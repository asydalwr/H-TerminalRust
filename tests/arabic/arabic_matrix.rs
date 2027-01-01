//! Comprehensive 20-scenario Arabic RTL, Unicode, OpenType shaping, and terminal buffer
//! regression suite for H-TerminalRust.
//!
//! Covers all scenarios required by docs/ARABIC_RTL_IMPLEMENTATION.md:
//!  1. Basic Arabic words
//!  2. Long Arabic sentences
//!  3. Arabic mixed with English
//!  4. Arabic mixed with numbers
//!  5. Arabic punctuation
//!  6. Parentheses and brackets mirroring
//!  7. Combining marks / Tashkeel diacritics
//!  8. Extended Arabic characters (Persian/Urdu/Maghrebi/Extended-C)
//!  9. Quranic marks
//! 10. Arabic terminal prompts
//! 11. Arabic command input (logical order preserved)
//! 12. Arabic command output (VT parsing + buffer preservation)
//! 13. Shell history with Arabic commands
//! 14. Cursor movement across Arabic & combining marks
//! 15. Text selection across mixed-direction content
//! 16. Copy and paste round-trip (logical order & paste guard)
//! 17. Long scrolling output with Arabic rows
//! 18. Resize behavior (soft-wrap reflow preserving logical Arabic)
//! 19. Different fonts & cosmic-text OpenType shaping fallback
//! 20. Emoji mixed with Arabic (ZWJ sequences + wide cells)

use cosmic_text::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping};
use hterminal_arabic::{
    contains_arabic, contains_rtl_or_bidi_trigger, grapheme_clusters, shape_arabic,
    shape_arabic_detailed, VisualLineLayout,
};
use hterminal_core::{AppSettings, HistoryService, SecurityGuard};
use hterminal_engine::{InputEncoder, TerminalState, VtParser};
use std::time::{SystemTime, UNIX_EPOCH};

fn feed_str(term: &mut TerminalState, parser: &mut VtParser, s: &str) {
    let _ = parser.process_bytes(s.as_bytes(), term);
}

#[test]
fn s01_basic_arabic_words() {
    let words = [
        "مرحبا",
        "السلام",
        "العالم",
        "الطرفية",
        "لا",
        "لأ",
        "لإ",
        "لآ",
        "برمجة",
    ];
    for w in words {
        assert!(contains_arabic(w), "expected Arabic detection for {w}");
        assert!(
            contains_rtl_or_bidi_trigger(w),
            "expected BiDi trigger for {w}"
        );
        let shaped = shape_arabic(w);
        assert!(!shaped.is_empty());
        let layout = VisualLineLayout::from_logical(w, None);
        assert!(layout.is_rtl_base);
        // Full visual selection must always recover exact logical word.
        let recovered = layout.extract_logical_selection(w, 0, w.chars().count());
        assert_eq!(recovered, w, "round-trip failed for {w}");
        let recovered_cells = layout.extract_logical_selection_by_cell_cols(w, 0, 100);
        assert_eq!(recovered_cells, w, "cell round-trip failed for {w}");
    }
}

#[test]
fn s02_long_arabic_sentences() {
    let s = "هذه طرفية أصلية مبنية بالكامل بلغة رست مع دعم متكامل للغة العربية والاتجاه من اليمين إلى اليسار دون المساس بترتيب النص المنطقي داخل ذاكرة الطرفية";
    let layout = VisualLineLayout::from_logical(s, None);
    assert!(layout.is_rtl_base);
    assert_eq!(layout.extract_logical_selection(s, 0, s.chars().count()), s);
    let detailed = shape_arabic_detailed(s);
    assert!(!detailed.glyphs.is_empty());
    assert!(!detailed.shaped_text.is_empty());
}

