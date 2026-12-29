use crate::paths::AppPaths;
use crate::settings::{BackdropMaterial, CursorShape, TerminalProfile};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SessionRestoreError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Refusing unsafe session path or symlink")]
    UnsafePath,
    #[error("Session snapshot exceeds 2 MB limit")]
    FileTooLarge,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedPaneState {
    #[serde(default = "default_true")]
    pub is_leaf: bool,
    #[serde(default)]
    pub profile_id: String,
    #[serde(default)]
    pub working_directory: String,
    #[serde(default = "default_orientation")]
    pub split_orientation: String,
    #[serde(default = "default_ratio")]
    pub split_ratio: f32,
    #[serde(default)]
    pub first_child: Option<Box<SavedPaneState>>,
    #[serde(default)]
    pub second_child: Option<Box<SavedPaneState>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedTabState {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub profile_id: String,
    #[serde(default)]
    pub working_directory: String,
    #[serde(default)]
    pub is_pinned: bool,
    #[serde(default)]
    pub root_pane: Option<SavedPaneState>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedSessionSnapshot {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub saved_at_utc: String,
    #[serde(default)]
    pub active_tab_index: usize,
    #[serde(default)]
    pub tabs: Vec<SavedTabState>,
}

impl Default for SavedSessionSnapshot {
    fn default() -> Self {
        Self {
            schema_version: 3,
            saved_at_utc: chrono::Utc::now().to_rfc3339(),
            active_tab_index: 0,
            tabs: Vec::new(),
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_orientation() -> String {
    "Vertical".into()
}

fn default_ratio() -> f32 {
    0.5
}

fn default_schema_version() -> u32 {
    3
}

/// Persists and restores tabs and recursive split-pane layouts safely without symlinks.
pub struct SessionRestoreService {
    file_path: PathBuf,
}

impl Default for SessionRestoreService {
    fn default() -> Self {
        Self::new(AppPaths::data_dir())
    }
}

impl SessionRestoreService {
    pub const MAX_SESSION_BYTES: u64 = 2 * 1024 * 1024;

    pub fn new(dir: PathBuf) -> Self {
        Self {
            file_path: dir.join("session.json"),
        }
    }

    pub fn file_path(&self) -> &Path {
        &self.file_path
    }

    pub fn save(&self, snapshot: &SavedSessionSnapshot) -> Result<(), SessionRestoreError> {
        if AppPaths::is_symlink(&self.file_path) {
            return Err(SessionRestoreError::UnsafePath);
        }
        let mut clean = snapshot.clone();
        if clean.saved_at_utc.is_empty() {
            clean.saved_at_utc = chrono::Utc::now().to_rfc3339();
        }
        for tab in &mut clean.tabs {
            if let Some(ref mut pane) = tab.root_pane {
                clamp_pane_ratios(pane);
            }
        }
        let json = serde_json::to_string_pretty(&clean)?;
        if let Some(parent) = self.file_path.parent() {
            fs::create_dir_all(parent)?;
            AppPaths::restrict_dir_permissions_to_user(parent);
        }
        let tmp = self
            .file_path
            .with_extension(format!("tmp.{}", std::process::id()));
        if AppPaths::is_symlink(&tmp) {
            return Err(SessionRestoreError::UnsafePath);
        }
        fs::write(&tmp, json)?;
        AppPaths::restrict_file_permissions_to_user(&tmp);
        fs::rename(&tmp, &self.file_path)?;
        AppPaths::restrict_file_permissions_to_user(&self.file_path);
        Ok(())
    }

    pub fn load(&self) -> Option<SavedSessionSnapshot> {
        if !self.file_path.is_file() || AppPaths::is_symlink(&self.file_path) {
            return None;
        }
        let meta = fs::metadata(&self.file_path).ok()?;
        if meta.len() == 0 || meta.len() > Self::MAX_SESSION_BYTES {
            return None;
        }
        let raw = fs::read_to_string(&self.file_path).ok()?;
        if let Ok(mut snap) = serde_json::from_str::<SavedSessionSnapshot>(&raw) {
            if !snap.tabs.is_empty() {
                for tab in &mut snap.tabs {
                    if let Some(ref mut pane) = tab.root_pane {
                        clamp_pane_ratios(pane);
                    }
                }
                if snap.active_tab_index >= snap.tabs.len() {
                    snap.active_tab_index = 0;
                }
                return Some(snap);
            }
        }
        // Attempt migration from legacy PascalCase v2 H-Terminal session.json.
        let value: serde_json::Value = serde_json::from_str(&raw).ok()?;
        parse_legacy_session(&value)
    }

    pub fn clear(&self) {
        if self.file_path.is_file() && !AppPaths::is_symlink(&self.file_path) {
            let _ = fs::remove_file(&self.file_path);
        }
    }
}

fn clamp_pane_ratios(pane: &mut SavedPaneState) {
    pane.split_ratio = if pane.split_ratio.is_finite() {
        pane.split_ratio.clamp(0.15, 0.85)
    } else {
        0.5
    };
    if let Some(ref mut first) = pane.first_child {
        clamp_pane_ratios(first);
    }
    if let Some(ref mut second) = pane.second_child {
        clamp_pane_ratios(second);
    }
}

fn parse_legacy_session(value: &serde_json::Value) -> Option<SavedSessionSnapshot> {
    let tabs_val = value.get("Tabs")?.as_array()?;
    let mut tabs = Vec::with_capacity(tabs_val.len());
    for t in tabs_val {
        let root_pane = t.get("RootPane").and_then(parse_legacy_pane);
        tabs.push(SavedTabState {
            title: t
                .get("Title")
                .and_then(|v| v.as_str())
                .unwrap_or("H-Terminal")
                .to_string(),
            profile_id: t
                .get("ProfileId")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            working_directory: t
                .get("WorkingDirectory")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            is_pinned: t.get("IsPinned").and_then(|v| v.as_bool()).unwrap_or(false),
            root_pane,
        });
    }
    if tabs.is_empty() {
        return None;
    }
    let active_tab_index = value
        .get("ActiveTabIndex")
        .and_then(|v| v.as_u64())
        .map(|i| i as usize)
        .unwrap_or(0)
        .min(tabs.len() - 1);
    Some(SavedSessionSnapshot {
        schema_version: 3,
        saved_at_utc: value
            .get("SavedAtUtc")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string(),
        active_tab_index,
        tabs,
    })
}

fn parse_legacy_pane(v: &serde_json::Value) -> Option<SavedPaneState> {
    let obj = v.as_object()?;
    let is_leaf = obj.get("IsLeaf").and_then(|x| x.as_bool()).unwrap_or(true);
    let mut state = SavedPaneState {
        is_leaf,
        profile_id: obj
            .get("ProfileId")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_string(),
        working_directory: obj
            .get("WorkingDirectory")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_string(),
        split_orientation: obj
            .get("SplitOrientation")
            .and_then(|x| x.as_str())
            .unwrap_or("Horizontal")
            .to_string(),
        split_ratio: obj
            .get("SplitRatio")
            .and_then(|x| x.as_f64())
            .map(|x| x as f32)
            .unwrap_or(0.5),
        first_child: obj
            .get("FirstChild")
            .and_then(parse_legacy_pane)
            .map(Box::new),
        second_child: obj
            .get("SecondChild")
            .and_then(parse_legacy_pane)
            .map(Box::new),
    };
    clamp_pane_ratios(&mut state);
    Some(state)
}

#[derive(Debug, Clone)]
pub struct ProfileService;

impl ProfileService {
    /// Merges user-configured profiles (first) with auto-discovered OS shells, deduplicating by ID or executable path.
    pub fn merge_profiles(
        user_profiles: &[TerminalProfile],
        discovered: &[TerminalProfile],
    ) -> Vec<TerminalProfile> {
        let mut merged: Vec<TerminalProfile> = user_profiles.to_vec();
        for auto in discovered {
            let exists = merged.iter().any(|p| {
                p.id.eq_ignore_ascii_case(&auto.id)
                    || p.command_line.eq_ignore_ascii_case(&auto.command_line)
            });
            if !exists {
                merged.push(auto.clone());
            }
        }
        merged
    }

    pub fn resolve_default<'a>(
        default_profile_id: &str,
        profiles: &'a [TerminalProfile],
    ) -> Option<&'a TerminalProfile> {
        profiles
            .iter()
            .find(|p| {
                !default_profile_id.is_empty() && p.id.eq_ignore_ascii_case(default_profile_id)
            })
            .or_else(|| profiles.iter().find(|p| p.is_default))
            .or_else(|| profiles.first())
    }
}

/// Utility parsers for legacy v1/v2 enum names used during settings migration.
pub(crate) fn parse_legacy_backdrop(raw: &serde_json::Value) -> Option<BackdropMaterial> {
    match raw {
        serde_json::Value::String(s) => match s.to_ascii_lowercase().as_str() {
            "none" => Some(BackdropMaterial::None),
            "mica" => Some(BackdropMaterial::Mica),
            "micaalt" | "mica_alt" => Some(BackdropMaterial::MicaAlt),
            "acrylic" => Some(BackdropMaterial::Acrylic),
            _ => None,
        },
        serde_json::Value::Number(n) => match n.as_u64() {
            Some(0) => Some(BackdropMaterial::None),
            Some(1) => Some(BackdropMaterial::Mica),
            Some(2) => Some(BackdropMaterial::MicaAlt),
            Some(3) => Some(BackdropMaterial::Acrylic),
            _ => None,
        },
        _ => None,
    }
}

pub(crate) fn parse_legacy_cursor_shape(raw: &serde_json::Value) -> Option<CursorShape> {
    match raw {
        serde_json::Value::String(s) => match s.to_ascii_lowercase().as_str() {
            "bar" => Some(CursorShape::Bar),
            "block" => Some(CursorShape::Block),
            "underline" => Some(CursorShape::Underline),
            _ => None,
        },
        serde_json::Value::Number(n) => match n.as_u64() {
            Some(0) => Some(CursorShape::Bar),
            Some(1) => Some(CursorShape::Block),
            Some(2) => Some(CursorShape::Underline),
            _ => None,
        },
        _ => None,
    }
}
