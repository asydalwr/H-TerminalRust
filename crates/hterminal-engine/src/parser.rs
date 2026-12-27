use crate::state::TerminalState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ParserState {
    Ground,
    Escape,
    EscapeIntermediate,
    CsiEntry,
    CsiParam,
    OscString,
    OscEscape,
    DcsIgnore,
    DcsEscape,
}

pub struct VtParser {
    state: ParserState,
    params: Vec<Vec<u32>>,
    current_param: Option<u32>,
    csi_private: Option<u8>,
    csi_intermediates: Vec<u8>,
    osc_buf: Vec<u8>,
    osc_overflow: bool,
    utf8_buf: [u8; 4],
    utf8_len: usize,
    utf8_expected: usize,
}

impl Default for VtParser {
    fn default() -> Self {
        Self::new()
    }
}

impl VtParser {
    pub const MAX_OSC_BYTES: usize = 4096;

    pub fn new() -> Self {
        Self {
            state: ParserState::Ground,
            params: Vec::with_capacity(16),
            current_param: None,
            csi_private: None,
            csi_intermediates: Vec::with_capacity(4),
            osc_buf: Vec::with_capacity(128),
            osc_overflow: false,
            utf8_buf: [0; 4],
            utf8_len: 0,
            utf8_expected: 0,
        }
    }

    pub fn process_bytes(&mut self, bytes: &[u8], term: &mut TerminalState) -> Vec<Vec<u8>> {
        let mut responses = Vec::new();
        for &b in bytes {
            self.process_byte(b, term, &mut responses);
        }
        responses
    }

    fn process_byte(&mut self, b: u8, term: &mut TerminalState, responses: &mut Vec<Vec<u8>>) {
        // Complete any in-progress multi-byte UTF-8 sequence first in Ground state.
        // Keeping this before C1 control checks ensures 0x9C inside UTF-8 never aborts a character.
        if self.state == ParserState::Ground && self.utf8_expected > 0 {
            if (b & 0xC0) == 0x80 {
                self.utf8_buf[self.utf8_len] = b;
                self.utf8_len += 1;
                if self.utf8_len == self.utf8_expected {
                    if let Ok(s) = std::str::from_utf8(&self.utf8_buf[..self.utf8_len]) {
                        for ch in s.chars() {
                            term.put_char(ch);
                        }
                    } else {
                        term.put_char('\u{FFFD}');
                    }
                    self.utf8_len = 0;
                    self.utf8_expected = 0;
                }
                return;
            } else {
                // Malformed continuation; emit replacement and reprocess current byte.
                term.put_char('\u{FFFD}');
                self.utf8_len = 0;
                self.utf8_expected = 0;
            }
        }

        // CAN / SUB abort any escape/CSI/OSC sequence immediately.
        if b == 0x18 || b == 0x1A {
            self.reset_escape_state();
            return;
        }

        match self.state {
            ParserState::Ground => self.ground(b, term),
            ParserState::Escape => self.escape(b, term),
            ParserState::EscapeIntermediate => self.escape_intermediate(b),
            ParserState::CsiEntry | ParserState::CsiParam => self.csi(b, term, responses),
            ParserState::OscString => self.osc(b, term),
            ParserState::OscEscape => {
                if b == b'\\' {
                    self.finish_osc(term);
                    self.state = ParserState::Ground;
                } else {
                    self.osc_buf.clear();
                    self.osc_overflow = false;
                    self.state = ParserState::Escape;
                    self.escape(b, term);
                }
            }
            ParserState::DcsIgnore => {
                if b == 0x1B {
                    self.state = ParserState::DcsEscape;
                } else if b == 0x07 {
                    self.state = ParserState::Ground;
                }
            }
            ParserState::DcsEscape => {
                if b == b'\\' {
                    self.state = ParserState::Ground;
                } else {
                    self.state = ParserState::DcsIgnore;
                }
            }
        }
    }

    fn ground(&mut self, b: u8, term: &mut TerminalState) {
        match b {
            0x1B => {
                self.state = ParserState::Escape;
                self.csi_intermediates.clear();
            }
            0x07 => term.bell(),
            0x08 => term.backspace(),
            0x09 => term.tab(),
            0x0A | 0x0B | 0x0C => term.line_feed(),
            0x0D => term.carriage_return(),
            0x00..=0x1F | 0x7F => {}
            0x20..=0x7E => term.put_char(b as char),
            0xC2..=0xDF => {
                self.utf8_buf[0] = b;
                self.utf8_len = 1;
                self.utf8_expected = 2;
            }
            0xE0..=0xEF => {
                self.utf8_buf[0] = b;
                self.utf8_len = 1;
                self.utf8_expected = 3;
            }
            0xF0..=0xF4 => {
                self.utf8_buf[0] = b;
                self.utf8_len = 1;
                self.utf8_expected = 4;
            }
            _ => term.put_char('\u{FFFD}'),
        }
    }

