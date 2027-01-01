#[cfg(target_os = "linux")]
use crate::capabilities::PlatformCapabilityReport;
use crate::DiscoveredShell;
use std::collections::HashSet;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinuxDistroInfo {
    pub id: String,
    pub name: String,
    pub version_id: String,
    pub pretty_name: String,
    pub id_like: String,
    pub distro_family: String,
    pub package_format: String,
    pub is_officially_targeted: bool,
}

fn known_distro(id: &str) -> Option<(&'static str, &'static str)> {
    match id {
        "ubuntu" | "linuxmint" | "pop" | "zorin" | "elementary" => Some(("Debian/Ubuntu", "deb")),
        "debian" | "kali" => Some(("Debian", "deb")),
        "fedora" => Some(("Red Hat / Fedora", "rpm")),
        "rhel" | "rocky" | "almalinux" => Some(("Red Hat Enterprise", "rpm")),
        "opensuse-leap" | "opensuse-tumbleweed" => Some(("SUSE", "rpm")),
        "arch" | "manjaro" => Some(("Arch Linux", "pkg.tar.zst")),
        _ => None,
    }
}

pub fn parse_os_release(content: &str) -> LinuxDistroInfo {
    let mut id = String::from("linux");
    let mut name = String::from("Linux");
    let mut version_id = String::new();
    let mut build_id = String::new();
    let mut pretty_name = String::new();
    let mut id_like = String::new();

    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim().trim_matches('"').trim_matches('\'');
        match key.to_ascii_uppercase().as_str() {
            "ID" => id = val.to_ascii_lowercase(),
            "NAME" => name = val.to_string(),
            "VERSION_ID" => version_id = val.to_string(),
            "BUILD_ID" => build_id = val.to_string(),
            "PRETTY_NAME" => pretty_name = val.to_string(),
            "ID_LIKE" => id_like = val.to_string(),
            _ => {}
        }
    }

    if version_id.is_empty() {
        version_id = build_id;
    }
    if pretty_name.is_empty() {
        pretty_name = if version_id.is_empty() {
            name.clone()
        } else {
            format!("{name} {version_id}")
        };
    }

    let (family, pkg, official) = if let Some((f, p)) = known_distro(&id) {
        (f, p, true)
    } else {
        let like = id_like.to_ascii_lowercase();
        if like.contains("debian") || like.contains("ubuntu") {
            ("Debian Derivative", "deb", false)
        } else if like.contains("fedora") || like.contains("rhel") {
            ("RPM Derivative", "rpm", false)
        } else if like.contains("suse") {
            ("SUSE Derivative", "rpm", false)
        } else if like.contains("arch") {
            ("Arch Derivative", "pkg.tar.zst", false)
        } else {
            ("Generic Linux", "tar.gz/AppImage", false)
        }
    };

    LinuxDistroInfo {
        id,
        name,
        version_id,
        pretty_name,
        id_like,
        distro_family: family.to_string(),
        package_format: pkg.to_string(),
        is_officially_targeted: official,
    }
}

pub fn detect_desktop_environment(
    xdg_current_desktop: Option<&str>,
    xdg_session_desktop: Option<&str>,
    desktop_session: Option<&str>,
) -> String {
    let parts: Vec<&str> = [xdg_current_desktop, xdg_session_desktop, desktop_session]
        .into_iter()
        .flatten()
        .filter(|s| !s.trim().is_empty())
        .collect();
    if parts.is_empty() {
        return "Unknown / TTY".to_string();
    }
    let raw = parts.join(" ").to_ascii_lowercase();
    if raw.contains("gnome") || raw.contains("ubuntu") || raw.contains("zorin") {
        "GNOME".to_string()
    } else if raw.contains("kde") || raw.contains("plasma") {
        "KDE Plasma".to_string()
    } else if raw.contains("xfce") {
        "XFCE".to_string()
    } else if raw.contains("cinnamon") {
        "Cinnamon".to_string()
    } else if raw.contains("pantheon") {
        "Pantheon".to_string()
    } else if raw.contains("cosmic") || raw.contains("pop") {
        "COSMIC / GNOME".to_string()
    } else if raw.contains("mate") {
        "MATE".to_string()
    } else if raw.contains("lxqt") {
        "LXQt".to_string()
    } else if raw.contains("hyprland") {
        "Hyprland".to_string()
    } else if raw.contains("sway") {
        "Sway".to_string()
    } else {
        parts[0].to_string()
    }
}

pub fn detect_display_server(
    xdg_session_type: Option<&str>,
    wayland_display: Option<&str>,
    x11_display: Option<&str>,
) -> String {
    let is_wayland = xdg_session_type
        .map(|s| s.eq_ignore_ascii_case("wayland"))
        .unwrap_or(false)
        || wayland_display
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
    let has_x11 = x11_display.map(|s| !s.trim().is_empty()).unwrap_or(false);
    if is_wayland {
        if has_x11 {
            "Wayland (XWayland available)".to_string()
        } else {
            "Wayland".to_string()
        }
    } else if xdg_session_type
        .map(|s| s.eq_ignore_ascii_case("x11"))
        .unwrap_or(false)
        || has_x11
    {
        "X11".to_string()
    } else {
        "TTY / Headless".to_string()
    }
}