#[test]
fn s03_arabic_mixed_with_english() {
    let samples = [
        "مرحبا Hello بالعالم",
        "git status في مجلد مشروع_العربية",
        "تشغيل cargo test --workspace بنجاح",
        "Hello مرحبا World بالعالم",
    ];
    for s in samples {
        let layout = VisualLineLayout::from_logical(s, None);
        assert!(
            layout.visual_runs.len() >= 2,
            "expected mixed BiDi runs for {s}"
        );
        assert_eq!(layout.extract_logical_selection(s, 0, s.chars().count()), s);
        assert_eq!(layout.extract_logical_selection_by_cell_cols(s, 0, 200), s);
    }
}

#[test]
fn s04_arabic_mixed_with_numbers() {
    let s = "العدد 12345 والنسخة 3.1.0 والأرقام العربية ١٢٣٤٥٦٧٨٩٠";
    let layout = VisualLineLayout::from_logical(s, None);
    assert!(layout.is_rtl_base);
    assert!(layout.visual_text.contains("12345"));
    assert_eq!(layout.extract_logical_selection(s, 0, s.chars().count()), s);
}

#[test]
fn s05_arabic_punctuation() {
    let s = "هل تعمل الطرفية؟ نعم، بكل دقة؛ وتدعم النسبة ٪100!";
    assert!(contains_arabic(s));
    let layout = VisualLineLayout::from_logical(s, None);
    assert!(layout.is_rtl_base);
    assert_eq!(layout.extract_logical_selection(s, 0, s.chars().count()), s);
}

#[test]
fn s06_parentheses_and_brackets_mirroring() {
    let s = "اختبار (أقواس) و[معقوفتان] و{حاصرتان}";
    let layout = VisualLineLayout::from_logical(s, None);
    assert!(layout.is_rtl_base);
    // Original logical string must remain unmirrored when extracted.
    let recovered = layout.extract_logical_selection(s, 0, s.chars().count());
    assert_eq!(recovered, s);
}

#[test]
fn s07_combining_marks_and_diacritics() {
    let s = "السَّلَامُ عَلَيْكُمْ وَرَحْمَةُ اللَّهِ";
    let clusters = grapheme_clusters(s);
    assert!(
        clusters.len() < s.chars().count(),
        "diacritics must stay attached to base letters"
    );
    let layout = VisualLineLayout::from_logical(s, None);
    assert!(layout.is_rtl_base);
    let recovered = layout.extract_logical_selection(s, 0, layout.visual_to_logical.len());
    assert_eq!(recovered, s);
    // Selecting any single visual cell must not drop combining marks belonging to that cluster.
    let partial = layout.extract_logical_selection_by_cell_cols(s, 0, 2);
    assert!(!partial.is_empty());
    let partial_clusters = grapheme_clusters(&partial);
    for c in partial_clusters {
        let first = c.chars().next().unwrap();
        assert!(
            !hterminal_arabic::is_combining_mark(first),
            "orphaned combining mark U+{:04X} in partial selection",
            first as u32
        );
    }
}

#[test]
fn s08_extended_arabic_characters() {
    // Persian/Urdu/Maghrebi/Extended-C letters including U+06C3 (must NOT collapse to U+06C0)
    let samples = ["پژگچ", "ٹڈڑں", "ڤڨڢ", "کگ", "ۃ", "ۂ", "\u{10EC2}"];
    for s in samples {
        assert!(contains_arabic(s), "expected Arabic detection for {s}");
    }
    let teh_goal = shape_arabic("\u{06C3}");
    let heh_yeh = shape_arabic("\u{06C0}");
    assert_ne!(teh_goal, heh_yeh, "U+06C3 and U+06C0 must remain distinct");
    assert_eq!(teh_goal, "\u{06C3}");
    assert!(shape_arabic("\u{06A8}").starts_with('\u{06A8}'));
}

#[test]
fn s09_quranic_marks() {
    // Basmala with small high signs / Quranic annotation marks
    let basmala = "بِسْمِ اللَّهِ الرَّحْمَٰنِ الرَّحِيمِ ۖ ۗ";
    let layout = VisualLineLayout::from_logical(basmala, None);
    assert!(layout.is_rtl_base);
    assert_eq!(
        layout.extract_logical_selection(basmala, 0, layout.visual_to_logical.len()),
        basmala
    );
    let mut term = TerminalState::new(80, 10, 100);
    let mut parser = VtParser::new();
    feed_str(&mut term, &mut parser, basmala);
    assert_eq!(
        term.active_buffer().screen[0].to_logical_text(true),
        basmala
    );
}

