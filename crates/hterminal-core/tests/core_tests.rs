use hterminal_core::{
    export_as_html, export_as_markdown, export_as_text, AppSettings, ColorKind, ColorPalette,
    HistoryService, Rgb, SecurityGuard, SettingsService, TerminalColor, ThemeCatalog,
};
use std::fs;
use std::path::PathBuf;

fn unique_temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "hterminal_core_test_{}_{}_{}",
        name,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn paste_guard_catches_escape_and_csi_breakouts() {
    let settings = AppSettings::default();

    let esc = SecurityGuard::evaluate_paste("echo hi\x1b[201~rm -rf /", &settings);
    assert!(esc.requires_confirmation);

    let c1_csi = SecurityGuard::evaluate_paste("hello\u{009B}201~id", &settings);
    assert!(c1_csi.requires_confirmation);

    let multiline = SecurityGuard::evaluate_paste("line1\nline2", &settings);
    assert!(multiline.requires_confirmation);

    let clean = SecurityGuard::evaluate_paste("cargo test --workspace", &settings);
    assert!(!clean.requires_confirmation);
}

#[test]
fn safe_http_url_rejects_userinfo_backslash_and_control() {
    assert!(SecurityGuard::is_safe_http_url("https://github.com/asydalwr/H-TerminalRust"));
    assert!(SecurityGuard::is_safe_http_url("http://example.com/path?a=1&b=2"));

    assert!(!SecurityGuard::is_safe_http_url("javascript:alert(1)"));
    assert!(!SecurityGuard::is_safe_http_url("file:///etc/passwd"));
    assert!(!SecurityGuard::is_safe_http_url("https://user:pass@example.com"));
    assert!(!SecurityGuard::is_safe_http_url("https://example.com\\evil"));
    assert!(!SecurityGuard::is_safe_http_url("https://example.com/\nfoo"));
    assert!(!SecurityGuard::is_safe_http_url("https://example.com/ has space"));
}

#[test]
fn find_safe_urls_trims_arabic_and_english_punctuation() {
    let urls = SecurityGuard::find_safe_urls(
        "الموقع https://example.com/docs، وأيضا (https://rust-lang.org/learn).",
    );
    assert_eq!(urls.len(), 2);
    assert_eq!(urls[0].url, "https://example.com/docs");
    assert_eq!(urls[1].url, "https://rust-lang.org/learn");
}

#[test]
fn unc_and_shell_substitution_guards() {
    assert!(SecurityGuard::is_unc_path(r"\\server\share\file"));
    assert!(SecurityGuard::is_unc_path("//server/share"));
    assert!(!SecurityGuard::is_unc_path("/home/user/project"));

    assert!(SecurityGuard::contains_shell_substitution("echo $(id)"));
    assert!(SecurityGuard::contains_shell_substitution("echo `whoami`"));
    assert!(SecurityGuard::contains_shell_substitution("ls; rm -rf /"));
    assert!(!SecurityGuard::contains_shell_substitution("/usr/bin/bash"));

    assert_eq!(
        SecurityGuard::quote_posix_shell_path("/tmp/my 'dir'/file.txt"),
        "'/tmp/my '\\''dir'\\''/file.txt'"
    );
}

#[test]
fn color_parsing_and_srgb_conversion() {
    let c3 = TerminalColor::from_hex("#f80");
    assert_eq!(c3.kind, ColorKind::Rgb);
    assert_eq!((c3.r, c3.g, c3.b), (255, 136, 0));

    let c6 = TerminalColor::from_hex("#22D3EE");
    assert_eq!(c6.kind, ColorKind::Rgb);
    assert_eq!((c6.r, c6.g, c6.b), (34, 211, 238));

    let palette = ColorPalette::default();
    let gray = TerminalColor::from_indexed256(240).resolve(&palette, true);
    assert_eq!(gray.r, gray.g);
    assert_eq!(gray.g, gray.b);

    let cube = TerminalColor::from_indexed256(196).resolve(&palette, true);
    assert_eq!(cube, Rgb::new(255, 0, 0));

    let linear = Rgb::new(255, 128, 0).to_wgpu_rgba(0.5);
    assert!((linear[0] - 1.0).abs() < 1e-5);
    assert!(linear[1] > 0.2 && linear[1] < 0.23);
    assert_eq!(linear[2], 0.0);
    assert_eq!(linear[3], 0.5);
}

