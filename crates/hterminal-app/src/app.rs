use crate::renderer::{GpuRenderer, UiOverlays, TAB_BAR_HEIGHT};
use crate::workspace::{SplitDirection, Workspace};
use arboard::Clipboard;
use hterminal_core::{
    AppSettings, SecurityGuard, SettingsService, StructuredLogger, TerminalTheme, ThemeCatalog,
};
use hterminal_engine::{InputEncoder, SpecialKey};
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Fullscreen, Icon, Window, WindowId};

pub struct TerminalApp {
    window: Option<Arc<Window>>,
    renderer: Option<GpuRenderer>,
    workspace: Workspace,
    settings: AppSettings,
    settings_svc: SettingsService,
    logger: StructuredLogger,
    themes: Vec<TerminalTheme>,
    active_theme_idx: usize,
    modifiers: ModifiersState,
    clipboard: Option<Clipboard>,
    cursor_pos: (f64, f64),
    is_selecting: bool,
    search_active: bool,
    search_query: String,
    palette_active: bool,
    palette_query: String,
    status_hint: Option<(String, Instant)>,
    last_blink: Instant,
    cursor_blink_on: bool,
}

impl TerminalApp {
    pub fn new(settings: AppSettings, settings_svc: SettingsService, logger: StructuredLogger) -> Self {
        let themes = ThemeCatalog::built_in_themes();
        let active_theme_idx = themes
            .iter()
            .position(|t| t.id.eq_ignore_ascii_case(&settings.active_theme_id))
            .unwrap_or(0);
        Self {
            window: None,
            renderer: None,
            workspace: Workspace::new(),
            settings,
            settings_svc,
            logger,
            themes,
            active_theme_idx,
            modifiers: ModifiersState::empty(),
            clipboard: Clipboard::new().ok(),
            cursor_pos: (0.0, 0.0),
            is_selecting: false,
            search_active: false,
            search_query: String::new(),
            palette_active: false,
            palette_query: String::new(),
            status_hint: None,
            last_blink: Instant::now(),
            cursor_blink_on: true,
        }
    }

    fn current_theme(&self) -> &TerminalTheme {
        &self.themes[self.active_theme_idx % self.themes.len()]
    }

    fn set_hint(&mut self, msg: impl Into<String>) {
        self.status_hint = Some((msg.into(), Instant::now() + Duration::from_secs(3)));
    }

    fn cycle_theme(&mut self) {
        self.active_theme_idx = (self.active_theme_idx + 1) % self.themes.len();
        let id = self.current_theme().id.clone();
        let name = self.current_theme().name.clone();
        self.settings.active_theme_id = id;
        let _ = self.settings_svc.save(&self.settings);
        self.set_hint(format!("  Theme switched: {name}"));
    }

    fn resize_all_panes(&mut self) {
        let Some(ref renderer) = self.renderer else {
            return;
        };
        let overlay = self.search_active || self.palette_active;
        let area = renderer.content_area(overlay);
        if let Some(tab) = self.workspace.active_tab() {
            let mut rects = Vec::new();
            let mut divs = Vec::new();
            tab.root.layout(area, &mut rects, &mut divs);
            for (pane_id, rect) in rects {
                let (cols, rows) = renderer.grid_size_for_rect(rect);
                if let Some(pane) = tab.root.find_pane(pane_id) {
                    let _ = pane.session.resize(cols, rows);
                }
            }
        }
    }

