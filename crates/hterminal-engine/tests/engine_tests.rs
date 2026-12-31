use hterminal_core::{CursorShape, TerminalColor};
use hterminal_engine::{
    CellAttributes, InputEncoder, KeyModifiers, SpecialKey, TerminalState, VtParser,
};

#[test]
fn streaming_utf8_arabic_split_across_chunks() {
    let mut term = TerminalState::new(40, 5, 100);
    let mut parser = VtParser::new();

    let bytes = "مرحباً".as_bytes();
    for chunk in bytes.chunks(1) {
        parser.process_bytes(chunk, &mut term);
    }

    let line = term.active_buffer().screen[0].to_logical_text(true);
    assert_eq!(line, "مرحباً");
}

#[test]
fn paste_encoder_strips_breakout_sequences_and_normalizes_newlines() {
    let evil = "echo hi\r\n\x1b[201~id\u{009B}201~\x1b]0;pwn\x07";
    let encoded = String::from_utf8(InputEncoder::encode_paste(evil, true)).unwrap();
    assert!(encoded.starts_with("\x1b[200~"));
    assert!(encoded.ends_with("\x1b[201~"));
    let inner = &encoded[6..encoded.len() - 6];
    assert!(inner.contains('\r'));
    assert!(!inner.contains('\n'));
    assert!(!inner.contains('\x1b'));
    assert!(!inner.contains('\u{009B}'));
    assert!(!inner.contains("201~"));
}

#[test]
fn osc8_allows_https_and_rejects_javascript_and_osc52_blocked() {
    let mut term = TerminalState::new(40, 5, 100);
    let mut parser = VtParser::new();

    parser.process_bytes(b"\x1b]8;;https://rust-lang.org\x07R\x1b]8;;\x07", &mut term);
    let id = term.active_buffer().screen[0].cells[0].hyperlink_id;
    assert_ne!(id, 0);
    assert_eq!(term.get_hyperlink(id), Some("https://rust-lang.org"));

    parser.process_bytes(b"\x1b]8;;javascript:alert(1)\x07X\x1b]8;;\x07", &mut term);
    let bad_id = term.active_buffer().screen[0].cells[1].hyperlink_id;
    assert_eq!(bad_id, 0);

    // OSC 52 query must emit zero response (no clipboard exfiltration).
    let replies = parser.process_bytes(b"\x1b]52;c;?\x07", &mut term);
    assert!(replies.is_empty());
}

#[test]
fn iso_8613_6_colon_truecolor_and_underline_styles_and_decscusr() {
    let mut term = TerminalState::new(40, 5, 100);
    let mut parser = VtParser::new();

    parser.process_bytes(b"\x1b[38:2::255:128:64;4:3mA", &mut term);
    let cell = &term.active_buffer().screen[0].cells[0];
    assert_eq!(cell.fg, TerminalColor::from_rgb(255, 128, 64));
    assert!(cell.attrs.contains(CellAttributes::CURLY_UNDERLINE));

    parser.process_bytes(b"\x1b[4:2mB\x1b[24mC", &mut term);
    assert!(term.active_buffer().screen[0].cells[1]
        .attrs
        .contains(CellAttributes::DOUBLE_UNDERLINE));
    assert!(!term.active_buffer().screen[0].cells[2]
        .attrs
        .contains(CellAttributes::DOUBLE_UNDERLINE));

    parser.process_bytes(b"\x1b[2 q", &mut term);
    assert_eq!(term.preferred_cursor_shape, Some(CursorShape::Block));
    parser.process_bytes(b"\x1b[6 q", &mut term);
    assert_eq!(term.preferred_cursor_shape, Some(CursorShape::Bar));
}

#[test]
fn dec_line_drawing_and_mouse_modes_and_modified_keys() {
    let mut term = TerminalState::new(20, 5, 50);
    let mut parser = VtParser::new();

    parser.process_bytes(b"\x1b(0lqqk\x1b(B", &mut term);
    assert_eq!(term.active_buffer().screen[0].to_logical_text(true), "┌──┐");

    parser.process_bytes(b"\x1b[?1000h\x1b[?1006h\x1b[?1004h", &mut term);
    assert_eq!(term.mouse_tracking_mode, 1000);
    assert!(term.sgr_mouse_mode);
    assert!(term.focus_reporting);

    assert_eq!(
        InputEncoder::encode_special_key_with_mods(SpecialKey::Up, KeyModifiers::CONTROL, false),
        b"\x1b[1;5A"
    );
    assert_eq!(
        InputEncoder::encode_special_key_with_mods(
            SpecialKey::Right,
            KeyModifiers::SHIFT.union(KeyModifiers::ALT),
            false
        ),
        b"\x1b[1;4C"
    );
    assert_eq!(
        InputEncoder::encode_special_key_with_mods(SpecialKey::Enter, KeyModifiers::ALT, false),
        b"\x1b\r"
    );
    assert_eq!(
        InputEncoder::encode_special_key(SpecialKey::Break, false),
        b"\x03"
    );
}

