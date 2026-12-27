use crate::buffer::{TerminalBuffer, TerminalLine};
use crate::cell::{CellAttributes, TerminalCell};
use hterminal_arabic::is_combining_mark;
use hterminal_core::{SecurityGuard, TerminalColor};
use std::collections::HashMap;
use unicode_width::UnicodeWidthChar;

#[derive(Debug, Clone)]
struct SavedCursor {
    row: usize,
    col: usize,
    fg: TerminalColor,
    bg: TerminalColor,
    attrs: CellAttributes,
    wrap_pending: bool,
}

impl Default for SavedCursor {
    fn default() -> Self {
        Self {
            row: 0,
            col: 0,
            fg: TerminalColor::DEFAULT,
            bg: TerminalColor::DEFAULT,
            attrs: CellAttributes::NONE,
            wrap_pending: false,
        }
    }
}

pub struct TerminalState {
    pub main_buffer: TerminalBuffer,
    alt_buffer: Option<TerminalBuffer>,
    using_alt: bool,
    pub cursor_row: usize,
    pub cursor_col: usize,
    pub cursor_visible: bool,
    pub wrap_pending: bool,
    pub autowrap: bool,
    pub bracketed_paste_mode: bool,
    pub synchronized_output: bool,
    pub app_cursor_keys: bool,
    pub app_keypad: bool,
    pub current_fg: TerminalColor,
    pub current_bg: TerminalColor,
    pub current_attrs: CellAttributes,
    pub current_hyperlink_id: u32,
    pub scroll_top: usize,
    pub scroll_bottom: usize,
    pub title: String,
    pub current_working_dir: Option<String>,
    pub bell_count: u64,
    saved_cursor: SavedCursor,
    saved_alt_cursor: SavedCursor,
    hyperlinks: HashMap<u32, String>,
    hyperlink_rev: HashMap<String, u32>,
    next_hyperlink_id: u32,
    last_printed_char: Option<char>,
}

impl TerminalState {
    pub const MAX_HYPERLINKS: usize = 512;

    pub fn new(cols: usize, rows: usize, scrollback_cap: usize) -> Self {
        let cols = cols.max(1);
        let rows = rows.max(1);
        Self {
            main_buffer: TerminalBuffer::new(cols, rows, scrollback_cap),
            alt_buffer: None,
            using_alt: false,
            cursor_row: 0,
            cursor_col: 0,
            cursor_visible: true,
            wrap_pending: false,
            autowrap: true,
            bracketed_paste_mode: false,
            synchronized_output: false,
            app_cursor_keys: false,
            app_keypad: false,
            current_fg: TerminalColor::DEFAULT,
            current_bg: TerminalColor::DEFAULT,
            current_attrs: CellAttributes::NONE,
            current_hyperlink_id: 0,
            scroll_top: 0,
            scroll_bottom: rows - 1,
            title: "H-TerminalRust".to_string(),
            current_working_dir: None,
            bell_count: 0,
            saved_cursor: SavedCursor::default(),
            saved_alt_cursor: SavedCursor::default(),
            hyperlinks: HashMap::new(),
            hyperlink_rev: HashMap::new(),
            next_hyperlink_id: 1,
            last_printed_char: None,
        }
    }

    pub fn active_buffer(&self) -> &TerminalBuffer {
        if self.using_alt {
            self.alt_buffer.as_ref().unwrap_or(&self.main_buffer)
        } else {
            &self.main_buffer
        }
    }

    pub fn active_buffer_mut(&mut self) -> &mut TerminalBuffer {
        if self.using_alt {
            if let Some(ref mut alt) = self.alt_buffer {
                return alt;
            }
        }
        &mut self.main_buffer
    }

    pub fn cols(&self) -> usize {
        self.active_buffer().cols
    }

    pub fn rows(&self) -> usize {
        self.active_buffer().rows
    }

    pub fn is_alt_screen(&self) -> bool {
        self.using_alt
    }

    pub fn get_hyperlink(&self, id: u32) -> Option<&str> {
        self.hyperlinks.get(&id).map(String::as_str)
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        let cols = cols.max(1);
        let rows = rows.max(1);
        let (fg, bg) = (self.current_fg, self.current_bg);
        self.main_buffer.resize(cols, rows, fg, bg);
        if let Some(ref mut alt) = self.alt_buffer {
            alt.resize(cols, rows, fg, bg);
        }
        self.scroll_top = 0;
        self.scroll_bottom = rows - 1;
        self.cursor_row = self.cursor_row.min(rows - 1);
        self.cursor_col = self.cursor_col.min(cols - 1);
        self.wrap_pending = false;
    }