    fn copy_selection(&mut self) {
        let text = if let Some(pane) = self.workspace.active_pane() {
            if let Some(((r0, c0), (r1, c1))) = pane.selection {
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
                        let slice: String = line.cells[start.min(line.cells.len())..end.min(line.cells.len())]
                            .iter()
                            .filter(|c| !c.is_wide_continuation())
                            .map(|c| if c.ch == '\0' { ' ' } else { c.ch })
                            .collect();
                        out.push_str(slice.trim_end());
                        if r < er {
                            out.push('\n');
                        }
                    }
                }
                Some(out)
            } else {
                None
            }
        } else {
            None
        };

        if let Some(t) = text {
            if !t.is_empty() {
                if let Some(ref mut cb) = self.clipboard {
                    let _ = cb.set_text(t);
                    self.set_hint("  Copied selection to clipboard");
                }
            }
        }
    }

    fn paste_clipboard(&mut self) {
        let text = self
            .clipboard
            .as_mut()
            .and_then(|cb| cb.get_text().ok())
            .unwrap_or_default();
        if text.is_empty() {
            return;
        }
        let assessment = SecurityGuard::evaluate_paste(&text, &self.settings);
        if assessment.requires_confirmation {
            self.logger.warn("security", "paste_sanitized: stripped unsafe sequences from pasted text");
            if let Some(msg) = assessment.warning_message {
                self.set_hint(format!("  [Guard] {msg}"));
            }
        }
        if let Some(pane) = self.workspace.active_pane() {
            let _ = pane.session.send_paste(&text);
        }
    }

    fn execute_palette_action(&mut self, query: &str) {
        let q = query.trim().to_lowercase();
        if q.contains("theme") || q.contains("ثيم") {
            self.cycle_theme();
        } else if q.contains("split") || q.contains("تقسيم") {
            let (cols, rows) = self.current_pane_grid();
            self.workspace.split_active(
                SplitDirection::Vertical,
                cols,
                rows,
                self.settings.scrollback_lines,
            );
            self.resize_all_panes();
        } else if q.contains("tab") || q.contains("تبويب") {
            let (cols, rows) = self.current_pane_grid();
            self.workspace
                .new_tab(cols, rows, self.settings.scrollback_lines);
            self.resize_all_panes();
        } else if q.contains("clear") || q.contains("مسح") {
            if let Some(pane) = self.workspace.active_pane() {
                let mut term = pane.session.state.lock().unwrap_or_else(|e| e.into_inner());
                let (fg, bg) = (term.current_fg, term.current_bg);
                term.active_buffer_mut().clear_all(true, fg, bg);
            }
        } else if q.contains("search") || q.contains("بحث") {
            self.palette_active = false;
            self.search_active = true;
            return;
        }
        self.palette_active = false;
        self.palette_query.clear();
    }

    fn current_pane_grid(&self) -> (u16, u16) {
        if let Some(ref r) = self.renderer {
            let area = r.content_area(self.search_active || self.palette_active);
            r.grid_size_for_rect(area)
        } else {
            (100, 30)
        }
    }

    fn handle_tab_bar_click(&mut self, x: f32) -> bool {
        let Some(ref r) = self.renderer else {
            return false;
        };
        let s = r.scale_factor;
        let w = self
            .window
            .as_ref()
            .map(|win| win.inner_size().width as f32)
            .unwrap_or(1200.0);

        let chip_w = 128.0 * s;
        let chip_x = w - chip_w - 10.0 * s;
        if x >= chip_x {
            self.cycle_theme();
            return true;
        }

        let mut tx = 10.0 * s;
        let tab_count = self.workspace.tabs.len();
        for i in 0..tab_count {
            let tw = (176.0 * s).min((w - 120.0 * s).max(96.0 * s));
            if x >= tx && x <= tx + tw {
                if x >= tx + tw - 24.0 * s {
                    let alive = self.workspace.close_tab(i);
                    if alive {
                        self.resize_all_panes();
                    }
                    return alive;
                } else {
                    self.workspace.active_tab = i;
                    self.resize_all_panes();
                    return true;
                }
            }
            tx += tw + 6.0 * s;
        }

        if x >= tx && x <= tx + 28.0 * s {
            let (cols, rows) = self.current_pane_grid();
            self.workspace
                .new_tab(cols, rows, self.settings.scrollback_lines);
            self.resize_all_panes();
        }
        true
    }
}

