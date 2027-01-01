use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

/// Byte/char span of a single extended grapheme cluster in a logical string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphemeClusterSpan {
    pub char_start: usize,
    pub char_len: usize,
    pub byte_start: usize,
    pub byte_len: usize,
}

impl GraphemeClusterSpan {
    pub fn char_end(&self) -> usize {
        self.char_start + self.char_len
    }
}

/// Checks if a character belongs to any Arabic Unicode block (including Extended-A/B/C and Presentation Forms).
pub fn is_arabic_block(ch: char) -> bool {
    let cp = ch as u32;
    matches!(
        cp,
        0x0600..=0x06FF // Arabic
        | 0x0750..=0x077F // Arabic Supplement
        | 0x0870..=0x089F // Arabic Extended-B
        | 0x08A0..=0x08FF // Arabic Extended-A
        | 0xFB50..=0xFDFF // Arabic Presentation Forms-A
        | 0xFE70..=0xFEFF // Arabic Presentation Forms-B
        | 0x10EC0..=0x10EFF // Arabic Extended-C
    )
}

/// Checks if a character is an Arabic diacritic / tashkeel / Quranic annotation mark (zero-width combining).
pub fn is_arabic_diacritic(ch: char) -> bool {
    let cp = ch as u32;
    matches!(
        cp,
        0x0610..=0x061A // Arabic signs
        | 0x064B..=0x065F // Fathatan..Wavy Hamza Below
        | 0x0670          // Superscript Alef
        | 0x06D6..=0x06DC // Quranic annotations
        | 0x06DF..=0x06E4 // Small high signs
        | 0x06E7..=0x06E8 // Small high yeh/noon
        | 0x06EA..=0x06ED // Small low signs
        | 0x08D3..=0x08E1 // Extended-A marks
        | 0x08E3..=0x08FF // Extended-A marks
    )
}

/// Checks if a character is a zero-width combining mark, joiner, variation selector, or skin-tone modifier.
pub fn is_combining_mark(ch: char) -> bool {
    if is_arabic_diacritic(ch) {
        return true;
    }
    let cp = ch as u32;
    matches!(
        cp,
        0x0300..=0x036F // Combining Diacritical Marks
        | 0x1AB0..=0x1AFF // Extended
        | 0x1DC0..=0x1DFF // Supplement
        | 0x20D0..=0x20FF // Symbols
        | 0xFE20..=0xFE2F // Half Marks
        | 0x200C..=0x200F // ZWNJ / ZWJ / LRM / RLM
        | 0x061C          // Arabic Letter Mark
        | 0xFE00..=0xFE0F // Variation Selectors
        | 0x1F3FB..=0x1F3FF // Emoji skin tone modifiers
        | 0xE0100..=0xE01EF // Variation Selectors Supplement
    )
}

/// Checks if a character is a base Arabic script letter (excluding digits, punctuation, and combining marks).
pub fn is_arabic_letter(ch: char) -> bool {
    if is_arabic_diacritic(ch) {
        return false;
    }
    let cp = ch as u32;
    matches!(
        cp,
        0x0620..=0x064A
        | 0x066E..=0x066F
        | 0x0671..=0x06D3
        | 0x06D5
        | 0x06EE..=0x06EF
        | 0x06FA..=0x06FC
        | 0x06FF
        | 0x0750..=0x077F
        | 0x0870..=0x088E
        | 0x08A0..=0x08C9
        | 0x10EC0..=0x10EFC
    )
}

/// Checks if a character is an Arabic-Indic or Extended Arabic-Indic digit.
pub fn is_arabic_indic_digit(ch: char) -> bool {
    matches!(ch, '\u{0660}'..='\u{0669}' | '\u{06F0}'..='\u{06F9}')
}

/// Checks if a character is common Arabic punctuation.
pub fn is_arabic_punctuation(ch: char) -> bool {
    matches!(
        ch,
        '\u{060C}'
            | '\u{061B}'
            | '\u{061F}'
            | '\u{066A}'
            | '\u{066B}'
            | '\u{066C}'
            | '\u{066D}'
            | '\u{06D4}'
    )
}

/// Normalizes logical text to Unicode NFC without mutating directionality or character order.
pub fn normalize_logical(input: &str) -> String {
    if input.is_empty() {
        String::new()
    } else {
        input.nfc().collect()
    }
}

/// Segments a string into extended grapheme clusters (preserving base + diacritics and emoji ZWJ sequences).
pub fn grapheme_clusters(text: &str) -> Vec<&str> {
    if text.is_empty() {
        Vec::new()
    } else {
        text.graphemes(true).collect()
    }
}

/// Computes extended grapheme cluster spans in both char and byte indices.
pub fn grapheme_cluster_spans(text: &str) -> Vec<GraphemeClusterSpan> {
    let mut out = Vec::new();
    let mut char_cursor = 0usize;
    for (byte_start, g) in text.grapheme_indices(true) {
        let char_len = g.chars().count();
        out.push(GraphemeClusterSpan {
            char_start: char_cursor,
            char_len,
            byte_start,
            byte_len: g.len(),
        });
        char_cursor += char_len;
    }
    out
}

/// Checks if text contains any Arabic character.
pub fn contains_arabic(text: &str) -> bool {
    text.chars().any(is_arabic_block)
}

/// Checks if text contains any RTL letter or BiDi formatting control that triggers UAX #9 reordering.
pub fn contains_rtl_or_bidi_trigger(text: &str) -> bool {
    text.chars().any(|ch| {
        if is_arabic_block(ch) {
            return true;
        }
        let cp = ch as u32;
        matches!(
            cp,
            0x0590..=0x05FF // Hebrew
            | 0x0700..=0x074F // Syriac
            | 0x0780..=0x07BF // Thaana
            | 0x07C0..=0x07FF // NKo
            | 0x200E..=0x200F // LRM / RLM
            | 0x202A..=0x202E // Embedding / override
            | 0x2066..=0x2069 // Isolates
            | 0x061C          // Arabic Letter Mark
        )
    })
}

/// Mirrors common paired brackets for RTL visual rendering.
pub fn mirror_bracket(ch: char) -> char {
    match ch {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '<' => '>',
        '>' => '<',
        '«' => '»',
        '»' => '«',
        '‹' => '›',
        '›' => '‹',
        _ => ch,
    }
}
