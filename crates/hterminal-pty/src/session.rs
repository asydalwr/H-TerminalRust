use hterminal_core::SecurityGuard;
use hterminal_engine::{InputEncoder, SpecialKey, TerminalState, VtParser};
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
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

#[derive(Debug, Clone)]
pub struct SessionConfig {
    pub executable: String,
    pub arguments: Vec<String>,
    pub working_directory: Option<String>,
    pub env: Vec<(String, String)>,
    pub cols: u16,
    pub rows: u16,
    pub scrollback_lines: usize,
}

pub struct TerminalSession {
    pub state: Arc<Mutex<TerminalState>>,
    pub dirty: Arc<AtomicBool>,
    pub alive: Arc<AtomicBool>,
    master: Mutex<Box<dyn MasterPty + Send>>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    child: Mutex<Box<dyn Child + Send + Sync>>,
    reader_thread: Option<JoinHandle<()>>,
}

impl TerminalSession {
    pub fn spawn(config: SessionConfig) -> Result<Self, PtyError> {
        if !SecurityGuard::is_valid_executable_path(&config.executable) {
            return Err(PtyError::UnsafeLaunch);
        }
        if let Some(ref cwd) = config.working_directory {
            if !cwd.trim().is_empty() && !SecurityGuard::is_valid_working_dir(cwd) {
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

        let mut cmd = CommandBuilder::new(&config.executable);
        for arg in &config.arguments {
            cmd.arg(arg);
        }
        if let Some(ref cwd) = config.working_directory {
            if !cwd.trim().is_empty() {
                cmd.cwd(cwd);
            }
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        if std::env::var("LANG").is_err() {
            cmd.env("LANG", "C.UTF-8");
        }
        for (k, v) in &config.env {
            cmd.env(k, v);
        }

        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| PtyError::Pty(e.to_string()))?;
        drop(pair.slave);

        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| PtyError::Pty(e.to_string()))?;
        let writer = Arc::new(Mutex::new(
            pair.master
                .take_writer()
                .map_err(|e| PtyError::Pty(e.to_string()))?,
        ));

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
                let mut buf = [0u8; 8192];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            let replies = {
                                let mut term =
                                    state_bg.lock().unwrap_or_else(|e| e.into_inner());
                                parser.process_bytes(&buf[..n], &mut term)
                            };
                            if !replies.is_empty() {
                                if let Ok(mut w) = writer_bg.lock() {
                                    for r in replies {
                                        let _ = w.write_all(&r);
                                    }
                                    let _ = w.flush();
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

        Ok(Self {
            state,
            dirty,
            alive,
            master: Mutex::new(pair.master),
            writer,
            child: Mutex::new(child),
            reader_thread: Some(reader_thread),
        })
    }

    pub fn send_bytes(&self, data: &[u8]) -> Result<(), PtyError> {
        let mut w = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        w.write_all(data)?;
        w.flush()?;
        Ok(())
    }

    pub fn send_text(&self, text: &str) -> Result<(), PtyError> {
        self.send_bytes(&InputEncoder::encode_text(text))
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
        let app_cursor = self
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .app_cursor_keys;
        let bytes = InputEncoder::encode_special_key(key, app_cursor);
        self.send_bytes(&bytes)
    }

    pub fn send_ctrl_c(&self) -> Result<(), PtyError> {
        self.send_bytes(&[0x03])
    }

    pub fn resize(&self, cols: u16, rows: u16) -> Result<(), PtyError> {
        let cols = cols.max(1);
        let rows = rows.max(1);
        {
            let mut term = self.state.lock().unwrap_or_else(|e| e.into_inner());
            term.resize(cols as usize, rows as usize);
        }
        let master = self.master.lock().unwrap_or_else(|e| e.into_inner());
        master
            .resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| PtyError::Pty(e.to_string()))?;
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
        let mut child = self.child.lock().unwrap_or_else(|e| e.into_inner());
        let _ = child.kill();
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        self.kill();
        if let Some(handle) = self.reader_thread.take() {
            let _ = handle.join();
        }
    }
}
