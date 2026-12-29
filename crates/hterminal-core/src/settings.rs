use crate::paths::AppPaths;
use crate::security::SecurityGuard;
use crate::session_restore::{parse_legacy_backdrop, parse_legacy_cursor_shape};
use crate::theme::{TerminalTheme, ThemeCatalog};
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BackdropMaterial {
    None,
    #[default]
    Mica,
    MicaAlt,
    Acrylic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UiLanguage {
    #[default]
    Arabic,
    English,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyBindingConfig {
    pub action: String,
    pub gesture: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalProfile {
    pub id: String,
    pub name: String,
    pub command_line: String,
    #[serde(default)]
    pub arguments: Vec<String>,
    #[serde(default)]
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
    pub ui_language: UiLanguage,
    pub active_theme_id: String,
    pub default_profile_id: String,
    pub font_family: String,
    pub arabic_fallback_font_family: String,
    pub font_size: f32,
    pub line_height_multiplier: f32,
    pub cursor_shape: CursorShape,
    pub backdrop: BackdropMaterial,
    pub background_opacity: f32,
    pub background_image_path: Option<String>,
    pub background_image_opacity: f32,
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
    /// Always forced to `false` on load/save/import (no telemetry).
    pub telemetry_enabled: bool,
    pub trusted_plugin_hashes: Vec<String>,
    pub visible_toolbar_items: Vec<String>,
    pub key_bindings: Vec<KeyBindingConfig>,
    pub profiles: Vec<TerminalProfile>,
    pub custom_themes: Vec<TerminalTheme>,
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
            "Noto Sans Arabic, IBM Plex Sans Arabic, DejaVu Sans, FreeSerif".into()
        };
        Self {
            schema_version: 3,
            ui_language: UiLanguage::Arabic,
            active_theme_id: "oled-dark".into(),
            default_profile_id: String::new(),
            font_family,
            arabic_fallback_font_family: arabic_font,
            font_size: 14.0,
            line_height_multiplier: 1.25,
            cursor_shape: CursorShape::Bar,
            backdrop: BackdropMaterial::Mica,
            background_opacity: 0.96,
            background_image_path: None,
            background_image_opacity: 0.25,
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
            telemetry_enabled: false,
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
        kb("NextTab", "Ctrl+Tab"),
        kb("PreviousTab", "Ctrl+Shift+Tab"),
        kb("NewWindow", "Ctrl+Shift+N"),
        kb("CommandPalette", "Ctrl+Shift+P"),
        kb("Search", "Ctrl+Shift+F"),
        kb("Copy", "Ctrl+Shift+C"),
        kb("Paste", "Ctrl+Shift+V"),
        kb("SplitVertical", "Alt+Shift+D"),
        kb("SplitHorizontal", "Alt+Shift+E"),
        kb("Settings", "Ctrl+,"),
        kb("ZoomIn", "Ctrl+Plus"),
        kb("ZoomOut", "Ctrl+Minus"),
        kb("ZoomReset", "Ctrl+0"),
        kb("ClearBuffer", "Ctrl+Shift+K"),
        kb("CycleTheme", "Ctrl+Shift+M"),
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
        if path.is_file() && !AppPaths::is_symlink(&path) {
            return self.load_from_file(&path, true);
        }
        // Check legacy Windows %LOCALAPPDATA%\HTerminal\settings.json without modifying the legacy file.
        if let Some(legacy_dir) = AppPaths::legacy_config_dir() {
            let legacy_path = legacy_dir.join("settings.json");
            if legacy_path != path && legacy_path.is_file() && !AppPaths::is_symlink(&legacy_path) {
                let mut migrated = self.load_from_file(&legacy_path, false);
                sanitize_imported(&mut migrated);
                let _ = self.save(&migrated);
                return migrated;
            }
        }
        AppSettings::default()
    }

    fn load_from_file(&self, path: &Path, backup_on_migrate: bool) -> AppSettings {
        let Ok(meta) = fs::metadata(path) else {
            return AppSettings::default();
        };
        if meta.len() == 0 || meta.len() > Self::MAX_IMPORT_BYTES {
            return AppSettings::default();
        }
        let Ok(raw) = fs::read_to_string(path) else {
            return AppSettings::default();
        };

        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) {
            if is_legacy_pascal_case(&value) {
                let old_ver = value
                    .get("SchemaVersion")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(1);
                if backup_on_migrate {
                    let bak = path.with_extension(format!("json.v{old_ver}.bak"));
                    if !AppPaths::is_symlink(&bak) {
                        let _ = fs::copy(path, &bak);
                        AppPaths::restrict_file_permissions_to_user(&bak);
                    }
                }
                let mut migrated = migrate_legacy_settings(&value);
                sanitize_bounds(&mut migrated);
                if backup_on_migrate {
                    let _ = self.save(&migrated);
                }
                return migrated;
            }
        }

        match serde_json::from_str::<AppSettings>(&raw) {
            Ok(mut s) => {
                sanitize_bounds(&mut s);
                s
            }
            Err(_) => {
                if backup_on_migrate {
                    let bak = path.with_extension("json.bak");
                    if !AppPaths::is_symlink(&bak) {
                        let _ = fs::copy(path, &bak);
                        AppPaths::restrict_file_permissions_to_user(&bak);
                    }
                }
                AppSettings::default()
            }
        }
    }

    pub fn save(&self, settings: &AppSettings) -> Result<(), SettingsError> {
        let path = self.settings_path();
        if AppPaths::is_symlink(&path) {
            return Err(SettingsError::UnsafePath);
        }
        let mut clean = settings.clone();
        sanitize_bounds(&mut clean);
        let json = serde_json::to_string_pretty(&clean)?;
        write_atomic(&path, &json)?;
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
        let value: serde_json::Value = serde_json::from_str(&raw)?;
        let mut imported = if is_legacy_pascal_case(&value) {
            migrate_legacy_settings(&value)
        } else {
            serde_json::from_value::<AppSettings>(value)?
        };
        sanitize_bounds(&mut imported);
        sanitize_imported(&mut imported);
        self.save(&imported)?;
        Ok(imported)
    }

    pub fn export_settings(
        &self,
        settings: &AppSettings,
        dest: &Path,
    ) -> Result<(), SettingsError> {
        if AppPaths::is_symlink(dest) {
            return Err(SettingsError::UnsafePath);
        }
        let json = serde_json::to_string_pretty(settings)?;
        write_atomic(dest, &json)?;
        Ok(())
    }
}

fn is_legacy_pascal_case(v: &serde_json::Value) -> bool {
    let Some(obj) = v.as_object() else {
        return false;
    };
    obj.contains_key("SchemaVersion")
        || obj.contains_key("ActiveThemeId")
        || obj.contains_key("FontFamily")
        || obj.contains_key("Profiles")
        || obj.contains_key("EnableArabicShaping")
}

fn migrate_legacy_settings(v: &serde_json::Value) -> AppSettings {
    let mut s = AppSettings::default();
    if let Some(id) = v.get("ActiveThemeId").and_then(|x| x.as_str()) {
        s.active_theme_id = ThemeCatalog::normalize_theme_id(id).to_string();
    }
    if let Some(id) = v.get("DefaultProfileId").and_then(|x| x.as_str()) {
        s.default_profile_id = id.to_string();
    }
    if let Some(f) = v.get("FontFamily").and_then(|x| x.as_str()) {
        if !f.trim().is_empty() {
            s.font_family = f.to_string();
        }
    }
    if let Some(f) = v.get("ArabicFallbackFontFamily").and_then(|x| x.as_str()) {
        if !f.trim().is_empty() {
            s.arabic_fallback_font_family = f.to_string();
        }
    }
    if let Some(n) = v.get("FontSize").and_then(|x| x.as_f64()) {
        s.font_size = n as f32;
    }
    if let Some(n) = v.get("LineHeightMultiplier").and_then(|x| x.as_f64()) {
        s.line_height_multiplier = n as f32;
    }
    if let Some(n) = v.get("BackgroundOpacity").and_then(|x| x.as_f64()) {
        s.background_opacity = n as f32;
    }
    if let Some(n) = v.get("BackgroundImageOpacity").and_then(|x| x.as_f64()) {
        s.background_image_opacity = n as f32;
    }
    if let Some(p) = v.get("BackgroundImagePath").and_then(|x| x.as_str()) {
        if !p.trim().is_empty() {
            s.background_image_path = Some(p.to_string());
        }
    }
    if let Some(b) = v.get("Backdrop").and_then(parse_legacy_backdrop) {
        s.backdrop = b;
    }
    if let Some(c) = v.get("CursorShape").and_then(parse_legacy_cursor_shape) {
        s.cursor_shape = c;
    }
    macro_rules! map_bool {
        ($key:literal, $field:ident) => {
            if let Some(b) = v.get($key).and_then(|x| x.as_bool()) {
                s.$field = b;
            }
        };
    }
    map_bool!("CopyOnSelect", copy_on_select);
    map_bool!("WarnOnMultiLinePaste", warn_on_multi_line_paste);
    map_bool!("WarnOnLargePaste", warn_on_large_paste);
    map_bool!("EnableArabicShaping", enable_arabic_shaping);
    map_bool!("EnableBidiLayout", enable_bidi_layout);
    map_bool!("EnableClickableUrls", enable_clickable_urls);
    map_bool!("EnableCommandSuggestions", enable_command_suggestions);
    map_bool!("RestoreSessionsOnStartup", restore_sessions_on_startup);

    if let Some(n) = v.get("LargePasteThresholdChars").and_then(|x| x.as_u64()) {
        s.large_paste_threshold_chars = n as usize;
    }
    if let Some(n) = v.get("ScrollbackLines").and_then(|x| x.as_u64()) {
        s.scrollback_lines = n as usize;
    }
    if let Some(arr) = v.get("VisibleToolbarItems").and_then(|x| x.as_array()) {
        let items: Vec<String> = arr
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect();
        if !items.is_empty() {
            s.visible_toolbar_items = items;
        }
    }
    if let Some(arr) = v.get("KeyBindings").and_then(|x| x.as_array()) {
        let bindings: Vec<KeyBindingConfig> = arr
            .iter()
            .filter_map(|obj| {
                Some(KeyBindingConfig {
                    action: obj.get("Action")?.as_str()?.to_string(),
                    gesture: obj.get("Gesture")?.as_str()?.to_string(),
                })
            })
            .collect();
        if !bindings.is_empty() {
            s.key_bindings = bindings;
        }
    }
    if let Some(arr) = v.get("Profiles").and_then(|x| x.as_array()) {
        s.profiles = arr.iter().filter_map(migrate_legacy_profile).collect();
    }
    if let Some(arr) = v.get("CustomThemes").and_then(|x| x.as_array()) {
        s.custom_themes = arr.iter().filter_map(migrate_legacy_theme).collect();
    }
    s.schema_version = 3;
    s.telemetry_enabled = false;
    s
}

fn migrate_legacy_profile(v: &serde_json::Value) -> Option<TerminalProfile> {
    let id = v.get("Id")?.as_str()?.to_string();
    let name = v
        .get("Name")
        .and_then(|x| x.as_str())
        .unwrap_or(&id)
        .to_string();
    let command_line = v.get("CommandLine")?.as_str()?.to_string();
    let arguments = match v.get("Arguments") {
        Some(serde_json::Value::String(s)) => split_legacy_args(s),
        Some(serde_json::Value::Array(arr)) => arr
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect(),
        _ => Vec::new(),
    };
    let working_directory = v
        .get("WorkingDirectory")
        .and_then(|x| x.as_str())
        .unwrap_or_default()
        .to_string();
    let startup_command = v
        .get("StartupCommand")
        .and_then(|x| x.as_str())
        .map(str::to_string);
    let mut env = BTreeMap::new();
    if let Some(obj) = v.get("EnvironmentVariables").and_then(|x| x.as_object()) {
        for (k, val) in obj {
            if let Some(vs) = val.as_str() {
                env.insert(k.clone(), vs.to_string());
            }
        }
    }
    let is_default = v
        .get("IsDefault")
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    Some(TerminalProfile {
        id,
        name,
        command_line,
        arguments,
        working_directory,
        startup_command,
        env,
        is_default,
    })
}

fn migrate_legacy_theme(v: &serde_json::Value) -> Option<TerminalTheme> {
    let s = |k: &str, d: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or(d).to_string();
    let ansi16_hex = v
        .get("Ansi16Hex")
        .and_then(|x| x.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    Some(TerminalTheme {
        id: v.get("Id")?.as_str()?.to_string(),
        name: s("Name", "Custom Theme"),
        is_dark: v.get("IsDark").and_then(|x| x.as_bool()).unwrap_or(true),
        background_hex: s("BackgroundHex", "#060A13"),
        surface_hex: s("SurfaceHex", "#131C31"),
        chrome_hex: s("ChromeHex", "#0A0F1C"),
        foreground_hex: s("ForegroundHex", "#F8FAFC"),
        muted_foreground_hex: s("MutedForegroundHex", "#94A3B8"),
        accent_hex: s("AccentHex", "#38BDF8"),
        border_hex: s("BorderHex", "#1E293B"),
        cursor_hex: s("CursorHex", "#22D3EE"),
        selection_hex: s("SelectionHex", "#1E3A5F"),
        ansi16_hex,
    })
}

fn split_legacy_args(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for ch in raw.chars() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => cur.push(ch),
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch.is_whitespace() => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            None => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn safe_clamp(val: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if val.is_finite() {
        val.clamp(min, max)
    } else {
        fallback
    }
}

fn sanitize_bounds(s: &mut AppSettings) {
    s.active_theme_id = ThemeCatalog::normalize_theme_id(&s.active_theme_id).to_string();
    s.font_size = safe_clamp(s.font_size, 8.0, 48.0, 14.0);
    s.line_height_multiplier = safe_clamp(s.line_height_multiplier, 1.0, 2.0, 1.25);
    s.background_opacity = safe_clamp(s.background_opacity, 0.3, 1.0, 0.96);
    s.background_image_opacity = safe_clamp(s.background_image_opacity, 0.05, 0.9, 0.25);
    s.scrollback_lines = s.scrollback_lines.clamp(500, 100_000);
    s.large_paste_threshold_chars = s.large_paste_threshold_chars.clamp(128, 100_000);
    s.telemetry_enabled = false;
    if s.visible_toolbar_items.is_empty() {
        s.visible_toolbar_items.push("Settings".into());
    }
    if s.key_bindings.is_empty() {
        s.key_bindings = default_key_bindings();
    } else {
        for def in default_key_bindings() {
            if !s
                .key_bindings
                .iter()
                .any(|k| k.action.eq_ignore_ascii_case(&def.action))
            {
                s.key_bindings.push(def);
            }
        }
    }
}

fn sanitize_imported(s: &mut AppSettings) {
    // Strip untrusted startup commands, unsafe profile executables/dirs, UNC/invalid images, and plugin hashes.
    s.profiles.retain(|p| {
        SecurityGuard::is_valid_executable_path(&p.command_line)
            && (p.working_directory.trim().is_empty()
                || SecurityGuard::is_valid_working_dir(&p.working_directory))
    });
    for p in &mut s.profiles {
        p.startup_command = None;
    }
    if let Some(bg) = &s.background_image_path {
        if SecurityGuard::is_unc_path(bg)
            || SecurityGuard::contains_shell_substitution(bg)
            || !SecurityGuard::is_safe_background_image_path(bg)
        {
            s.background_image_path = None;
        }
    }
    s.trusted_plugin_hashes.clear();
    s.telemetry_enabled = false;
}

fn write_atomic(dest: &Path, contents: &str) -> Result<(), SettingsError> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
        AppPaths::restrict_dir_permissions_to_user(parent);
    }
    let tmp = dest.with_extension(format!("tmp.{}", std::process::id()));
    if AppPaths::is_symlink(&tmp) {
        return Err(SettingsError::UnsafePath);
    }
    fs::write(&tmp, contents)?;
    AppPaths::restrict_file_permissions_to_user(&tmp);
    fs::rename(&tmp, dest)?;
    AppPaths::restrict_file_permissions_to_user(dest);
    Ok(())
}