#[cfg(target_os = "linux")]
pub fn detect_linux_capabilities() -> PlatformCapabilityReport {
    let os_release = fs::read_to_string("/etc/os-release")
        .or_else(|_| fs::read_to_string("/usr/lib/os-release"))
        .unwrap_or_default();
    let distro = parse_os_release(&os_release);
    let desktop = detect_desktop_environment(
        std::env::var("XDG_CURRENT_DESKTOP").ok().as_deref(),
        std::env::var("XDG_SESSION_DESKTOP").ok().as_deref(),
        std::env::var("DESKTOP_SESSION").ok().as_deref(),
    );
    let display = detect_display_server(
        std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
        std::env::var("WAYLAND_DISPLAY").ok().as_deref(),
        std::env::var("DISPLAY").ok().as_deref(),
    );
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x86_64 (AMD64)".to_string(),
        "aarch64" => "ARM64 (AArch64)".to_string(),
        other => other.to_string(),
    };
    let supports_backdrop =
        display.contains("Wayland") || desktop.contains("KDE") || desktop.contains("GNOME");

    PlatformCapabilityReport {
        platform_name: "Linux".to_string(),
        os_version: distro.version_id,
        release_name: format!("{} [{}]", distro.pretty_name, distro.package_format),
        architecture: arch,
        desktop_environment: desktop,
        display_server: display,
        pty_backend_name: "POSIX PTY (openpty/termios IUTF8)".to_string(),
        supports_native_pty: true,
        supports_backdrop_effects: supports_backdrop,
        supports_rounded_corners: supports_backdrop,
        supports_dark_mode: true,
        fallback_diagnostic: None,
    }
}

/// Pure helper allowing deterministic verification of `/etc/shells` and `$SHELL` parsing on any OS.
pub fn discover_linux_shells_from_content<F>(
    etc_shells_content: &str,
    env_shell: Option<&str>,
    mut exists: F,
) -> Vec<DiscoveredShell>
where
    F: FnMut(&str) -> bool,
{
    let mut seen_paths = HashSet::new();
    let mut seen_basenames = HashSet::new();
    let mut out = Vec::new();
    let env_basename = env_shell
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| Path::new(s).file_name())
        .and_then(|n| n.to_str())
        .map(str::to_string);

    let mut try_add = |raw: &str| {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || !exists(trimmed) {
            return;
        }
        if !seen_paths.insert(trimmed.to_string()) {
            return;
        }
        let Some(base) = Path::new(trimmed).file_name().and_then(|n| n.to_str()) else {
            return;
        };
        // Deduplicate /bin/bash vs /usr/bin/bash on usrmerge distros.
        if !seen_basenames.insert(base.to_string()) {
            return;
        }
        let (id, name) = describe_unix_shell(base);
        let is_default = env_basename.as_deref() == Some(base);
        out.push(DiscoveredShell {
            id,
            name,
            executable: trimmed.to_string(),
            arguments: if matches!(base, "sh" | "dash") {
                vec![]
            } else {
                vec!["-l".to_string()]
            },
            is_default,
        });
    };

    if let Some(sh) = env_shell {
        try_add(sh);
    }
    for line in etc_shells_content.lines() {
        try_add(line);
    }
    for fallback in [
        "/bin/bash",
        "/usr/bin/bash",
        "/usr/bin/zsh",
        "/bin/zsh",
        "/usr/bin/fish",
        "/usr/bin/nu",
        "/usr/bin/pwsh",
        "/bin/dash",
        "/bin/sh",
    ] {
        try_add(fallback);
    }

    if out.is_empty() {
        out.push(DiscoveredShell {
            id: "sh".to_string(),
            name: "POSIX Shell (/bin/sh)".to_string(),
            executable: "/bin/sh".to_string(),
            arguments: vec![],
            is_default: true,
        });
    } else if !out.iter().any(|s| s.is_default) {
        out[0].is_default = true;
    }

    out
}

pub fn discover_linux_shells() -> Vec<DiscoveredShell> {
    let env_shell = std::env::var("SHELL").ok();
    let etc_shells = fs::read_to_string("/etc/shells").unwrap_or_default();
    discover_linux_shells_from_content(&etc_shells, env_shell.as_deref(), |p| {
        Path::new(p).is_file()
    })
}

fn describe_unix_shell(basename: &str) -> (String, String) {
    match basename {
        "bash" => ("bash".into(), "GNU Bash".into()),
        "zsh" => ("zsh".into(), "Z Shell (zsh)".into()),
        "fish" => ("fish".into(), "Fish Shell".into()),
        "pwsh" => ("pwsh".into(), "PowerShell 7".into()),
        "nu" => ("nushell".into(), "Nushell".into()),
        "dash" => ("dash".into(), "Debian Almquist Shell (dash)".into()),
        "ksh" | "mksh" => ("ksh".into(), "KornShell (ksh)".into()),
        "tcsh" | "csh" => (basename.into(), format!("C Shell ({basename})")),
        "sh" => ("sh".into(), "POSIX Shell (sh)".into()),
        other => (other.to_ascii_lowercase(), format!("Shell ({other})")),
    }
}

/// Enables the POSIX `IUTF8` input flag on a PTY file descriptor so kernel canonical erase handles multi-byte Arabic UTF-8 cleanly.
#[cfg(unix)]
pub fn enable_pty_iutf8(fd: std::os::unix::io::RawFd) -> bool {
    // SAFETY: `termios` is initialized with `tcgetattr` before modification and passed back to `tcsetattr`.
    unsafe {
        let mut tio: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(fd, &mut tio) != 0 {
            return false;
        }
        #[cfg(any(target_os = "linux", target_os = "android"))]
        {
            tio.c_iflag |= libc::IUTF8;
        }
        libc::tcsetattr(fd, libc::TCSANOW, &tio) == 0
    }
}

/// Sends a POSIX signal to the entire process group led by `pid` (if positive).
#[cfg(unix)]
pub fn signal_process_group(pid: u32, signal: i32) {
    if pid == 0 || pid > i32::MAX as u32 {
        return;
    }
    let pgid = -(pid as i32);
    // SAFETY: `kill` with negative PID targets the child's process group created by `setsid`.
    unsafe {
        let _ = libc::kill(pgid, signal);
    }
}
