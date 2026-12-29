use hterminal_core::SecurityGuard;
use std::process::Command;

/// Opens a URL in the user's default browser **only** if it passes `SecurityGuard::is_safe_http_url`.
/// Uses direct executable arguments (never a shell) to eliminate command injection.
pub fn open_safe_url(url: &str) -> Result<(), String> {
    if !SecurityGuard::is_safe_http_url(url) {
        return Err("Rejected unsafe URL scheme or malformed URL".to_string());
    }

    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to open URL with xdg-open: {e}"))
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to open URL with open: {e}"))
    }
    #[cfg(windows)]
    {
        Command::new("rundll32")
            .arg("url.dll,FileProtocolHandler")
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to open URL: {e}"))
    }
}
