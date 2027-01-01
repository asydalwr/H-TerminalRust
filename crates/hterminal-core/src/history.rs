use crate::paths::AppPaths;
use chrono::Utc;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub command: String,
    pub profile_id: String,
    pub count: u32,
    #[serde(default)]
    pub timestamp_utc: String,
}

pub struct HistoryService {
    path: PathBuf,
    entries: Mutex<Vec<HistoryEntry>>,
    max_entries: usize,
}

impl Default for HistoryService {
    fn default() -> Self {
        Self::new(AppPaths::state_dir().join("history.json"), 2000)
    }
}

impl HistoryService {
    pub fn new(path: PathBuf, max_entries: usize) -> Self {
        let entries = if path.is_file() && !AppPaths::is_symlink(&path) {
            fs::read_to_string(&path)
                .ok()
                .and_then(|s| serde_json::from_str::<Vec<HistoryEntry>>(&s).ok())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        Self {
            path,
            entries: Mutex::new(entries),
            max_entries: max_entries.max(50),
        }
    }

    pub fn record_command(&self, command: &str, profile_id: &str) {
        let trimmed = command.trim();
        if trimmed.is_empty() || contains_secret(trimmed) {
            return;
        }
        let now = Utc::now().to_rfc3339();
        let snapshot = {
            let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(existing) = guard.iter_mut().find(|e| e.command == trimmed) {
                existing.count = existing.count.saturating_add(1);
                existing.profile_id = profile_id.to_string();
                existing.timestamp_utc = now;
            } else {
                guard.push(HistoryEntry {
                    command: trimmed.to_string(),
                    profile_id: profile_id.to_string(),
                    count: 1,
                    timestamp_utc: now,
                });
            }
            if guard.len() > self.max_entries {
                let drop_count = guard.len() - self.max_entries;
                guard.drain(0..drop_count);
            }
            guard.clone()
        };
        self.persist(&snapshot);
    }

    pub fn suggestions(&self, prefix: &str, limit: usize) -> Vec<String> {
        let guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let p = prefix.trim().to_lowercase();
        let mut items: Vec<&HistoryEntry> = guard
            .iter()
            .filter(|e| p.is_empty() || e.command.to_lowercase().contains(&p))
            .collect();
        items.sort_by_key(|e| (Reverse(e.count), Reverse(e.timestamp_utc.as_str())));
        items
            .into_iter()
            .take(limit)
            .map(|e| e.command.clone())
            .collect()
    }

    pub fn recent(&self, limit: usize) -> Vec<HistoryEntry> {
        let guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let mut items = guard.clone();
        items.sort_by(|a, b| b.timestamp_utc.cmp(&a.timestamp_utc));
        items.truncate(limit);
        items
    }

    pub fn clear(&self) {
        {
            let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            guard.clear();
        }
        self.persist(&[]);
    }

    fn persist(&self, snapshot: &[HistoryEntry]) {
        if AppPaths::is_symlink(&self.path) {
            return;
        }
        if let Some(parent) = self.path.parent() {
            let _ = fs::create_dir_all(parent);
            AppPaths::restrict_dir_permissions_to_user(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(snapshot) {
            let tmp = self
                .path
                .with_extension(format!("tmp.{}", std::process::id()));
            if !AppPaths::is_symlink(&tmp) && fs::write(&tmp, json).is_ok() {
                AppPaths::restrict_file_permissions_to_user(&tmp);
                let _ = fs::rename(&tmp, &self.path);
                AppPaths::restrict_file_permissions_to_user(&self.path);
            }
        }
    }
}

fn contains_secret(cmd: &str) -> bool {
    static SECRET_RE: OnceLock<Regex> = OnceLock::new();
    let re = SECRET_RE.get_or_init(|| {
        Regex::new(
            r"(?i)(password|passwd|secret|api[_-]?key|apikey|token|bearer|authorization:|connectionstring|pwd=|gh_token|aws_secret|ghp_|gho_|sk-[a-z0-9]{16,})",
        )
        .expect("valid secret regex")
    });
    re.is_match(cmd)
}
