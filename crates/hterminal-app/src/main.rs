mod app;
mod palette;
mod renderer;
mod ui_state;
mod workspace;

use app::TerminalApp;
use hterminal_core::{SettingsService, StructuredLogger};
use winit::event_loop::EventLoop;

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let logger = StructuredLogger::default();
    let settings_svc = SettingsService::default();
    let settings = settings_svc.load();

    let event_loop = EventLoop::new().expect("failed to create winit event loop");
    let mut app = TerminalApp::new(settings, settings_svc, logger);
    if let Err(err) = event_loop.run_app(&mut app) {
        log::error!("H-TerminalRust exited with error: {err}");
    }
}
