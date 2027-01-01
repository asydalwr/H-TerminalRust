use hterminal_core::{
    export_as_html, export_as_markdown, export_as_text, AppPaths, AppSettings, ColorKind,
    ColorPalette, HistoryService, ProfileService, Rgb, SavedPaneState, SavedSessionSnapshot,
    SavedTabState, SecurityGuard, SessionRestoreService, SettingsService, TerminalColor,
    TerminalProfile, ThemeCatalog,
};
use std::collections::BTreeMap;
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
fn paste_guard_catches_escape_and_csi_breakouts_bilingual() {
    let settings = AppSettings::default();

    let esc = SecurityGuard::evaluate_paste("echo hi\x1b[201~rm -rf /", &settings);
    assert!(esc.requires_confirmation);
    assert!(esc.warning_message.unwrap().contains("ESC/CSI"));

    let esc_en = SecurityGuard::evaluate_paste_localized("echo\x1b[201~id", &settings, false);
    assert!(esc_en.requires_confirmation);
    assert!(esc_en.warning_message.unwrap().contains("Sanitize"));

    let c1_csi = SecurityGuard::evaluate_paste("hello\u{009B}201~id", &settings);
    assert!(c1_csi.requires_confirmation);

    let multiline = SecurityGuard::evaluate_paste("line1\nline2", &settings);
    assert!(multiline.requires_confirmation);

    let clean = SecurityGuard::evaluate_paste("cargo test --workspace", &settings);
    assert!(!clean.requires_confirmation);
}