impl ApplicationHandler for TerminalApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("H-TerminalRust v3.0 — Arabic-First GPU Terminal")
            .with_inner_size(LogicalSize::new(1240.0, 760.0))
            .with_min_inner_size(LogicalSize::new(560.0, 360.0))
            .with_window_icon(load_window_icon());

        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("failed to create window"),
        );

        let renderer = GpuRenderer::new(Arc::clone(&window), self.settings.font_size)
            .expect("failed to initialize wgpu renderer");
        let area = renderer.content_area(false);
        let (cols, rows) = renderer.grid_size_for_rect(area);

        self.window = Some(window);
        self.renderer = Some(renderer);
        self.workspace
            .new_tab(cols, rows, self.settings.scrollback_lines);
        self.logger.info("app", "startup: H-TerminalRust GPU window initialized");
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
            }
            WindowEvent::Resized(new_size) => {
                let scale = self
                    .window
                    .as_ref()
                    .map(|w| w.scale_factor() as f32)
                    .unwrap_or(1.0);
                if let Some(ref mut r) = self.renderer {
                    r.resize(new_size.width, new_size.height, scale);
                }
                self.resize_all_panes();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let (Some(win), Some(r)) = (self.window.as_ref(), self.renderer.as_mut()) {
                    let sz = win.inner_size();
                    r.resize(sz.width, sz.height, scale_factor as f32);
                }
                self.resize_all_panes();
            }
            WindowEvent::ModifiersChanged(mods) => {
                self.modifiers = mods.state();
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_pos = (position.x, position.y);
                if self.is_selecting {
                    if let Some(ref r) = self.renderer {
                        let overlay = self.search_active || self.palette_active;
                        let area = r.content_area(overlay);
                        let s = r.scale_factor;
                        let row = ((position.y as f32 - area.y - 8.0 * s) / r.cell_height).max(0.0) as usize;
                        let col = ((position.x as f32 - area.x - 12.0 * s) / r.cell_width).max(0.0) as usize;
                        if let Some(pane) = self.workspace.active_pane_mut() {
                            if let Some((start, _)) = pane.selection {
                                pane.selection = Some((start, (row, col)));
                            }
                        }
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if button == MouseButton::Left {
                    let (px, py) = self.cursor_pos;
                    let scale = self
                        .renderer
                        .as_ref()
                        .map(|r| r.scale_factor)
                        .unwrap_or(1.0);
                    if state == ElementState::Pressed {
                        if (py as f32) <= TAB_BAR_HEIGHT * scale {
                            let alive = self.handle_tab_bar_click(px as f32);
                            if !alive {
                                event_loop.exit();
                            }
                            return;
                        }
                        if let Some(ref r) = self.renderer {
                            let overlay = self.search_active || self.palette_active;
                            let area = r.content_area(overlay);
                            if let Some(tab) = self.workspace.active_tab_mut() {
                                let mut rects = Vec::new();
                                let mut divs = Vec::new();
                                tab.root.layout(area, &mut rects, &mut divs);
                                for (pid, rect) in rects {
                                    if px as f32 >= rect.x
                                        && px as f32 <= rect.x + rect.w
                                        && py as f32 >= rect.y
                                        && py as f32 <= rect.y + rect.h
                                    {
                                        tab.active_pane_id = pid;
                                        let row = ((py as f32 - rect.y - 8.0 * scale) / r.cell_height)
                                            .max(0.0) as usize;
                                        let col = ((px as f32 - rect.x - 12.0 * scale) / r.cell_width)
                                            .max(0.0) as usize;
                                        if let Some(pane) = tab.root.find_pane_mut(pid) {
                                            pane.selection = Some(((row, col), (row, col)));
                                        }
                                        self.is_selecting = true;
                                        break;
                                    }
                                }
                            }
                        }
                    } else {
                        if self.is_selecting && self.settings.copy_on_select {
                            self.copy_selection();
                        }
                        self.is_selecting = false;
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y.round() as i32 * 3,
                    MouseScrollDelta::PixelDelta(pos) => (pos.y / 20.0).round() as i32,
                };
                if let Some(pane) = self.workspace.active_pane_mut() {
                    let max_off = {
                        let term = pane.session.state.lock().unwrap_or_else(|e| e.into_inner());
                        term.active_buffer().scrollback.len()
                    };
                    if lines > 0 {
                        pane.scroll_offset = (pane.scroll_offset + lines as usize).min(max_off);
                    } else if lines < 0 {
                        pane.scroll_offset = pane.scroll_offset.saturating_sub((-lines) as usize);
                    }
                }
            }
            WindowEvent::DroppedFile(path) => {
                let quoted = SecurityGuard::quote_posix_shell_path(&path.to_string_lossy());
                if let Some(pane) = self.workspace.active_pane() {
                    let _ = pane.session.send_text(&format!("{quoted} "));
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state != ElementState::Pressed {
                    return;
                }
                let ctrl = self.modifiers.control_key();
                let shift = self.modifiers.shift_key();
                let alt = self.modifiers.alt_key();

                // Search or Command Palette input capture
                if self.search_active || self.palette_active {
                    match &event.logical_key {
                        Key::Named(NamedKey::Escape) => {
                            self.search_active = false;
                            self.palette_active = false;
                            self.resize_all_panes();
                            return;
                        }
                        Key::Named(NamedKey::Enter) => {
                            if self.palette_active {
                                let q = self.palette_query.clone();
                                self.execute_palette_action(&q);
                            } else {
                                self.search_active = false;
                                self.resize_all_panes();
                            }
                            return;
                        }
                        Key::Named(NamedKey::Backspace) => {
                            if self.palette_active {
                                self.palette_query.pop();
                            } else {
                                self.search_query.pop();
                            }
                            return;
                        }
                        Key::Character(s) if !ctrl && !alt => {
                            if self.palette_active {
                                self.palette_query.push_str(s.as_str());
                            } else {
                                self.search_query.push_str(s.as_str());
                            }
                            return;
                        }
                        _ => {}
                    }
                }

                // Global shortcuts
                if ctrl && shift {
                    if let Key::Character(c) = &event.logical_key {
                        match c.to_ascii_lowercase().as_str() {
                            "t" => {
                                let (cols, rows) = self.current_pane_grid();
                                self.workspace
                                    .new_tab(cols, rows, self.settings.scrollback_lines);
                                self.resize_all_panes();
                                return;
                            }
                            "w" => {
                                if !self.workspace.close_active_pane() {
                                    event_loop.exit();
                                } else {
                                    self.resize_all_panes();
                                }
                                return;
                            }
                            "c" => {
                                self.copy_selection();
                                return;
                            }
                            "v" => {
                                self.paste_clipboard();
                                return;
                            }
                            "f" => {
                                self.search_active = !self.search_active;
                                self.palette_active = false;
                                self.resize_all_panes();
                                return;
                            }
                            "p" => {
                                self.palette_active = !self.palette_active;
                                self.search_active = false;
                                self.resize_all_panes();
                                return;
                            }
                            "m" => {
                                self.cycle_theme();
                                return;
                            }
                            "k" => {
                                if let Some(pane) = self.workspace.active_pane() {
                                    let mut term =
                                        pane.session.state.lock().unwrap_or_else(|e| e.into_inner());
                                    let (fg, bg) = (term.current_fg, term.current_bg);
                                    term.active_buffer_mut().clear_all(true, fg, bg);
                                }
                                return;
                            }
                            _ => {}
                        }
                    }
                }

                if alt && shift {
                    if let Key::Character(c) = &event.logical_key {
                        match c.to_ascii_lowercase().as_str() {
                            "d" => {
                                let (cols, rows) = self.current_pane_grid();
                                self.workspace.split_active(
                                    SplitDirection::Vertical,
                                    cols,
                                    rows,
                                    self.settings.scrollback_lines,
                                );
                                self.resize_all_panes();
                                return;
                            }
                            "e" => {
                                let (cols, rows) = self.current_pane_grid();
                                self.workspace.split_active(
                                    SplitDirection::Horizontal,
                                    cols,
                                    rows,
                                    self.settings.scrollback_lines,
                                );
                                self.resize_all_panes();
                                return;
                            }
                            _ => {}
                        }
                    }
                }

                if ctrl && matches!(&event.logical_key, Key::Named(NamedKey::Tab)) {
                    self.workspace.next_tab();
                    self.resize_all_panes();
                    return;
                }

                if ctrl && !shift && !alt {
                    if let Key::Character(c) = &event.logical_key {
                        match c.as_str() {
                            "=" | "+" => {
                                if let Some(ref mut r) = self.renderer {
                                    r.set_font_size(r.font_size + 1.0);
                                    self.settings.font_size = r.font_size;
                                }
                                self.resize_all_panes();
                                return;
                            }
                            "-" => {
                                if let Some(ref mut r) = self.renderer {
                                    r.set_font_size(r.font_size - 1.0);
                                    self.settings.font_size = r.font_size;
                                }
                                self.resize_all_panes();
                                return;
                            }
                            "0" => {
                                if let Some(ref mut r) = self.renderer {
                                    r.set_font_size(14.5);
                                    self.settings.font_size = 14.5;
                                }
                                self.resize_all_panes();
                                return;
                            }
                            _ => {}
                        }
                    }
                }

                if matches!(&event.logical_key, Key::Named(NamedKey::F11)) {
                    if let Some(ref win) = self.window {
                        let fs = if win.fullscreen().is_some() {
                            None
                        } else {
                            Some(Fullscreen::Borderless(None))
                        };
                        win.set_fullscreen(fs);
                    }
                    return;
                }

                // Forward input to active PTY
                if let Some(pane) = self.workspace.active_pane() {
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
                    match &event.logical_key {
                        Key::Named(NamedKey::Enter) => {
                            let _ = pane.session.send_key(SpecialKey::Enter);
                        }
                        Key::Named(NamedKey::Tab) => {
                            let _ = pane.session.send_key(if shift {
                                SpecialKey::BackTab
                            } else {
                                SpecialKey::Tab
                            });
                        }
                        Key::Named(NamedKey::Backspace) => {
                            let _ = pane.session.send_key(SpecialKey::Backspace);
                        }
                        Key::Named(NamedKey::Escape) => {
                            let _ = pane.session.send_key(SpecialKey::Escape);
                        }
                        Key::Named(NamedKey::ArrowUp) => {
                            let _ = pane.session.send_key(SpecialKey::Up);
                        }
                        Key::Named(NamedKey::ArrowDown) => {
                            let _ = pane.session.send_key(SpecialKey::Down);
                        }
                        Key::Named(NamedKey::ArrowLeft) => {
                            let _ = pane.session.send_key(SpecialKey::Left);
                        }
                        Key::Named(NamedKey::ArrowRight) => {
                            let _ = pane.session.send_key(SpecialKey::Right);
                        }
                        Key::Named(NamedKey::Home) => {
                            let _ = pane.session.send_key(SpecialKey::Home);
                        }
                        Key::Named(NamedKey::End) => {
                            let _ = pane.session.send_key(SpecialKey::End);
                        }
                        Key::Named(NamedKey::Delete) => {
                            let _ = pane.session.send_key(SpecialKey::Delete);
                        }
                        Key::Named(NamedKey::PageUp) => {
                            let _ = pane.session.send_key(SpecialKey::PageUp);
                        }
                        Key::Named(NamedKey::PageDown) => {
                            let _ = pane.session.send_key(SpecialKey::PageDown);
                        }
                        Key::Named(NamedKey::Space) => {
                            let _ = pane.session.send_text(" ");
                        }
                        _ => {
                            if let Some(ref txt) = event.text {
                                if !txt.is_empty() {
                                    let _ = pane.session.send_text(txt.as_str());
                                }
                            }
                        }
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                if let Some((ref _msg, expiry)) = self.status_hint {
                    if Instant::now() >= expiry {
                        self.status_hint = None;
                    }
                }
                let theme = self.current_theme().clone();
                let overlays = UiOverlays {
                    search_active: self.search_active,
                    search_query: &self.search_query,
                    palette_active: self.palette_active,
                    palette_query: &self.palette_query,
                    status_hint: self.status_hint.as_ref().map(|(s, _)| s.as_str()),
                    cursor_shape: self.settings.cursor_shape,
                    cursor_blink_on: self.cursor_blink_on,
                };
                if let Some(ref mut r) = self.renderer {
                    match r.render(&self.workspace, &theme, &overlays) {
                        Ok(()) => {}
                        Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                            if let Some(ref win) = self.window {
                                let sz = win.inner_size();
                                r.resize(sz.width, sz.height, win.scale_factor() as f32);
                            }
                        }
                        Err(wgpu::SurfaceError::OutOfMemory) => event_loop.exit(),
                        Err(_) => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let mut need_redraw = self.workspace.any_dirty();
        if now.duration_since(self.last_blink) >= Duration::from_millis(530) {
            self.last_blink = now;
            self.cursor_blink_on = !self.cursor_blink_on;
            need_redraw = true;
        }
        if need_redraw {
            if let Some(ref win) = self.window {
                win.request_redraw();
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(now + Duration::from_millis(16)));
    }
}

fn load_window_icon() -> Option<Icon> {
    let candidates = [
        "assets/branding/icons/h-terminal-256.png",
        "../assets/branding/icons/h-terminal-256.png",
    ];
    for p in candidates {
        if let Ok(img) = image::open(p) {
            let rgba = img.to_rgba8();
            let (w, h) = rgba.dimensions();
            if let Ok(icon) = Icon::from_rgba(rgba.into_raw(), w, h) {
                return Some(icon);
            }
        }
    }
    None
}
