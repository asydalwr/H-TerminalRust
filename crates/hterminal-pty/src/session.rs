use hterminal_core::{AppPaths, SecurityGuard};
use hterminal_engine::{InputEncoder, KeyModifiers, SpecialKey, TerminalState, VtParser};
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PtyError {
    #[error("PTY error: {0}")]
    Pty(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Unsafe executable or working directory rejected")]
    UnsafeLaunch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PtySignal {
    Interrupt,
    Quit,
    Terminate,
    Kill,
}

#[derive(Debug, Clone)]
pub struct SessionConfig {
    pub executable: String,
    pub arguments: Vec<String>,
    pub working_directory: Option<String>,
    pub startup_command: Option<String>,
    pub env: Vec<(String, String)>,
    pub cols: u16,
    pub rows: u16,
    pub scrollback_lines: usize,
}

pub struct TerminalSession {
    pub state: Arc<Mutex<TerminalState>>,
    pub dirty: Arc<AtomicBool>,
    pub alive: Arc<AtomicBool>,
    pub process_id: Option<u32>,
    master: Mutex<Option<Box<dyn MasterPty + Send>>>,
    writer: Arc<Mutex<Option<Box<dyn Write + Send>>>>,
    child: Mutex<Box<dyn Child + Send + Sync>>,
    #[cfg(windows)]
    _job: Option<hterminal_platform::windows::ChildJobObject>,
    reader_thread: Option<JoinHandle<()>>,
}

impl TerminalSession {
    pub fn spawn(config: SessionConfig) -> Result<Self, PtyError> {
        let exe = AppPaths::expand_path_variables(&config.executable);
        if !SecurityGuard::is_valid_executable_path(&exe) {
            return Err(PtyError::UnsafeLaunch);
        }
        let expanded_cwd = config
            .working_directory
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(AppPaths::expand_path_variables);
        if let Some(ref cwd) = expanded_cwd {
            if !SecurityGuard::is_valid_working_dir(cwd) {
                return Err(PtyError::UnsafeLaunch);
            }
        }

        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: config.rows.max(1),
                cols: config.cols.max(1),
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| PtyError::Pty(e.to_string()))?;

        #[cfg(unix)]
        if let Some(fd) = pair.master.as_raw_fd() {
            let _ = hterminal_platform::linux::enable_pty_iutf8(fd);
        }

        let mut cmd = CommandBuilder::new(&exe);
        for arg in &config.arguments {
            cmd.arg(arg);
        }
        if let Some(ref cwd) = expanded_cwd {
            if std::path::Path::new(cwd).is_dir() {
                cmd.cwd(cwd);
            }
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        let lang_is_utf8 = std::env::var("LANG")
            .map(|l| {
                l.to_ascii_uppercase().contains("UTF-8") || l.to_ascii_uppercase().contains("UTF8")
            })
            .unwrap_or(false);
        if !lang_is_utf8 {
            cmd.env("LANG", "C.UTF-8");
        }
        for (k, v) in &config.env {
            cmd.env(k, v);
        }

        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| PtyError::Pty(e.to_string()))?;
        let process_id = child.process_id();
        drop(pair.slave);

        #[cfg(windows)]
        let _job = process_id.and_then(hterminal_platform::windows::ChildJobObject::attach_pid);

        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| PtyError::Pty(e.to_string()))?;
        let writer = Arc::new(Mutex::new(Some(
            pair.master
                .take_writer()
                .map_err(|e| PtyError::Pty(e.to_string()))?,
        )));

        let state = Arc::new(Mutex::new(TerminalState::new(
            config.cols.max(1) as usize,
            config.rows.max(1) as usize,
            config.scrollback_lines,
        )));
        let dirty = Arc::new(AtomicBool::new(true));
        let alive = Arc::new(AtomicBool::new(true));

        let state_bg = Arc::clone(&state);
        let dirty_bg = Arc::clone(&dirty);
        let alive_bg = Arc::clone(&alive);
        let writer_bg = Arc::clone(&writer);

        let reader_thread = thread::Builder::new()
            .name("hterminal-pty-reader".to_string())
            .spawn(move || {
                let mut parser = VtParser::new();
                let mut buf = [0u8; 16384];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            let replies = {
                                let mut term = state_bg.lock().unwrap_or_else(|e| e.into_inner());
                                parser.process_bytes(&buf[..n], &mut term)
                            };
                            if !replies.is_empty() {
                                if let Ok(mut guard) = writer_bg.lock() {
                                    if let Some(ref mut w) = *guard {
                                        for r in replies {
                                            let _ = w.write_all(&r);
                                        }
                                        let _ = w.flush();
                                    }
                                }
                            }
                            dirty_bg.store(true, Ordering::Release);
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
                alive_bg.store(false, Ordering::Release);
                dirty_bg.store(true, Ordering::Release);
            })
            .map_err(PtyError::Io)?;

        let session = Self {
            state,
            dirty,
            alive,
            process_id,
            master: Mutex::new(Some(pair.master)),
            writer,
            child: Mutex::new(child),
            #[cfg(windows)]
            _job,
            reader_thread: Some(reader_thread),
        };

        if let Some(ref startup) = config.startup_command {
            let trimmed = startup.trim();
            if !trimmed.is_empty() && !trimmed.contains('\x1b') {
                let _ = session.send_text(&format!("{trimmed}\r"));
            }
        }

        Ok(session)
    }

    pub fn send_bytes(&self, data: &[u8]) -> Result<(), PtyError> {
        let mut guard = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        let Some(ref mut w) = *guard else {
            return Err(PtyError::Pty("PTY writer is closed".into()));
        };
        w.write_all(data)?;
        w.flush()?;
        Ok(())
    }

    pub fn send_text(&self, text: &str) -> Result<(), PtyError> {
        self.send_bytes(&InputEncoder::encode_text(text))
    }

    pub fn send_alt_text(&self, text: &str) -> Result<(), PtyError> {
        self.send_bytes(&InputEncoder::encode_alt_text(text))
    }

    pub fn send_paste(&self, text: &str) -> Result<(), PtyError> {
        let bracketed = self
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .bracketed_paste_mode;
        let payload = InputEncoder::encode_paste(text, bracketed);
        self.send_bytes(&payload)
    }

    pub fn send_key(&self, key: SpecialKey) -> Result<(), PtyError> {
        self.send_key_with_mods(key, KeyModifiers::NONE)
    }

    pub fn send_key_with_mods(&self, key: SpecialKey, mods: KeyModifiers) -> Result<(), PtyError> {
        let app_cursor = self
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .app_cursor_keys;
        let bytes = InputEncoder::encode_special_key_with_mods(key, mods, app_cursor);
        self.send_bytes(&bytes)
    }

    pub fn send_mouse_sgr(
        &self,
        button: u8,
        col_1based: usize,
        row_1based: usize,
        press: bool,
    ) -> Result<(), PtyError> {
        let bytes = InputEncoder::encode_mouse_sgr(button, col_1based, row_1based, press);
        self.send_bytes(&bytes)
    }

    pub fn send_ctrl_c(&self) -> Result<(), PtyError> {
        self.send_signal(PtySignal::Interrupt)
    }

    pub fn send_signal(&self, signal: PtySignal) -> Result<(), PtyError> {
        match signal {
            PtySignal::Interrupt => self.send_bytes(&[0x03]),
            PtySignal::Quit => self.send_bytes(&[0x1C]),
            PtySignal::Terminate => {
                #[cfg(unix)]
                if let Some(pid) = self.process_id {
                    hterminal_platform::linux::signal_process_group(pid, libc::SIGTERM);
                }
                #[cfg(windows)]
                self.kill();
                Ok(())
            }
            PtySignal::Kill => {
                self.kill();
                Ok(())
            }
        }
    }

    pub fn current_working_dir(&self) -> Option<String> {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .current_working_dir
            .clone()
    }

    pub fn resize(&self, cols: u16, rows: u16) -> Result<(), PtyError> {
        let cols = cols.max(1);
        let rows = rows.max(1);
        {
            let mut term = self.state.lock().unwrap_or_else(|e| e.into_inner());
            term.resize(cols as usize, rows as usize);
        }
        let guard = self.master.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ref master) = *guard {
            master
                .resize(PtySize {
                    rows,
                    cols,
                    pixel_width: 0,
                    pixel_height: 0,
                })
                .map_err(|e| PtyError::Pty(e.to_string()))?;
        }
        self.dirty.store(true, Ordering::Release);
        Ok(())
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Acquire)
    }

    pub fn take_dirty(&self) -> bool {
        self.dirty.swap(false, Ordering::AcqRel)
    }

    pub fn try_wait_exit_code(&self) -> Option<u32> {
        let mut child = self.child.lock().unwrap_or_else(|e| e.into_inner());
        child.try_wait().ok().flatten().map(|s| s.exit_code())
    }

    pub fn kill(&self) {
        #[cfg(unix)]
        if let Some(pid) = self.process_id {
            hterminal_platform::linux::signal_process_group(pid, libc::SIGHUP);
            hterminal_platform::linux::signal_process_group(pid, libc::SIGKILL);
        }
        let mut child = self.child.lock().unwrap_or_else(|e| e.into_inner());
        let _ = child.kill();
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        // Close writer & master first to wake reader thread promptly.
        if let Ok(mut w) = self.writer.lock() {
            w.take();
        }
        self.kill();
        if let Ok(mut m) = self.master.lock() {
            m.take();
        }
        if let Some(handle) = self.reader_thread.take() {
            let deadline = Instant::now() + Duration::from_millis(500);
            while !handle.is_finished() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(10));
            }
            if handle.is_finished() {
                let _ = handle.join();
            }
        }
    }
}
