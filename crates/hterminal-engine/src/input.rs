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
    F(u8),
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

    pub fn encode_paste(text: &str, bracketed_paste_mode: bool) -> Vec<u8> {
        let safe = Self::sanitize_paste_text(text);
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
        let seq: &[u8] = match key {
            SpecialKey::Enter => b"\r",
            SpecialKey::Tab => b"\t",
            SpecialKey::BackTab => b"\x1b[Z",
            SpecialKey::Backspace => b"\x7f",
            SpecialKey::Escape => b"\x1b",
            SpecialKey::Up => if app_cursor_keys { b"\x1bOA" } else { b"\x1b[A" },
            SpecialKey::Down => if app_cursor_keys { b"\x1bOB" } else { b"\x1b[B" },
            SpecialKey::Right => if app_cursor_keys { b"\x1bOC" } else { b"\x1b[C" },
            SpecialKey::Left => if app_cursor_keys { b"\x1bOD" } else { b"\x1b[D" },
            SpecialKey::Home => if app_cursor_keys { b"\x1bOH" } else { b"\x1b[H" },
            SpecialKey::End => if app_cursor_keys { b"\x1bOF" } else { b"\x1b[F" },
            SpecialKey::Insert => b"\x1b[2~",
            SpecialKey::Delete => b"\x1b[3~",
            SpecialKey::PageUp => b"\x1b[5~",
            SpecialKey::PageDown => b"\x1b[6~",
            SpecialKey::F(1) => b"\x1bOP",
            SpecialKey::F(2) => b"\x1bOQ",
            SpecialKey::F(3) => b"\x1bOR",
            SpecialKey::F(4) => b"\x1bOS",
            SpecialKey::F(5) => b"\x1b[15~",
            SpecialKey::F(6) => b"\x1b[17~",
            SpecialKey::F(7) => b"\x1b[18~",
            SpecialKey::F(8) => b"\x1b[19~",
            SpecialKey::F(9) => b"\x1b[20~",
            SpecialKey::F(10) => b"\x1b[21~",
            SpecialKey::F(11) => b"\x1b[23~",
            SpecialKey::F(12) => b"\x1b[24~",
            SpecialKey::F(_) => b"",
        };
        seq.to_vec()
    }

    pub fn encode_mouse_sgr(button: u8, col_1based: usize, row_1based: usize, press: bool) -> Vec<u8> {
        let suffix = if press { 'M' } else { 'm' };
        format!("\x1b[<{button};{col_1based};{row_1based}{suffix}").into_bytes()
    }
}