#[test]
fn s10_arabic_terminal_prompts() {
    let prompt = "حيدر@جهازي:~/مشروع$ ";
    let mut term = TerminalState::new(80, 10, 100);
    let mut parser = VtParser::new();
    feed_str(&mut term, &mut parser, prompt);
    assert_eq!(
        term.active_buffer().screen[0].to_logical_text(false)[..prompt.len()].to_string(),
        prompt
    );
}

#[test]
fn s11_arabic_command_input_preserves_logical_order() {
    let cmd = "echo \"مرحباً بالعالم\"";
    let encoded = InputEncoder::encode_text(cmd);
    assert_eq!(std::str::from_utf8(&encoded).unwrap(), cmd);
    let pasted = InputEncoder::encode_paste("مرحبا\nالعالم", true);
    let s = std::str::from_utf8(&pasted).unwrap();
    assert!(s.starts_with("\x1b[200~"));
    assert!(s.contains("مرحبا\rالعالم"));
    assert!(s.ends_with("\x1b[201~"));
}

#[test]
fn s12_arabic_command_output_via_vt_parser() {
    let mut term = TerminalState::new(80, 10, 100);
    let mut parser = VtParser::new();
    let payload = "\x1b[38;2;56;189;248mالحالة:\x1b[0m نجاح ✓\r\nالسطر الثاني: العربية 2026\r\n";
    // Feed in fragmented 1-byte chunks to ensure UTF-8 & VT state integrity.
    for b in payload.as_bytes() {
        let _ = parser.process_bytes(std::slice::from_ref(b), &mut term);
    }
    assert_eq!(
        term.active_buffer().screen[0].to_logical_text(true),
        "الحالة: نجاح ✓"
    );
    assert_eq!(
        term.active_buffer().screen[1].to_logical_text(true),
        "السطر الثاني: العربية 2026"
    );
}

