pub mod discovery;
pub mod session;

pub use discovery::{default_shell, discover_shells, DiscoveredShell};
pub use session::{PtyError, PtySignal, SessionConfig, TerminalSession};
