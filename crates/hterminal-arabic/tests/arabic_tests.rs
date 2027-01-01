use hterminal_arabic::{
    contains_arabic, contains_rtl_or_bidi_trigger, grapheme_clusters, is_arabic_block,
    is_arabic_diacritic, is_arabic_indic_digit, is_arabic_letter, is_arabic_punctuation,
    is_combining_mark, mirror_bracket, normalize_logical, shape_arabic, shape_arabic_detailed,
    VisualLineLayout,
};

#[test]
fn unicode_classification_covers_extended_blocks_digits_and_diacritics() {
    assert!(is_arabic_block('م'));
    assert!(is_arabic_block('\u{0870}')); // Extended-B
    assert!(is_arabic_block('\u{10EC0}')); // Extended-C
    assert!(is_arabic_letter('س'));
    assert!(is_arabic_letter('پ')); // Persian Peh
    assert!(is_arabic_letter('گ')); // Persian Gaf
    assert!(!is_arabic_letter('\u{064E}')); // Fatha is a diacritic, not a base letter

    assert!(is_arabic_diacritic('\u{064E}')); // Fatha
    assert!(is_arabic_diacritic('\u{06D6}')); // Quranic annotation mark
    assert!(is_combining_mark('\u{0651}')); // Shadda
    assert!(is_combining_mark('\u{0301}')); // Combining acute
    assert!(is_combining_mark('\u{FE0F}')); // Variation selector
    assert!(is_arabic_indic_digit('٣'));
    assert!(is_arabic_indic_digit('۳'));
    assert!(is_arabic_punctuation('،'));
    assert!(is_arabic_punctuation('؟'));

    assert!(contains_arabic("cargo build مرحباً"));
    assert!(!contains_arabic("hello world 123"));

    assert!(contains_rtl_or_bidi_trigger("שלום"));
    assert!(contains_rtl_or_bidi_trigger("hello \u{202E}world"));
    assert_eq!(mirror_bracket('('), ')');
    assert_eq!(mirror_bracket('«'), '»');
    assert!(!normalize_logical("مرحباً").is_empty());
    assert_eq!(grapheme_clusters("مَرْحَبًا").len(), 5);
}

#[test]
fn contextual_shaper_joins_arabic_forms_ligatures_and_fixes_06c3() {
    let shaped = shape_arabic("لا");
    assert_eq!(shaped, "\u{FEFB}"); // Isolated Lam-Alef

    let connected_la = shape_arabic_detailed("بلا");
    assert_eq!(connected_la.logical_text, "بلا");
    assert_eq!(connected_la.glyphs.len(), 2);
    assert!(connected_la.glyphs[1].is_ligature);
    assert_eq!(
        connected_la.shaped_text.chars().collect::<Vec<_>>(),
        vec!['\u{FE91}', '\u{FEFC}']
    );

    let salam = shape_arabic("سلام");
    assert_eq!(
        salam.chars().collect::<Vec<_>>(),
        vec!['\u{FEB3}', '\u{FEFC}', '\u{FEE1}']
    );

    // Diacritics must be preserved and must not break joining.
    let with_fatha = shape_arabic("سَلَام");
    assert!(with_fatha.contains('\u{064E}'));
    assert!(with_fatha.contains('\u{FEFC}'));

    // Extended Persian/Urdu letters shape cleanly.
    let persian = shape_arabic("پچ");
    assert_eq!(
        persian.chars().collect::<Vec<_>>(),
        vec!['\u{FB58}', '\u{FB7B}']
    );

    // U+06C3 (Teh Marbuta Goal) must NOT be mapped to U+FBA4/U+FBA5 (Heh with Yeh Above).
    let teh_goal = shape_arabic("\u{06C3}");
    assert_eq!(teh_goal, "\u{06C3}");
    assert_eq!(shape_arabic("\u{06C0}"), "\u{FBA4}");

    // ZWNJ breaks joining.
    let zwnj = shape_arabic("ب\u{200C}ب");
    let zwnj_chars: Vec<char> = zwnj.chars().collect();
    assert_eq!(zwnj_chars[0], '\u{FE8F}'); // isolated Beh
    assert_eq!(zwnj_chars[2], '\u{FE8F}'); // isolated Beh
}

#[test]
fn bidi_layout_matrix_preserves_logical_order_and_clusters() {
    let cases = [
        "مرحبا بالعالم",
        "Hello مرحبا 123",
        "المستخدم: Hayder",
        r"C:\Users\Hayder\Desktop",
        "اكتب الأمر التالي: Get-ChildItem",
        r"مرحبا Hello 123 C:\Users\Hayder\Desktop",
        "السَّلَامُ عَلَيْكُمْ وَرَحْمَةُ اللَّهِ",
        "العدد ١٢٣٤٥ و 67890",
        "الموقع: https://learn.microsoft.com/windows",
        "النص (بين أقواس) [ومربعات]",
        "Hello (مرحبا) العالم",
        "🚀 مرحبًا بالعالم",
        "بِسْمِ اللَّهِ الرَّحْمَٰنِ الرَّحِيمِ",
        "git commit -m \"إصلاح العرض العربي\"",
        "پژوهش ڤہ کوردی",
    ];
    for input in cases {
        let layout = VisualLineLayout::from_logical(input, None);
        let char_count = input.chars().count();
        assert_eq!(layout.visual_to_logical.len(), char_count, "input={input}");
        assert_eq!(layout.logical_to_visual.len(), char_count, "input={input}");
        let full = layout.extract_logical_selection(input, 0, char_count);
        assert_eq!(full, input, "round-trip failed for input={input}");
    }

    // Selecting base char 'ب' expands to its full grapheme cluster including combining Fathatan.
    let diac = "مرحبًا";
    let aligned = VisualLineLayout::extract_logical_range_cluster_aligned(diac, 0, 4);
    assert_eq!(aligned, "مرحبً");

    // Partial selection of Arabic+English recovers natural order.
    let mixed = "مرحبا Rust";
    let layout = VisualLineLayout::from_logical(mixed, Some(true));
    assert!(layout.is_rtl_base);
    let g_start = layout.logical_to_visual[6];
    let g_end = layout.logical_to_visual[9];
    let (lo, hi) = (g_start.min(g_end), g_start.max(g_end) + 1);
    assert_eq!(layout.extract_logical_selection(mixed, lo, hi), "Rust");
}
