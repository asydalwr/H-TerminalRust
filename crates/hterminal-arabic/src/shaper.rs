use crate::unicode::is_arabic_diacritic;

/// Contextual joining forms for Arabic script letters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct GlyphForms {
    isolated: char,
    final_form: char,
    initial: Option<char>,
    medial: Option<char>,
}

impl GlyphForms {
    const fn dual(isolated: char, final_form: char, initial: char, medial: char) -> Self {
        Self {
            isolated,
            final_form,
            initial: Some(initial),
            medial: Some(medial),
        }
    }

    const fn right(isolated: char, final_form: char) -> Self {
        Self {
            isolated,
            final_form,
            initial: None,
            medial: None,
        }
    }

    fn can_join_next(self) -> bool {
        self.initial.is_some()
    }
}

/// Shaped visual glyph paired with its originating logical char span.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapedGlyph {
    pub visual_text: String,
    pub logical_start: usize,
    pub logical_len: usize,
    pub is_ligature: bool,
}

/// Result of contextual shaping preserving original logical text immutably.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapedArabicResult {
    pub logical_text: String,
    pub shaped_text: String,
    pub glyphs: Vec<ShapedGlyph>,
}

fn lookup_forms(ch: char) -> Option<GlyphForms> {
    use GlyphForms as G;
    let forms = match ch {
        // Core Arabic alphabet
        '\u{0621}' => return None, // Hamza (non-joining)
        '\u{0622}' => G::right('\u{FE81}', '\u{FE82}'), // Alef Madda
        '\u{0623}' => G::right('\u{FE83}', '\u{FE84}'), // Alef Hamza Above
        '\u{0624}' => G::right('\u{FE85}', '\u{FE86}'), // Waw Hamza
        '\u{0625}' => G::right('\u{FE87}', '\u{FE88}'), // Alef Hamza Below
        '\u{0626}' => G::dual('\u{FE89}', '\u{FE8A}', '\u{FE8B}', '\u{FE8C}'), // Yeh Hamza
        '\u{0627}' => G::right('\u{FE8D}', '\u{FE8E}'), // Alef
        '\u{0628}' => G::dual('\u{FE8F}', '\u{FE90}', '\u{FE91}', '\u{FE92}'), // Beh
        '\u{0629}' => G::right('\u{FE93}', '\u{FE94}'), // Teh Marbuta
        '\u{062A}' => G::dual('\u{FE95}', '\u{FE96}', '\u{FE97}', '\u{FE98}'), // Teh
        '\u{062B}' => G::dual('\u{FE99}', '\u{FE9A}', '\u{FE9B}', '\u{FE9C}'), // Theh
        '\u{062C}' => G::dual('\u{FE9D}', '\u{FE9E}', '\u{FE9F}', '\u{FEA0}'), // Jeem
        '\u{062D}' => G::dual('\u{FEA1}', '\u{FEA2}', '\u{FEA3}', '\u{FEA4}'), // Hah
        '\u{062E}' => G::dual('\u{FEA5}', '\u{FEA6}', '\u{FEA7}', '\u{FEA8}'), // Khah
        '\u{062F}' => G::right('\u{FEA9}', '\u{FEAA}'), // Dal
        '\u{0630}' => G::right('\u{FEAB}', '\u{FEAC}'), // Thal
        '\u{0631}' => G::right('\u{FEAD}', '\u{FEAE}'), // Reh
        '\u{0632}' => G::right('\u{FEAF}', '\u{FEB0}'), // Zain
        '\u{0633}' => G::dual('\u{FEB1}', '\u{FEB2}', '\u{FEB3}', '\u{FEB4}'), // Seen
        '\u{0634}' => G::dual('\u{FEB5}', '\u{FEB6}', '\u{FEB7}', '\u{FEB8}'), // Sheen
        '\u{0635}' => G::dual('\u{FEB9}', '\u{FEBA}', '\u{FEBB}', '\u{FEBC}'), // Sad
        '\u{0636}' => G::dual('\u{FEBD}', '\u{FEBE}', '\u{FEBF}', '\u{FEC0}'), // Dad
        '\u{0637}' => G::dual('\u{FEC1}', '\u{FEC2}', '\u{FEC3}', '\u{FEC4}'), // Tah
        '\u{0638}' => G::dual('\u{FEC5}', '\u{FEC6}', '\u{FEC7}', '\u{FEC8}'), // Zah
        '\u{0639}' => G::dual('\u{FEC9}', '\u{FECA}', '\u{FECB}', '\u{FECC}'), // Ain
        '\u{063A}' => G::dual('\u{FECD}', '\u{FECE}', '\u{FECF}', '\u{FED0}'), // Ghain
        '\u{0640}' => G::dual('\u{0640}', '\u{0640}', '\u{0640}', '\u{0640}'), // Tatweel
        '\u{0641}' => G::dual('\u{FED1}', '\u{FED2}', '\u{FED3}', '\u{FED4}'), // Feh
        '\u{0642}' => G::dual('\u{FED5}', '\u{FED6}', '\u{FED7}', '\u{FED8}'), // Qaf
        '\u{0643}' => G::dual('\u{FED9}', '\u{FEDA}', '\u{FEDB}', '\u{FEDC}'), // Kaf
        '\u{0644}' => G::dual('\u{FEDD}', '\u{FEDE}', '\u{FEDF}', '\u{FEE0}'), // Lam
        '\u{0645}' => G::dual('\u{FEE1}', '\u{FEE2}', '\u{FEE3}', '\u{FEE4}'), // Meem
        '\u{0646}' => G::dual('\u{FEE5}', '\u{FEE6}', '\u{FEE7}', '\u{FEE8}'), // Noon
        '\u{0647}' => G::dual('\u{FEE9}', '\u{FEEA}', '\u{FEEB}', '\u{FEEC}'), // Heh
        '\u{0648}' => G::right('\u{FEED}', '\u{FEEE}'), // Waw
        '\u{0649}' => G::right('\u{FEEF}', '\u{FEF0}'), // Alef Maksura
        '\u{064A}' => G::dual('\u{FEF1}', '\u{FEF2}', '\u{FEF3}', '\u{FEF4}'), // Yeh
        // Persian / Urdu / Maghrebi / Kurdish / Extended Arabic
        '\u{0671}' => G::right('\u{FB50}', '\u{FB51}'), // Alef Wasla
        '\u{0679}' => G::dual('\u{FB66}', '\u{FB67}', '\u{FB68}', '\u{FB69}'), // Tteh
        '\u{067E}' => G::dual('\u{FB56}', '\u{FB57}', '\u{FB58}', '\u{FB59}'), // Peh
        '\u{0686}' => G::dual('\u{FB7A}', '\u{FB7B}', '\u{FB7C}', '\u{FB7D}'), // Tcheh
        '\u{0688}' => G::right('\u{FB88}', '\u{FB89}'), // Ddal
        '\u{0691}' => G::right('\u{FB8C}', '\u{FB8D}'), // Rreh
        '\u{0698}' => G::right('\u{FB8A}', '\u{FB8B}'), // Jeh
        '\u{06A4}' => G::dual('\u{FB6A}', '\u{FB6B}', '\u{FB6C}', '\u{FB6D}'), // Veh
        '\u{06A8}' => G::dual('\u{06A8}', '\u{06A8}', '\u{06A8}', '\u{06A8}'), // Maghrebi Qaf
        '\u{06A9}' => G::dual('\u{FB8E}', '\u{FB8F}', '\u{FB90}', '\u{FB91}'), // Keheh
        '\u{06AD}' => G::dual('\u{FBD3}', '\u{FBD4}', '\u{FBD5}', '\u{FBD6}'), // Ng
        '\u{06AF}' => G::dual('\u{FB92}', '\u{FB93}', '\u{FB94}', '\u{FB95}'), // Gaf
        '\u{06BA}' => G::right('\u{FB9E}', '\u{FB9F}'), // Noon Ghunna
        '\u{06BB}' => G::dual('\u{FBA0}', '\u{FBA1}', '\u{FBA2}', '\u{FBA3}'), // Rnoon
        '\u{06BE}' => G::dual('\u{FBAA}', '\u{FBAB}', '\u{FBAC}', '\u{FBAD}'), // Heh Doachashmee
        '\u{06C0}' => G::right('\u{FBA4}', '\u{FBA5}'), // Heh with Yeh Above
        '\u{06C1}' => G::dual('\u{FBA6}', '\u{FBA7}', '\u{FBA8}', '\u{FBA9}'), // Heh Goal
        // U+06C3 (Teh Marbuta Goal) has no Presentation Forms-A codepoint; keep base char for OpenType GSUB.
        '\u{06C3}' => G::right('\u{06C3}', '\u{06C3}'),
        '\u{06C6}' => G::right('\u{FBD9}', '\u{FBDA}'), // Oe
        '\u{06CC}' => G::dual('\u{FBFC}', '\u{FBFD}', '\u{FBFE}', '\u{FBFF}'), // Farsi Yeh
        '\u{06D0}' => G::dual('\u{FBE4}', '\u{FBE5}', '\u{FBE6}', '\u{FBE7}'), // E
        '\u{06D2}' => G::right('\u{FBAE}', '\u{FBAF}'), // Yeh Barree
        '\u{06D5}' => G::right('\u{06D5}', '\u{06D5}'), // Kurdish Ae
        _ => return None,
    };
    Some(forms)
}