#[test]
fn safe_http_url_rejects_userinfo_backslash_and_control() {
    assert!(SecurityGuard::is_safe_http_url(
        "https://github.com/asydalwr/H-TerminalRust"
    ));
    assert!(SecurityGuard::is_safe_http_url(
        "http://example.com/path?a=1&b=2"
    ));

    assert!(!SecurityGuard::is_safe_http_url("javascript:alert(1)"));
    assert!(!SecurityGuard::is_safe_http_url("file:///etc/passwd"));
    assert!(!SecurityGuard::is_safe_http_url(
        "https://user:pass@example.com"
    ));
    assert!(!SecurityGuard::is_safe_http_url(
        "https://example.com\\evil"
    ));
    assert!(!SecurityGuard::is_safe_http_url(
        "https://example.com/\nfoo"
    ));
    assert!(!SecurityGuard::is_safe_http_url(
        "https://example.com/ has space"
    ));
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
fn unc_shell_substitution_and_background_image_guards() {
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
    assert_eq!(
        SecurityGuard::quote_windows_shell_path(r"C:\My Docs\file.txt"),
        r#""C:\My Docs\file.txt""#
    );

    let dir = unique_temp_dir("bg");
    let bad_ext = dir.join("evil.sh");
    fs::write(&bad_ext, "#!/bin/sh").unwrap();
    assert!(!SecurityGuard::is_safe_background_image_path(
        &bad_ext.to_string_lossy()
    ));
    let good_png = dir.join("bg.png");
    fs::write(&good_png, b"\x89PNG\r\n\x1a\n").unwrap();
    assert!(SecurityGuard::is_safe_background_image_path(
        &good_png.to_string_lossy()
    ));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn path_variable_expansion_handles_tilde_and_userprofile() {
    let expanded_tilde = AppPaths::expand_path_variables("~/projects");
    assert!(expanded_tilde.ends_with("projects"));
    let expanded_up = AppPaths::expand_path_variables("%USERPROFILE%/docs");
    assert!(expanded_up.ends_with("docs"));
    assert!(!expanded_up.contains("%USERPROFILE%"));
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
fn theme_catalog_supports_v3_and_legacy_v2_aliases() {
    let catalog = ThemeCatalog::built_in_themes();
    assert!(catalog.len() >= 4);
    assert_eq!(ThemeCatalog::resolve("oled-dark", &[]).id, "oled-dark");
    assert_eq!(ThemeCatalog::resolve("dark-fluent", &[]).id, "oled-dark");
    assert_eq!(
        ThemeCatalog::resolve("light-fluent", &[]).id,
        "fluent-light"
    );
    assert_eq!(
        ThemeCatalog::resolve("arabic-midnight", &[]).id,
        "midnight-gold"
    );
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
fn history_service_filters_secrets_sorts_and_clears() {
    let dir = unique_temp_dir("history");
    let path = dir.join("history.json");
    let svc = HistoryService::new(path, 100);
    svc.record_command("cargo test", "default");
    svc.record_command("cargo test", "default");
    svc.record_command("git status", "default");
    svc.record_command("export GITHUB_TOKEN=ghp_1234567890abcdef", "default");
    svc.record_command("curl -H 'Authorization: Bearer abc'", "default");
    svc.record_command("psql connectionstring=postgres://secret", "default");

    let all = svc.suggestions("", 10);
    assert_eq!(all, vec!["cargo test", "git status"]);
    assert_eq!(svc.recent(1).len(), 1);
    svc.clear();
    assert!(svc.suggestions("", 10).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn settings_import_sanitizes_dangerous_fields() {
    let dir = unique_temp_dir("settings");
    let svc = SettingsService::new(dir.clone());
    let import_path = dir.join("import.json");
    let json = r#"{
        "active_theme_id": "midnight-gold",
        "font_size": 999.0,
        "background_image_path": "\\\\evil\\share\\bg.png",
        "trusted_plugin_hashes": ["deadbeef"],
        "telemetry_enabled": true,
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
    assert!(!imported.telemetry_enabled);
    assert!(imported
        .profiles
        .iter()
        .all(|p| p.startup_command.is_none()));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn settings_migrates_legacy_v2_pascal_case_and_creates_backup() {
    let dir = unique_temp_dir("settings_v2");
    let settings_file = dir.join("settings.json");
    let v2_json = r#"{
        "SchemaVersion": 1,
        "ActiveThemeId": "arabic-midnight",
        "DefaultProfileId": "bash",
        "FontFamily": "JetBrains Mono",
        "ArabicFallbackFontFamily": "Noto Sans Arabic",
        "FontSize": 16.0,
        "LineHeightMultiplier": 1.3,
        "Backdrop": "Acrylic",
        "CursorShape": "Block",
        "ScrollbackLines": 25000,
        "TelemetryEnabled": true,
        "Profiles": [{
            "Id": "custom-bash",
            "Name": "Custom Bash",
            "CommandLine": "/bin/bash",
            "Arguments": "-l -i",
            "WorkingDirectory": "%USERPROFILE%",
            "IsDefault": true
        }]
    }"#;
    fs::write(&settings_file, v2_json).unwrap();

    let svc = SettingsService::new(dir.clone());
    let loaded = svc.load();
    assert_eq!(loaded.schema_version, 3);
    assert_eq!(loaded.active_theme_id, "midnight-gold");
    assert_eq!(loaded.font_size, 16.0);
    assert_eq!(loaded.scrollback_lines, 25000);
    assert!(!loaded.telemetry_enabled);
    assert_eq!(loaded.profiles.len(), 1);
    assert_eq!(loaded.profiles[0].arguments, vec!["-l", "-i"]);
    assert!(dir.join("settings.json.v1.bak").is_file());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn session_restore_round_trips_and_clamps_split_ratios() {
    let dir = unique_temp_dir("session");
    let svc = SessionRestoreService::new(dir.clone());
    let snap = SavedSessionSnapshot {
        schema_version: 3,
        saved_at_utc: String::new(),
        active_tab_index: 0,
        tabs: vec![SavedTabState {
            title: "Main".into(),
            profile_id: "bash".into(),
            working_directory: "/tmp".into(),
            is_pinned: true,
            root_pane: Some(SavedPaneState {
                is_leaf: false,
                profile_id: String::new(),
                working_directory: String::new(),
                split_orientation: "Vertical".into(),
                split_ratio: 99.0,
                first_child: Some(Box::new(SavedPaneState {
                    is_leaf: true,
                    profile_id: "bash".into(),
                    working_directory: "/tmp".into(),
                    split_orientation: "Vertical".into(),
                    split_ratio: 0.5,
                    first_child: None,
                    second_child: None,
                })),
                second_child: Some(Box::new(SavedPaneState {
                    is_leaf: true,
                    profile_id: "sh".into(),
                    working_directory: "/tmp".into(),
                    split_orientation: "Vertical".into(),
                    split_ratio: 0.5,
                    first_child: None,
                    second_child: None,
                })),
            }),
        }],
    };
    svc.save(&snap).unwrap();
    let loaded = svc.load().unwrap();
    assert_eq!(loaded.tabs.len(), 1);
    assert!(loaded.tabs[0].is_pinned);
    let ratio = loaded.tabs[0].root_pane.as_ref().unwrap().split_ratio;
    assert!((ratio - 0.85).abs() < 1e-5);

    // ProfileService merge deduplication
    let user = vec![TerminalProfile {
        id: "my-bash".into(),
        name: "My Bash".into(),
        command_line: "/bin/bash".into(),
        arguments: vec![],
        working_directory: "/tmp".into(),
        startup_command: None,
        env: BTreeMap::new(),
        is_default: true,
    }];
    let disc = vec![
        TerminalProfile {
            id: "bash".into(),
            name: "Bash".into(),
            command_line: "/bin/bash".into(),
            arguments: vec![],
            working_directory: "/tmp".into(),
            startup_command: None,
            env: BTreeMap::new(),
            is_default: false,
        },
        TerminalProfile {
            id: "sh".into(),
            name: "POSIX sh".into(),
            command_line: "/bin/sh".into(),
            arguments: vec![],
            working_directory: "/tmp".into(),
            startup_command: None,
            env: BTreeMap::new(),
            is_default: false,
        },
    ];
    let merged = ProfileService::merge_profiles(&user, &disc);
    assert_eq!(merged.len(), 2);
    assert_eq!(merged[0].id, "my-bash");
    assert_eq!(merged[1].id, "sh");

    let _ = fs::remove_dir_all(&dir);
}
