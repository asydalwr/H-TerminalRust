use crate::unicode::{
    contains_arabic, contains_rtl_or_bidi_trigger, grapheme_cluster_spans, mirror_bracket,
};
use unicode_bidi::{BidiInfo, Level};

/// A contiguous directional run in visual display order referencing original logical chars.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisualRun {
    pub logical_start: usize,
    pub logical_len: usize,
    pub is_rtl: bool,
    pub contains_arabic: bool,
    pub logical_slice: String,
    pub visual_text: String,
}

/// A single visual line mapping between display positions and original logical indices.
#[derive(Debug, Clone)]
pub struct VisualLineLayout {
    pub visual_text: String,
    pub visual_runs: Vec<VisualRun>,
    /// Maps each visual char index to its logical char index in the source line.
    pub visual_to_logical: Vec<usize>,
    /// Maps each logical char index to its visual char index in `visual_text`.
    pub logical_to_visual: Vec<usize>,
    /// True if the resolved base paragraph direction is RTL.
    pub is_rtl_base: bool,
}

impl VisualLineLayout {
    /// Detects the strong base paragraph direction (first strong character per UAX #9 P2/P3).
    pub fn detect_paragraph_direction(logical: &str) -> bool {
        if !contains_rtl_or_bidi_trigger(logical) {
            return false;
        }
        let info = BidiInfo::new(logical, None);
        info.paragraphs
            .first()
            .map(|p| p.level.is_rtl())
            .unwrap_or(false)
    }

    /// Computes UAX #9 BiDi visual reordering for a logical line without mutating logical order.
    pub fn from_logical(logical: &str, force_base_rtl: Option<bool>) -> Self {
        let logical_chars: Vec<char> = logical.chars().collect();
        if logical_chars.is_empty() {
            return Self {
                visual_text: String::new(),
                visual_runs: Vec::new(),
                visual_to_logical: Vec::new(),
                logical_to_visual: Vec::new(),
                is_rtl_base: force_base_rtl.unwrap_or(false),
            };
        }

        if force_base_rtl.is_none() && !contains_rtl_or_bidi_trigger(logical) {
            let map: Vec<usize> = (0..logical_chars.len()).collect();
            return Self {
                visual_text: logical.to_string(),
                visual_runs: vec![VisualRun {
                    logical_start: 0,
                    logical_len: logical_chars.len(),
                    is_rtl: false,
                    contains_arabic: false,
                    logical_slice: logical.to_string(),
                    visual_text: logical.to_string(),
                }],
                visual_to_logical: map.clone(),
                logical_to_visual: map,
                is_rtl_base: false,
            };
        }

        let default_level = force_base_rtl.map(|rtl| if rtl { Level::rtl() } else { Level::ltr() });
        let bidi_info = BidiInfo::new(logical, default_level);
        let para = &bidi_info.paragraphs[0];
        let is_rtl_base = para.level.is_rtl();
        let line_range = para.range.clone();
        let (levels, runs) = bidi_info.visual_runs(para, line_range);

        // Precompute byte-offset -> logical char index table.
        let mut byte_to_char = vec![0usize; logical.len() + 1];
        for (ci, (bi, ch)) in logical.char_indices().enumerate() {
            byte_to_char[bi..bi + ch.len_utf8()].fill(ci);
        }
        byte_to_char[logical.len()] = logical_chars.len();

        let mut visual_text = String::with_capacity(logical.len());
        let mut visual_to_logical = Vec::with_capacity(logical_chars.len());
        let mut visual_runs = Vec::with_capacity(runs.len());

        for run in runs {
            let run_start = run.start;
            let run_end = run.end;
            let is_rtl = levels[run_start].is_rtl();
            let slice = &logical[run_start..run_end];
            let start_char = byte_to_char[run_start];
            let end_char = byte_to_char[run_end];
            let mut run_visual = String::with_capacity(slice.len());

            if is_rtl {
                // Reverse by grapheme cluster so base letters + combining diacritics / emoji ZWJ stay intact.
                let clusters = grapheme_cluster_spans(slice);
                for span in clusters.into_iter().rev() {
                    let g = &slice[span.byte_start..span.byte_start + span.byte_len];
                    for (off, ch) in g.chars().enumerate() {
                        let mirrored = mirror_bracket(ch);
                        visual_text.push(mirrored);
                        run_visual.push(mirrored);
                        visual_to_logical.push(start_char + span.char_start + off);
                    }
                }
            } else {
                for (off, ch) in slice.chars().enumerate() {
                    visual_text.push(ch);
                    run_visual.push(ch);
                    visual_to_logical.push(start_char + off);
                }
            }

            visual_runs.push(VisualRun {
                logical_start: start_char,
                logical_len: end_char.saturating_sub(start_char),
                is_rtl,
                contains_arabic: contains_arabic(slice),
                logical_slice: slice.to_string(),
                visual_text: run_visual,
            });
        }

        let mut logical_to_visual = vec![0usize; logical_chars.len()];
        for (vi, &li) in visual_to_logical.iter().enumerate() {
            if let Some(slot) = logical_to_visual.get_mut(li) {
                *slot = vi;
            }
        }

        Self {
            visual_text,
            visual_runs,
            visual_to_logical,
            logical_to_visual,
            is_rtl_base,
        }
    }

