use crate::palette::{build_palette_entries, filter_palette_entries, PaletteAction, PaletteEntry};
use crate::renderer::{GpuRenderer, RenderOutput, UiOverlays, TAB_BAR_HEIGHT};
use crate::ui_state::{
    ContextAction, HitRegion, HitTarget, ModalState, SettingsAction, SettingsField,
};
use crate::workspace::{DividerInfo, Rect, SplitDirection, Workspace};
use arboard::Clipboard;
use chrono::Local;
use hterminal_arabic::VisualLineLayout;
use hterminal_core::{
    default_key_bindings, export_as_html, export_as_markdown, export_as_text, AppPaths,
    AppSettings, BackdropMaterial, CursorShape, HistoryService, ProfileService, SecurityGuard,
    SessionRestoreService, SettingsService, StructuredLogger, TerminalProfile, TerminalTheme,
    ThemeCatalog, UiLanguage,
};
use hterminal_engine::{InputEncoder, KeyModifiers, SpecialKey};
use hterminal_platform::{
    apply_windows_backdrop, detect_capabilities, discover_shells, open_safe_url,
    PlatformCapabilityReport,
};
use hterminal_plugins::{PluginContext, PluginManager};
use hterminal_pty::PtySignal;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Fullscreen, Icon, Window, WindowId};

static WINDOW_ICON_PNG: &[u8] = include_bytes!("../../../assets/branding/icons/h-terminal-256.png");

struct WindowState {
    window: Arc<Window>,
    renderer: GpuRenderer,
    workspace: Workspace,
    modifiers: ModifiersState,
    cursor_pos: (f64, f64),
    is_selecting: bool,
    dragging_tab: Option<usize>,
    dragging_divider: Option<DividerInfo>,
    last_click: Option<(Instant, (f64, f64), u8)>,
    search_active: bool,
    search_query: String,
    search_case_sensitive: bool,
    palette_active: bool,
    palette_query: String,
    palette_selected: usize,
    quick_bar_focused: bool,
    quick_bar_text: String,
    modal: ModalState,
    status_hint: Option<(String, Instant)>,
    last_hits: Vec<HitRegion>,
    last_dividers: Vec<DividerInfo>,
    last_pane_rects: Vec<(u64, Rect)>,
    last_content_area: Rect,
}

impl WindowState {
    fn set_hint(&mut self, msg: impl Into<String>) {
        self.status_hint = Some((msg.into(), Instant::now() + Duration::from_secs(4)));
    }

    fn current_grid(&self) -> (u16, u16) {
        self.renderer.grid_size_for_rect(self.last_content_area)
    }

    fn resize_all_panes(&mut self, settings: &AppSettings) {
        let area = self
            .renderer
            .content_area(self.search_active, settings.show_quick_command_bar);
        self.last_content_area = area;
        if let Some(tab) = self.workspace.active_tab() {
            let mut rects = Vec::new();
            let mut divs = Vec::new();
            tab.root.layout(area, &mut rects, &mut divs);
            for (pane_id, rect) in rects {
                let (cols, rows) = self.renderer.grid_size_for_rect(rect);
                if let Some(pane) = tab.root.find_pane(pane_id) {
                    let _ = pane.session.resize(cols, rows);
                }
            }
        }
    }

    fn active_search_counts(&self) -> (usize, usize) {
        if !self.search_active || self.search_query.is_empty() {
            return (0, 0);
        }
        let Some(pane) = self.workspace.active_pane() else {
            return (0, 0);
        };
        let term = pane.session.state.lock().unwrap_or_else(|e| e.into_inner());
        let matches = term
            .active_buffer()
            .search(&self.search_query, self.search_case_sensitive);
        let total = matches.len();
        let cur = if total == 0 {
            0
        } else {
            pane.search_idx.min(total - 1)
        };
        (cur, total)
    }
}

struct AppPluginContext<'a> {
    win: &'a mut WindowState,
    caps: &'a PlatformCapabilityReport,
}

impl<'a> PluginContext for AppPluginContext<'a> {
    fn send_text_to_active_session(&mut self, text: &str) {
        if let Some(pane) = self.win.workspace.active_pane() {
            let _ = pane.session.send_text(text);
        }
    }

    fn show_notification(&mut self, title: &str, message: &str) {
        self.win.set_hint(format!("[{title}] {message}"));
    }

    fn platform_capabilities(&self) -> Option<PlatformCapabilityReport> {
        Some(self.caps.clone())
    }
}

pub struct TerminalApp {
    windows: HashMap<WindowId, WindowState>,
    settings: AppSettings,
    settings_svc: SettingsService,
    history_svc: HistoryService,
    session_svc: SessionRestoreService,
    logger: StructuredLogger,
    plugins: PluginManager,
    caps: PlatformCapabilityReport,
    profiles: Vec<TerminalProfile>,
    themes: Vec<TerminalTheme>,
    palette_entries: Vec<PaletteEntry>,
    clipboard: Option<Clipboard>,
    last_blink: Instant,
    cursor_blink_on: bool,
    initial_session_restored: bool,
}

impl TerminalApp {
    pub fn new(
        settings: AppSettings,
        settings_svc: SettingsService,
        logger: StructuredLogger,
    ) -> Self {
        let caps = detect_capabilities();
        let mut plugins = PluginManager::new();
        plugins.load_all(None, &settings.trusted_plugin_hashes);
        let profiles = build_effective_profiles(&settings);
        let themes = ThemeCatalog::all_themes(&settings.custom_themes);
        let palette_entries =
            build_palette_entries(settings.ui_language, &themes, &profiles, &plugins);

        Self {
            windows: HashMap::new(),
            settings,
            settings_svc,
            history_svc: HistoryService::default(),
            session_svc: SessionRestoreService::default(),
            logger,
            plugins,
            caps,
            profiles,
            themes,
            palette_entries,
            clipboard: Clipboard::new().ok(),
            last_blink: Instant::now(),
            cursor_blink_on: true,
            initial_session_restored: false,
        }
    }

    fn refresh_catalogs(&mut self) {
        self.profiles = build_effective_profiles(&self.settings);
        self.themes = ThemeCatalog::all_themes(&self.settings.custom_themes);
        self.plugins
            .load_all(None, &self.settings.trusted_plugin_hashes);
        self.palette_entries = build_palette_entries(
            self.settings.ui_language,
            &self.themes,
            &self.profiles,
            &self.plugins,
        );
        for win in self.windows.values_mut() {
            win.renderer.apply_settings(&self.settings);
            let theme =
                ThemeCatalog::resolve(&self.settings.active_theme_id, &self.settings.custom_themes);
            apply_backdrop_to_window(&win.window, theme.is_dark, self.settings.backdrop);
            win.resize_all_panes(&self.settings);
        }
    }

    fn current_theme(&self) -> TerminalTheme {
        ThemeCatalog::resolve(&self.settings.active_theme_id, &self.settings.custom_themes)
    }

    fn default_profile(&self) -> Option<TerminalProfile> {
        ProfileService::resolve_default(&self.settings.default_profile_id, &self.profiles).cloned()
    }

    fn spawn_window(&mut self, event_loop: &ActiveEventLoop, try_restore: bool) {
        let attrs = Window::default_attributes()
            .with_title("H-TerminalRust — Arabic-First GPU Terminal")
            .with_inner_size(LogicalSize::new(1260.0, 780.0))
            .with_min_inner_size(LogicalSize::new(620.0, 400.0))
            .with_window_icon(load_window_icon());

        #[cfg(target_os = "linux")]
        let attrs = {
            use winit::platform::wayland::WindowAttributesExtWayland;
            use winit::platform::x11::WindowAttributesExtX11;
            let attrs =
                WindowAttributesExtX11::with_name(attrs, "H-TerminalRust", "h-terminal-rust");
            WindowAttributesExtWayland::with_name(attrs, "H-TerminalRust", "h-terminal-rust")
        };

        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(err) => {
                let msg = format!("failed to create winit window: {err}");
                self.logger.error("app", &msg);
                #[cfg(all(windows, not(debug_assertions)))]
                if self.windows.is_empty() {
                    hterminal_platform::show_fatal_error_dialog("H-TerminalRust", &msg);
                }
                return;
            }
        };
        let theme = self.current_theme();
        apply_backdrop_to_window(&window, theme.is_dark, self.settings.backdrop);

        let renderer = match GpuRenderer::new(Arc::clone(&window), &self.settings) {
            Ok(r) => r,
            Err(err) => {
                let msg = format!("failed to initialize wgpu: {err}");
                self.logger.error("renderer", &msg);
                #[cfg(all(windows, not(debug_assertions)))]
                if self.windows.is_empty() {
                    hterminal_platform::show_fatal_error_dialog("H-TerminalRust", &msg);
                }
                return;
            }
        };
        let area = renderer.content_area(false, self.settings.show_quick_command_bar);
        let (cols, rows) = renderer.grid_size_for_rect(area);
        let mut workspace = Workspace::new();