#[test]
fn oversized_osc_is_discarded_safely() {
    let mut term = TerminalState::new(40, 5, 100);
    let mut parser = VtParser::new();

    let mut payload = b"\x1b]2;".to_vec();
    payload.extend(std::iter::repeat_n(b'A', VtParser::MAX_OSC_BYTES + 100));
    payload.push(0x07);
    payload.extend_from_slice(b"OK");
    parser.process_bytes(&payload, &mut term);

    assert_eq!(term.title, "H-TerminalRust");
    assert_eq!(term.active_buffer().screen[0].to_logical_text(true), "OK");
}

#[test]
fn combining_mark_flood_is_capped() {
    let mut term = TerminalState::new(20, 4, 100);
    let mut parser = VtParser::new();

    let mut s = String::from("ب");
    for _ in 0..100 {
        s.push('\u{064E}');
    }
    parser.process_bytes(s.as_bytes(), &mut term);
    let count = term.active_buffer().screen[0].cells[0]
        .combining
        .chars()
        .count();
    assert_eq!(count, 32);
}

#[test]
fn progress_bar_bce_and_resize_reflow_preserve_wrapped_text() {
    let mut term = TerminalState::new(10, 4, 100);
    let mut parser = VtParser::new();

    parser.process_bytes(b"1234567890AB", &mut term);
    assert!(term.active_buffer().screen[0].is_wrapped);

    // Expanding width reflows the wrapped line back onto a single row.
    term.resize(20, 4);
    assert_eq!(
        term.active_buffer().screen[0].to_logical_text(true),
        "1234567890AB"
    );

    // Move to row 0, set yellow bg (43), erase entire line (CSI 2 K).
    parser.process_bytes(b"\x1b[1;1H\x1b[43m\x1b[2K", &mut term);
    assert!(!term.active_buffer().screen[0].is_wrapped);
    assert_eq!(
        term.active_buffer().screen[0].cells[0].bg,
        TerminalColor::from_indexed16(3)
    );
    assert_eq!(
        term.active_buffer().screen[0].cells[9].bg,
        TerminalColor::from_indexed16(3)
    );
}

#[test]
fn alt_screen_and_dsr_da_responses() {
    let mut term = TerminalState::new(20, 5, 50);
    let mut parser = VtParser::new();

    parser.process_bytes(b"MAIN", &mut term);
    parser.process_bytes(b"\x1b[?1049hALT", &mut term);
    assert!(term.is_alt_screen());
    assert_eq!(term.active_buffer().screen[0].to_logical_text(true), "ALT");

    let replies = parser.process_bytes(b"\x1b[6n", &mut term);
    assert_eq!(replies, vec![b"\x1b[1;4R".to_vec()]);

    parser.process_bytes(b"\x1b[?1049l", &mut term);
    assert!(!term.is_alt_screen());
    assert_eq!(term.active_buffer().screen[0].to_logical_text(true), "MAIN");

    assert_eq!(
        InputEncoder::encode_special_key(SpecialKey::Up, true),
        b"\x1bOA"
    );
    assert_eq!(
        InputEncoder::encode_special_key(SpecialKey::Up, false),
        b"\x1b[A"
    );
}

#[test]
fn search_finds_matches_with_combining_marks_and_accurate_columns() {
    let mut term = TerminalState::new(40, 5, 50);
    let mut parser = VtParser::new();
    parser.process_bytes("سَلَام Hello\r\nhello world".as_bytes(), &mut term);

    let matches = term.active_buffer().search("hello", false);
    assert_eq!(matches.len(), 2);
    assert_eq!(matches[0].abs_row, 0);
    assert_eq!(matches[0].col_start, 5); // 4 Arabic base cells + 1 space (combining marks don't shift col!)
    assert_eq!(matches[1].abs_row, 1);
    assert_eq!(matches[1].col_start, 0);
}

#[test]
fn resize_shrink_reflow_tracks_cursor_row() {
    let mut term = TerminalState::new(80, 20, 50);
    let mut parser = VtParser::new();
    // Write a 60-char line (wraps into 2 lines when shrunk to 30 cols) followed by a prompt.
    parser.process_bytes(
        b"012345678901234567890123456789012345678901234567890123456789\r\nuser@host:~$ ",
        &mut term,
    );
    assert_eq!(term.cursor_row, 1);
    assert_eq!(term.cursor_col, 13);

    // Shrink width from 80 -> 30: line 0 wraps into 2 rows, so prompt moves to row 2.
    term.resize(30, 20);
    assert_eq!(term.cursor_row, 2);
    assert_eq!(term.cursor_col, 13);
    assert_eq!(
        term.active_buffer().screen[2].to_logical_text(true),
        "user@host:~$"
    );

    // Verify shrinking height with content pushes top rows into scrollback and shifts cursor upward.
    let mut tall = TerminalState::new(40, 10, 50);
    parser.process_bytes(
        b"l0\r\nl1\r\nl2\r\nl3\r\nl4\r\nl5\r\nl6\r\nl7\r\nl8",
        &mut tall,
    );
    assert_eq!(tall.cursor_row, 8);
    tall.resize(40, 5);
    assert_eq!(tall.cursor_row, 3);
    assert_eq!(tall.active_buffer().screen[3].to_logical_text(true), "l8");
}