    pub fn full_reset(&mut self) {
        let cols = self.main_buffer.cols;
        let rows = self.main_buffer.rows;
        let sb = self.main_buffer.scrollback_cap;
        *self = Self::new(cols, rows, sb);
    }

    pub fn set_app_keypad(&mut self, enabled: bool) {
        self.app_keypad = enabled;
    }

    pub fn bell(&mut self) {
        self.bell_count = self.bell_count.saturating_add(1);
    }

    pub fn backspace(&mut self) {
        if self.wrap_pending {
            self.wrap_pending = false;
        }
        if self.cursor_col > 0 {
            self.cursor_col -= 1;
        }
    }

    pub fn carriage_return(&mut self) {
        self.cursor_col = 0;
        self.wrap_pending = false;
    }

    pub fn tab(&mut self) {
        self.wrap_pending = false;
        let cols = self.cols();
        let next = ((self.cursor_col / 8) + 1) * 8;
        self.cursor_col = next.min(cols.saturating_sub(1));
    }

    pub fn line_feed(&mut self) {
        self.index();
    }

    pub fn index(&mut self) {
        self.wrap_pending = false;
        if self.cursor_row == self.scroll_bottom {
            let (top, bottom) = (self.scroll_top, self.scroll_bottom);
            let save = !self.using_alt;
            let (fg, bg) = (self.current_fg, self.current_bg);
            self.active_buffer_mut()
                .scroll_up(top, bottom, 1, save, fg, bg);
        } else if self.cursor_row + 1 < self.rows() {
            self.cursor_row += 1;
        }
    }

    pub fn reverse_index(&mut self) {
        self.wrap_pending = false;
        if self.cursor_row == self.scroll_top {
            let (top, bottom) = (self.scroll_top, self.scroll_bottom);
            let (fg, bg) = (self.current_fg, self.current_bg);
            self.active_buffer_mut()
                .scroll_down(top, bottom, 1, fg, bg);
        } else if self.cursor_row > 0 {
            self.cursor_row -= 1;
        }
    }

    pub fn save_cursor(&mut self) {
        let saved = SavedCursor {
            row: self.cursor_row,
            col: self.cursor_col,
            fg: self.current_fg,
            bg: self.current_bg,
            attrs: self.current_attrs,
            wrap_pending: self.wrap_pending,
        };
        if self.using_alt {
            self.saved_alt_cursor = saved;
        } else {
            self.saved_cursor = saved;
        }
    }

    pub fn restore_cursor(&mut self) {
        let saved = if self.using_alt {
            self.saved_alt_cursor.clone()
        } else {
            self.saved_cursor.clone()
        };
        self.cursor_row = saved.row.min(self.rows().saturating_sub(1));
        self.cursor_col = saved.col.min(self.cols().saturating_sub(1));
        self.current_fg = saved.fg;
        self.current_bg = saved.bg;
        self.current_attrs = saved.attrs;
        self.wrap_pending = saved.wrap_pending;
    }

