pub mod capabilities;
pub mod linux;
pub mod opener;
pub mod windows;

pub use capabilities::PlatformCapabilityReport;
pub use linux::{
    detect_desktop_environment, detect_display_server, discover_linux_shells,
    discover_linux_shells_from_content, parse_os_release, LinuxDistroInfo,
};
pub use opener::open_safe_url;
pub use windows::{
    apply_windows_backdrop, discover_windows_shells, show_fatal_error_dialog,
    windows_capability_summary, WindowsCapabilityReport,
};

#[derive(Debug, Clone)]
pub struct DiscoveredShell {
    pub id: String,
    pub name: String,
    pub executable: String,
    pub arguments: Vec<String>,
    pub is_default: bool,
}

impl DiscoveredShell {
    pub fn into_profile(
        self,
        working_directory: String,
        is_default: bool,
    ) -> hterminal_core::TerminalProfile {
        hterminal_core::TerminalProfile {
            id: self.id,
            name: self.name,
            command_line: self.executable,
            arguments: self.arguments,
            working_directory,
            startup_command: None,
            env: std::collections::BTreeMap::new(),
            is_default,
        }
    }
}

pub fn detect_capabilities() -> PlatformCapabilityReport {
    #[cfg(target_os = "linux")]
    {
        linux::detect_linux_capabilities()
    }
    #[cfg(windows)]
    {
        windows::detect_windows_capabilities()
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        PlatformCapabilityReport {
            platform_name: std::env::consts::OS.to_string(),
            os_version: String::new(),
            release_name: std::env::consts::OS.to_string(),
            architecture: std::env::consts::ARCH.to_string(),
            desktop_environment: "Native".to_string(),
            display_server: "Native".to_string(),
            pty_backend_name: "POSIX PTY (portable-pty)".to_string(),
            supports_native_pty: cfg!(unix),
            supports_backdrop_effects: false,
            supports_rounded_corners: false,
            supports_dark_mode: false,
            fallback_diagnostic: None,
        }
    }
}

pub fn discover_shells() -> Vec<DiscoveredShell> {
    #[cfg(unix)]
    {
        discover_linux_shells()
    }
    #[cfg(windows)]
    {
        discover_windows_shells()
    }
    #[cfg(not(any(unix, windows)))]
    {
        Vec::new()
    }
}

pub fn default_shell() -> DiscoveredShell {
    let shells = discover_shells();
    if let Some(def) = shells.iter().find(|s| s.is_default) {
        return def.clone();
    }
    if let Some(first) = shells.into_iter().next() {
        return first;
    }
    #[cfg(unix)]
    {
        DiscoveredShell {
            id: "sh".to_string(),
            name: "POSIX Shell (sh)".to_string(),
            executable: "/bin/sh".to_string(),
            arguments: vec![],
            is_default: true,
        }
    }
    #[cfg(windows)]
    {
        DiscoveredShell {
            id: "cmd".to_string(),
            name: "Command Prompt".to_string(),
            executable: "cmd.exe".to_string(),
            arguments: vec!["/K".into(), "chcp 65001 >nul".into()],
            is_default: true,
        }
    }
}