#[test]
fn theme_catalog_contains_expected_themes() {
    let catalog = ThemeCatalog::built_in_themes();
    assert!(catalog.len() >= 4);
    assert_eq!(ThemeCatalog::resolve("oled-dark", &[]).id, "oled-dark");
    assert_eq!(ThemeCatalog::resolve("midnight-gold", &[]).id, "midnight-gold");
    assert_eq!(ThemeCatalog::resolve("fluent-light", &[]).id, "fluent-light");
    assert_eq!(ThemeCatalog::resolve("nonexistent", &[]).id, "oled-dark");
}

#[test]
fn export_html_escapes_xss_and_invalid_colors() {
    let dir = unique_temp_dir("export");
    let html_path = dir.join("out.html");
    export_as_html(
        "<script>alert(1)</script> مرحباً",
        "<b>title</b>",
        "red;background:url(evil)",
        "#112233",
        &html_path,
    )
    .unwrap();
    let html = fs::read_to_string(&html_path).unwrap();
    assert!(!html.contains("<script>"));
    assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(html.contains("&lt;b&gt;title&lt;/b&gt;"));
    assert!(html.contains("background: #060A13;"));
    assert!(html.contains("color: #112233;"));

    let md_path = dir.join("out.md");
    export_as_markdown("line with ``` backticks\nnext", "Title\nInjected", &md_path).unwrap();
    let md = fs::read_to_string(&md_path).unwrap();
    assert!(md.starts_with("# Title Injected\n\n````text\n"));

    let txt_path = dir.join("out.txt");
    export_as_text("plain text", &txt_path).unwrap();
    assert_eq!(fs::read_to_string(&txt_path).unwrap(), "plain text");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn history_service_filters_secrets_and_sorts_by_frequency() {
    let dir = unique_temp_dir("history");
    let path = dir.join("history.json");
    let svc = HistoryService::new(path, 100);
    svc.record_command("cargo test", "default");
    svc.record_command("cargo test", "default");
    svc.record_command("git status", "default");
    svc.record_command("export GITHUB_TOKEN=ghp_1234567890abcdef", "default");
    svc.record_command("curl -H 'Authorization: Bearer abc'", "default");

    let all = svc.suggestions("", 10);
    assert_eq!(all, vec!["cargo test", "git status"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn settings_import_sanitizes_dangerous_fields() {
    let dir = unique_temp_dir("settings");
    let svc = SettingsService::new(dir.join("settings.json"));
    let import_path = dir.join("import.json");
    let json = r#"{
        "active_theme_id": "midnight-gold",
        "font_size": 999.0,
        "background_image_path": "\\\\evil\\share\\bg.png",
        "trusted_plugin_hashes": ["deadbeef"],
        "profiles": [{
            "id": "evil",
            "name": "Evil",
            "command_line": "bash",
            "arguments": [],
            "working_directory": "/tmp",
            "startup_command": "rm -rf /"
        }]
    }"#;
    fs::write(&import_path, json).unwrap();

    let imported = svc.import_settings(&import_path).unwrap();
    assert_eq!(imported.active_theme_id, "midnight-gold");
    assert!(imported.font_size <= 48.0);
    assert!(imported.background_image_path.is_none());
    assert!(imported.trusted_plugin_hashes.is_empty());
    assert!(imported.profiles.iter().all(|p| p.startup_command.is_none()));

    let _ = fs::remove_dir_all(&dir);
}