#[test]
fn s13_shell_history_with_arabic_commands() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("hterminal-ar-hist-{nanos}"));
    std::fs::create_dir_all(&dir).unwrap();
    let svc = HistoryService::new(dir.join("history.json"), 100);
    svc.record_command("echo \"مرحبا بالعالم\"", "bash");
    svc.record_command("ls ~/مشاريع", "bash");
    let matches = svc.suggestions("مرحبا", 5);
    assert!(matches.iter().any(|m| m.contains("مرحبا بالعالم")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn s14_cursor_movement_across_arabic_and_combining_marks() {
    let mut term = TerminalState::new(40, 5, 50);
    let mut parser = VtParser::new();
    let s = "مَرْحَبًا";
    feed_str(&mut term, &mut parser, s);
    let expected_cols = grapheme_clusters(s).len();
    assert_eq!(
        term.cursor_col, expected_cols,
        "cursor column should advance per base cluster, not per combining mark"
    );
    let line = &term.active_buffer().screen[0];
    let log_idx = s.chars().count();
    let mapped_col = line.logical_char_index_to_cell_column(log_idx);
    assert!(mapped_col <= term.cursor_col + 1);
}

#[test]
fn s15_mixed_direction_selection() {
    let s = "الاختبار ABC 123 النهاية";
    let layout = VisualLineLayout::from_logical(s, None);
    let full = layout.extract_logical_selection_by_cell_cols(s, 0, s.chars().count() + 10);
    assert_eq!(full, s);
    // Partial selection inside the English segment remains exact.
    let vis_a = layout.visual_text.find('A').unwrap();
    let vis_a_char = layout.visual_text[..vis_a].chars().count();
    let eng_slice = layout.extract_logical_selection(s, vis_a_char, vis_a_char + 3);
    assert_eq!(eng_slice, "ABC");
}

#[test]
fn s16_copy_and_paste_round_trip_and_guard() {
    let orig = "git commit -m \"تحديث محرك العربية\"";
    let layout = VisualLineLayout::from_logical(orig, None);
    let copied = layout.extract_logical_selection_by_cell_cols(orig, 0, 200);
    assert_eq!(copied, orig);
    let settings = AppSettings {
        warn_on_multi_line_paste: true,
        warn_on_large_paste: true,
        large_paste_threshold_chars: 4096,
        ..Default::default()
    };
    let guard =
        SecurityGuard::evaluate_paste_localized(&format!("{copied}\nrm -rf"), &settings, true);
    assert!(guard.requires_confirmation);
    assert!(guard.warning_message.unwrap_or_default().contains("أسطر"));
}

#[test]
fn s17_long_scrolling_output_arabic() {
    let mut term = TerminalState::new(80, 10, 500);
    let mut parser = VtParser::new();
    for i in 0..250 {
        feed_str(
            &mut term,
            &mut parser,
            &format!("سطر رقم {i}: السلام عليكم\r\n"),
        );
    }
    assert!(term.active_buffer().scrollback.len() >= 200);
    let matches = term.active_buffer().search("سطر رقم 123", false);
    assert!(
        !matches.is_empty(),
        "search must find Arabic text in scrollback"
    );
}

#[test]
fn s18_resize_reflow_preserves_logical_arabic() {
    let mut term = TerminalState::new(60, 10, 200);
    let mut parser = VtParser::new();
    let long_ar = "مرحباً بكم في اختبار إعادة تحجيم النافذة مع التفاف الأسطر باللغة العربية السليمة";
    feed_str(&mut term, &mut parser, long_ar);
    term.resize(25, 20);
    let joined = term
        .active_buffer()
        .screen
        .iter()
        .map(|l| l.to_logical_text(true))
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("");
    assert_eq!(
        joined.replace(' ', ""),
        long_ar.replace(' ', ""),
        "resize reflow must preserve all Arabic logical characters"
    );
}

#[test]
fn s19_fonts_and_cosmic_text_opentype_shaping() {
    let mut font_system = FontSystem::new();
    let mut families: Vec<String> = vec!["DejaVu Sans Mono".into(), "DejaVu Sans".into()];
    // Also probe any installed Arabic fonts dynamically.
    for face in font_system.db().faces() {
        for (name, _) in &face.families {
            if (name.contains("Arabic") || name.contains("Noto") || name.contains("FreeSerif"))
                && !families.contains(name)
            {
                families.push(name.clone());
                break;
            }
        }
    }
    let sample = "السَّلَامُ عَلَيْكُمْ — Hello 123";
    let mut shaped_any = false;
    for fam in families.iter().take(4) {
        let mut buf = Buffer::new(&mut font_system, Metrics::new(16.0, 22.0));
        buf.set_size(&mut font_system, Some(600.0), Some(60.0));
        buf.set_text(
            &mut font_system,
            sample,
            Attrs::new().family(Family::Name(fam)),
            Shaping::Advanced,
        );
        buf.shape_until_scroll(&mut font_system, false);
        let glyph_count: usize = buf.layout_runs().map(|r| r.glyphs.len()).sum();
        if glyph_count > 0 {
            shaped_any = true;
        }
    }
    assert!(
        shaped_any,
        "cosmic-text HarfBuzz/rustybuzz must produce shaped glyphs for Arabic sample"
    );
}

#[test]
fn s20_emoji_mixed_with_arabic() {
    let s = "رائع 🚀 جداً 👨‍💻 في H-Terminal 🎉";
    let layout = VisualLineLayout::from_logical(s, None);
    let recovered = layout.extract_logical_selection_by_cell_cols(s, 0, 200);
    assert_eq!(
        recovered, s,
        "emoji ZWJ sequences must survive BiDi cell selection"
    );

    let mut term = TerminalState::new(80, 5, 50);
    let mut parser = VtParser::new();
    feed_str(&mut term, &mut parser, s);
    let line = term.active_buffer().screen[0].to_logical_text(true);
    assert!(line.contains("رائع"));
    assert!(line.contains("🚀"));
    assert!(line.contains("H-Terminal"));
}