    /// Extracts the original logical text covered by a visual selection range `[start_vis, end_vis)`,
    /// aligned to extended grapheme cluster boundaries so combining marks and emoji are never split.
    pub fn extract_logical_selection(
        &self,
        logical: &str,
        start_vis: usize,
        end_vis: usize,
    ) -> String {
        if start_vis >= end_vis || self.visual_to_logical.is_empty() {
            return String::new();
        }
        let clamped_start = start_vis.min(self.visual_to_logical.len());
        let clamped_end = end_vis.min(self.visual_to_logical.len());
        if clamped_start >= clamped_end {
            return String::new();
        }

        let mut indices: Vec<usize> = self.visual_to_logical[clamped_start..clamped_end].to_vec();

        // Expand any selected index to include its full grapheme cluster (diacritics/ZWJ).
        let spans = grapheme_cluster_spans(logical);
        for span in &spans {
            let s_end = span.char_end();
            if indices.iter().any(|&i| i >= span.char_start && i < s_end) {
                for i in span.char_start..s_end {
                    indices.push(i);
                }
            }
        }
        indices.sort_unstable();
        indices.dedup();

        let logical_chars: Vec<char> = logical.chars().collect();
        let mut out = String::with_capacity(indices.len() * 2);
        for idx in indices {
            if let Some(&ch) = logical_chars.get(idx) {
                out.push(ch);
            }
        }
        out
    }

    /// Extracts original logical text for a terminal visual cell-column range `[start_col, end_col)`,
    /// accounting for wide CJK/emoji cells (width 2) and multi-codepoint grapheme clusters
    /// (Arabic base letters + combining diacritics / ZWJ emoji).
    pub fn extract_logical_selection_by_cell_cols(
        &self,
        logical: &str,
        start_col: usize,
        end_col: usize,
    ) -> String {
        use unicode_width::UnicodeWidthStr;

        if start_col >= end_col || self.visual_to_logical.is_empty() {
            return String::new();
        }
        let spans = grapheme_cluster_spans(&self.visual_text);
        let mut col = 0usize;
        let mut indices: Vec<usize> = Vec::new();
        for span in spans {
            let g = &self.visual_text[span.byte_start..span.byte_start + span.byte_len];
            let width = UnicodeWidthStr::width(g).max(1);
            let cell_end = col + width;
            if cell_end > start_col && col < end_col {
                for vi in span.char_start..span.char_end() {
                    if let Some(&li) = self.visual_to_logical.get(vi) {
                        indices.push(li);
                    }
                }
            }
            col = cell_end;
        }
        if indices.is_empty() {
            return String::new();
        }

        // Ensure complete logical grapheme clusters are retained.
        let logical_spans = grapheme_cluster_spans(logical);
        let mut expanded = indices.clone();
        for span in &logical_spans {
            let s_end = span.char_end();
            if indices.iter().any(|&i| i >= span.char_start && i < s_end) {
                for i in span.char_start..s_end {
                    expanded.push(i);
                }
            }
        }
        expanded.sort_unstable();
        expanded.dedup();

        let logical_chars: Vec<char> = logical.chars().collect();
        let mut out = String::with_capacity(expanded.len() * 2);
        for idx in expanded {
            if let Some(&ch) = logical_chars.get(idx) {
                out.push(ch);
            }
        }
        out
    }

    /// Extracts a contiguous logical range aligned to extended grapheme clusters.
    pub fn extract_logical_range_cluster_aligned(
        logical: &str,
        start_char: usize,
        end_char_exclusive: usize,
    ) -> String {
        if logical.is_empty() || start_char >= end_char_exclusive {
            return String::new();
        }
        let spans = grapheme_cluster_spans(logical);
        let mut out = String::new();
        for span in spans {
            if span.char_end() > start_char && span.char_start < end_char_exclusive {
                out.push_str(&logical[span.byte_start..span.byte_start + span.byte_len]);
            }
        }
        out
    }
}
