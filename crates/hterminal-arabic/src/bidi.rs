use crate::unicode::{contains_rtl_or_bidi_trigger, mirror_bracket};
use unicode_bidi::{BidiInfo, Level};

/// A single visual line mapping between display positions and original logical indices.
#[derive(Debug, Clone)]
pub struct VisualLineLayout {
    pub visual_text: String,
    /// Maps each visual char index to its logical char index in the source line.
    pub visual_to_logical: Vec<usize>,
    /// True if the resolved base paragraph direction is RTL.
    pub is_rtl_base: bool,
}

impl VisualLineLayout {
    /// Computes UAX #9 BiDi visual reordering for a logical line.
    pub fn from_logical(logical: &str, force_base_rtl: Option<bool>) -> Self {
        let logical_chars: Vec<char> = logical.chars().collect();
        if logical_chars.is_empty() {
            return Self {
                visual_text: String::new(),
                visual_to_logical: Vec::new(),
                is_rtl_base: force_base_rtl.unwrap_or(false),
            };
        }

        if force_base_rtl.is_none() && !contains_rtl_or_bidi_trigger(logical) {
            let map = (0..logical_chars.len()).collect();
            return Self {
                visual_text: logical.to_string(),
                visual_to_logical: map,
                is_rtl_base: false,
            };
        }

        let default_level = force_base_rtl.map(|rtl| {
            if rtl {
                Level::rtl()
            } else {
                Level::ltr()
            }
        });
        let bidi_info = BidiInfo::new(logical, default_level);
        let para = &bidi_info.paragraphs[0];
        let is_rtl_base = para.level.is_rtl();
        let line_range = para.range.clone();
        let (levels, runs) = bidi_info.visual_runs(para, line_range);

        // Precompute byte-offset -> logical char index table.
        let mut byte_to_char = vec![0usize; logical.len() + 1];
        for (ci, (bi, ch)) in logical.char_indices().enumerate() {
            for b in bi..(bi + ch.len_utf8()) {
                byte_to_char[b] = ci;
            }
        }
        byte_to_char[logical.len()] = logical_chars.len();

        let mut visual_text = String::with_capacity(logical.len());
        let mut visual_to_logical = Vec::with_capacity(logical_chars.len());

        for run in runs {
            let run_start = run.start;
            let run_end = run.end;
            let is_rtl = levels[run_start].is_rtl();

            let slice = &logical[run_start..run_end];
            if is_rtl {
                let start_char = byte_to_char[run_start];
                let mut run_chars: Vec<(usize, char)> = slice
                    .chars()
                    .enumerate()
                    .map(|(off, ch)| (start_char + off, mirror_bracket(ch)))
                    .collect();
                run_chars.reverse();
                for (li, ch) in run_chars {
                    visual_text.push(ch);
                    visual_to_logical.push(li);
                }
            } else {
                let start_char = byte_to_char[run_start];
                for (off, ch) in slice.chars().enumerate() {
                    visual_text.push(ch);
                    visual_to_logical.push(start_char + off);
                }
            }
        }

        Self {
            visual_text,
            visual_to_logical,
            is_rtl_base,
        }
    }

    /// Extracts the original logical text covered by a visual selection range `[start_vis, end_vis)`.
    /// Preserves natural logical reading order even across mixed Arabic/English BiDi runs.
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
}
