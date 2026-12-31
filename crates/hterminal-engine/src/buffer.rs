use crate::cell::TerminalCell;
use hterminal_core::TerminalColor;
use std::collections::VecDeque;
use unicode_width::UnicodeWidthChar;

#[derive(Debug, Clone)]
pub struct TerminalLine {
    pub cells: Vec<TerminalCell>,
    pub is_wrapped: bool,
    pub dirty: bool,
    pub revision: u64,
}

impl TerminalLine {
    pub fn new(cols: usize, fg: TerminalColor, bg: TerminalColor) -> Self {
        Self {
            cells: vec![TerminalCell::blank(fg, bg); cols],
            is_wrapped: false,
            dirty: true,
            revision: 1,
        }
    }

    #[inline]
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn len(&self) -> usize {
        self.cells.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// Clears `[start, end)` using BCE colors, cleaning orphaned wide-character halves.
    pub fn clear_range(&mut self, start: usize, end: usize, fg: TerminalColor, bg: TerminalColor) {
        let len = self.cells.len();
        let s = start.min(len);
        let e = end.min(len);
        if s >= e {
            return;
        }
        if s > 0 && self.cells[s].is_wide_continuation() {
            self.cells[s - 1] = TerminalCell::blank(fg, bg);
        }
        for cell in &mut self.cells[s..e] {
            *cell = TerminalCell::blank(fg, bg);
        }
        if e < len && self.cells[e].is_wide_continuation() {
            self.cells[e] = TerminalCell::blank(fg, bg);
        }
        if s == 0 && e == len {
            self.is_wrapped = false;
        }
        self.mark_dirty();
    }

    pub fn set_cell(
        &mut self,
        col: usize,
        cell: TerminalCell,
        fg: TerminalColor,
        bg: TerminalColor,
    ) {
        let len = self.cells.len();
        if col >= len {
            return;
        }
        // Clean orphaned partner if overwriting either half of a wide glyph.
        if self.cells[col].is_wide_continuation() && col > 0 {
            self.cells[col - 1] = TerminalCell::blank(fg, bg);
        } else if col + 1 < len && self.cells[col + 1].is_wide_continuation() {
            self.cells[col + 1] = TerminalCell::blank(fg, bg);
        }
        self.cells[col] = cell;
        self.mark_dirty();
    }

    pub fn insert_blank_cells(
        &mut self,
        col: usize,
        count: usize,
        fg: TerminalColor,
        bg: TerminalColor,
    ) {
        let len = self.cells.len();
        if col >= len || count == 0 {
            return;
        }
        if col > 0 && self.cells[col].is_wide_continuation() {
            self.cells[col - 1] = TerminalCell::blank(fg, bg);
            self.cells[col] = TerminalCell::blank(fg, bg);
        }
        let n = count.min(len - col);
        self.cells.splice(
            col..col,
            std::iter::repeat_n(TerminalCell::blank(fg, bg), n),
        );
        self.cells.truncate(len);
        if col + n < len && self.cells[col + n].is_wide_continuation() {
            self.cells[col + n] = TerminalCell::blank(fg, bg);
        }
        if let Some(last) = self.cells.last_mut() {
            if UnicodeWidthChar::width(last.ch) == Some(2) {
                *last = TerminalCell::blank(fg, bg);
            }
        }
        self.mark_dirty();
    }

    pub fn delete_cells(&mut self, col: usize, count: usize, fg: TerminalColor, bg: TerminalColor) {
        let len = self.cells.len();
        if col >= len || count == 0 {
            return;
        }
        if col > 0 && self.cells[col].is_wide_continuation() {
            self.cells[col - 1] = TerminalCell::blank(fg, bg);
        }
        let n = count.min(len - col);
        self.cells.drain(col..(col + n));
        self.cells.resize(len, TerminalCell::blank(fg, bg));
        if col < len && self.cells[col].is_wide_continuation() {
            self.cells[col] = TerminalCell::blank(fg, bg);
        }
        self.mark_dirty();
    }

    pub fn resize(&mut self, new_cols: usize, fg: TerminalColor, bg: TerminalColor) {
        if new_cols != self.cells.len() {
            self.cells.resize(new_cols, TerminalCell::blank(fg, bg));
            if let Some(last) = self.cells.last_mut() {
                if UnicodeWidthChar::width(last.ch) == Some(2) {
                    *last = TerminalCell::blank(fg, bg);
                }
            }
            self.mark_dirty();
        }
    }

    pub fn to_logical_text(&self, trim_trailing_spaces: bool) -> String {
        let mut out = String::with_capacity(self.cells.len());
        let mut end = self.cells.len();
        if trim_trailing_spaces {
            while end > 0 && self.cells[end - 1].is_empty() {
                end -= 1;
            }
        }
        for cell in &self.cells[..end] {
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
        out
    }

    /// Maps a char index inside `to_logical_text()` back to the owning terminal cell column.
    pub fn logical_char_index_to_cell_column(&self, char_idx: usize) -> usize {
        if char_idx == 0 {
            return 0;
        }
        let mut pos = 0usize;
        for (col, cell) in self.cells.iter().enumerate() {
            if cell.is_wide_continuation() {
                continue;
            }
            let len = 1 + cell.combining.chars().count();
            if char_idx < pos + len {
                return col;
            }
            pos += len;
        }
        self.cells.len().saturating_sub(1)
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
            if top == 0 && bottom == self.rows - 1 {
                let fresh = TerminalLine::new(self.cols, bce_fg, bce_bg);
                self.screen.rotate_left(1);
                let removed = std::mem::replace(&mut self.screen[bottom], fresh);
                if save_to_scrollback && self.scrollback_cap > 0 {
                    if self.scrollback.len() >= self.scrollback_cap {
                        self.scrollback.pop_front();
                    }
                    self.scrollback.push_back(removed);
                }
            } else {
                let _removed = self.screen.remove(top);
                self.screen
                    .insert(bottom, TerminalLine::new(self.cols, bce_fg, bce_bg));
            }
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
            if top == 0 && bottom == self.rows - 1 {
                self.screen.rotate_right(1);
                self.screen[0] = TerminalLine::new(self.cols, bce_fg, bce_bg);
            } else {
                self.screen.remove(bottom);
                self.screen
                    .insert(top, TerminalLine::new(self.cols, bce_fg, bce_bg));
            }
        }
    }

    pub fn clear_all(
        &mut self,
        clear_scrollback: bool,
        bce_fg: TerminalColor,
        bce_bg: TerminalColor,
    ) {
        for line in &mut self.screen {
            line.clear_range(0, self.cols, bce_fg, bce_bg);
        }
        if clear_scrollback {
            self.scrollback.clear();
        }
    }

    /// Resizes the buffer. When `reflow` is true (primary screen), soft-wrapped logical lines
    /// are unwrapped and re-wrapped to `new_cols` without losing content.
    pub fn resize(
        &mut self,
        new_cols: usize,
        new_rows: usize,
        bce_fg: TerminalColor,
        bce_bg: TerminalColor,
    ) {
        self.resize_with_mode(new_cols, new_rows, false, bce_fg, bce_bg);
    }

    pub fn resize_with_mode(
        &mut self,
        new_cols: usize,
        new_rows: usize,
        reflow: bool,
        bce_fg: TerminalColor,
        bce_bg: TerminalColor,
    ) {
        let _ = self.resize_with_cursor(new_cols, new_rows, reflow, bce_fg, bce_bg, 0, 0);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn resize_with_cursor(
        &mut self,
        new_cols: usize,
        new_rows: usize,
        reflow: bool,
        bce_fg: TerminalColor,
        bce_bg: TerminalColor,
        cursor_row: usize,
        cursor_col: usize,
    ) -> (usize, usize) {
        let new_cols = new_cols.max(1);
        let new_rows = new_rows.max(1);

        if reflow && new_cols != self.cols {
            let cursor_abs_row = self.scrollback.len() + cursor_row;
            let mut all_lines: Vec<TerminalLine> = self
                .scrollback
                .drain(..)
                .chain(self.screen.drain(..))
                .collect();

            // Trim trailing blank non-wrapped lines below the cursor so reflow stays crisp
            // while never discarding the line holding the active cursor.
            let mut trailing_blanks = 0usize;
            for (rev_i, line) in all_lines.iter().rev().enumerate() {
                let abs_idx = all_lines.len() - 1 - rev_i;
                if abs_idx > cursor_abs_row
                    && !line.is_wrapped
                    && line.cells.iter().all(TerminalCell::is_empty)
                {
                    trailing_blanks += 1;
                } else {
                    break;
                }
            }
            let keep_len = all_lines.len().saturating_sub(trailing_blanks);
            all_lines.truncate(keep_len);

            let mut reflowed: Vec<TerminalLine> = Vec::with_capacity(all_lines.len());
            let mut logical_cells: Vec<TerminalCell> = Vec::new();
            let mut cursor_in_logical: Option<usize> = None;
            let mut new_cursor_abs: Option<(usize, usize)> = None;

            for (abs_idx, line) in all_lines.into_iter().enumerate() {
                if abs_idx == cursor_abs_row {
                    cursor_in_logical = Some(logical_cells.len() + cursor_col);
                }
                let continued = line.is_wrapped;
                logical_cells.extend(line.cells);
                if !continued {
                    let min_len = cursor_in_logical.map(|c| c + 1).unwrap_or(0);
                    while logical_cells.len() > min_len
                        && logical_cells.last().is_some_and(TerminalCell::is_empty)
                    {
                        logical_cells.pop();
                    }
                    if let Some(mapped) = wrap_logical_cells(
                        &mut reflowed,
                        &logical_cells,
                        new_cols,
                        bce_fg,
                        bce_bg,
                        cursor_in_logical.take(),
                    ) {
                        new_cursor_abs = Some(mapped);
                    }
                    logical_cells.clear();
                }
            }
            if !logical_cells.is_empty() || cursor_in_logical.is_some() {
                let min_len = cursor_in_logical.map(|c| c + 1).unwrap_or(0);
                while logical_cells.len() > min_len
                    && logical_cells.last().is_some_and(TerminalCell::is_empty)
                {
                    logical_cells.pop();
                }
                if let Some(mapped) = wrap_logical_cells(
                    &mut reflowed,
                    &logical_cells,
                    new_cols,
                    bce_fg,
                    bce_bg,
                    cursor_in_logical.take(),
                ) {
                    new_cursor_abs = Some(mapped);
                }
            }

            // Ensure at least `new_rows` screen lines exist.
            if reflowed.len() < new_rows {
                let pad = new_rows - reflowed.len();
                for _ in 0..pad {
                    reflowed.push(TerminalLine::new(new_cols, bce_fg, bce_bg));
                }
            }

            let split_at = reflowed.len().saturating_sub(new_rows);
            let mut new_sb: VecDeque<TerminalLine> = reflowed.drain(..split_at).collect();
            while new_sb.len() > self.scrollback_cap {
                new_sb.pop_front();
            }
            self.scrollback = new_sb;
            self.screen = reflowed;
            self.cols = new_cols;
            self.rows = new_rows;
            if let Some((abs_r, new_c)) = new_cursor_abs {
                return (
                    abs_r.saturating_sub(split_at).min(new_rows - 1),
                    new_c.min(new_cols - 1),
                );
            }
            return (cursor_row.min(new_rows - 1), cursor_col.min(new_cols - 1));
        }

        if new_cols != self.cols {
            for line in &mut self.scrollback {
                line.resize(new_cols, bce_fg, bce_bg);
            }
            for line in &mut self.screen {
                line.resize(new_cols, bce_fg, bce_bg);
            }
            self.cols = new_cols;
        }
        let mut adjusted_cursor_row = cursor_row;
        if new_rows > self.rows {
            let add = new_rows - self.rows;
            for _ in 0..add {
                self.screen
                    .push(TerminalLine::new(new_cols, bce_fg, bce_bg));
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
            adjusted_cursor_row = adjusted_cursor_row.saturating_sub(drop);
        }
        self.rows = new_rows;
        (
            adjusted_cursor_row.min(new_rows - 1),
            cursor_col.min(new_cols - 1),
        )
    }

    pub fn dump_all_logical_text(&self) -> String {
        let mut out = String::new();
        let total = self.total_lines();
        for abs_row in 0..total {
            if let Some(line) = self.get_abs_line(abs_row) {
                let text = line.to_logical_text(!line.is_wrapped);
                out.push_str(&text);
                if !line.is_wrapped && abs_row + 1 < total {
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
        let needle_chars = needle.chars().count();
        let mut matches = Vec::new();
        for abs_row in 0..self.total_lines() {
            if let Some(line) = self.get_abs_line(abs_row) {
                let raw = line.to_logical_text(true);
                if raw.is_empty() {
                    continue;
                }
                let hay = if case_sensitive {
                    raw
                } else {
                    raw.to_lowercase()
                };
                let mut offset = 0usize;
                while let Some(pos) = hay[offset..].find(&needle) {
                    let byte_idx = offset + pos;
                    let start_char = hay[..byte_idx].chars().count();
                    let end_char = start_char + needle_chars.saturating_sub(1);
                    let col_start = line.logical_char_index_to_cell_column(start_char);
                    let col_end = line.logical_char_index_to_cell_column(end_char);
                    let width_end = line
                        .cells
                        .get(col_end + 1)
                        .is_some_and(TerminalCell::is_wide_continuation);
                    let col_len = (col_end + usize::from(width_end))
                        .saturating_sub(col_start)
                        .saturating_add(1);
                    matches.push(SearchMatch {
                        abs_row,
                        col_start,
                        col_len,
                    });
                    offset = byte_idx + needle.len().max(1);
                }
            }
        }
        matches
    }
}

fn wrap_logical_cells(
    out: &mut Vec<TerminalLine>,
    cells: &[TerminalCell],
    cols: usize,
    bce_fg: TerminalColor,
    bce_bg: TerminalColor,
    cursor_offset: Option<usize>,
) -> Option<(usize, usize)> {
    if cells.is_empty() {
        let row = out.len();
        out.push(TerminalLine::new(cols, bce_fg, bce_bg));
        return cursor_offset.map(|c| (row, c.min(cols - 1)));
    }
    let mut i = 0usize;
    let mut line = TerminalLine::new(cols, bce_fg, bce_bg);
    let mut col = 0usize;
    let mut mapped_cursor: Option<(usize, usize)> = None;

    while i < cells.len() {
        let cell = &cells[i];
        if cell.is_wide_continuation() {
            if cursor_offset == Some(i) && mapped_cursor.is_none() {
                mapped_cursor = Some((out.len(), col.saturating_sub(1)));
            }
            i += 1;
            continue;
        }
        let is_wide = i + 1 < cells.len() && cells[i + 1].is_wide_continuation();
        let w = if is_wide && cols >= 2 { 2 } else { 1 };
        if col + w > cols && col > 0 {
            line.is_wrapped = true;
            out.push(line);
            line = TerminalLine::new(cols, bce_fg, bce_bg);
            col = 0;
        }
        if cursor_offset == Some(i) && mapped_cursor.is_none() {
            mapped_cursor = Some((out.len(), col));
        }
        line.cells[col] = cell.clone();
        if w == 2 && col + 1 < cols {
            if cursor_offset == Some(i + 1) && mapped_cursor.is_none() {
                mapped_cursor = Some((out.len(), col));
            }
            line.cells[col + 1] = cells[i + 1].clone();
            i += 2;
        } else {
            i += 1;
        }
        col += w;
    }
    if mapped_cursor.is_none() {
        if let Some(off) = cursor_offset {
            let extra = off.saturating_sub(cells.len());
            mapped_cursor = Some((out.len(), (col + extra).min(cols - 1)));
        }
    }
    line.mark_dirty();
    out.push(line);
    mapped_cursor
}
