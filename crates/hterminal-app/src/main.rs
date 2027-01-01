#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod palette;
mod renderer;
mod ui_state;
mod workspace;

use app::TerminalApp;
use hterminal_core::{SettingsService, StructuredLogger};
use winit::event_loop::EventLoop;

fn report_fatal_startup(logger: &StructuredLogger, category: &str, message: &str) {
    logger.error(category, message);
    log::error!("{message}");
    #[cfg(all(windows, not(debug_assertions)))]
    hterminal_platform::show_fatal_error_dialog(
        "H-TerminalRust — Startup Error",
        &format!(
            "{message}\n\nDiagnostic log directory:\n{}",
            hterminal_core::AppPaths::logs_dir().display()
        ),
    );
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let logger = StructuredLogger::default();
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = format!("panic: {info}");
        StructuredLogger::default().error("panic", &msg);
        #[cfg(all(windows, not(debug_assertions)))]
        hterminal_platform::show_fatal_error_dialog(
            "H-TerminalRust — Fatal Error",
            &format!(
                "{msg}\n\nDiagnostic log directory:\n{}",
                hterminal_core::AppPaths::logs_dir().display()
            ),
        );
        default_hook(info);
    }));

    let settings_svc = SettingsService::default();
    let settings = settings_svc.load();

    let event_loop = match EventLoop::new() {
        Ok(el) => el,
        Err(err) => {
            report_fatal_startup(
                &logger,
                "startup",
                &format!("Failed to initialize winit event loop: {err}"),
            );
            std::process::exit(1);
        }
    };

    let mut app = TerminalApp::new(settings, settings_svc, logger);
    if let Err(err) = event_loop.run_app(&mut app) {
        let fallback_logger = StructuredLogger::default();
        report_fatal_startup(
            &fallback_logger,
            "app",
            &format!("H-TerminalRust exited with error: {err}"),
        );
        std::process::exit(1);
    }
}
