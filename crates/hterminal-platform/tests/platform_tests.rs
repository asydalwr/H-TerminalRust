use hterminal_platform::{
    detect_desktop_environment, detect_display_server, discover_linux_shells_from_content,
    open_safe_url, parse_os_release, windows_capability_summary,
};

#[test]
fn parses_linux_os_release_for_major_distros() {
    let ubuntu = "ID=ubuntu\nNAME=\"Ubuntu\"\nVERSION_ID=\"24.04\"\nPRETTY_NAME=\"Ubuntu 24.04 LTS\"\nID_LIKE=debian\n";
    let info = parse_os_release(ubuntu);
    assert_eq!(info.id, "ubuntu");
    assert_eq!(info.package_format, "deb");
    assert!(info.is_officially_targeted);

    let fedora = "ID=fedora\nNAME=Fedora\nVERSION_ID=41\n";
    let f = parse_os_release(fedora);
    assert_eq!(f.package_format, "rpm");
    assert!(f.is_officially_targeted);

    let derivative = "ID=nobara\nNAME=Nobara\nID_LIKE=fedora\n";
    let d = parse_os_release(derivative);
    assert_eq!(d.package_format, "rpm");
    assert!(!d.is_officially_targeted);
}

#[test]
fn detects_desktop_and_display_server() {
    assert_eq!(
        detect_desktop_environment(Some("ubuntu:GNOME"), None, None),
        "GNOME"
    );
    assert_eq!(
        detect_desktop_environment(Some("KDE"), None, None),
        "KDE Plasma"
    );
    assert_eq!(
        detect_desktop_environment(Some("Hyprland"), None, None),
        "Hyprland"
    );
    assert_eq!(
        detect_display_server(Some("wayland"), Some("wayland-0"), Some(":0")),
        "Wayland (XWayland available)"
    );
    assert_eq!(detect_display_server(Some("x11"), None, Some(":0")), "X11");
    assert_eq!(detect_display_server(None, None, None), "TTY / Headless");
}

#[test]
fn discovers_linux_shells_deduping_usrmerge_entries() {
    let etc_shells = "# comment\n/bin/bash\n/usr/bin/bash\n/usr/bin/zsh\n/nonexistent/shell\n";
    let shells = discover_linux_shells_from_content(etc_shells, Some("/usr/bin/zsh"), |p| {
        matches!(
            p,
            "/bin/bash" | "/usr/bin/bash" | "/usr/bin/zsh" | "/bin/sh"
        )
    });
    assert_eq!(shells.len(), 3);
    assert_eq!(shells[0].id, "zsh");
    assert!(shells[0].is_default);
    assert_eq!(shells[1].id, "bash");
    assert_eq!(shells[2].id, "sh");
}

#[test]
fn windows_capability_gates_match_os_builds() {
    let win10_old = windows_capability_summary(10, 0, 17134);
    assert!(!win10_old.supports_conpty);
    assert!(!win10_old.supports_system_backdrop);

    let win10_2004 = windows_capability_summary(10, 0, 19041);
    assert!(win10_2004.supports_conpty);
    assert!(win10_2004.supports_immersive_dark_mode);
    assert!(!win10_2004.supports_rounded_corners);

    let win11_22h2 = windows_capability_summary(10, 0, 22621);
    assert!(win11_22h2.is_windows_11_or_greater);
    assert!(win11_22h2.supports_system_backdrop);
    assert!(win11_22h2.supports_rounded_corners);
}

#[test]
fn opener_rejects_unsafe_url_schemes() {
    assert!(open_safe_url("javascript:alert(1)").is_err());
    assert!(open_safe_url("file:///etc/passwd").is_err());
    assert!(open_safe_url("https://user:pass@example.com").is_err());
}