        let mut restored = false;
        if try_restore
            && !self.initial_session_restored
            && self.settings.restore_sessions_on_startup
        {
            self.initial_session_restored = true;
            if let Some(snap) = self.session_svc.load() {
                let profiles = self.profiles.clone();
                let def_id = self.settings.default_profile_id.clone();
                restored = workspace.restore_from_snapshot(
                    &snap,
                    |pid| {
                        profiles
                            .iter()
                            .find(|p| p.id.eq_ignore_ascii_case(pid))
                            .cloned()
                            .or_else(|| {
                                ProfileService::resolve_default(&def_id, &profiles).cloned()
                            })
                    },
                    cols,
                    rows,
                    self.settings.scrollback_lines,
                );
            }
        }
        if !restored {
            let prof = self.default_profile();
            workspace.new_tab_with_profile(
                prof.as_ref(),
                None,
                None,
                cols,
                rows,
                self.settings.scrollback_lines,
            );
        }

        let wid = window.id();
        self.windows.insert(
            wid,
            WindowState {
                window,
                renderer,
                workspace,
                modifiers: ModifiersState::empty(),
                cursor_pos: (0.0, 0.0),
                is_selecting: false,
                dragging_tab: None,
                dragging_divider: None,
                last_click: None,
                search_active: false,
                search_query: String::new(),
                search_case_sensitive: false,
                palette_active: false,
                palette_query: String::new(),
                palette_selected: 0,
                quick_bar_focused: false,
                quick_bar_text: String::new(),
                modal: ModalState::None,
                status_hint: None,
                last_hits: Vec::new(),
                last_dividers: Vec::new(),
                last_pane_rects: Vec::new(),
                last_content_area: area,
            },
        );
        self.logger
            .info("app", "startup: H-TerminalRust GPU window initialized");
    }

    fn copy_selection(&mut self, win_id: WindowId) {
        let Some(win) = self.windows.get_mut(&win_id) else {
            return;
        };
        let text = win.workspace.active_pane().and_then(|pane| {
            let ((r0, c0), (r1, c1)) = pane.selection?;
            let (sr, sc, er, ec) = if (r0, c0) <= (r1, c1) {
                (r0, c0, r1, c1)
            } else {
                (r1, c1, r0, c0)
            };
            let term = pane.session.state.lock().unwrap_or_else(|e| e.into_inner());
            let lines = term.visible_lines(pane.scroll_offset);
            let mut out = String::new();
            for r in sr..=er {
                if let Some(line) = lines.get(r) {
                    let start = if r == sr { sc } else { 0 };
                    let end = if r == er { ec } else { line.cells.len() };
                    let full_logical = line.to_logical_text(true);
                    if start == 0 && end >= line.cells.len() {
                        out.push_str(&full_logical);
                    } else if self.settings.enable_bidi_layout {
                        // Use VisualLineLayout so visual selection over mixed AR/EN returns natural logical order.
                        let layout = VisualLineLayout::from_logical(&full_logical, None);
                        let extracted = layout.extract_logical_selection_by_cell_cols(
                            &full_logical,
                            start,
                            end,
                        );
                        out.push_str(extracted.trim_end());
                    } else {
                        let s_idx = start.min(line.cells.len());
                        let e_idx = end.min(line.cells.len());
                        let mut slice = String::new();
                        for cell in &line.cells[s_idx..e_idx] {
                            if cell.is_wide_continuation() {
                                continue;
                            }
                            slice.push(if cell.ch == '\0' { ' ' } else { cell.ch });
                            if !cell.combining.is_empty() {
                                slice.push_str(&cell.combining);
                            }
                        }
                        out.push_str(slice.trim_end());
                    }
                    if r < er && !line.is_wrapped {
                        out.push('\n');
                    }
                }
            }
            Some(out)
        });
        if let Some(t) = text {
            if !t.is_empty() {
                if let Some(ref mut cb) = self.clipboard {
                    let _ = cb.set_text(t);
                    win.set_hint(if self.settings.ui_language == UiLanguage::Arabic {
                        "تم نسخ التحديد إلى الحافظة (بترتيب منطقي سليم)"
                    } else {
                        "Copied selection (logical Unicode preserved)"
                    });
                }
            }
        }
    }

    fn request_paste(&mut self, win_id: WindowId) {
        let text = self
            .clipboard
            .as_mut()
            .and_then(|cb| cb.get_text().ok())
            .unwrap_or_default();
        if text.is_empty() {
            return;
        }
        let ar = self.settings.ui_language == UiLanguage::Arabic;
        let assessment = SecurityGuard::evaluate_paste_localized(&text, &self.settings, ar);
        let Some(win) = self.windows.get_mut(&win_id) else {
            return;
        };
        if assessment.requires_confirmation {
            self.logger.warn("security", "paste_confirmation_required");
            win.modal = ModalState::PasteConfirm {
                text,
                warning: assessment.warning_message.unwrap_or_default(),
            };
        } else if let Some(pane) = win.workspace.active_pane() {
            let _ = pane.session.send_paste(&text);
        }
    }

    fn export_output(&mut self, win_id: WindowId, fmt: &str) {
        let theme = self.current_theme();
        let Some(win) = self.windows.get_mut(&win_id) else {
            return;
        };
        let Some(pane) = win.workspace.active_pane() else {
            return;
        };
        let (dump, title) = {
            let term = pane.session.state.lock().unwrap_or_else(|e| e.into_inner());
            (
                term.active_buffer().dump_all_logical_text(),
                pane.title.clone(),
            )
        };
        let base_dir = {
            let dl = AppPaths::default_home_dir().join("Downloads");
            if dl.is_dir() {
                dl
            } else {
                AppPaths::default_home_dir()
            }
        };
        let stamp = Local::now().format("%Y%m%d-%H%M%S");
        let path = base_dir.join(format!("HTerminalRust-{stamp}.{fmt}"));
        let res = match fmt {
            "html" => export_as_html(
                &dump,
                &title,
                &theme.background_hex,
                &theme.foreground_hex,
                &path,
            ),
            "md" => export_as_markdown(&dump, &title, &path),
            _ => export_as_text(&dump, &path),
        };
        match res {
            Ok(()) => win.set_hint(format!("Exported: {}", path.display())),
            Err(e) => win.set_hint(format!("Export failed: {e}")),
        }
    }

    fn execute_action(
        &mut self,
        event_loop: &ActiveEventLoop,
        win_id: WindowId,
        action: PaletteAction,
    ) {
        match action {
            PaletteAction::NewTab => {
                let prof = self.default_profile();
                if let Some(win) = self.windows.get_mut(&win_id) {
                    let (c, r) = win.current_grid();
                    win.workspace.new_tab_with_profile(
                        prof.as_ref(),
                        None,
                        None,
                        c,
                        r,
                        self.settings.scrollback_lines,
                    );
                    win.resize_all_panes(&self.settings);
                }
            }
            PaletteAction::DuplicateTab => {
                let prof = self.default_profile();
                if let Some(win) = self.windows.get_mut(&win_id) {
                    let (c, r) = win.current_grid();
                    let title = win
                        .workspace
                        .active_tab()
                        .map(|t| format!("{} (copy)", t.title));
                    let cwd = win
                        .workspace
                        .active_pane()
                        .and_then(|p| p.session.current_working_dir());
                    win.workspace.new_tab_with_profile(
                        prof.as_ref(),
                        title,
                        cwd.as_deref(),
                        c,
                        r,
                        self.settings.scrollback_lines,
                    );
                    win.resize_all_panes(&self.settings);
                }
            }
            PaletteAction::NextTab => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.workspace.next_tab();
                    win.resize_all_panes(&self.settings);
                }
            }
            PaletteAction::PrevTab => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.workspace.prev_tab();
                    win.resize_all_panes(&self.settings);
                }
            }
            PaletteAction::TogglePinTab => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    if let Some(tab) = win.workspace.active_tab_mut() {
                        tab.pinned = !tab.pinned;
                    }
                }
            }
            PaletteAction::RenameTab => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    if let Some(tab) = win.workspace.active_tab() {
                        let idx = win.workspace.active_tab;
                        win.modal = ModalState::RenameTab {
                            tab_idx: idx,
                            text: tab.title.clone(),
                        };
                    }
                }
            }
            PaletteAction::SplitVertical => {
                let prof = self.default_profile();
                if let Some(win) = self.windows.get_mut(&win_id) {
                    let (c, r) = win.current_grid();
                    win.workspace.split_active(
                        SplitDirection::Vertical,
                        prof.as_ref(),
                        c,
                        r,
                        self.settings.scrollback_lines,
                    );
                    win.resize_all_panes(&self.settings);
                }
            }
            PaletteAction::SplitHorizontal => {
                let prof = self.default_profile();
                if let Some(win) = self.windows.get_mut(&win_id) {
                    let (c, r) = win.current_grid();
                    win.workspace.split_active(
                        SplitDirection::Horizontal,
                        prof.as_ref(),
                        c,
                        r,
                        self.settings.scrollback_lines,
                    );
                    win.resize_all_panes(&self.settings);
                }
            }
            PaletteAction::ClosePane => {
                let alive = self
                    .windows
                    .get_mut(&win_id)
                    .map(|w| w.workspace.close_active_pane())
                    .unwrap_or(false);
                if !alive {
                    self.close_window(event_loop, win_id);
                } else if let Some(win) = self.windows.get_mut(&win_id) {
                    win.resize_all_panes(&self.settings);
                }
            }
            PaletteAction::ToggleSearch => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.search_active = !win.search_active;
                    win.palette_active = false;
                    win.quick_bar_focused = false;
                    win.resize_all_panes(&self.settings);
                }
            }
            PaletteAction::TogglePalette => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.palette_active = !win.palette_active;
                    win.palette_query.clear();
                    win.palette_selected = 0;
                    win.search_active = false;
                    win.quick_bar_focused = false;
                }
            }
            PaletteAction::CycleTheme => {
                let idx = self
                    .themes
                    .iter()
                    .position(|t| t.id.eq_ignore_ascii_case(&self.settings.active_theme_id))
                    .unwrap_or(0);
                let next_id = self.themes[(idx + 1) % self.themes.len()].id.clone();
                self.execute_action(event_loop, win_id, PaletteAction::SelectTheme(next_id));
            }
            PaletteAction::Copy => self.copy_selection(win_id),
            PaletteAction::Paste => self.request_paste(win_id),
            PaletteAction::ClearTerminal => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    if let Some(pane) = win.workspace.active_pane() {
                        let mut term = pane.session.state.lock().unwrap_or_else(|e| e.into_inner());
                        let (fg, bg) = (term.current_fg, term.current_bg);
                        term.active_buffer_mut().clear_all(true, fg, bg);
                    }
                }
            }
            PaletteAction::SendCtrlC => {
                if let Some(win) = self.windows.get(&win_id) {
                    if let Some(pane) = win.workspace.active_pane() {
                        let _ = pane.session.send_signal(PtySignal::Interrupt);
                    }
                }
            }
            PaletteAction::SendCtrlBreak => {
                if let Some(win) = self.windows.get(&win_id) {
                    if let Some(pane) = win.workspace.active_pane() {
                        let _ = pane.session.send_key(SpecialKey::Break);
                    }
                }
            }
            PaletteAction::KillSession => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    if let Some(pane) = win.workspace.active_pane() {
                        pane.session.send_signal(PtySignal::Terminate).ok();
                        win.set_hint("Sent termination signal to process group");
                    }
                }
            }
            PaletteAction::ExportText => self.export_output(win_id, "txt"),
            PaletteAction::ExportHtml => self.export_output(win_id, "html"),
            PaletteAction::ExportMarkdown => self.export_output(win_id, "md"),
            PaletteAction::ClearHistory => {
                self.history_svc.clear();
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.set_hint("Command history cleared");
                }
            }
            PaletteAction::NewWindow => self.spawn_window(event_loop, false),
            PaletteAction::OpenSettings => {
                let s = self.settings.clone();
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.modal = ModalState::new_settings(&s);
                }
            }
            PaletteAction::OpenAbout => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.modal = ModalState::About {
                        show_notices: false,
                    };
                }
            }
            PaletteAction::ToggleQuickBar => {
                self.settings.show_quick_command_bar = !self.settings.show_quick_command_bar;
                let _ = self.settings_svc.save(&self.settings);
                for win in self.windows.values_mut() {
                    win.resize_all_panes(&self.settings);
                }
            }
            PaletteAction::ToggleFullscreen => {
                if let Some(win) = self.windows.get(&win_id) {
                    let fs = if win.window.fullscreen().is_some() {
                        None
                    } else {
                        Some(Fullscreen::Borderless(None))
                    };
                    win.window.set_fullscreen(fs);
                }
            }
            PaletteAction::ToggleLanguage => {
                self.settings.ui_language = match self.settings.ui_language {
                    UiLanguage::Arabic => UiLanguage::English,
                    UiLanguage::English => UiLanguage::Arabic,
                };
                let _ = self.settings_svc.save(&self.settings);
                self.refresh_catalogs();
            }
            PaletteAction::ZoomIn => self.adjust_font_size(1.0),
            PaletteAction::ZoomOut => self.adjust_font_size(-1.0),
            PaletteAction::ZoomReset => {
                self.settings.font_size = 14.0;
                let _ = self.settings_svc.save(&self.settings);
                self.refresh_catalogs();
            }
            PaletteAction::SelectTheme(id) => {
                self.settings.active_theme_id = id;
                let _ = self.settings_svc.save(&self.settings);
                let name = self.current_theme().name;
                self.refresh_catalogs();
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.set_hint(format!("Theme: {name}"));
                }
            }
            PaletteAction::LaunchProfile(pid) => {
                let prof = self.profiles.iter().find(|p| p.id == pid).cloned();
                if let Some(win) = self.windows.get_mut(&win_id) {
                    let (c, r) = win.current_grid();
                    win.workspace.new_tab_with_profile(
                        prof.as_ref(),
                        None,
                        None,
                        c,
                        r,
                        self.settings.scrollback_lines,
                    );
                    win.resize_all_panes(&self.settings);
                }
            }
            PaletteAction::PluginCommand {
                plugin_id,
                command_id,
            } => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    let mut ctx = AppPluginContext {
                        win,
                        caps: &self.caps,
                    };
                    if let Err(err) =
                        self.plugins
                            .execute_command(&plugin_id, &command_id, &mut ctx)
                    {
                        ctx.win.set_hint(format!("Plugin error: {err}"));
                    }
                }
            }
        }
    }

    fn adjust_font_size(&mut self, delta: f32) {
        self.settings.font_size = (self.settings.font_size + delta).clamp(8.0, 48.0);
        let _ = self.settings_svc.save(&self.settings);
        self.refresh_catalogs();
    }

    fn close_window(&mut self, event_loop: &ActiveEventLoop, win_id: WindowId) {
        if self.windows.len() == 1 && self.settings.restore_sessions_on_startup {
            if let Some(win) = self.windows.get(&win_id) {
                let snap = win
                    .workspace
                    .to_session_snapshot(&self.settings.default_profile_id);
                let _ = self.session_svc.save(&snap);
            }
        }
        self.windows.remove(&win_id);
        if self.windows.is_empty() {
            event_loop.exit();
        }
    }

    fn handle_hit_target(
        &mut self,
        event_loop: &ActiveEventLoop,
        win_id: WindowId,
        target: HitTarget,
    ) {
        match target {
            HitTarget::TabClose(idx) => {
                let alive = self
                    .windows
                    .get_mut(&win_id)
                    .map(|w| w.workspace.close_tab(idx))
                    .unwrap_or(false);
                if !alive {
                    self.close_window(event_loop, win_id);
                } else if let Some(win) = self.windows.get_mut(&win_id) {
                    win.resize_all_panes(&self.settings);
                }
            }
            HitTarget::TabSelect(idx) => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.workspace.active_tab = idx;
                    win.dragging_tab = Some(idx);
                    win.resize_all_panes(&self.settings);
                }
            }
            HitTarget::NewTab => self.execute_action(event_loop, win_id, PaletteAction::NewTab),
            HitTarget::ProfileDropdown => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.modal = ModalState::ProfileMenu;
                }
            }
            HitTarget::ThemeChip => {
                let idx = self
                    .themes
                    .iter()
                    .position(|t| t.id.eq_ignore_ascii_case(&self.settings.active_theme_id))
                    .unwrap_or(0);
                let next_id = self.themes[(idx + 1) % self.themes.len()].id.clone();
                self.execute_action(event_loop, win_id, PaletteAction::SelectTheme(next_id));
            }
            HitTarget::Toolbar(id) => match id.as_str() {
                "Search" => self.execute_action(event_loop, win_id, PaletteAction::ToggleSearch),
                "Palette" => {
                    if let Some(win) = self.windows.get_mut(&win_id) {
                        win.palette_active = !win.palette_active;
                        win.palette_query.clear();
                        win.palette_selected = 0;
                    }
                }
                "SplitV" => self.execute_action(event_loop, win_id, PaletteAction::SplitVertical),
                "SplitH" => self.execute_action(event_loop, win_id, PaletteAction::SplitHorizontal),
                "NewWindow" => self.execute_action(event_loop, win_id, PaletteAction::NewWindow),
                "Settings" => self.execute_action(event_loop, win_id, PaletteAction::OpenSettings),
                "About" => self.execute_action(event_loop, win_id, PaletteAction::OpenAbout),
                _ => {}
            },
            HitTarget::SearchCaseToggle => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.search_case_sensitive = !win.search_case_sensitive;
                }
            }
            HitTarget::SearchPrev | HitTarget::SearchNext => {
                let forward = matches!(target, HitTarget::SearchNext);
                if let Some(win) = self.windows.get_mut(&win_id) {
                    let (_, total) = win.active_search_counts();
                    if total > 0 {
                        if let Some(pane) = win.workspace.active_pane_mut() {
                            pane.search_idx = if forward {
                                (pane.search_idx + 1) % total
                            } else {
                                (pane.search_idx + total - 1) % total
                            };
                        }
                    }
                }
            }
            HitTarget::SearchClose => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.search_active = false;
                    win.resize_all_panes(&self.settings);
                }
            }
            HitTarget::PaletteItem(orig_idx) => {
                let act = self.palette_entries.get(orig_idx).map(|e| e.action.clone());
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.palette_active = false;
                    win.palette_query.clear();
                }
                if let Some(a) = act {
                    self.execute_action(event_loop, win_id, a);
                }
            }
            HitTarget::QuickInputFocus => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.quick_bar_focused = true;
                    win.search_active = false;
                    win.palette_active = false;
                }
            }
            HitTarget::QuickSuggestion(cmd) => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.quick_bar_text = cmd;
                    win.quick_bar_focused = true;
                }
            }
            HitTarget::QuickSend => self.submit_quick_command(win_id),
            HitTarget::QuickCtrlC => {
                self.execute_action(event_loop, win_id, PaletteAction::SendCtrlC)
            }
            HitTarget::QuickClear => {
                self.execute_action(event_loop, win_id, PaletteAction::ClearTerminal)
            }
            HitTarget::QuickExport => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.modal = ModalState::ExportPicker;
                }
            }
            HitTarget::QuickKill => {
                self.execute_action(event_loop, win_id, PaletteAction::KillSession)
            }
            HitTarget::ModalBackdrop | HitTarget::ModalClose | HitTarget::PasteConfirmCancel => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.modal = ModalState::None;
                }
            }
            HitTarget::PasteConfirmProceed => {
                let pending = self.windows.get_mut(&win_id).and_then(|win| {
                    let old = std::mem::replace(&mut win.modal, ModalState::None);
                    if let ModalState::PasteConfirm { text, .. } = old {
                        Some(text)
                    } else {
                        None
                    }
                });
                if let (Some(text), Some(win)) = (pending, self.windows.get(&win_id)) {
                    if let Some(pane) = win.workspace.active_pane() {
                        let _ = pane.session.send_paste(&text);
                    }
                }
            }
            HitTarget::AboutToggleNotices => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    if let ModalState::About {
                        ref mut show_notices,
                    } = win.modal
                    {
                        *show_notices = !*show_notices;
                    }
                }
            }
            HitTarget::ExportFormat(fmt) => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.modal = ModalState::None;
                }
                self.export_output(win_id, fmt);
            }
            HitTarget::ProfileMenuItem(pid) => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.modal = ModalState::None;
                }
                self.execute_action(event_loop, win_id, PaletteAction::LaunchProfile(pid));
            }
            HitTarget::RenameConfirm => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    if let ModalState::RenameTab { tab_idx, text } =
                        std::mem::replace(&mut win.modal, ModalState::None)
                    {
                        if !text.trim().is_empty() {
                            if let Some(tab) = win.workspace.tabs.get_mut(tab_idx) {
                                tab.title = text.trim().to_string();
                            }
                        }
                    }
                }
            }
            HitTarget::SettingsTab(t) => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    if let ModalState::Settings {
                        ref mut active_tab,
                        ref mut focused_field,
                        ..
                    } = win.modal
                    {
                        *active_tab = t;
                        *focused_field = None;
                    }
                }
            }
            HitTarget::SettingsCancel => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.modal = ModalState::None;
                }
            }
            HitTarget::SettingsSave => {
                let updated = self.windows.get_mut(&win_id).and_then(|win| {
                    if let ModalState::Settings { draft, .. } =
                        std::mem::replace(&mut win.modal, ModalState::None)
                    {
                        Some(draft)
                    } else {
                        None
                    }
                });
                if let Some(new_settings) = updated {
                    self.settings = *new_settings;
                    let _ = self.settings_svc.save(&self.settings);
                    self.refresh_catalogs();
                }
            }
            HitTarget::SettingsAction(act) => self.apply_settings_action(win_id, act),
            HitTarget::ContextItem(act) => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.modal = ModalState::None;
                }
                self.apply_context_action(event_loop, win_id, act);
            }
        }
    }

    fn apply_context_action(
        &mut self,
        event_loop: &ActiveEventLoop,
        win_id: WindowId,
        act: ContextAction,
    ) {
        match act {
            ContextAction::TabRename(i) => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    if let Some(tab) = win.workspace.tabs.get(i) {
                        win.modal = ModalState::RenameTab {
                            tab_idx: i,
                            text: tab.title.clone(),
                        };
                    }
                }
            }
            ContextAction::TabTogglePin(i) => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    if let Some(tab) = win.workspace.tabs.get_mut(i) {
                        tab.pinned = !tab.pinned;
                    }
                }
            }
            ContextAction::TabDuplicate(i) => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.workspace.active_tab = i;
                }
                self.execute_action(event_loop, win_id, PaletteAction::DuplicateTab);
            }
            ContextAction::TabSplitV(i) => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.workspace.active_tab = i;
                }
                self.execute_action(event_loop, win_id, PaletteAction::SplitVertical);
            }
            ContextAction::TabSplitH(i) => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.workspace.active_tab = i;
                }
                self.execute_action(event_loop, win_id, PaletteAction::SplitHorizontal);
            }
            ContextAction::TabCloseOthers(i) => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.workspace.close_other_tabs(i);
                    win.resize_all_panes(&self.settings);
                }
            }
            ContextAction::TabClose(i) => {
                let alive = self
                    .windows
                    .get_mut(&win_id)
                    .map(|w| w.workspace.close_tab(i))
                    .unwrap_or(false);
                if !alive {
                    self.close_window(event_loop, win_id);
                }
            }
            ContextAction::PaneCopy => self.copy_selection(win_id),
            ContextAction::PanePaste => self.request_paste(win_id),
            ContextAction::PaneClear => {
                self.execute_action(event_loop, win_id, PaletteAction::ClearTerminal)
            }
            ContextAction::PaneSplitV => {
                self.execute_action(event_loop, win_id, PaletteAction::SplitVertical)
            }
            ContextAction::PaneSplitH => {
                self.execute_action(event_loop, win_id, PaletteAction::SplitHorizontal)
            }
            ContextAction::PaneExport => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.modal = ModalState::ExportPicker;
                }
            }
            ContextAction::PaneClose => {
                self.execute_action(event_loop, win_id, PaletteAction::ClosePane)
            }
        }
    }

    fn apply_settings_action(&mut self, win_id: WindowId, act: SettingsAction) {
        let Some(win) = self.windows.get_mut(&win_id) else {
            return;
        };
        let ModalState::Settings {
            ref mut draft,
            ref mut focused_field,
            ref mut selected_profile_idx,
            ref mut theme_draft,
            ref mut profile_draft,
            ref mut feedback,
            ..
        } = win.modal
        else {
            return;
        };
        match act {
            SettingsAction::CycleTheme => {
                let all = ThemeCatalog::all_themes(&draft.custom_themes);
                let idx = all
                    .iter()
                    .position(|t| t.id.eq_ignore_ascii_case(&draft.active_theme_id))
                    .unwrap_or(0);
                draft.active_theme_id = all[(idx + 1) % all.len()].id.clone();
            }
            SettingsAction::SaveCustomTheme => {
                let name = theme_draft.name.trim();
                if !name.is_empty() {
                    let id = format!(
                        "custom-{}",
                        name.to_ascii_lowercase()
                            .chars()
                            .filter(|c| c.is_ascii_alphanumeric())
                            .collect::<String>()
                    );
                    let id = if id == "custom-" {
                        format!("custom-{}", Local::now().timestamp())
                    } else {
                        id
                    };
                    let t = TerminalTheme {
                        id: id.clone(),
                        name: name.to_string(),
                        is_dark: true,
                        background_hex: theme_draft.bg_hex.clone(),
                        surface_hex: "#1E293B".into(),
                        chrome_hex: "#0A0F1C".into(),
                        foreground_hex: "#F8FAFC".into(),
                        muted_foreground_hex: "#94A3B8".into(),
                        accent_hex: theme_draft.accent_hex.clone(),
                        border_hex: "#334155".into(),
                        cursor_hex: theme_draft.accent_hex.clone(),
                        selection_hex: "#1E3A5F".into(),
                        ansi16_hex: vec![],
                    };
                    draft.custom_themes.retain(|x| x.id != id);
                    draft.custom_themes.push(t);
                    draft.active_theme_id = id;
                    *feedback = Some("Custom theme saved to draft".into());
                }
            }
            SettingsAction::DeleteCustomTheme => {
                draft
                    .custom_themes
                    .retain(|t| t.id != draft.active_theme_id);
                draft.active_theme_id = "oled-dark".into();
                *feedback = Some("Reverted to built-in theme".into());
            }
            SettingsAction::CycleBackdrop => {
                draft.backdrop = match draft.backdrop {
                    BackdropMaterial::None => BackdropMaterial::Mica,
                    BackdropMaterial::Mica => BackdropMaterial::MicaAlt,
                    BackdropMaterial::MicaAlt => BackdropMaterial::Acrylic,
                    BackdropMaterial::Acrylic => BackdropMaterial::None,
                };
            }
            SettingsAction::CycleCursorShape => {
                draft.cursor_shape = match draft.cursor_shape {
                    CursorShape::Bar => CursorShape::Block,
                    CursorShape::Block => CursorShape::Underline,
                    CursorShape::Underline => CursorShape::Bar,
                };
            }
            SettingsAction::CycleLanguage => {
                draft.ui_language = match draft.ui_language {
                    UiLanguage::Arabic => UiLanguage::English,
                    UiLanguage::English => UiLanguage::Arabic,
                };
            }
            SettingsAction::FontSizeDelta(d) => {
                draft.font_size = (draft.font_size + d as f32).clamp(8.0, 48.0);
            }
            SettingsAction::LineHeightDelta(d) => {
                draft.line_height_multiplier =
                    (draft.line_height_multiplier + d as f32 / 100.0).clamp(1.0, 2.0);
            }
            SettingsAction::OpacityDelta(d) => {
                draft.background_opacity =
                    (draft.background_opacity + d as f32 / 100.0).clamp(0.3, 1.0);
            }
            SettingsAction::ScrollbackDelta(d) => {
                draft.scrollback_lines =
                    (draft.scrollback_lines as i64 + d as i64).clamp(500, 100_000) as usize;
            }
            SettingsAction::ToggleArabicShaping => {
                draft.enable_arabic_shaping = !draft.enable_arabic_shaping;
            }
            SettingsAction::ToggleBidi => draft.enable_bidi_layout = !draft.enable_bidi_layout,
            SettingsAction::ToggleCopyOnSelect => draft.copy_on_select = !draft.copy_on_select,
            SettingsAction::ToggleMultiLineWarn => {
                draft.warn_on_multi_line_paste = !draft.warn_on_multi_line_paste;
            }
            SettingsAction::ToggleLargePasteWarn => {
                draft.warn_on_large_paste = !draft.warn_on_large_paste;
            }
            SettingsAction::ToggleClickableUrls => {
                draft.enable_clickable_urls = !draft.enable_clickable_urls;
            }
            SettingsAction::ToggleCommandSuggestions => {
                draft.enable_command_suggestions = !draft.enable_command_suggestions;
            }
            SettingsAction::ToggleQuickBar => {
                draft.show_quick_command_bar = !draft.show_quick_command_bar;
            }
            SettingsAction::ToggleRestoreSessions => {
                draft.restore_sessions_on_startup = !draft.restore_sessions_on_startup;
            }
            SettingsAction::ClearHistory => {
                self.history_svc.clear();
                *feedback = Some("Local command history cleared".into());
            }
            SettingsAction::ToggleToolbarItem(item) => {
                if let Some(pos) = draft
                    .visible_toolbar_items
                    .iter()
                    .position(|x| x.eq_ignore_ascii_case(&item))
                {
                    if draft.visible_toolbar_items.len() > 1 {
                        draft.visible_toolbar_items.remove(pos);
                    }
                } else {
                    draft.visible_toolbar_items.push(item);
                }
            }
            SettingsAction::SelectProfile(i) => {
                if let Some(p) = draft.profiles.get(i) {
                    *selected_profile_idx = i;
                    profile_draft.name = p.name.clone();
                    profile_draft.cmd = p.command_line.clone();
                    profile_draft.args = p.arguments.join(" ");
                    profile_draft.dir = p.working_directory.clone();
                }
            }
            SettingsAction::SetDefaultProfile => {
                if let Some(p) = draft.profiles.get(*selected_profile_idx) {
                    let id = p.id.clone();
                    draft.default_profile_id = id.clone();
                    for item in &mut draft.profiles {
                        item.is_default = item.id == id;
                    }
                    *feedback = Some("Default profile updated".into());
                }
            }
            SettingsAction::DeleteProfile => {
                if *selected_profile_idx < draft.profiles.len() {
                    draft.profiles.remove(*selected_profile_idx);
                    *selected_profile_idx = 0;
                    *feedback = Some("Profile deleted".into());
                }
            }
            SettingsAction::AddProfileFromDraft => {
                let cmd = profile_draft.cmd.trim();
                let name = profile_draft.name.trim();
                if !name.is_empty()
                    && SecurityGuard::is_valid_executable_path(cmd)
                    && (profile_draft.dir.trim().is_empty()
                        || SecurityGuard::is_valid_working_dir(&profile_draft.dir))
                {
                    let args: Vec<String> = profile_draft
                        .args
                        .split_whitespace()
                        .map(str::to_string)
                        .collect();
                    let id = format!("user-{}", Local::now().timestamp_millis());
                    draft.profiles.push(TerminalProfile {
                        id,
                        name: name.to_string(),
                        command_line: cmd.to_string(),
                        arguments: args,
                        working_directory: profile_draft.dir.trim().to_string(),
                        startup_command: None,
                        env: Default::default(),
                        is_default: draft.profiles.is_empty(),
                    });
                    *feedback = Some("Profile added to draft".into());
                } else {
                    *feedback = Some("Invalid profile executable or directory".into());
                }
            }
            SettingsAction::ResetShortcuts => {
                draft.key_bindings = default_key_bindings();
                *feedback = Some("Keybindings reset to defaults".into());
            }
            SettingsAction::ExportSettingsJson => {
                let dest = AppPaths::default_home_dir().join("hterminal-settings-export.json");
                match self.settings_svc.export_settings(draft, &dest) {
                    Ok(()) => *feedback = Some(format!("Saved {}", dest.display())),
                    Err(e) => *feedback = Some(format!("Export failed: {e}")),
                }
            }
            SettingsAction::FocusField(f) => {
                *focused_field = Some(f);
            }
        }
    }

    fn submit_quick_command(&mut self, win_id: WindowId) {
        let Some(win) = self.windows.get_mut(&win_id) else {
            return;
        };
        let cmd = std::mem::take(&mut win.quick_bar_text);
        win.quick_bar_focused = false;
        if cmd.trim().is_empty() {
            return;
        }
        if let Some(pane) = win.workspace.active_pane() {
            self.history_svc.record_command(&cmd, &pane.profile_id);
            let _ = pane.session.send_text(&format!("{cmd}\r"));
        }
    }

    fn match_configured_shortcut(&self, mods: ModifiersState, key: &Key) -> Option<PaletteAction> {
        for kb in &self.settings.key_bindings {
            if gesture_matches(&kb.gesture, mods, key) {
                return action_from_name(&kb.action);
            }
        }
        None
    }
}

