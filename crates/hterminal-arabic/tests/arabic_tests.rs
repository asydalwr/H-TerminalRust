use hterminal_arabic::{
    contains_arabic, contains_rtl_or_bidi_trigger, is_arabic_block, is_arabic_diacritic,
    is_arabic_letter, is_combining_mark, mirror_bracket, shape_arabic, VisualLineLayout,
};

#[test]
fn unicode_classification_covers_extended_blocks_and_diacritics() {
    assert!(is_arabic_block('م'));
    assert!(is_arabic_block('\u{0870}')); // Extended-B
    assert!(is_arabic_letter('س'));
    assert!(is_arabic_letter('پ')); // Persian Peh
    assert!(is_arabic_letter('گ')); // Persian Gaf
    assert!(!is_arabic_letter('\u{064E}')); // Fatha is a diacritic, not a base letter

    assert!(is_arabic_diacritic('\u{064E}')); // Fatha
    assert!(is_combining_mark('\u{0651}')); // Shadda
    assert!(is_combining_mark('\u{0301}')); // Combining acute

    assert!(contains_arabic("cargo build مرحباً"));
    assert!(!contains_arabic("hello world 123"));

    assert!(contains_rtl_or_bidi_trigger("שלום"));
    assert!(contains_rtl_or_bidi_trigger("hello \u{202E}world"));
    assert_eq!(mirror_bracket('('), ')');
    assert_eq!(mirror_bracket('«'), '»');
}

#[test]
fn contextual_shaper_joins_arabic_and_forms_lam_alef() {
    let shaped = shape_arabic("لا");
    assert_eq!(shaped, "\u{FEFB}"); // Isolated Lam-Alef

    let connected_la = shape_arabic("بلا");
    assert_eq!(connected_la.chars().collect::<Vec<_>>(), vec!['\u{FE91}', '\u{FEFC}']);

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
    assert_eq!(persian.chars().collect::<Vec<_>>(), vec!['\u{FB58}', '\u{FB7B}']);
}

#[test]
fn bidi_layout_reorders_mixed_text_and_extracts_logical_selection() {
    let logical = "مرحبا Rust";
    let layout = VisualLineLayout::from_logical(logical, Some(true));
    assert!(layout.is_rtl_base);
    assert_eq!(layout.visual_to_logical.len(), logical.chars().count());

    // Selecting the entire visual line must recover the exact original logical string.
    let full = layout.extract_logical_selection(logical, 0, layout.visual_to_logical.len());
    assert_eq!(full, logical);

    // Pure LTR fast path preserves identity mapping.
    let ltr = "echo hello";
    let ltr_layout = VisualLineLayout::from_logical(ltr, None);
    assert!(!ltr_layout.is_rtl_base);
    assert_eq!(ltr_layout.visual_text, ltr);
}
