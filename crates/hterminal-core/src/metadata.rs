pub struct AppMetadata;

impl AppMetadata {
    pub const PRODUCT_NAME: &'static str = "H-TerminalRust";
    pub const SUBTITLE: &'static str = "A Modern Cross-Platform Arabic-First Terminal Emulator";
    pub const DEVELOPER: &'static str = "Hayder Fuad";
    pub const COPYRIGHT_NOTICE: &'static str = "Copyright (c) 2026 Hayder Fuad.";
    pub const COPYRIGHT_NOTICE_FULL: &'static str =
        "Copyright (c) 2026 Hayder Fuad. All Rights Reserved.";
    pub const LICENSE: &'static str = "MIT";
    pub const REPOSITORY_URL: &'static str = "https://github.com/asydalwr/H-TerminalRust";
    pub const VERSION: &'static str = env!("CARGO_PKG_VERSION");
}