    pub fn put_char(&mut self, ch: char) {
        if is_combining_mark(ch) {
            let row = self.cursor_row;
            let col = if self.wrap_pending {
                self.cursor_col
            } else {
                self.cursor_col.saturating_sub(1)
            };
            let buf = self.active_buffer_mut();
            if let Some(line) = buf.screen.get_mut(row) {
                let mut target_col = col.min(line.cells.len().saturating_sub(1));
                if line.cells[target_col].is_wide_continuation() && target_col > 0 {
                    target_col -= 1;
                }
                line.cells[target_col].push_combining(ch);
                line.dirty = true;
            }
            return;
        }

        let width = UnicodeWidthChar::width(ch).unwrap_or(1);
        if width == 0 {
            return;
        }

        let cols = self.cols();
        if self.wrap_pending {
            self.wrap_pending = false;
            let cur_row = self.cursor_row;
            if let Some(line) = self.active_buffer_mut().screen.get_mut(cur_row) {
                line.is_wrapped = true;
            }
            self.cursor_col = 0;
            self.index();
        }

        if width == 2 && self.cursor_col + 1 >= cols && cols >= 2 {
            // Pad trailing column with BCE blank before wrapping wide char to next row.
            let (row, col, fg, bg) = (self.cursor_row, self.cursor_col, self.current_fg, self.current_bg);
            if let Some(line) = self.active_buffer_mut().screen.get_mut(row) {
                line.cells[col] = TerminalCell::blank(fg, bg);
                line.is_wrapped = true;
                line.dirty = true;
            }
            self.cursor_col = 0;
            self.index();
        }

        let (row, col) = (self.cursor_row, self.cursor_col.min(cols - 1));
        let fg = self.current_fg;
        let bg = self.current_bg;
        let attrs = self.current_attrs;
        let hyperlink_id = self.current_hyperlink_id;

        let buf = self.active_buffer_mut();
        if let Some(line) = buf.screen.get_mut(row) {
            line.cells[col] = TerminalCell {
                ch,
                combining: String::new(),
                fg,
                bg,
                attrs,
                hyperlink_id,
            };
            if width == 2 && col + 1 < cols {
                line.cells[col + 1] = TerminalCell::wide_continuation(fg, bg);
            }
            line.dirty = true;
        }
        self.last_printed_char = Some(ch);

        let advance = width.min(cols);
        if self.cursor_col + advance >= cols {
            if self.autowrap {
                self.cursor_col = cols - 1;
                self.wrap_pending = true;
            } else {
                self.cursor_col = cols - 1;
            }
        } else {
            self.cursor_col += advance;
        }
    }

    pub fn handle_osc(&mut self, payload: &str) {
        let Some((code_str, rest)) = payload.split_once(';') else {
            return;
        };
        match code_str {
            "0" | "2" => {
                let sanitized: String = rest
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(256)
                    .collect();
                if !sanitized.is_empty() {
                    self.title = sanitized;
                }
            }
            "7" => {
                // file://host/path
                if let Some(path) = rest.strip_prefix("file://") {
                    if let Some(slash) = path.find('/') {
                        let dir = &path[slash..];
                        if SecurityGuard::is_valid_working_dir(dir) {
                            self.current_working_dir = Some(dir.to_string());
                        }
                    }
                }
            }
            "8" => {
                // OSC 8 ; params ; uri
                if let Some((_params, uri)) = rest.split_once(';') {
                    if uri.is_empty() {
                        self.current_hyperlink_id = 0;
                    } else if SecurityGuard::is_safe_http_url(uri) {
                        if let Some(&existing) = self.hyperlink_rev.get(uri) {
                            self.current_hyperlink_id = existing;
                        } else {
                            if self.hyperlinks.len() >= Self::MAX_HYPERLINKS {
                                self.hyperlinks.clear();
                                self.hyperlink_rev.clear();
                            }
                            let id = self.next_hyperlink_id;
                            self.next_hyperlink_id = self.next_hyperlink_id.wrapping_add(1).max(1);
                            self.hyperlinks.insert(id, uri.to_string());
                            self.hyperlink_rev.insert(uri.to_string(), id);
                            self.current_hyperlink_id = id;
                        }
                    } else {
                        // Reject unsafe schemes like javascript:, file:, data:, etc.
                        self.current_hyperlink_id = 0;
                    }
                }
            }
            "9" => {
                if let Some(dir) = rest.strip_prefix("9;") {
                    if SecurityGuard::is_valid_working_dir(dir) {
                        self.current_working_dir = Some(dir.to_string());
                    }
                }
            }
            _ => {}
        }
    }

