use crate::paths::AppPaths;
use crate::security::SecurityGuard;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SettingsError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Unsafe settings path or symlink rejected")]
    UnsafePath,
    #[error("Settings file exceeds 5 MB limit")]
    FileTooLarge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CursorShape {
    #[default]
    Bar,
    Block,
    Underline,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyBindingConfig {
    pub action: String,
    pub gesture: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TerminalProfile {
    pub id: String,
    pub name: String,
    pub command_line: String,
    pub arguments: Vec<String>,
    pub working_directory: String,
    #[serde(default)]
    pub startup_command: Option<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub schema_version: u32,
    pub active_theme_id: String,
    pub default_profile_id: String,
    pub font_family: String,
    pub arabic_fallback_font_family: String,
    pub font_size: f32,
    pub line_height_multiplier: f32,
    pub cursor_shape: CursorShape,
    pub background_opacity: f32,
    pub background_image_path: Option<String>,
    pub enable_arabic_shaping: bool,
    pub enable_bidi_layout: bool,
    pub copy_on_select: bool,
    pub warn_on_multi_line_paste: bool,
    pub warn_on_large_paste: bool,
    pub large_paste_threshold_chars: usize,
    pub enable_clickable_urls: bool,
    pub enable_command_suggestions: bool,
    pub show_quick_command_bar: bool,
    pub restore_sessions_on_startup: bool,
    pub scrollback_lines: usize,
    pub trusted_plugin_hashes: Vec<String>,
    pub visible_toolbar_items: Vec<String>,
    pub key_bindings: Vec<KeyBindingConfig>,
    pub profiles: Vec<TerminalProfile>,
    pub custom_themes: Vec<crate::theme::TerminalTheme>,
}

impl Default for AppSettings {
    fn default() -> Self {
        let font_family = if cfg!(windows) {
            "Cascadia Mono, Consolas, JetBrains Mono".into()
        } else {
            "JetBrains Mono, DejaVu Sans Mono, monospace".into()
        };
        let arabic_font = if cfg!(windows) {
            "IBM Plex Sans Arabic, Noto Sans Arabic, Courier New".into()
        } else {
            "Noto Sans Arabic, IBM Plex Sans Arabic, DejaVu Sans Mono".into()
        };
        Self {
            schema_version: 3,
            active_theme_id: "oled-dark".into(),
            default_profile_id: String::new(),
            font_family,
            arabic_fallback_font_family: arabic_font,
            font_size: 14.0,
            line_height_multiplier: 1.25,
            cursor_shape: CursorShape::Bar,
            background_opacity: 0.96,
            background_image_path: None,
            enable_arabic_shaping: true,
            enable_bidi_layout: true,
            copy_on_select: false,
            warn_on_multi_line_paste: true,
            warn_on_large_paste: true,
            large_paste_threshold_chars: 1024,
            enable_clickable_urls: true,
            enable_command_suggestions: true,
            show_quick_command_bar: true,
            restore_sessions_on_startup: true,
            scrollback_lines: 10_000,
            trusted_plugin_hashes: Vec::new(),
            visible_toolbar_items: vec![
                "Search".into(),
                "Palette".into(),
                "SplitV".into(),
                "SplitH".into(),
                "NewWindow".into(),
                "Settings".into(),
                "About".into(),
            ],
            key_bindings: default_key_bindings(),
            profiles: Vec::new(),
            custom_themes: Vec::new(),
        }
    }
}

pub fn default_key_bindings() -> Vec<KeyBindingConfig> {
    vec![
        kb("NewTab", "Ctrl+Shift+T"),
        kb("ClosePane", "Ctrl+Shift+W"),
        kb("NewWindow", "Ctrl+Shift+N"),
        kb("CommandPalette", "Ctrl+Shift+P"),
        kb("Search", "Ctrl+Shift+F"),
        kb("SplitVertical", "Alt+Shift+D"),
        kb("SplitHorizontal", "Alt+Shift+E"),
        kb("Settings", "Ctrl+,"),
        kb("ZoomIn", "Ctrl+Plus"),
        kb("ZoomOut", "Ctrl+Minus"),
        kb("ZoomReset", "Ctrl+0"),
    ]
}

fn kb(action: &str, gesture: &str) -> KeyBindingConfig {
    KeyBindingConfig {
        action: action.into(),
        gesture: gesture.into(),
    }
}

pub struct SettingsService {
    dir: PathBuf,
}

impl Default for SettingsService {
    fn default() -> Self {
        Self::new(AppPaths::config_dir())
    }
}

impl SettingsService {
    pub const MAX_IMPORT_BYTES: u64 = 5 * 1024 * 1024;

    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub fn settings_path(&self) -> PathBuf {
        self.dir.join("settings.json")
    }

    pub fn load(&self) -> AppSettings {
        let path = self.settings_path();
        if !path.is_file() || AppPaths::is_symlink(&path) {
            return AppSettings::default();
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            return AppSettings::default();
        };
        match serde_json::from_str::<AppSettings>(&raw) {
            Ok(mut s) => {
                sanitize_bounds(&mut s);
                s
            }
            Err(_) => {
                let bak = path.with_extension("json.bak");
                let _ = fs::copy(&path, &bak);
                AppPaths::restrict_file_permissions_to_user(&bak);
                AppSettings::default()
            }
        }
    }

    pub fn save(&self, settings: &AppSettings) -> Result<(), SettingsError> {
        let mut clean = settings.clone();
        sanitize_bounds(&mut clean);
        let json = serde_json::to_string_pretty(&clean)?;
        write_atomic(&self.settings_path(), &json)?;
        Ok(())
    }

    pub fn import_settings(&self, source: &Path) -> Result<AppSettings, SettingsError> {
        if AppPaths::is_symlink(source) {
            return Err(SettingsError::UnsafePath);
        }
        let meta = fs::metadata(source)?;
        if meta.len() == 0 || meta.len() > Self::MAX_IMPORT_BYTES {
            return Err(SettingsError::FileTooLarge);
        }
        let raw = fs::read_to_string(source)?;
        let mut imported: AppSettings = serde_json::from_str(&raw)?;
        sanitize_bounds(&mut imported);
        sanitize_imported(&mut imported);
        self.save(&imported)?;
        Ok(imported)
    }

    pub fn export_settings(&self, settings: &AppSettings, dest: &Path) -> Result<(), SettingsError> {
        if AppPaths::is_symlink(dest) {
            return Err(SettingsError::UnsafePath);
        }
        let json = serde_json::to_string_pretty(settings)?;
        write_atomic(dest, &json)?;
        Ok(())
    }
}

fn safe_clamp(val: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if val.is_finite() {
        val.clamp(min, max)
    } else {
        fallback
    }
}

fn sanitize_bounds(s: &mut AppSettings) {
    s.font_size = safe_clamp(s.font_size, 8.0, 48.0, 14.0);
    s.line_height_multiplier = safe_clamp(s.line_height_multiplier, 1.0, 2.0, 1.25);
    s.background_opacity = safe_clamp(s.background_opacity, 0.3, 1.0, 0.96);
    s.scrollback_lines = s.scrollback_lines.clamp(500, 100_000);
    s.large_paste_threshold_chars = s.large_paste_threshold_chars.clamp(128, 100_000);
    if s.visible_toolbar_items.is_empty() {
        s.visible_toolbar_items.push("Settings".into());
    }
    if s.key_bindings.is_empty() {
        s.key_bindings = default_key_bindings();
    }
}

fn sanitize_imported(s: &mut AppSettings) {
    // Strip untrusted startup commands, unsafe profile executables/dirs, UNC images, and plugin hashes.
    s.profiles.retain(|p| {
        SecurityGuard::is_valid_executable_path(&p.command_line)
            && SecurityGuard::is_valid_working_dir(&p.working_directory)
    });
    for p in &mut s.profiles {
        p.startup_command = None;
    }
    if let Some(bg) = &s.background_image_path {
        if SecurityGuard::is_unc_path(bg) || SecurityGuard::contains_shell_substitution(bg) {
            s.background_image_path = None;
        }
    }
    s.trusted_plugin_hashes.clear();
}

fn write_atomic(dest: &Path, contents: &str) -> Result<(), SettingsError> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
        AppPaths::restrict_dir_permissions_to_user(parent);
    }
    let tmp = dest.with_extension(format!("tmp.{}", std::process::id()));
    fs::write(&tmp, contents)?;
    AppPaths::restrict_file_permissions_to_user(&tmp);
    fs::rename(&tmp, dest)?;
    AppPaths::restrict_file_permissions_to_user(dest);
    Ok(())
}
