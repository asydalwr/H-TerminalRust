pub mod color;
pub mod export;
pub mod history;
pub mod logger;
pub mod metadata;
pub mod paths;
pub mod security;
pub mod session_restore;
pub mod settings;
pub mod theme;

pub use color::{ColorKind, ColorPalette, Rgb, TerminalColor};
pub use export::{export_as_html, export_as_markdown, export_as_text};
pub use history::{HistoryEntry, HistoryService};
pub use logger::StructuredLogger;
pub use metadata::AppMetadata;
pub use paths::AppPaths;
pub use security::{DetectedUrl, PasteSafetyAssessment, SecurityGuard};
pub use session_restore::{
    ProfileService, SavedPaneState, SavedSessionSnapshot, SavedTabState, SessionRestoreError,
    SessionRestoreService,
};
pub use settings::{
    default_key_bindings, AppSettings, BackdropMaterial, CursorShape, KeyBindingConfig,
    SettingsError, SettingsService, TerminalProfile, UiLanguage,
};
pub use theme::{TerminalTheme, ThemeCatalog};