fn lam_alef_ligature(alef: char, join_prev: bool) -> Option<char> {
    match alef {
        '\u{0622}' => Some(if join_prev { '\u{FEF6}' } else { '\u{FEF5}' }),
        '\u{0623}' => Some(if join_prev { '\u{FEF8}' } else { '\u{FEF7}' }),
        '\u{0625}' => Some(if join_prev { '\u{FEFA}' } else { '\u{FEF9}' }),
        '\u{0627}' => Some(if join_prev { '\u{FEFC}' } else { '\u{FEFB}' }),
        _ => None,
    }
}

/// Performs O(N) contextual Arabic shaping with Lam-Alef ligatures, preserving diacritics
/// and returning exact logical-to-shaped glyph span mappings.
pub fn shape_arabic_detailed(input: &str) -> ShapedArabicResult {
    if input.is_empty() {
        return ShapedArabicResult {
            logical_text: String::new(),
            shaped_text: String::new(),
            glyphs: Vec::new(),
        };
    }

    let chars: Vec<char> = input.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(input.len());
    let mut glyphs: Vec<ShapedGlyph> = Vec::with_capacity(len);

    // Precompute next non-diacritic index for each position (O(N)).
    let mut next_base = vec![None; len];
    let mut last_seen = None;
    for i in (0..len).rev() {
        next_base[i] = last_seen;
        if !is_arabic_diacritic(chars[i]) {
            last_seen = Some(i);
        }
    }

    let mut prev_joinable = false;
    let mut i = 0usize;
    while i < len {
        let ch = chars[i];

        if ch == '\u{200C}' {
            // ZWNJ breaks joining.
            prev_joinable = false;
            out.push(ch);
            glyphs.push(ShapedGlyph {
                visual_text: ch.to_string(),
                logical_start: i,
                logical_len: 1,
                is_ligature: false,
            });
            i += 1;
            continue;
        }
        if ch == '\u{200D}' {
            // ZWJ forces joining context.
            prev_joinable = true;
            out.push(ch);
            glyphs.push(ShapedGlyph {
                visual_text: ch.to_string(),
                logical_start: i,
                logical_len: 1,
                is_ligature: false,
            });
            i += 1;
            continue;
        }

        if is_arabic_diacritic(ch) {
            out.push(ch);
            if let Some(prev) = glyphs.last_mut() {
                prev.visual_text.push(ch);
                prev.logical_len += 1;
            } else {
                glyphs.push(ShapedGlyph {
                    visual_text: ch.to_string(),
                    logical_start: i,
                    logical_len: 1,
                    is_ligature: false,
                });
            }
            i += 1;
            continue;
        }

        // Check Lam-Alef ligature across optional diacritics between Lam and Alef.
        if ch == '\u{0644}' {
            if let Some(next_idx) = next_base[i] {
                if let Some(lig) = lam_alef_ligature(chars[next_idx], prev_joinable) {
                    let mut visual = String::new();
                    visual.push(lig);
                    for &d in &chars[(i + 1)..next_idx] {
                        visual.push(d);
                    }
                    out.push_str(&visual);
                    glyphs.push(ShapedGlyph {
                        visual_text: visual,
                        logical_start: i,
                        logical_len: (next_idx - i) + 1,
                        is_ligature: true,
                    });
                    prev_joinable = false;
                    i = next_idx + 1;
                    continue;
                }
            }
        }

        if let Some(forms) = lookup_forms(ch) {
            let next_joinable = next_base[i]
                .map(|idx| lookup_forms(chars[idx]).is_some())
                .unwrap_or(false);
            let can_join_next = forms.can_join_next() && next_joinable;

            let shaped = match (prev_joinable, can_join_next) {
                (true, true) => forms.medial.unwrap_or(forms.final_form),
                (true, false) => forms.final_form,
                (false, true) => forms.initial.unwrap_or(forms.isolated),
                (false, false) => forms.isolated,
            };
            out.push(shaped);
            glyphs.push(ShapedGlyph {
                visual_text: shaped.to_string(),
                logical_start: i,
                logical_len: 1,
                is_ligature: false,
            });
            prev_joinable = forms.can_join_next();
        } else {
            out.push(ch);
            glyphs.push(ShapedGlyph {
                visual_text: ch.to_string(),
                logical_start: i,
                logical_len: 1,
                is_ligature: false,
            });
            prev_joinable = false;
        }

        i += 1;
    }

    ShapedArabicResult {
        logical_text: input.to_string(),
        shaped_text: out,
        glyphs,
    }
}

/// Convenience wrapper returning only the shaped string.
/// Note: GPU rendering uses `cosmic-text` (HarfBuzz/`rustybuzz`) for full OpenType GSUB/GPOS shaping.
pub fn shape_arabic(input: &str) -> String {
    shape_arabic_detailed(input).shaped_text
}
