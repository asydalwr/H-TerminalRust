use crate::paths::AppPaths;
use chrono::Utc;
use serde::Serialize;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Debug, Serialize)]
struct LogRecord<'a> {
    ts: String,
    level: &'a str,
    category: &'a str,
    message: String,
}

pub struct StructuredLogger {
    logs_dir: PathBuf,
    lock: Mutex<()>,
}

impl Default for StructuredLogger {
    fn default() -> Self {
        Self::new(AppPaths::logs_dir())
    }
}

impl StructuredLogger {
    pub const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;

    pub fn new(logs_dir: PathBuf) -> Self {
        Self {
            logs_dir,
            lock: Mutex::new(()),
        }
    }

    pub fn info(&self, category: &str, message: &str) {
        self.write("INFO", category, message);
    }

    pub fn warn(&self, category: &str, message: &str) {
        self.write("WARN", category, message);
    }

    pub fn error(&self, category: &str, message: &str) {
        self.write("ERROR", category, message);
    }

    fn write(&self, level: &str, category: &str, message: &str) {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        if fs::create_dir_all(&self.logs_dir).is_err() {
            return;
        }
        AppPaths::restrict_dir_permissions_to_user(&self.logs_dir);

        let now = Utc::now();
        let file = self
            .logs_dir
            .join(format!("hterminal-{}.jsonl", now.format("%Y-%m-%d")));
        if AppPaths::is_symlink(&file) {
            return;
        }
        if let Ok(meta) = fs::metadata(&file) {
            if meta.len() >= Self::MAX_LOG_BYTES {
                let rotated = self
                    .logs_dir
                    .join(format!("hterminal-{}.1.jsonl", now.format("%Y-%m-%d")));
                let _ = fs::rename(&file, rotated);
            }
        }

        let clean_msg = message
            .chars()
            .map(|c| if c.is_control() && c != ' ' { ' ' } else { c })
            .collect::<String>();
        let rec = LogRecord {
            ts: now.to_rfc3339(),
            level,
            category,
            message: clean_msg,
        };
        if let Ok(line) = serde_json::to_string(&rec) {
            if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&file) {
                let _ = writeln!(f, "{line}");
                AppPaths::restrict_file_permissions_to_user(&file);
            }
        }
    }
}
