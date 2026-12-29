use chrono::Local;
use hterminal_core::{AppMetadata, AppPaths};
use hterminal_platform::PlatformCapabilityReport;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use thiserror::Error;

pub const PLUGIN_API_VERSION: u32 = 1;
pub const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
pub const MAX_PLUGIN_TEXT_LEN: usize = 4096;

#[derive(Debug, Error)]
pub enum PluginError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Invalid plugin manifest JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Unsafe plugin path or symlink rejected")]
    UnsafePath,
    #[error("Plugin manifest exceeds 64 KB limit")]
    ManifestTooLarge,
    #[error("Incompatible plugin api_version {found}; expected {expected}")]
    IncompatibleApi { found: u32, expected: u32 },
    #[error("Invalid plugin metadata: {0}")]
    InvalidMetadata(String),
    #[error("Plugin '{plugin_id}' lacks required permission '{permission:?}'")]
    PermissionDenied {
        plugin_id: String,
        permission: PluginPermission,
    },
    #[error("Plugin hash is not in trusted_plugin_hashes allowlist")]
    UntrustedHash,
    #[error("Duplicate plugin ID '{0}'")]
    DuplicateId(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginPermission {
    InsertText,
    ShowNotification,
    ReadPlatformInfo,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DeclarativeAction {
    InsertText { text: String },
    InsertTimestamp { format: Option<String> },
    Notify { title: String, message: String },
    ShowPlatformInfo,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestCommand {
    pub id: String,
    pub display_name: String,
    pub action: DeclarativeAction,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    #[serde(default = "default_api_version")]
    pub api_version: u32,
    #[serde(default)]
    pub permissions: Vec<PluginPermission>,
    #[serde(default)]
    pub commands: Vec<ManifestCommand>,
}

fn default_api_version() -> u32 {
    PLUGIN_API_VERSION
}

pub trait PluginContext {
    fn send_text_to_active_session(&mut self, text: &str);
    fn show_notification(&mut self, title: &str, message: &str);
    fn platform_capabilities(&self) -> Option<PlatformCapabilityReport>;
}

#[derive(Debug, Clone)]
pub struct PluginCommandDescriptor {
    pub plugin_id: String,
    pub command_id: String,
    pub display_name: String,
    pub required_permission: PluginPermission,
    pub action: DeclarativeAction,
}

#[derive(Debug, Clone)]
pub struct LoadedPluginInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub is_built_in: bool,
    pub permissions: Vec<PluginPermission>,
    pub sha256_hex: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PluginLoadFailure {
    pub source: String,
    pub reason: String,
}

/// Safe Rust-native plugin manager.
///
/// Unlike the legacy C# implementation, this does **not** load unrestricted dynamic DLLs/SOs.
/// External plugins are declarative `.hterminal-plugin.json` manifests validated against
/// API version, permissions, size caps, symlink checks, and optional SHA-256 trust allowlist.
pub struct PluginManager {
    plugins: Vec<LoadedPluginInfo>,
    commands: Vec<PluginCommandDescriptor>,
    failures: Vec<PluginLoadFailure>,
}

impl Default for PluginManager {
    fn default() -> Self {
        Self::new()
    }
}

impl PluginManager {
    pub fn new() -> Self {
        Self {
            plugins: Vec::new(),
            commands: Vec::new(),
            failures: Vec::new(),
        }
    }

    pub fn load_all(&mut self, plugin_dir: Option<&Path>, trusted_hashes: &[String]) {
        self.plugins.clear();
        self.commands.clear();
        self.failures.clear();

        self.register_built_ins();

        let owned_dir;
        let dir = match plugin_dir {
            Some(p) => p,
            None => {
                owned_dir = AppPaths::plugins_dir();
                &owned_dir
            }
        };
        if !dir.is_dir() || AppPaths::is_symlink(dir) {
            return;
        }

        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let mut paths = Vec::new();
        for entry in entries.flatten() {
            let p = entry.path();
            if p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.ends_with(".hterminal-plugin.json"))
                .unwrap_or(false)
            {
                paths.push(p);
            }
        }
        paths.sort();

        for path in paths {
            if let Err(err) = self.load_manifest_file(&path, trusted_hashes) {
                log::warn!("Failed loading plugin '{}': {err}", path.display());
                self.failures.push(PluginLoadFailure {
                    source: path.display().to_string(),
                    reason: err.to_string(),
                });
            }
        }
    }

    fn register_built_ins(&mut self) {
        self.plugins.push(LoadedPluginInfo {
            id: "hterminal.builtin.diagnostics".into(),
            name: "System & PTY Diagnostics".into(),
            version: AppMetadata::VERSION.into(),
            author: AppMetadata::DEVELOPER.into(),
            description:
                "Displays current OS, Desktop Environment, Architecture, and PTY Backend status."
                    .into(),
            is_built_in: true,
            permissions: vec![
                PluginPermission::ReadPlatformInfo,
                PluginPermission::ShowNotification,
            ],
            sha256_hex: None,
        });
        self.commands.push(PluginCommandDescriptor {
            plugin_id: "hterminal.builtin.diagnostics".into(),
            command_id: "show-platform-info".into(),
            display_name: "إضافة: عرض معلومات النظام و PTY (Platform Diagnostics)".into(),
            required_permission: PluginPermission::ReadPlatformInfo,
            action: DeclarativeAction::ShowPlatformInfo,
        });

        self.plugins.push(LoadedPluginInfo {
            id: "hterminal.builtin.timestamp".into(),
            name: "ISO Timestamp Inserter".into(),
            version: AppMetadata::VERSION.into(),
            author: AppMetadata::DEVELOPER.into(),
            description:
                "Inserts the current local ISO-8601 timestamp into the active terminal session."
                    .into(),
            is_built_in: true,
            permissions: vec![PluginPermission::InsertText],
            sha256_hex: None,
        });
        self.commands.push(PluginCommandDescriptor {
            plugin_id: "hterminal.builtin.timestamp".into(),
            command_id: "insert-iso-timestamp".into(),
            display_name: "إضافة: إدراج الطابع الزمني الحالي (Insert ISO Timestamp)".into(),
            required_permission: PluginPermission::InsertText,
            action: DeclarativeAction::InsertTimestamp {
                format: Some("%Y-%m-%d %H:%M:%S".into()),
            },
        });
    }

    pub fn load_manifest_file(
        &mut self,
        path: &Path,
        trusted_hashes: &[String],
    ) -> Result<(), PluginError> {
        if AppPaths::is_symlink(path) {
            return Err(PluginError::UnsafePath);
        }
        let meta = fs::metadata(path)?;
        if !meta.is_file() {
            return Err(PluginError::UnsafePath);
        }
        if meta.len() == 0 || meta.len() > MAX_MANIFEST_BYTES {
            return Err(PluginError::ManifestTooLarge);
        }
        let bytes = fs::read(path)?;
        let digest_hex = sha256_hex(&bytes);
        if !trusted_hashes.is_empty()
            && !trusted_hashes
                .iter()
                .any(|h| h.eq_ignore_ascii_case(&digest_hex))
        {
            return Err(PluginError::UntrustedHash);
        }
        let manifest: PluginManifest = serde_json::from_slice(&bytes)?;
        self.validate_and_register(manifest, Some(digest_hex))
    }

    fn validate_and_register(
        &mut self,
        manifest: PluginManifest,
        sha256_hex: Option<String>,
    ) -> Result<(), PluginError> {
        if manifest.api_version != PLUGIN_API_VERSION {
            return Err(PluginError::IncompatibleApi {
                found: manifest.api_version,
                expected: PLUGIN_API_VERSION,
            });
        }
        if manifest.id.trim().is_empty() || manifest.name.trim().is_empty() {
            return Err(PluginError::InvalidMetadata(
                "id and name must be non-empty".into(),
            ));
        }
        if !manifest
            .id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        {
            return Err(PluginError::InvalidMetadata(
                "id contains disallowed characters".into(),
            ));
        }
        if self.plugins.iter().any(|p| p.id == manifest.id) {
            return Err(PluginError::DuplicateId(manifest.id));
        }

        let granted: HashSet<PluginPermission> = manifest.permissions.iter().copied().collect();
        let mut staged_cmds = Vec::with_capacity(manifest.commands.len());

        for cmd in &manifest.commands {
            if cmd.id.trim().is_empty() || cmd.display_name.trim().is_empty() {
                return Err(PluginError::InvalidMetadata(
                    "command id and display_name must be non-empty".into(),
                ));
            }
            let req = required_permission_for(&cmd.action);
            if !granted.contains(&req) {
                return Err(PluginError::PermissionDenied {
                    plugin_id: manifest.id.clone(),
                    permission: req,
                });
            }
            if let DeclarativeAction::InsertText { ref text } = cmd.action {
                if text.len() > MAX_PLUGIN_TEXT_LEN || text.contains('\x1b') {
                    return Err(PluginError::InvalidMetadata(
                        "insert_text exceeds 4096 bytes or contains raw ESC".into(),
                    ));
                }
            }
            staged_cmds.push(PluginCommandDescriptor {
                plugin_id: manifest.id.clone(),
                command_id: cmd.id.clone(),
                display_name: cmd.display_name.clone(),
                required_permission: req,
                action: cmd.action.clone(),
            });
        }

        self.plugins.push(LoadedPluginInfo {
            id: manifest.id,
            name: manifest.name,
            version: manifest.version,
            author: manifest.author,
            description: manifest.description,
            is_built_in: false,
            permissions: manifest.permissions,
            sha256_hex,
        });
        self.commands.extend(staged_cmds);
        Ok(())
    }

    pub fn plugins(&self) -> &[LoadedPluginInfo] {
        &self.plugins
    }

    pub fn commands(&self) -> &[PluginCommandDescriptor] {
        &self.commands
    }

    pub fn failures(&self) -> &[PluginLoadFailure] {
        &self.failures
    }

    pub fn execute_command<C: PluginContext>(
        &self,
        plugin_id: &str,
        command_id: &str,
        ctx: &mut C,
    ) -> Result<(), PluginError> {
        let Some(cmd) = self
            .commands
            .iter()
            .find(|c| c.plugin_id == plugin_id && c.command_id == command_id)
        else {
            return Err(PluginError::InvalidMetadata(format!(
                "Unknown command {plugin_id}:{command_id}"
            )));
        };
        let Some(plugin) = self.plugins.iter().find(|p| p.id == plugin_id) else {
            return Err(PluginError::InvalidMetadata("Plugin not loaded".into()));
        };
        if !plugin.permissions.contains(&cmd.required_permission) {
            return Err(PluginError::PermissionDenied {
                plugin_id: plugin_id.into(),
                permission: cmd.required_permission,
            });
        }

        match &cmd.action {
            DeclarativeAction::InsertText { text } => {
                // Defense in depth: strip escape chars even after validation.
                let safe: String = text
                    .chars()
                    .filter(|&c| c != '\x1b' && c != '\u{009B}')
                    .collect();
                ctx.send_text_to_active_session(&safe);
            }
            DeclarativeAction::InsertTimestamp { format } => {
                let fmt = format.as_deref().unwrap_or("%Y-%m-%d %H:%M:%S");
                let ts = Local::now().format(fmt).to_string();
                ctx.send_text_to_active_session(&ts);
            }
            DeclarativeAction::Notify { title, message } => {
                ctx.show_notification(title, message);
            }
            DeclarativeAction::ShowPlatformInfo => {
                let msg = match ctx.platform_capabilities() {
                    Some(cap) => format!(
                        "{} | {} ({}) | {} | {}",
                        cap.release_name,
                        cap.desktop_environment,
                        cap.display_server,
                        cap.architecture,
                        cap.pty_backend_name
                    ),
                    None => format!("{} | {}", std::env::consts::OS, std::env::consts::ARCH),
                };
                ctx.show_notification("H-TerminalRust — Platform Info", &msg);
            }
        }
        Ok(())
    }
}

fn required_permission_for(action: &DeclarativeAction) -> PluginPermission {
    match action {
        DeclarativeAction::InsertText { .. } | DeclarativeAction::InsertTimestamp { .. } => {
            PluginPermission::InsertText
        }
        DeclarativeAction::Notify { .. } => PluginPermission::ShowNotification,
        DeclarativeAction::ShowPlatformInfo => PluginPermission::ReadPlatformInfo,
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}