    pub fn handle_csi(
        &mut self,
        final_char: char,
        private: Option<u8>,
        params: &[Vec<u32>],
        responses: &mut Vec<Vec<u8>>,
    ) {
        let p = |idx: usize, default: u32| -> u32 {
            params
                .get(idx)
                .and_then(|v| v.first().copied())
                .filter(|&v| v > 0)
                .unwrap_or(default)
        };
        let p_raw = |idx: usize| -> u32 {
            params
                .get(idx)
                .and_then(|v| v.first().copied())
                .unwrap_or(0)
        };

        if private == Some(b'?') {
            match final_char {
                'h' => self.set_dec_private_mode(params, true),
                'l' => self.set_dec_private_mode(params, false),
                _ => {}
            }
            return;
        }

        match final_char {
            'A' => {
                let n = p(0, 1) as usize;
                self.cursor_row = self.cursor_row.saturating_sub(n);
                self.wrap_pending = false;
            }
            'B' => {
                let n = p(0, 1) as usize;
                self.cursor_row = (self.cursor_row + n).min(self.rows().saturating_sub(1));
                self.wrap_pending = false;
            }
            'C' => {
                let n = p(0, 1) as usize;
                self.cursor_col = (self.cursor_col + n).min(self.cols().saturating_sub(1));
                self.wrap_pending = false;
            }
            'D' => {
                let n = p(0, 1) as usize;
                self.cursor_col = self.cursor_col.saturating_sub(n);
                self.wrap_pending = false;
            }
            'E' => {
                let n = p(0, 1) as usize;
                self.cursor_row = (self.cursor_row + n).min(self.rows().saturating_sub(1));
                self.cursor_col = 0;
                self.wrap_pending = false;
            }
            'F' => {
                let n = p(0, 1) as usize;
                self.cursor_row = self.cursor_row.saturating_sub(n);
                self.cursor_col = 0;
                self.wrap_pending = false;
            }
            'G' | '`' => {
                let col = p(0, 1).saturating_sub(1) as usize;
                self.cursor_col = col.min(self.cols().saturating_sub(1));
                self.wrap_pending = false;
            }
            'H' | 'f' => {
                let row = p(0, 1).saturating_sub(1) as usize;
                let col = p(1, 1).saturating_sub(1) as usize;
                self.cursor_row = row.min(self.rows().saturating_sub(1));
                self.cursor_col = col.min(self.cols().saturating_sub(1));
                self.wrap_pending = false;
            }
            'I' => {
                let n = p(0, 1);
                for _ in 0..n {
                    self.tab();
                }
            }
            'Z' => {
                let n = p(0, 1) as usize;
                for _ in 0..n {
                    if self.cursor_col == 0 {
                        break;
                    }
                    self.cursor_col = ((self.cursor_col - 1) / 8) * 8;
                }
                self.wrap_pending = false;
            }
            'd' => {
                let row = p(0, 1).saturating_sub(1) as usize;
                self.cursor_row = row.min(self.rows().saturating_sub(1));
                self.wrap_pending = false;
            }
            'J' => {
                let mode = p_raw(0);
                let (row, col, cols, rows) = (self.cursor_row, self.cursor_col, self.cols(), self.rows());
                let (fg, bg) = (self.current_fg, self.current_bg);
                let buf = self.active_buffer_mut();
                match mode {
                    0 => {
                        if let Some(line) = buf.screen.get_mut(row) {
                            line.clear_range(col, cols, fg, bg);
                        }
                        for r in (row + 1)..rows {
                            buf.screen[r].clear_range(0, cols, fg, bg);
                        }
                    }
                    1 => {
                        for r in 0..row {
                            buf.screen[r].clear_range(0, cols, fg, bg);
                        }
                        if let Some(line) = buf.screen.get_mut(row) {
                            line.clear_range(0, (col + 1).min(cols), fg, bg);
                        }
                    }
                    2 => buf.clear_all(false, fg, bg),
                    3 => buf.clear_all(true, fg, bg),
                    _ => {}
                }
            }
            'K' => {
                let mode = p_raw(0);
                let (row, col, cols) = (self.cursor_row, self.cursor_col, self.cols());
                let (fg, bg) = (self.current_fg, self.current_bg);
                if let Some(line) = self.active_buffer_mut().screen.get_mut(row) {
                    match mode {
                        0 => line.clear_range(col, cols, fg, bg),
                        1 => line.clear_range(0, (col + 1).min(cols), fg, bg),
                        2 => line.clear_range(0, cols, fg, bg),
                        _ => {}
                    }
                }
            }
            '@' => {
                let n = p(0, 1) as usize;
                let (row, col, fg, bg) = (self.cursor_row, self.cursor_col, self.current_fg, self.current_bg);
                if let Some(line) = self.active_buffer_mut().screen.get_mut(row) {
                    line.insert_blank_cells(col, n, fg, bg);
                }
            }
            'P' => {
                let n = p(0, 1) as usize;
                let (row, col, fg, bg) = (self.cursor_row, self.cursor_col, self.current_fg, self.current_bg);
                if let Some(line) = self.active_buffer_mut().screen.get_mut(row) {
                    line.delete_cells(col, n, fg, bg);
                }
            }
            'X' => {
                let n = p(0, 1) as usize;
                let (row, col, cols, fg, bg) =
                    (self.cursor_row, self.cursor_col, self.cols(), self.current_fg, self.current_bg);
                if let Some(line) = self.active_buffer_mut().screen.get_mut(row) {
                    line.clear_range(col, (col + n).min(cols), fg, bg);
                }
            }
            'L' => {
                let n = p(0, 1) as usize;
                if self.cursor_row >= self.scroll_top && self.cursor_row <= self.scroll_bottom {
                    let (top, bottom, fg, bg) =
                        (self.cursor_row, self.scroll_bottom, self.current_fg, self.current_bg);
                    self.active_buffer_mut()
                        .scroll_down(top, bottom, n, fg, bg);
                }
            }
            'M' => {
                let n = p(0, 1) as usize;
                if self.cursor_row >= self.scroll_top && self.cursor_row <= self.scroll_bottom {
                    let (top, bottom, fg, bg) =
                        (self.cursor_row, self.scroll_bottom, self.current_fg, self.current_bg);
                    self.active_buffer_mut()
                        .scroll_up(top, bottom, n, false, fg, bg);
                }
            }
            'S' => {
                let n = p(0, 1) as usize;
                let (top, bottom, fg, bg) =
                    (self.scroll_top, self.scroll_bottom, self.current_fg, self.current_bg);
                let save = !self.using_alt;
                self.active_buffer_mut()
                    .scroll_up(top, bottom, n, save, fg, bg);
            }
            'T' => {
                let n = p(0, 1) as usize;
                let (top, bottom, fg, bg) =
                    (self.scroll_top, self.scroll_bottom, self.current_fg, self.current_bg);
                self.active_buffer_mut()
                    .scroll_down(top, bottom, n, fg, bg);
            }
            'b' => {
                let n = (p(0, 1) as usize).min(self.cols() * 2);
                if let Some(ch) = self.last_printed_char {
                    for _ in 0..n {
                        self.put_char(ch);
                    }
                }
            }
            'm' => self.handle_sgr(params),
            'r' => {
                let rows = self.rows();
                let top = p(0, 1).saturating_sub(1) as usize;
                let bottom = p(1, rows as u32).saturating_sub(1) as usize;
                if top < bottom && bottom < rows {
                    self.scroll_top = top;
                    self.scroll_bottom = bottom;
                } else {
                    self.scroll_top = 0;
                    self.scroll_bottom = rows.saturating_sub(1);
                }
                self.cursor_row = 0;
                self.cursor_col = 0;
                self.wrap_pending = false;
            }
            's' => self.save_cursor(),
            'u' => self.restore_cursor(),
            'n' => {
                match p_raw(0) {
                    5 => responses.push(b"\x1b[0n".to_vec()),
                    6 => responses.push(
                        format!("\x1b[{};{}R", self.cursor_row + 1, self.cursor_col + 1)
                            .into_bytes(),
                    ),
                    _ => {}
                }
            }
            'c' => {
                if private == Some(b'>') {
                    responses.push(b"\x1b[>0;300;0c".to_vec());
                } else {
                    responses.push(b"\x1b[?62;22c".to_vec());
                }
            }
            _ => {}
        }
    }

