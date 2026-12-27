use hterminal_pty::{discover_shells, SessionConfig, TerminalSession};
use std::time::{Duration, Instant};

#[cfg(unix)]
#[test]
fn pty_session_echo_arabic_resize_and_exit() {
    let shells = discover_shells();
    assert!(!shells.is_empty(), "expected at least one shell on Unix");

    let session = TerminalSession::spawn(SessionConfig {
        executable: "/bin/sh".to_string(),
        arguments: vec!["-c".to_string(), "printf 'مرحبا Rust\\n'; exit 0".to_string()],
        working_directory: Some("/tmp".to_string()),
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
    assert!(found, "did not receive expected Arabic UTF-8 output from PTY");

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
