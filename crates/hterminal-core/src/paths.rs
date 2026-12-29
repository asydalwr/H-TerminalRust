use std::fs;
use std::path::{Path, PathBuf};

pub struct AppPaths;

impl AppPaths {
    pub fn config_dir() -> PathBuf {
        if let Some(dir) = dirs::config_dir() {
            return dir.join("hterminal");
        }
        Self::default_home_dir().join(".config").join("hterminal")
    }

    pub fn state_dir() -> PathBuf {
        if let Some(dir) = dirs::state_dir() {
            return dir.join("hterminal");
        }
        Self::default_home_dir()
            .join(".local")
            .join("state")
            .join("hterminal")
    }

    pub fn data_dir() -> PathBuf {
        if let Some(dir) = dirs::data_local_dir() {
            return dir.join("hterminal");
        }
        Self::default_home_dir()
            .join(".local")
            .join("share")
            .join("hterminal")
    }

    pub fn logs_dir() -> PathBuf {
        Self::state_dir().join("logs")
    }

    pub fn plugins_dir() -> PathBuf {
        Self::data_dir().join("plugins")
    }

    /// Original C# H-Terminal config location on Windows (`%LOCALAPPDATA%\HTerminal`).
    pub fn legacy_config_dir() -> Option<PathBuf> {
        #[cfg(windows)]
        {
            return dirs::data_local_dir().map(|d| d.join("HTerminal"));
        }
        #[cfg(not(windows))]
        {
            dirs::config_dir().map(|d| d.join("hterminal"))
        }
    }

    pub fn default_home_dir() -> PathBuf {
        dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
    }

    pub fn is_symlink(path: &Path) -> bool {
        fs::symlink_metadata(path)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false)
    }

    pub fn restrict_file_permissions_to_user(path: &Path) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
        }
        #[cfg(not(unix))]
        let _ = path;
    }

    pub fn restrict_dir_permissions_to_user(path: &Path) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
        }
        #[cfg(not(unix))]
        let _ = path;
    }

    /// Expands `~` prefix and simple OS-scoped environment variables without recursive expansion.
    pub fn expand_path_variables(raw: &str) -> String {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return String::new();
        }
        if trimmed == "~" {
            return Self::default_home_dir().to_string_lossy().into_owned();
        }
        if let Some(rest) = trimmed
            .strip_prefix("~/")
            .or_else(|| trimmed.strip_prefix("~\\"))
        {
            return Self::default_home_dir()
                .join(rest)
                .to_string_lossy()
                .into_owned();
        }

        // Single-pass %VAR% (Windows + cross-platform %USERPROFILE%) and $VAR / ${VAR} (Unix)
        let mut out = String::with_capacity(trimmed.len());
        let chars: Vec<char> = trimmed.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            if chars[i] == '%' {
                if let Some(end) = chars[i + 1..].iter().position(|&c| c == '%') {
                    let var_name: String = chars[i + 1..i + 1 + end].iter().collect();
                    if var_name.eq_ignore_ascii_case("USERPROFILE") && !cfg!(windows) {
                        out.push_str(&Self::default_home_dir().to_string_lossy());
                        i += end + 2;
                        continue;
                    }
                    if cfg!(windows) {
                        if let Ok(val) = std::env::var(&var_name) {
                            out.push_str(&val);
                        } else {
                            out.push('%');
                            out.push_str(&var_name);
                            out.push('%');
                        }
                        i += end + 2;
                        continue;
                    }
                }
            } else if !cfg!(windows) && chars[i] == '$' {
                if i + 1 < chars.len() && chars[i + 1] == '{' {
                    if let Some(end) = chars[i + 2..].iter().position(|&c| c == '}') {
                        let var_name: String = chars[i + 2..i + 2 + end].iter().collect();
                        if var_name == "USERPROFILE" {
                            out.push_str(&Self::default_home_dir().to_string_lossy());
                        } else if let Ok(val) = std::env::var(&var_name) {
                            out.push_str(&val);
                        }
                        i += end + 3;
                        continue;
                    }
                } else {
                    let mut j = i + 1;
                    while j < chars.len() && (chars[j].is_ascii_alphanumeric() || chars[j] == '_') {
                        j += 1;
                    }
                    if j > i + 1 {
                        let var_name: String = chars[i + 1..j].iter().collect();
                        if var_name == "USERPROFILE" {
                            out.push_str(&Self::default_home_dir().to_string_lossy());
                        } else if let Ok(val) = std::env::var(&var_name) {
                            out.push_str(&val);
                        }
                        i = j;
                        continue;
                    }
                }
            }
            out.push(chars[i]);
            i += 1;
        }
        out
    }
}