impl ApplicationHandler for TerminalApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.windows.is_empty() {
            self.spawn_window(event_loop, true);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, win_id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                self.close_window(event_loop, win_id);
            }
            WindowEvent::Resized(new_size) => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    let scale = win.window.scale_factor() as f32;
                    win.renderer.resize(new_size.width, new_size.height, scale);
                    win.resize_all_panes(&self.settings);
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    let sz = win.window.inner_size();
                    win.renderer
                        .resize(sz.width, sz.height, scale_factor as f32);
                    win.resize_all_panes(&self.settings);
                }
            }
            WindowEvent::ModifiersChanged(mods) => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.modifiers = mods.state();
                }
            }
            WindowEvent::Ime(Ime::Commit(txt)) => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    if !win.modal.is_open() && !txt.is_empty() {
                        if win.search_active {
                            win.search_query.push_str(&txt);
                        } else if win.palette_active {
                            win.palette_query.push_str(&txt);
                            win.palette_selected = 0;
                        } else if win.quick_bar_focused {
                            win.quick_bar_text.push_str(&txt);
                        } else if let Some(pane) = win.workspace.active_pane() {
                            let _ = pane.session.send_text(&txt);
                        }
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.cursor_pos = (position.x, position.y);
                    let px = position.x as f32;
                    let py = position.y as f32;
                    if let Some(ref div) = win.dragging_divider.clone() {
                        let ratio = match div.direction {
                            SplitDirection::Vertical => {
                                (px - div.parent_rect.x) / div.parent_rect.w.max(1.0)
                            }
                            SplitDirection::Horizontal => {
                                (py - div.parent_rect.y) / div.parent_rect.h.max(1.0)
                            }
                        };
                        if let Some(tab) = win.workspace.active_tab_mut() {
                            tab.root.set_ratio_at_path(&div.path, ratio);
                        }
                        win.resize_all_panes(&self.settings);
                        return;
                    }
                    if let Some(from_idx) = win.dragging_tab {
                        if py <= TAB_BAR_HEIGHT * win.renderer.scale_factor {
                            for hr in &win.last_hits {
                                if let HitTarget::TabSelect(to_idx) = hr.target {
                                    if hr.rect.contains(px, py) && to_idx != from_idx {
                                        win.workspace.move_tab(from_idx, to_idx);
                                        win.dragging_tab = Some(to_idx);
                                        break;
                                    }
                                }
                            }
                        }
                        return;
                    }
                    if win.is_selecting {
                        let s = win.renderer.scale_factor;
                        let active_id = win.workspace.active_tab().map(|t| t.active_pane_id);
                        let rect = active_id
                            .and_then(|aid| {
                                win.last_pane_rects
                                    .iter()
                                    .find(|(id, _)| *id == aid)
                                    .map(|(_, r)| *r)
                            })
                            .unwrap_or(win.last_content_area);
                        let row =
                            ((py - rect.y - 8.0 * s) / win.renderer.cell_height).max(0.0) as usize;
                        let col =
                            ((px - rect.x - 12.0 * s) / win.renderer.cell_width).max(0.0) as usize;
                        if let Some(pane) = win.workspace.active_pane_mut() {
                            if let Some((start, _)) = pane.selection {
                                pane.selection = Some((start, (row, col)));
                            }
                        }
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let (px, py, mods) = match self.windows.get(&win_id) {
                    Some(w) => (w.cursor_pos.0 as f32, w.cursor_pos.1 as f32, w.modifiers),
                    None => return,
                };

                if state == ElementState::Released {
                    let should_copy = if let Some(win) = self.windows.get_mut(&win_id) {
                        win.dragging_tab = None;
                        win.dragging_divider = None;
                        let c = win.is_selecting && self.settings.copy_on_select;
                        win.is_selecting = false;
                        c
                    } else {
                        false
                    };
                    if should_copy {
                        self.copy_selection(win_id);
                    }
                    return;
                }

                // Right-click context menus
                if button == MouseButton::Right {
                    if let Some(win) = self.windows.get_mut(&win_id) {
                        if win.modal.is_open() {
                            win.modal = ModalState::None;
                            return;
                        }
                        if py <= TAB_BAR_HEIGHT * win.renderer.scale_factor {
                            for hr in &win.last_hits {
                                if let HitTarget::TabSelect(idx) = hr.target {
                                    if hr.rect.contains(px, py) {
                                        win.modal = ModalState::TabContextMenu {
                                            tab_idx: idx,
                                            x: px,
                                            y: py,
                                        };
                                        return;
                                    }
                                }
                            }
                        } else {
                            win.modal = ModalState::PaneContextMenu { x: px, y: py };
                        }
                    }
                    return;
                }

                // Middle-click tab close
                if button == MouseButton::Middle {
                    let close_idx = self.windows.get(&win_id).and_then(|win| {
                        win.last_hits.iter().find_map(|hr| match hr.target {
                            HitTarget::TabSelect(i) if hr.rect.contains(px, py) => Some(i),
                            _ => None,
                        })
                    });
                    if let Some(idx) = close_idx {
                        self.handle_hit_target(event_loop, win_id, HitTarget::TabClose(idx));
                    }
                    return;
                }

                if button != MouseButton::Left {
                    return;
                }

                // Check UI hit regions (reverse order so modals/overlays capture first!)
                let hit = self.windows.get(&win_id).and_then(|win| {
                    win.last_hits
                        .iter()
                        .rev()
                        .find(|hr| hr.rect.contains(px, py))
                        .map(|hr| hr.target.clone())
                });
                if let Some(target) = hit {
                    self.handle_hit_target(event_loop, win_id, target);
                    return;
                }

                // Check split divider drag start
                let div_hit = self.windows.get(&win_id).and_then(|win| {
                    win.last_dividers
                        .iter()
                        .find(|d| {
                            let pad = 3.0 * win.renderer.scale_factor;
                            Rect {
                                x: d.rect.x - pad,
                                y: d.rect.y - pad,
                                w: d.rect.w + pad * 2.0,
                                h: d.rect.h + pad * 2.0,
                            }
                            .contains(px, py)
                        })
                        .cloned()
                });
                if let Some(d) = div_hit {
                    if let Some(win) = self.windows.get_mut(&win_id) {
                        win.dragging_divider = Some(d);
                    }
                    return;
                }

                // Pane click: focus, Ctrl+Click URL, SGR mouse reporting, or text selection
                let mut url_to_open: Option<String> = None;
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.quick_bar_focused = false;
                    let s = win.renderer.scale_factor;
                    let cw = win.renderer.cell_width;
                    let ch = win.renderer.cell_height;
                    let hit_pane = win
                        .last_pane_rects
                        .iter()
                        .find(|(_, r)| r.contains(px, py))
                        .copied();
                    if let Some((pid, rect)) = hit_pane {
                        if let Some(tab) = win.workspace.active_tab_mut() {
                            tab.active_pane_id = pid;
                        }
                        let row = ((py - rect.y - 8.0 * s) / ch).max(0.0) as usize;
                        let col = ((px - rect.x - 12.0 * s) / cw).max(0.0) as usize;

                        // Ctrl+Click safe URL open (OSC 8 or detected http/https)
                        if mods.control_key() && self.settings.enable_clickable_urls {
                            if let Some(pane) = win.workspace.active_pane() {
                                let term =
                                    pane.session.state.lock().unwrap_or_else(|e| e.into_inner());
                                let lines = term.visible_lines(pane.scroll_offset);
                                if let Some(line) = lines.get(row) {
                                    if let Some(cell) = line.cells.get(col) {
                                        if cell.hyperlink_id != 0 {
                                            if let Some(u) = term.get_hyperlink(cell.hyperlink_id) {
                                                url_to_open = Some(u.to_string());
                                            }
                                        }
                                    }
                                    if url_to_open.is_none() {
                                        let logical = line.to_logical_text(true);
                                        for d in SecurityGuard::find_safe_urls(&logical) {
                                            let sc = logical[..d.start].chars().count();
                                            let ec = sc + d.url.chars().count();
                                            if col >= sc && col < ec {
                                                url_to_open = Some(d.url);
                                                break;
                                            }
                                        }
                                    }
                                }
                            }
                        } else {
                            // Forward SGR mouse event if enabled and Shift isn't held.
                            let forward_sgr = if let Some(pane) = win.workspace.active_pane() {
                                let term =
                                    pane.session.state.lock().unwrap_or_else(|e| e.into_inner());
                                !mods.shift_key()
                                    && term.mouse_tracking_mode > 0
                                    && term.sgr_mouse_mode
                            } else {
                                false
                            };
                            if forward_sgr {
                                if let Some(pane) = win.workspace.active_pane() {
                                    let _ = pane.session.send_mouse_sgr(0, col + 1, row + 1, true);
                                }
                            } else {
                                let now = Instant::now();
                                let clicks = match win.last_click {
                                    Some((t, (lx, ly), count))
                                        if now.duration_since(t) <= Duration::from_millis(400)
                                            && (lx - px as f64).abs() < 6.0
                                            && (ly - py as f64).abs() < 6.0 =>
                                    {
                                        (count % 3) + 1
                                    }
                                    _ => 1,
                                };
                                win.last_click = Some((now, (px as f64, py as f64), clicks));
                                if let Some(pane) = win.workspace.active_pane_mut() {
                                    let cols = pane
                                        .session
                                        .state
                                        .lock()
                                        .unwrap_or_else(|e| e.into_inner())
                                        .cols();
                                    pane.selection = match clicks {
                                        3 => Some(((row, 0), (row, cols))),
                                        2 => Some((
                                            (row, col.saturating_sub(2)),
                                            (row, (col + 3).min(cols)),
                                        )),
                                        _ => Some(((row, col), (row, col))),
                                    };
                                }
                                win.is_selecting = clicks == 1;
                            }
                        }
                    }
                }
                if let Some(url) = url_to_open {
                    let _ = open_safe_url(&url);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    let lines = match delta {
                        MouseScrollDelta::LineDelta(_, y) => y.round() as i32 * 3,
                        MouseScrollDelta::PixelDelta(pos) => (pos.y / 20.0).round() as i32,
                    };
                    if let Some(pane) = win.workspace.active_pane_mut() {
                        let max_off = {
                            let term = pane.session.state.lock().unwrap_or_else(|e| e.into_inner());
                            term.active_buffer().scrollback.len()
                        };
                        if lines > 0 {
                            pane.scroll_offset = (pane.scroll_offset + lines as usize).min(max_off);
                        } else if lines < 0 {
                            pane.scroll_offset =
                                pane.scroll_offset.saturating_sub((-lines) as usize);
                        }
                    }
                }
            }
            WindowEvent::DroppedFile(path) => {
                let quoted = SecurityGuard::quote_shell_path_for_os(&path.to_string_lossy());
                if let Some(win) = self.windows.get(&win_id) {
                    if let Some(pane) = win.workspace.active_pane() {
                        let _ = pane.session.send_text(&format!("{quoted} "));
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state != ElementState::Pressed {
                    return;
                }
                let mods = match self.windows.get(&win_id) {
                    Some(w) => w.modifiers,
                    None => return,
                };
                let ctrl = mods.control_key();
                let shift = mods.shift_key();
                let alt = mods.alt_key();

                // Modal keyboard routing first (PasteConfirm, RenameTab, Settings fields, etc.)
                if let Some(modal_handled) =
                    self.handle_modal_key(event_loop, win_id, &event.logical_key, ctrl, alt)
                {
                    if modal_handled {
                        return;
                    }
                }

                // Command Palette / Search / Quick Command Bar input capture
                let mut exec_palette: Option<PaletteAction> = None;
                let mut submit_quick = false;
                let mut captured = false;
                if let Some(win) = self.windows.get_mut(&win_id) {
                    if win.palette_active {
                        let filtered_count =
                            filter_palette_entries(&self.palette_entries, &win.palette_query).len();
                        match &event.logical_key {
                            Key::Named(NamedKey::Escape) => {
                                win.palette_active = false;
                                captured = true;
                            }
                            Key::Named(NamedKey::ArrowDown) if filtered_count > 0 => {
                                win.palette_selected = (win.palette_selected + 1) % filtered_count;
                                captured = true;
                            }
                            Key::Named(NamedKey::ArrowUp) if filtered_count > 0 => {
                                win.palette_selected =
                                    (win.palette_selected + filtered_count - 1) % filtered_count;
                                captured = true;
                            }
                            Key::Named(NamedKey::Enter) => {
                                let filtered = filter_palette_entries(
                                    &self.palette_entries,
                                    &win.palette_query,
                                );
                                exec_palette = filtered
                                    .get(win.palette_selected)
                                    .map(|(_, e)| e.action.clone());
                                win.palette_active = false;
                                win.palette_query.clear();
                                captured = true;
                            }
                            Key::Named(NamedKey::Backspace) => {
                                win.palette_query.pop();
                                win.palette_selected = 0;
                                captured = true;
                            }
                            Key::Named(NamedKey::Space) => {
                                win.palette_query.push(' ');
                                win.palette_selected = 0;
                                captured = true;
                            }
                            Key::Character(s) if !ctrl && !alt => {
                                win.palette_query.push_str(s.as_str());
                                win.palette_selected = 0;
                                captured = true;
                            }
                            _ => {}
                        }
                    } else if win.search_active && !ctrl && !alt {
                        match &event.logical_key {
                            Key::Named(NamedKey::Escape) => {
                                win.search_active = false;
                                win.resize_all_panes(&self.settings);
                                captured = true;
                            }
                            Key::Named(NamedKey::Enter) => {
                                let (_, total) = win.active_search_counts();
                                if total > 0 {
                                    if let Some(pane) = win.workspace.active_pane_mut() {
                                        pane.search_idx = (pane.search_idx + 1) % total;
                                    }
                                }
                                captured = true;
                            }
                            Key::Named(NamedKey::Backspace) => {
                                win.search_query.pop();
                                captured = true;
                            }
                            Key::Named(NamedKey::Space) => {
                                win.search_query.push(' ');
                                captured = true;
                            }
                            Key::Character(s) => {
                                win.search_query.push_str(s.as_str());
                                captured = true;
                            }
                            _ => {}
                        }
                    } else if win.quick_bar_focused && !ctrl && !alt {
                        match &event.logical_key {
                            Key::Named(NamedKey::Escape) => {
                                win.quick_bar_focused = false;
                                captured = true;
                            }
                            Key::Named(NamedKey::Enter) => {
                                submit_quick = true;
                                captured = true;
                            }
                            Key::Named(NamedKey::Backspace) => {
                                win.quick_bar_text.pop();
                                captured = true;
                            }
                            Key::Named(NamedKey::Space) => {
                                win.quick_bar_text.push(' ');
                                captured = true;
                            }
                            Key::Character(s) => {
                                win.quick_bar_text.push_str(s.as_str());
                                captured = true;
                            }
                            _ => {}
                        }
                    }
                }
                if let Some(act) = exec_palette {
                    self.execute_action(event_loop, win_id, act);
                    return;
                }
                if submit_quick {
                    self.submit_quick_command(win_id);
                    return;
                }
                if captured {
                    return;
                }

                // F11 fullscreen
                if matches!(&event.logical_key, Key::Named(NamedKey::F11)) {
                    self.execute_action(event_loop, win_id, PaletteAction::ToggleFullscreen);
                    return;
                }

                // Configured keybindings
                if let Some(act) = self.match_configured_shortcut(mods, &event.logical_key) {
                    self.execute_action(event_loop, win_id, act);
                    return;
                }

                // Forward input to active PTY with full modifiers
                if let Some(win) = self.windows.get_mut(&win_id) {
                    if let Some(pane) = win.workspace.active_pane_mut() {
                        pane.scroll_offset = 0;
                    }
                    if let Some(pane) = win.workspace.active_pane() {
                        let mut kmods = KeyModifiers::NONE;
                        if shift {
                            kmods = kmods.union(KeyModifiers::SHIFT);
                        }
                        if alt {
                            kmods = kmods.union(KeyModifiers::ALT);
                        }
                        if ctrl {
                            kmods = kmods.union(KeyModifiers::CONTROL);
                        }

                        if ctrl && !alt {
                            if let Key::Character(c) = &event.logical_key {
                                if let Some(ch) = c.chars().next() {
                                    if let Some(bytes) = InputEncoder::encode_control_char(ch) {
                                        let _ = pane.session.send_bytes(&bytes);
                                        return;
                                    }
                                }
                            }
                        }
                        if alt && !ctrl {
                            if let Key::Character(c) = &event.logical_key {
                                let _ = pane.session.send_alt_text(c.as_str());
                                return;
                            }
                        }

                        let special = match &event.logical_key {
                            Key::Named(NamedKey::Enter) => Some(SpecialKey::Enter),
                            Key::Named(NamedKey::Tab) => Some(SpecialKey::Tab),
                            Key::Named(NamedKey::Backspace) => Some(SpecialKey::Backspace),
                            Key::Named(NamedKey::Escape) => Some(SpecialKey::Escape),
                            Key::Named(NamedKey::ArrowUp) => Some(SpecialKey::Up),
                            Key::Named(NamedKey::ArrowDown) => Some(SpecialKey::Down),
                            Key::Named(NamedKey::ArrowLeft) => Some(SpecialKey::Left),
                            Key::Named(NamedKey::ArrowRight) => Some(SpecialKey::Right),
                            Key::Named(NamedKey::Home) => Some(SpecialKey::Home),
                            Key::Named(NamedKey::End) => Some(SpecialKey::End),
                            Key::Named(NamedKey::Insert) => Some(SpecialKey::Insert),
                            Key::Named(NamedKey::Delete) => Some(SpecialKey::Delete),
                            Key::Named(NamedKey::PageUp) => Some(SpecialKey::PageUp),
                            Key::Named(NamedKey::PageDown) => Some(SpecialKey::PageDown),
                            Key::Named(NamedKey::F1) => Some(SpecialKey::F(1)),
                            Key::Named(NamedKey::F2) => Some(SpecialKey::F(2)),
                            Key::Named(NamedKey::F3) => Some(SpecialKey::F(3)),
                            Key::Named(NamedKey::F4) => Some(SpecialKey::F(4)),
                            Key::Named(NamedKey::F5) => Some(SpecialKey::F(5)),
                            Key::Named(NamedKey::F6) => Some(SpecialKey::F(6)),
                            Key::Named(NamedKey::F7) => Some(SpecialKey::F(7)),
                            Key::Named(NamedKey::F8) => Some(SpecialKey::F(8)),
                            Key::Named(NamedKey::F9) => Some(SpecialKey::F(9)),
                            Key::Named(NamedKey::F10) => Some(SpecialKey::F(10)),
                            Key::Named(NamedKey::F12) => Some(SpecialKey::F(12)),
                            _ => None,
                        };
                        if let Some(sk) = special {
                            let _ = pane.session.send_key_with_mods(sk, kmods);
                        } else if matches!(&event.logical_key, Key::Named(NamedKey::Space)) {
                            let _ = pane.session.send_text(" ");
                        } else if let Some(ref txt) = event.text {
                            if !txt.is_empty() {
                                let _ = pane.session.send_text(txt.as_str());
                            }
                        }
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                let theme = self.current_theme();
                let blink_on = self.cursor_blink_on;
                let settings = &self.settings;
                let profiles = &self.profiles;
                let caps = &self.caps;
                let palette_entries = &self.palette_entries;
                let history_svc = &self.history_svc;

                let mut out_opt: Option<RenderOutput> = None;
                let mut resize_needed = false;
                let mut oom = false;

                if let Some(win) = self.windows.get_mut(&win_id) {
                    if let Some((_, expiry)) = win.status_hint {
                        if Instant::now() >= expiry {
                            win.status_hint = None;
                        }
                    }
                    let (sc, st) = win.active_search_counts();
                    let suggestions = if settings.enable_command_suggestions
                        && settings.show_quick_command_bar
                        && !win.quick_bar_text.trim().is_empty()
                    {
                        history_svc.suggestions(&win.quick_bar_text, 4)
                    } else {
                        Vec::new()
                    };
                    let ov = UiOverlays {
                        settings,
                        profiles_list: profiles,
                        caps,
                        search_active: win.search_active,
                        search_query: &win.search_query,
                        search_case_sensitive: win.search_case_sensitive,
                        search_current: sc,
                        search_total: st,
                        palette_active: win.palette_active,
                        palette_query: &win.palette_query,
                        palette_selected: win.palette_selected,
                        palette_entries,
                        quick_bar_focused: win.quick_bar_focused,
                        quick_bar_text: &win.quick_bar_text,
                        quick_suggestions: &suggestions,
                        status_hint: win.status_hint.as_ref().map(|(s, _)| s.as_str()),
                        cursor_blink_on: blink_on,
                        modal: &win.modal,
                    };
                    match win.renderer.render(&win.workspace, &theme, &ov) {
                        Ok(out) => out_opt = Some(out),
                        Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                            resize_needed = true;
                        }
                        Err(wgpu::SurfaceError::OutOfMemory) => oom = true,
                        Err(_) => {}
                    }
                    if let Some(out) = out_opt {
                        win.last_hits = out.hits;
                        win.last_dividers = out.dividers;
                        win.last_pane_rects = out.pane_rects;
                        win.last_content_area = out.content_area;
                    } else if resize_needed {
                        let sz = win.window.inner_size();
                        win.renderer
                            .resize(sz.width, sz.height, win.window.scale_factor() as f32);
                    }
                }
                if oom {
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let blink_flipped = now.duration_since(self.last_blink) >= Duration::from_millis(530);
        if blink_flipped {
            self.last_blink = now;
            self.cursor_blink_on = !self.cursor_blink_on;
        }
        for win in self.windows.values_mut() {
            if win.workspace.any_dirty() || blink_flipped || win.modal.is_open() {
                win.window.request_redraw();
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(now + Duration::from_millis(16)));
    }
}

impl TerminalApp {
    fn handle_modal_key(
        &mut self,
        _event_loop: &ActiveEventLoop,
        win_id: WindowId,
        key: &Key,
        ctrl: bool,
        alt: bool,
    ) -> Option<bool> {
        let win = self.windows.get_mut(&win_id)?;
        if !win.modal.is_open() {
            return None;
        }
        if matches!(key, Key::Named(NamedKey::Escape)) {
            win.modal = ModalState::None;
            return Some(true);
        }
        match &mut win.modal {
            ModalState::RenameTab { tab_idx, text } => match key {
                Key::Named(NamedKey::Enter) => {
                    let t = text.trim().to_string();
                    let idx = *tab_idx;
                    if !t.is_empty() {
                        if let Some(tab) = win.workspace.tabs.get_mut(idx) {
                            tab.title = t;
                        }
                    }
                    win.modal = ModalState::None;
                }
                Key::Named(NamedKey::Backspace) => {
                    text.pop();
                }
                Key::Named(NamedKey::Space) => text.push(' '),
                Key::Character(s) if !ctrl && !alt => text.push_str(s.as_str()),
                _ => {}
            },
            ModalState::Settings {
                draft,
                focused_field,
                theme_draft,
                profile_draft,
                ..
            } => {
                if let Some(field) = *focused_field {
                    let target_str = match field {
                        SettingsField::FontFamily => &mut draft.font_family,
                        SettingsField::ArabicFont => &mut draft.arabic_fallback_font_family,
                        SettingsField::BgImagePath => {
                            draft.background_image_path.get_or_insert_with(String::new)
                        }
                        SettingsField::CustomThemeName => &mut theme_draft.name,
                        SettingsField::CustomThemeBg => &mut theme_draft.bg_hex,
                        SettingsField::CustomThemeAccent => &mut theme_draft.accent_hex,
                        SettingsField::ProfileName => &mut profile_draft.name,
                        SettingsField::ProfileCmd => &mut profile_draft.cmd,
                        SettingsField::ProfileArgs => &mut profile_draft.args,
                        SettingsField::ProfileDir => &mut profile_draft.dir,
                    };
                    match key {
                        Key::Named(NamedKey::Enter) => *focused_field = None,
                        Key::Named(NamedKey::Backspace) => {
                            target_str.pop();
                        }
                        Key::Named(NamedKey::Space) => target_str.push(' '),
                        Key::Character(s) if !ctrl && !alt => target_str.push_str(s.as_str()),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        Some(true)
    }
}

fn build_effective_profiles(settings: &AppSettings) -> Vec<TerminalProfile> {
    let discovered: Vec<TerminalProfile> = discover_shells()
        .into_iter()
        .map(|s| {
            let def = s.is_default;
            s.into_profile(
                AppPaths::default_home_dir().to_string_lossy().into_owned(),
                def,
            )
        })
        .collect();
    ProfileService::merge_profiles(&settings.profiles, &discovered)
}

fn action_from_name(name: &str) -> Option<PaletteAction> {
    match name.to_ascii_lowercase().as_str() {
        "newtab" => Some(PaletteAction::NewTab),
        "closepane" => Some(PaletteAction::ClosePane),
        "nexttab" => Some(PaletteAction::NextTab),
        "previoustab" => Some(PaletteAction::PrevTab),
        "newwindow" => Some(PaletteAction::NewWindow),
        "commandpalette" => Some(PaletteAction::TogglePalette),
        "cycletheme" => Some(PaletteAction::CycleTheme),
        "search" | "find" => Some(PaletteAction::ToggleSearch),
        "copy" => Some(PaletteAction::Copy),
        "paste" => Some(PaletteAction::Paste),
        "splitvertical" => Some(PaletteAction::SplitVertical),
        "splithorizontal" => Some(PaletteAction::SplitHorizontal),
        "settings" => Some(PaletteAction::OpenSettings),
        "zoomin" => Some(PaletteAction::ZoomIn),
        "zoomout" => Some(PaletteAction::ZoomOut),
        "zoomreset" => Some(PaletteAction::ZoomReset),
        "clearbuffer" => Some(PaletteAction::ClearTerminal),
        _ => None,
    }
}

fn gesture_matches(gesture: &str, mods: ModifiersState, key: &Key) -> bool {
    let mut want_ctrl = false;
    let mut want_shift = false;
    let mut want_alt = false;
    let parts: Vec<&str> = gesture.split('+').map(str::trim).collect();
    let Some(last) = parts.last() else {
        return false;
    };
    for p in &parts[..parts.len() - 1] {
        match p.to_ascii_uppercase().as_str() {
            "CTRL" | "CONTROL" => want_ctrl = true,
            "SHIFT" => want_shift = true,
            "ALT" => want_alt = true,
            _ => {}
        }
    }
    if mods.control_key() != want_ctrl
        || mods.shift_key() != want_shift
        || mods.alt_key() != want_alt
    {
        return false;
    }
    let l = last.to_ascii_lowercase();
    match key {
        Key::Named(NamedKey::Tab) => l == "tab",
        Key::Named(NamedKey::F11) => l == "f11",
        Key::Character(c) => {
            let cl = c.to_ascii_lowercase();
            match l.as_str() {
                "plus" | "oemplus" => cl == "+" || cl == "=",
                "minus" | "oemminus" => cl == "-",
                "d0" | "0" => cl == "0",
                "oemcomma" | "," => cl == ",",
                other => cl == other,
            }
        }
        _ => false,
    }
}

fn apply_backdrop_to_window(window: &Window, is_dark: bool, material: BackdropMaterial) {
    #[cfg(windows)]
    {
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if let Ok(handle) = window.window_handle() {
            if let RawWindowHandle::Win32(h) = handle.as_raw() {
                let _ = apply_windows_backdrop(h.hwnd.get(), is_dark, material);
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (window, is_dark, material);
        let _ = apply_windows_backdrop;
    }
}

fn load_window_icon() -> Option<Icon> {
    let img = image::load_from_memory(WINDOW_ICON_PNG).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Icon::from_rgba(rgba.into_raw(), w, h).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use hterminal_core::default_key_bindings;

    #[test]
    fn all_default_keybindings_map_to_known_actions() {
        for kb in default_key_bindings() {
            assert!(
                action_from_name(&kb.action).is_some(),
                "unmapped action: {}",
                kb.action
            );
        }
        assert!(matches!(
            action_from_name("CommandPalette"),
            Some(PaletteAction::TogglePalette)
        ));
        assert!(matches!(
            action_from_name("CycleTheme"),
            Some(PaletteAction::CycleTheme)
        ));
    }

    #[test]
    fn gesture_matches_modifiers_and_named_keys() {
        let ctrl_shift = ModifiersState::CONTROL | ModifiersState::SHIFT;
        let ctrl = ModifiersState::CONTROL;
        let alt_shift = ModifiersState::ALT | ModifiersState::SHIFT;
        assert!(gesture_matches(
            "Ctrl+Shift+T",
            ctrl_shift,
            &Key::Character("t".into())
        ));
        assert!(!gesture_matches(
            "Ctrl+Shift+T",
            ctrl,
            &Key::Character("t".into())
        ));
        assert!(gesture_matches(
            "Ctrl+Tab",
            ctrl,
            &Key::Named(NamedKey::Tab)
        ));
        assert!(gesture_matches(
            "Alt+Shift+D",
            alt_shift,
            &Key::Character("D".into())
        ));
        assert!(gesture_matches(
            "Ctrl+Plus",
            ctrl,
            &Key::Character("=".into())
        ));
        assert!(gesture_matches("Ctrl+,", ctrl, &Key::Character(",".into())));
        assert!(gesture_matches(
            "F11",
            ModifiersState::empty(),
            &Key::Named(NamedKey::F11)
        ));
    }
}
