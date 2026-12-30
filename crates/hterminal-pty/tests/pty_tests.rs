#[cfg(unix)]
use hterminal_pty::{discover_shells, PtySignal, SessionConfig, TerminalSession};
#[cfg(unix)]
use std::time::{Duration, Instant};

#[cfg(unix)]
#[test]
fn pty_session_echo_arabic_resize_and_exit() {
    let shells = discover_shells();
    assert!(!shells.is_empty(), "expected at least one shell on Unix");

    let session = TerminalSession::spawn(SessionConfig {
        executable: "/bin/sh".to_string(),
        arguments: vec![
            "-c".to_string(),
            "printf 'مرحبا Rust\\n'; exit 0".to_string(),
        ],
        working_directory: Some("/tmp".to_string()),
        startup_command: None,
        env: vec![],
        cols: 80,
        rows: 24,
        scrollback_lines: 200,
    })
    .unwrap();

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut found = false;
    while Instant::now() < deadline {
        let dump = session
            .state
            .lock()
            .unwrap()
            .active_buffer()
            .dump_all_logical_text();
        if dump.contains("مرحبا Rust") {
            found = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(
        found,
        "did not receive expected Arabic UTF-8 output from PTY"
    );

    session.resize(100, 30).unwrap();
    {
        let term = session.state.lock().unwrap();
        assert_eq!(term.cols(), 100);
        assert_eq!(term.rows(), 30);
    }

    let exit_deadline = Instant::now() + Duration::from_secs(5);
    let mut code = None;
    while Instant::now() < exit_deadline {
        if let Some(c) = session.try_wait_exit_code() {
            code = Some(c);
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    assert_eq!(code, Some(0));
}

#[cfg(unix)]
#[test]
fn pty_session_rejects_unsafe_launch_and_terminates_cleanly() {
    let res = TerminalSession::spawn(SessionConfig {
        executable: "/bin/sh; rm -rf /".to_string(),
        arguments: vec![],
        working_directory: Some("/tmp".to_string()),
        startup_command: None,
        env: vec![],
        cols: 80,
        rows: 24,
        scrollback_lines: 100,
    });
    assert!(res.is_err());

    let session = TerminalSession::spawn(SessionConfig {
        executable: "/bin/sh".to_string(),
        arguments: vec!["-c".to_string(), "sleep 30".to_string()],
        working_directory: Some("/tmp".to_string()),
        startup_command: None,
        env: vec![],
        cols: 80,
        rows: 24,
        scrollback_lines: 100,
    })
    .unwrap();
    session.send_signal(PtySignal::Kill).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut exited = false;
    while Instant::now() < deadline {
        if session.try_wait_exit_code().is_some() {
            exited = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(exited, "child process did not terminate after Kill signal");
}

#[cfg(windows)]
#[test]
fn windows_conpty_discovery_and_lifecycle() {
    use hterminal_pty::{discover_shells, PtySignal, SessionConfig, TerminalSession};
    use std::time::{Duration, Instant};

    let shells = discover_shells();
    assert!(!shells.is_empty(), "expected at least one shell on Windows");

    let unsafe_res = TerminalSession::spawn(SessionConfig {
        executable: "cmd.exe; calc.exe".to_string(),
        arguments: vec![],
        working_directory: None,
        startup_command: None,
        env: vec![],
        cols: 80,
        rows: 24,
        scrollback_lines: 100,
    });
    assert!(unsafe_res.is_err());

    let tmp_dir = std::env::temp_dir().to_string_lossy().into_owned();
    let session = TerminalSession::spawn(SessionConfig {
        executable: "cmd.exe".to_string(),
        arguments: vec!["/C".to_string(), "echo HTERM_WIN_OK".to_string()],
        working_directory: Some(tmp_dir),
        startup_command: None,
        env: vec![],
        cols: 80,
        rows: 24,
        scrollback_lines: 100,
    })
    .expect("ConPTY cmd.exe should spawn on Windows runner");

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut found = false;
    while Instant::now() < deadline {
        let dump = session
            .state
            .lock()
            .unwrap()
            .active_buffer()
            .dump_all_logical_text();
        if dump.contains("HTERM_WIN_OK") {
            found = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(found, "did not receive expected output from Windows ConPTY");

    session.resize(100, 30).unwrap();
    {
        let term = session.state.lock().unwrap();
        assert_eq!(term.cols(), 100);
        assert_eq!(term.rows(), 30);
    }

    let _ = session.send_signal(PtySignal::Kill);
}
