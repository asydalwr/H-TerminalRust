use hterminal_core::TerminalColor;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CellAttributes(pub u16);

impl CellAttributes {
    pub const NONE: Self = Self(0);
    pub const BOLD: u16 = 1 << 0;
    pub const DIM: u16 = 1 << 1;
    pub const ITALIC: u16 = 1 << 2;
    pub const UNDERLINE: u16 = 1 << 3;
    pub const BLINK: u16 = 1 << 4;
    pub const INVERSE: u16 = 1 << 5;
    pub const HIDDEN: u16 = 1 << 6;
    pub const STRIKETHROUGH: u16 = 1 << 7;
    pub const WIDE_CONTINUATION: u16 = 1 << 8;
    pub const DOUBLE_UNDERLINE: u16 = 1 << 9;
    pub const CURLY_UNDERLINE: u16 = 1 << 10;

    #[inline]
    pub fn contains(self, flag: u16) -> bool {
        (self.0 & flag) != 0
    }

    #[inline]
    pub fn insert(&mut self, flag: u16) {
        self.0 |= flag;
    }

    #[inline]
    pub fn remove(&mut self, flag: u16) {
        self.0 &= !flag;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalCell {
    pub ch: char,
    /// Optional combining marks (Arabic diacritics, variation selectors, ZWJ sequences) capped at 32 chars.
    pub combining: String,
    pub fg: TerminalColor,
    pub bg: TerminalColor,
    pub attrs: CellAttributes,
    /// Index into `TerminalState`'s bounded hyperlink table (0 = no link).
    pub hyperlink_id: u32,
}

impl Default for TerminalCell {
    fn default() -> Self {
        Self::blank(TerminalColor::DEFAULT, TerminalColor::DEFAULT)
    }
}

impl TerminalCell {
    pub const fn blank(fg: TerminalColor, bg: TerminalColor) -> Self {
        Self {
            ch: ' ',
            combining: String::new(),
            fg,
            bg,
            attrs: CellAttributes::NONE,
            hyperlink_id: 0,
        }
    }

    pub const fn wide_continuation(fg: TerminalColor, bg: TerminalColor) -> Self {
        Self {
            ch: '\0',
            combining: String::new(),
            fg,
            bg,
            attrs: CellAttributes(CellAttributes::WIDE_CONTINUATION),
            hyperlink_id: 0,
        }
    }

    #[inline]
    pub fn is_wide_continuation(&self) -> bool {
        self.attrs.contains(CellAttributes::WIDE_CONTINUATION)
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.ch == ' '
            && self.combining.is_empty()
            && self.attrs == CellAttributes::NONE
            && self.fg == TerminalColor::DEFAULT
            && self.bg == TerminalColor::DEFAULT
            && self.hyperlink_id == 0
    }

    pub fn push_combining(&mut self, mark: char) {
        if self.combining.chars().count() < 32 {
            self.combining.push(mark);
        }
    }
}
