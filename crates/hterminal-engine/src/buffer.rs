use crate::cell::TerminalCell;
use hterminal_core::TerminalColor;
use std::collections::VecDeque;

#[derive(Debug, Clone)]
pub struct TerminalLine {
    pub cells: Vec<TerminalCell>,
    pub is_wrapped: bool,
    pub dirty: bool,
}

impl TerminalLine {
    pub fn new(cols: usize, fg: TerminalColor, bg: TerminalColor) -> Self {
        Self {
            cells: vec![TerminalCell::blank(fg, bg); cols],
            is_wrapped: false,
            dirty: true,
        }
    }

    pub fn len(&self) -> usize {
        self.cells.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// Clears `[start, end)` using BCE colors. Resets `is_wrapped` when clearing through the end of the line or full line.
    pub fn clear_range(&mut self, start: usize, end: usize, fg: TerminalColor, bg: TerminalColor) {
        let len = self.cells.len();
        let s = start.min(len);
        let e = end.min(len);
        if s >= e {
            return;
        }
        for cell in &mut self.cells[s..e] {
            *cell = TerminalCell::blank(fg, bg);
        }
        if s == 0 && e == len {
            self.is_wrapped = false;
        }
        self.dirty = true;
    }

    pub fn insert_blank_cells(&mut self, col: usize, count: usize, fg: TerminalColor, bg: TerminalColor) {
        let len = self.cells.len();
        if col >= len || count == 0 {
            return;
        }
        let n = count.min(len - col);
        self.cells.splice(col..col, std::iter::repeat_n(TerminalCell::blank(fg, bg), n));
        self.cells.truncate(len);
        self.dirty = true;
    }

    pub fn delete_cells(&mut self, col: usize, count: usize, fg: TerminalColor, bg: TerminalColor) {
        let len = self.cells.len();
        if col >= len || count == 0 {
            return;
        }
        let n = count.min(len - col);
        self.cells.drain(col..(col + n));
        self.cells.resize(len, TerminalCell::blank(fg, bg));
        self.dirty = true;
    }

    pub fn resize(&mut self, new_cols: usize, fg: TerminalColor, bg: TerminalColor) {
        if new_cols != self.cells.len() {
            self.cells.resize(new_cols, TerminalCell::blank(fg, bg));
            self.dirty = true;
        }
    }

    pub fn to_logical_text(&self, trim_trailing_spaces: bool) -> String {
        let mut out = String::with_capacity(self.cells.len());
        for cell in &self.cells {
            if cell.is_wide_continuation() {
                continue;
            }
            if cell.ch == '\0' {
                out.push(' ');
            } else {
                out.push(cell.ch);
            }
            if !cell.combining.is_empty() {
                out.push_str(&cell.combining);
            }
        }
        if trim_trailing_spaces {
            out.trim_end_matches(' ').to_string()
        } else {
            out
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchMatch {
    pub abs_row: usize,
    pub col_start: usize,
    pub col_len: usize,
}

#[derive(Debug, Clone)]
pub struct TerminalBuffer {
    pub cols: usize,
    pub rows: usize,
    pub scrollback_cap: usize,
    pub scrollback: VecDeque<TerminalLine>,
    pub screen: Vec<TerminalLine>,
}

impl TerminalBuffer {
    pub fn new(cols: usize, rows: usize, scrollback_cap: usize) -> Self {
        let cols = cols.max(1);
        let rows = rows.max(1);
        let screen = (0..rows)
            .map(|_| TerminalLine::new(cols, TerminalColor::DEFAULT, TerminalColor::DEFAULT))
            .collect();
        Self {
            cols,
            rows,
            scrollback_cap,
            scrollback: VecDeque::with_capacity(scrollback_cap.min(2048)),
            screen,
        }
    }

    pub fn total_lines(&self) -> usize {
        self.scrollback.len() + self.screen.len()
    }

    pub fn get_abs_line(&self, abs_row: usize) -> Option<&TerminalLine> {
        let sb_len = self.scrollback.len();
        if abs_row < sb_len {
            self.scrollback.get(abs_row)
        } else {
            self.screen.get(abs_row - sb_len)
        }
    }

    pub fn scroll_up(
        &mut self,
        top: usize,
        bottom: usize,
        count: usize,
        save_to_scrollback: bool,
        bce_fg: TerminalColor,
        bce_bg: TerminalColor,
    ) {
        if self.rows == 0 || top > bottom || bottom >= self.rows || count == 0 {
            return;
        }
        let region_len = bottom - top + 1;
        let n = count.min(region_len);
        for _ in 0..n {
            let removed = self.screen.remove(top);
            if save_to_scrollback && top == 0 && bottom == self.rows - 1 && self.scrollback_cap > 0 {
                if self.scrollback.len() >= self.scrollback_cap {
                    self.scrollback.pop_front();
                }
                self.scrollback.push_back(removed);
            }
            self.screen
                .insert(bottom, TerminalLine::new(self.cols, bce_fg, bce_bg));
        }
    }

    pub fn scroll_down(
        &mut self,
        top: usize,
        bottom: usize,
        count: usize,
        bce_fg: TerminalColor,
        bce_bg: TerminalColor,
    ) {
        if self.rows == 0 || top > bottom || bottom >= self.rows || count == 0 {
            return;
        }
        let region_len = bottom - top + 1;
        let n = count.min(region_len);
        for _ in 0..n {
            self.screen.remove(bottom);
            self.screen
                .insert(top, TerminalLine::new(self.cols, bce_fg, bce_bg));
        }
    }

    pub fn clear_all(&mut self, clear_scrollback: bool, bce_fg: TerminalColor, bce_bg: TerminalColor) {
        for line in &mut self.screen {
            line.clear_range(0, self.cols, bce_fg, bce_bg);
        }
        if clear_scrollback {
            self.scrollback.clear();
        }
    }

    pub fn resize(&mut self, new_cols: usize, new_rows: usize, bce_fg: TerminalColor, bce_bg: TerminalColor) {
        let new_cols = new_cols.max(1);
        let new_rows = new_rows.max(1);
        if new_cols != self.cols {
            for line in &mut self.scrollback {
                line.resize(new_cols, bce_fg, bce_bg);
            }
            for line in &mut self.screen {
                line.resize(new_cols, bce_fg, bce_bg);
            }
            self.cols = new_cols;
        }
        if new_rows > self.rows {
            let add = new_rows - self.rows;
            for _ in 0..add {
                self.screen.push(TerminalLine::new(new_cols, bce_fg, bce_bg));
            }
        } else if new_rows < self.rows {
            let drop = self.rows - new_rows;
            for _ in 0..drop {
                let top = self.screen.remove(0);
                if self.scrollback_cap > 0 {
                    if self.scrollback.len() >= self.scrollback_cap {
                        self.scrollback.pop_front();
                    }
                    self.scrollback.push_back(top);
                }
            }
        }
        self.rows = new_rows;
    }

    pub fn dump_all_logical_text(&self) -> String {
        let mut out = String::new();
        for abs_row in 0..self.total_lines() {
            if let Some(line) = self.get_abs_line(abs_row) {
                let text = line.to_logical_text(!line.is_wrapped);
                out.push_str(&text);
                if !line.is_wrapped && abs_row + 1 < self.total_lines() {
                    out.push('\n');
                }
            }
        }
        out.trim_end_matches('\n').to_string()
    }

    pub fn search(&self, query: &str, case_sensitive: bool) -> Vec<SearchMatch> {
        if query.is_empty() {
            return Vec::new();
        }
        let needle = if case_sensitive {
            query.to_string()
        } else {
            query.to_lowercase()
        };
        let mut matches = Vec::new();
        let needle_chars = needle.chars().count();
        for abs_row in 0..self.total_lines() {
            if let Some(line) = self.get_abs_line(abs_row) {
                let raw = line.to_logical_text(true);
                let hay = if case_sensitive {
                    raw
                } else {
                    raw.to_lowercase()
                };
                let mut offset = 0usize;
                while let Some(pos) = hay[offset..].find(&needle) {
                    let byte_idx = offset + pos;
                    let col_start = hay[..byte_idx].chars().count();
                    matches.push(SearchMatch {
                        abs_row,
                        col_start,
                        col_len: needle_chars,
                    });
                    offset = byte_idx + needle.len().max(1);
                }
            }
        }
        matches
    }
}