    fn set_dec_private_mode(&mut self, params: &[Vec<u32>], enable: bool) {
        for group in params {
            let mode = group.first().copied().unwrap_or(0);
            match mode {
                7 => self.autowrap = enable,
                1 => self.app_cursor_keys = enable,
                25 => self.cursor_visible = enable,
                47 | 1047 | 1049 => {
                    if enable && !self.using_alt {
                        if mode == 1049 {
                            self.save_cursor();
                        }
                        let cols = self.main_buffer.cols;
                        let rows = self.main_buffer.rows;
                        self.alt_buffer = Some(TerminalBuffer::new(cols, rows, 0));
                        self.using_alt = true;
                        self.cursor_row = 0;
                        self.cursor_col = 0;
                        self.wrap_pending = false;
                    } else if !enable && self.using_alt {
                        self.using_alt = false;
                        self.alt_buffer = None;
                        if mode == 1049 {
                            self.restore_cursor();
                        }
                        self.wrap_pending = false;
                    }
                }
                2004 => self.bracketed_paste_mode = enable,
                2026 => self.synchronized_output = enable,
                _ => {}
            }
        }
    }

    fn handle_sgr(&mut self, params: &[Vec<u32>]) {
        if params.is_empty() {
            self.reset_sgr();
            return;
        }
        let mut i = 0usize;
        while i < params.len() {
            let group = &params[i];
            let code = group.first().copied().unwrap_or(0);
            match code {
                0 => self.reset_sgr(),
                1 => self.current_attrs.insert(CellAttributes::BOLD),
                2 => self.current_attrs.insert(CellAttributes::DIM),
                3 => self.current_attrs.insert(CellAttributes::ITALIC),
                4 => self.current_attrs.insert(CellAttributes::UNDERLINE),
                5 | 6 => self.current_attrs.insert(CellAttributes::BLINK),
                7 => self.current_attrs.insert(CellAttributes::INVERSE),
                8 => self.current_attrs.insert(CellAttributes::HIDDEN),
                9 => self.current_attrs.insert(CellAttributes::STRIKETHROUGH),
                22 => {
                    self.current_attrs.remove(CellAttributes::BOLD);
                    self.current_attrs.remove(CellAttributes::DIM);
                }
                23 => self.current_attrs.remove(CellAttributes::ITALIC),
                24 => self.current_attrs.remove(CellAttributes::UNDERLINE),
                25 => self.current_attrs.remove(CellAttributes::BLINK),
                27 => self.current_attrs.remove(CellAttributes::INVERSE),
                28 => self.current_attrs.remove(CellAttributes::HIDDEN),
                29 => self.current_attrs.remove(CellAttributes::STRIKETHROUGH),
                30..=37 => self.current_fg = TerminalColor::from_indexed16((code - 30) as u8),
                39 => self.current_fg = TerminalColor::DEFAULT,
                40..=47 => self.current_bg = TerminalColor::from_indexed16((code - 40) as u8),
                49 => self.current_bg = TerminalColor::DEFAULT,
                90..=97 => self.current_fg = TerminalColor::from_indexed16((code - 90 + 8) as u8),
                100..=107 => self.current_bg = TerminalColor::from_indexed16((code - 100 + 8) as u8),
                38 | 48 => {
                    let is_fg = code == 38;
                    let color = if group.len() >= 3 && group[1] == 5 {
                        Some(TerminalColor::from_indexed256(group[2] as u8))
                    } else if group.len() >= 5 && group[1] == 2 {
                        Some(TerminalColor::from_rgb(
                            group[2] as u8,
                            group[3] as u8,
                            group[4] as u8,
                        ))
                    } else if group.len() >= 6 && group[1] == 2 {
                        // Colon form with colorspace id: 38:2::R:G:B
                        Some(TerminalColor::from_rgb(
                            group[3] as u8,
                            group[4] as u8,
                            group[5] as u8,
                        ))
                    } else {
                        let next1 = params.get(i + 1).and_then(|v| v.first().copied());
                        if next1 == Some(5) {
                            if let Some(idx) = params.get(i + 2).and_then(|v| v.first().copied()) {
                                i += 2;
                                Some(TerminalColor::from_indexed256(idx as u8))
                            } else {
                                None
                            }
                        } else if next1 == Some(2) {
                            if let (Some(r), Some(g), Some(b)) = (
                                params.get(i + 2).and_then(|v| v.first().copied()),
                                params.get(i + 3).and_then(|v| v.first().copied()),
                                params.get(i + 4).and_then(|v| v.first().copied()),
                            ) {
                                i += 4;
                                Some(TerminalColor::from_rgb(r as u8, g as u8, b as u8))
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    };
                    if let Some(c) = color {
                        if is_fg {
                            self.current_fg = c;
                        } else {
                            self.current_bg = c;
                        }
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }

    fn reset_sgr(&mut self) {
        self.current_fg = TerminalColor::DEFAULT;
        self.current_bg = TerminalColor::DEFAULT;
        self.current_attrs = CellAttributes::NONE;
    }

    /// Returns visible screen lines plus scrollback slice based on `scroll_offset` (0 = bottom).
    pub fn visible_lines(&self, scroll_offset: usize) -> Vec<&TerminalLine> {
        let buf = self.active_buffer();
        let total = buf.total_lines();
        let rows = buf.rows;
        let max_offset = total.saturating_sub(rows);
        let offset = scroll_offset.min(max_offset);
        let start = total.saturating_sub(rows + offset);
        let mut out = Vec::with_capacity(rows);
        for i in 0..rows {
            if let Some(line) = buf.get_abs_line(start + i) {
                out.push(line);
            }
        }
        out
    }
}
