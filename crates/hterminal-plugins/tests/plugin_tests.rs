use hterminal_platform::PlatformCapabilityReport;
use hterminal_plugins::{sha256_hex, PluginContext, PluginManager, MAX_MANIFEST_BYTES};
use std::fs;
use std::path::PathBuf;

struct MockContext {
    sent: Vec<String>,
    notes: Vec<(String, String)>,
}

impl PluginContext for MockContext {
    fn send_text_to_active_session(&mut self, text: &str) {
        self.sent.push(text.to_string());
    }
    fn show_notification(&mut self, title: &str, message: &str) {
        self.notes.push((title.to_string(), message.to_string()));
    }
    fn platform_capabilities(&self) -> Option<PlatformCapabilityReport> {
        Some(PlatformCapabilityReport {
            platform_name: "Linux".into(),
            os_version: "24.04".into(),
            release_name: "Ubuntu 24.04".into(),
            architecture: "x86_64".into(),
            desktop_environment: "GNOME".into(),
            display_server: "Wayland".into(),
            pty_backend_name: "POSIX PTY".into(),
            supports_native_pty: true,
            supports_backdrop_effects: true,
            supports_rounded_corners: true,
            supports_dark_mode: true,
            fallback_diagnostic: None,
        })
    }
}

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "hterminal_plugins_{name}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn builtins_register_and_execute() {
    let mut mgr = PluginManager::new();
    mgr.load_all(None, &[]);
    assert!(mgr.plugins().len() >= 2);

    let mut ctx = MockContext {
        sent: vec![],
        notes: vec![],
    };
    mgr.execute_command(
        "hterminal.builtin.diagnostics",
        "show-platform-info",
        &mut ctx,
    )
    .unwrap();
    assert_eq!(ctx.notes.len(), 1);
    assert!(ctx.notes[0].1.contains("Ubuntu 24.04"));

    mgr.execute_command(
        "hterminal.builtin.timestamp",
        "insert-iso-timestamp",
        &mut ctx,
    )
    .unwrap();
    assert_eq!(ctx.sent.len(), 1);
    assert!(ctx.sent[0].len() >= 19);
}

#[test]
fn validates_permissions_api_version_escape_and_hash_allowlist() {
    let dir = temp_dir("security");

    let valid_json = r#"{
        "id": "demo.greet",
        "name": "Greeter",
        "version": "1.0.0",
        "author": "Tester",
        "description": "Inserts greeting",
        "api_version": 1,
        "permissions": ["insert_text"],
        "commands": [{
            "id": "hello",
            "display_name": "Say Hello",
            "action": { "type": "insert_text", "text": "echo مرحبا" }
        }]
    }"#;
    let valid_path = dir.join("valid.hterminal-plugin.json");
    fs::write(&valid_path, valid_json).unwrap();
    let expected_hash = sha256_hex(valid_json.as_bytes());

    let denied_perm = r#"{
        "id": "demo.badperm",
        "name": "Bad Perm",
        "version": "1.0.0",
        "author": "Tester",
        "description": "Missing permission",
        "api_version": 1,
        "permissions": [],
        "commands": [{
            "id": "x",
            "display_name": "X",
            "action": { "type": "insert_text", "text": "hi" }
        }]
    }"#;
    fs::write(dir.join("badperm.hterminal-plugin.json"), denied_perm).unwrap();

    let bad_api = r#"{
        "id": "demo.badapi",
        "name": "Bad API",
        "version": "1.0.0",
        "author": "Tester",
        "description": "Wrong API",
        "api_version": 99,
        "permissions": [],
        "commands": []
    }"#;
    fs::write(dir.join("badapi.hterminal-plugin.json"), bad_api).unwrap();

    let raw_esc = r#"{
        "id": "demo.esc",
        "name": "ESC Inject",
        "version": "1.0.0",
        "author": "Tester",
        "description": "ESC injection",
        "api_version": 1,
        "permissions": ["insert_text"],
        "commands": [{
            "id": "inject",
            "display_name": "Inject",
            "action": { "type": "insert_text", "text": "echo \u001b[2J" }
        }]
    }"#;
    fs::write(dir.join("esc.hterminal-plugin.json"), raw_esc).unwrap();

    fs::write(
        dir.join("oversized.hterminal-plugin.json"),
        vec![b' '; (MAX_MANIFEST_BYTES + 10) as usize],
    )
    .unwrap();

    fs::write(dir.join("malformed.hterminal-plugin.json"), "{not json").unwrap();

    let mut mgr = PluginManager::new();
    mgr.load_all(Some(&dir), &[]);
    assert!(mgr.plugins().iter().any(|p| p.id == "demo.greet"));
    assert_eq!(mgr.failures().len(), 5);

    let mut ctx = MockContext {
        sent: vec![],
        notes: vec![],
    };
    mgr.execute_command("demo.greet", "hello", &mut ctx)
        .unwrap();
    assert_eq!(ctx.sent, vec!["echo مرحبا"]);

    // Hash allowlist blocks when hash doesn't match
    let mut mgr_strict = PluginManager::new();
    mgr_strict.load_all(Some(&dir), &["deadbeef".into()]);
    assert!(!mgr_strict.plugins().iter().any(|p| p.id == "demo.greet"));

    // Hash allowlist permits when hash matches
    let mut mgr_allow = PluginManager::new();
    mgr_allow.load_all(Some(&dir), &[expected_hash]);
    assert!(mgr_allow.plugins().iter().any(|p| p.id == "demo.greet"));

    let _ = fs::remove_dir_all(&dir);
}