    fn escape(&mut self, b: u8, term: &mut TerminalState) {
        if b == 0x7F {
            return;
        }
        match b {
            b'[' => {
                self.params.clear();
                self.current_param = None;
                self.csi_private = None;
                self.csi_intermediates.clear();
                self.state = ParserState::CsiEntry;
            }
            b']' => {
                self.osc_buf.clear();
                self.osc_overflow = false;
                self.state = ParserState::OscString;
            }
            b'P' | b'^' | b'_' | b'X' => {
                self.state = ParserState::DcsIgnore;
            }
            b'7' => {
                term.save_cursor();
                self.state = ParserState::Ground;
            }
            b'8' => {
                term.restore_cursor();
                self.state = ParserState::Ground;
            }
            b'D' => {
                term.index();
                self.state = ParserState::Ground;
            }
            b'E' => {
                term.carriage_return();
                term.index();
                self.state = ParserState::Ground;
            }
            b'M' => {
                term.reverse_index();
                self.state = ParserState::Ground;
            }
            b'c' => {
                term.full_reset();
                self.state = ParserState::Ground;
            }
            b'=' => {
                term.set_app_keypad(true);
                self.state = ParserState::Ground;
            }
            b'>' => {
                term.set_app_keypad(false);
                self.state = ParserState::Ground;
            }
            0x20..=0x2F => {
                self.state = ParserState::EscapeIntermediate;
            }
            _ => {
                self.state = ParserState::Ground;
            }
        }
    }

    fn escape_intermediate(&mut self, b: u8) {
        if b == 0x7F {
            return;
        }
        if (0x30..=0x7E).contains(&b) {
            self.state = ParserState::Ground;
        }
    }

    fn csi(&mut self, b: u8, term: &mut TerminalState, responses: &mut Vec<Vec<u8>>) {
        if b == 0x7F {
            return;
        }
        match b {
            0x1B => {
                self.state = ParserState::Escape;
            }
            b'0'..=b'9' => {
                let d = (b - b'0') as u32;
                let next = self
                    .current_param
                    .unwrap_or(0)
                    .saturating_mul(10)
                    .saturating_add(d)
                    .min(65535);
                self.current_param = Some(next);
                self.state = ParserState::CsiParam;
            }
            b':' => {
                let val = self.current_param.take().unwrap_or(0);
                if self.params.is_empty() {
                    self.params.push(vec![val]);
                } else if let Some(last) = self.params.last_mut() {
                    last.push(val);
                }
                self.state = ParserState::CsiParam;
            }
            b';' => {
                let val = self.current_param.take().unwrap_or(0);
                if self.params.len() < 32 {
                    self.params.push(vec![val]);
                }
                self.state = ParserState::CsiParam;
            }
            b'?' | b'>' | b'<' | b'=' if self.state == ParserState::CsiEntry && self.csi_private.is_none() => {
                self.csi_private = Some(b);
                self.state = ParserState::CsiParam;
            }
            0x20..=0x2F => {
                if self.csi_intermediates.len() < 4 {
                    self.csi_intermediates.push(b);
                }
                self.state = ParserState::CsiParam;
            }
            0x40..=0x7E => {
                if let Some(val) = self.current_param.take() {
                    if self.params.len() < 32 {
                        self.params.push(vec![val]);
                    }
                }
                let private = self.csi_private;
                let params = std::mem::take(&mut self.params);
                term.handle_csi(b as char, private, &params, responses);
                self.params = params;
                self.params.clear();
                self.reset_escape_state();
            }
            _ => {
                self.reset_escape_state();
            }
        }
    }

    fn osc(&mut self, b: u8, term: &mut TerminalState) {
        match b {
            0x07 => {
                self.finish_osc(term);
                self.state = ParserState::Ground;
            }
            0x1B => {
                self.state = ParserState::OscEscape;
            }
            _ => {
                if !self.osc_overflow {
                    if self.osc_buf.len() < Self::MAX_OSC_BYTES {
                        self.osc_buf.push(b);
                    } else {
                        self.osc_overflow = true;
                        self.osc_buf.clear();
                    }
                }
            }
        }
    }

    fn finish_osc(&mut self, term: &mut TerminalState) {
        if self.osc_overflow || self.osc_buf.is_empty() {
            self.osc_buf.clear();
            self.osc_overflow = false;
            return;
        }
        if let Ok(payload) = std::str::from_utf8(&self.osc_buf) {
            term.handle_osc(payload);
        }
        self.osc_buf.clear();
        self.osc_overflow = false;
    }

    fn reset_escape_state(&mut self) {
        self.state = ParserState::Ground;
        self.current_param = None;
        self.csi_private = None;
        self.csi_intermediates.clear();
    }
}
