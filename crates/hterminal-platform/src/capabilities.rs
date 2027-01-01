use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformCapabilityReport {
    pub platform_name: String,
    pub os_version: String,
    pub release_name: String,
    pub architecture: String,
    pub desktop_environment: String,
    pub display_server: String,
    pub pty_backend_name: String,
    pub supports_native_pty: bool,
    pub supports_backdrop_effects: bool,
    pub supports_rounded_corners: bool,
    pub supports_dark_mode: bool,
    pub fallback_diagnostic: Option<String>,
}

impl PlatformCapabilityReport {
    pub fn summary_line(&self) -> String {
        format!(
            "{} ({}) • {} • {}",
            self.release_name, self.architecture, self.display_server, self.pty_backend_name
        )
    }
}
