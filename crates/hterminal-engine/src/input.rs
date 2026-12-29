#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpecialKey {
    Enter,
    Tab,
    BackTab,
    Backspace,
    Escape,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    Insert,
    Delete,
    PageUp,
    PageDown,
    Break,
    F(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyModifiers(pub u8);

impl KeyModifiers {
    pub const NONE: Self = Self(0);
    pub const SHIFT: Self = Self(1 << 0);
    pub const ALT: Self = Self(1 << 1);
    pub const CONTROL: Self = Self(1 << 2);

    #[inline]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    #[inline]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[inline]
    pub fn xterm_param(self) -> u8 {
        if self.0 == 0 {
            0
        } else {
            let mut code = 1u8;
            if self.contains(Self::SHIFT) {
                code += 1;
            }
            if self.contains(Self::ALT) {
                code += 2;
            }
            if self.contains(Self::CONTROL) {
                code += 4;
            }
            code
        }
    }
}

pub struct InputEncoder;

impl InputEncoder {
    /// Strips escape sequences and bracketed-paste breakout tokens from untrusted pasted text.
    pub fn sanitize_paste_text(text: &str) -> String {
        let mut cleaned = text
            .replace("\x1b[200~", "")
            .replace("\x1b[201~", "")
            .replace("\u{009B}200~", "")
            .replace("\u{009B}201~", "");
        cleaned.retain(|ch| ch != '\x1b' && ch != '\u{009B}');
        cleaned
    }

    pub fn encode_text(text: &str) -> Vec<u8> {
        text.as_bytes().to_vec()
    }

    pub fn encode_alt_text(text: &str) -> Vec<u8> {
        let mut out = Vec::with_capacity(text.len() + 1);
        out.push(0x1B);
        out.extend_from_slice(text.as_bytes());
        out
    }

    pub fn encode_paste(text: &str, bracketed_paste_mode: bool) -> Vec<u8> {
        let safe = Self::sanitize_paste_text(text)
            .replace("\r\n", "\r")
            .replace('\n', "\r");
        if bracketed_paste_mode {
            let mut out = Vec::with_capacity(safe.len() + 12);
            out.extend_from_slice(b"\x1b[200~");
            out.extend_from_slice(safe.as_bytes());
            out.extend_from_slice(b"\x1b[201~");
            out
        } else {
            safe.into_bytes()
        }
    }

    pub fn encode_control_char(ch: char) -> Option<Vec<u8>> {
        let upper = ch.to_ascii_uppercase();
        if upper.is_ascii_uppercase() {
            Some(vec![(upper as u8) - b'A' + 1])
        } else {
            match ch {
                ' ' | '@' | '2' => Some(vec![0x00]),
                '[' | '3' => Some(vec![0x1B]),
                '\\' | '4' => Some(vec![0x1C]),
                ']' | '5' => Some(vec![0x1D]),
                '^' | '6' => Some(vec![0x1E]),
                '_' | '7' => Some(vec![0x1F]),
                '?' => Some(vec![0x7F]),
                _ => None,
            }
        }
    }

    pub fn encode_special_key(key: SpecialKey, app_cursor_keys: bool) -> Vec<u8> {
        Self::encode_special_key_with_mods(key, KeyModifiers::NONE, app_cursor_keys)
    }

    pub fn encode_special_key_with_mods(
        key: SpecialKey,
        mods: KeyModifiers,
        app_cursor_keys: bool,
    ) -> Vec<u8> {
        let xmod = mods.xterm_param();
        match key {
            SpecialKey::Break => vec![0x03],
            SpecialKey::Enter => {
                if mods.contains(KeyModifiers::ALT) {
                    b"\x1b\r".to_vec()
                } else {
                    b"\r".to_vec()
                }
            }
            SpecialKey::Tab => {
                if mods.contains(KeyModifiers::SHIFT) {
                    b"\x1b[Z".to_vec()
                } else {
                    b"\t".to_vec()
                }
            }
            SpecialKey::BackTab => b"\x1b[Z".to_vec(),
            SpecialKey::Backspace => {
                if mods.contains(KeyModifiers::ALT) {
                    b"\x1b\x7f".to_vec()
                } else if mods.contains(KeyModifiers::CONTROL) {
                    b"\x08".to_vec()
                } else {
                    b"\x7f".to_vec()
                }
            }
            SpecialKey::Escape => b"\x1b".to_vec(),
            SpecialKey::Up => format_cursor_or_home_end('A', xmod, app_cursor_keys),
            SpecialKey::Down => format_cursor_or_home_end('B', xmod, app_cursor_keys),
            SpecialKey::Right => format_cursor_or_home_end('C', xmod, app_cursor_keys),
            SpecialKey::Left => format_cursor_or_home_end('D', xmod, app_cursor_keys),
            SpecialKey::Home => format_cursor_or_home_end('H', xmod, app_cursor_keys),
            SpecialKey::End => format_cursor_or_home_end('F', xmod, app_cursor_keys),
            SpecialKey::Insert => format_tilde_key(2, xmod),
            SpecialKey::Delete => format_tilde_key(3, xmod),
            SpecialKey::PageUp => format_tilde_key(5, xmod),
            SpecialKey::PageDown => format_tilde_key(6, xmod),
            SpecialKey::F(1) => format_f1_to_f4('P', xmod),
            SpecialKey::F(2) => format_f1_to_f4('Q', xmod),
            SpecialKey::F(3) => format_f1_to_f4('R', xmod),
            SpecialKey::F(4) => format_f1_to_f4('S', xmod),
            SpecialKey::F(5) => format_tilde_key(15, xmod),
            SpecialKey::F(6) => format_tilde_key(17, xmod),
            SpecialKey::F(7) => format_tilde_key(18, xmod),
            SpecialKey::F(8) => format_tilde_key(19, xmod),
            SpecialKey::F(9) => format_tilde_key(20, xmod),
            SpecialKey::F(10) => format_tilde_key(21, xmod),
            SpecialKey::F(11) => format_tilde_key(23, xmod),
            SpecialKey::F(12) => format_tilde_key(24, xmod),
            SpecialKey::F(_) => Vec::new(),
        }
    }

    pub fn encode_mouse_sgr(
        button: u8,
        col_1based: usize,
        row_1based: usize,
        press: bool,
    ) -> Vec<u8> {
        let suffix = if press { 'M' } else { 'm' };
        format!(
            "\x1b[<{button};{};{}{suffix}",
            col_1based.max(1),
            row_1based.max(1)
        )
        .into_bytes()
    }
}

fn format_cursor_or_home_end(final_ch: char, xmod: u8, app_cursor: bool) -> Vec<u8> {
    if xmod > 1 {
        format!("\x1b[1;{xmod}{final_ch}").into_bytes()
    } else if app_cursor {
        format!("\x1bO{final_ch}").into_bytes()
    } else {
        format!("\x1b[{final_ch}").into_bytes()
    }
}

fn format_tilde_key(num: u8, xmod: u8) -> Vec<u8> {
    if xmod > 1 {
        format!("\x1b[{num};{xmod}~").into_bytes()
    } else {
        format!("\x1b[{num}~").into_bytes()
    }
}

fn format_f1_to_f4(final_ch: char, xmod: u8) -> Vec<u8> {
    if xmod > 1 {
        format!("\x1b[1;{xmod}{final_ch}").into_bytes()
    } else {
        format!("\x1bO{final_ch}").into_bytes()
    }
}
