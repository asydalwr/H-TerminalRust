//! Real, reproducible micro-benchmarks for H-TerminalRust core hot paths.
//!
//! Marked `#[ignore]` so regular `cargo test --workspace` stays fast. Run in release mode:
//!   cargo test --release -p hterminal-app --test perf_bench -- --ignored --nocapture

use cosmic_text::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping};
use hterminal_arabic::{shape_arabic, VisualLineLayout};
use hterminal_engine::{TerminalState, VtParser};
use std::time::Instant;

#[test]
#[ignore]
fn bench_vt_throughput_arabic_shaping_and_resize() {
    // 1. VT parser throughput — plain ASCII + SGR truecolor
    let chunk_ascii = b"\x1b[38;2;56;189;248mINFO\x1b[0m 2026-12-29 request_id=abc123 status=200 latency=4ms path=/api/v1/health\r\n";
    let mut payload_ascii = Vec::with_capacity(chunk_ascii.len() * 20_000);
    for _ in 0..20_000 {
        payload_ascii.extend_from_slice(chunk_ascii);
    }
    let mut term = TerminalState::new(120, 40, 10_000);
    let mut parser = VtParser::new();
    let t0 = Instant::now();
    let _ = parser.process_bytes(&payload_ascii, &mut term);
    let dt_ascii = t0.elapsed();
    let mb_ascii = payload_ascii.len() as f64 / (1024.0 * 1024.0);
    println!(
        "VT_ASCII_SGR: {:.2} MiB in {:.3} s => {:.2} MiB/s",
        mb_ascii,
        dt_ascii.as_secs_f64(),
        mb_ascii / dt_ascii.as_secs_f64()
    );

    // 2. VT parser throughput — mixed Arabic + UTF-8
    let chunk_ar =
        "الحالة: تم تشغيل الطرفية بنجاح — Cargo build OK 2026-12-29 (السَّلَامُ عَلَيْكُمْ)\r\n".as_bytes();
    let mut payload_ar = Vec::with_capacity(chunk_ar.len() * 10_000);
    for _ in 0..10_000 {
        payload_ar.extend_from_slice(chunk_ar);
    }
    let mut term_ar = TerminalState::new(120, 40, 10_000);
    let mut parser_ar = VtParser::new();
    let t1 = Instant::now();
    let _ = parser_ar.process_bytes(&payload_ar, &mut term_ar);
    let dt_ar = t1.elapsed();
    let mb_ar = payload_ar.len() as f64 / (1024.0 * 1024.0);
    println!(
        "VT_ARABIC_UTF8: {:.2} MiB in {:.3} s => {:.2} MiB/s",
        mb_ar,
        dt_ar.as_secs_f64(),
        mb_ar / dt_ar.as_secs_f64()
    );

    // 3. Scrollback search over 10,000 lines
    let t_s = Instant::now();
    let hits = term.active_buffer().search("status=200", false);
    let dt_s = t_s.elapsed();
    println!(
        "SCROLLBACK_SEARCH_10K: {} hits in {:.3} ms",
        hits.len(),
        dt_s.as_secs_f64() * 1000.0
    );

    // 4. Resize reflow across 40x120 -> 40x80 -> 40x120
    let t_r = Instant::now();
    for _ in 0..10 {
        term_ar.resize(80, 40);
        term_ar.resize(120, 40);
    }
    let dt_r = t_r.elapsed();
    println!(
        "RESIZE_REFLOW_20X: {:.3} ms total ({:.3} ms/resize)",
        dt_r.as_secs_f64() * 1000.0,
        dt_r.as_secs_f64() * 1000.0 / 20.0
    );

    // 5. Arabic BiDi + fallback shaper throughput (10,000 lines)
    let line = "مرحباً بالعالم! السَّلَامُ عَلَيْكُمْ | git status في ~/مشروع_رست 2026";
    let t_b = Instant::now();
    let mut acc = 0usize;
    for _ in 0..10_000 {
        let layout = VisualLineLayout::from_logical(line, None);
        acc += layout.visual_text.len();
    }
    let dt_b = t_b.elapsed();
    println!(
        "ARABIC_BIDI_10K: {:.3} ms ({:.3} us/line) [chk={acc}]",
        dt_b.as_secs_f64() * 1000.0,
        dt_b.as_secs_f64() * 1_000_000.0 / 10_000.0
    );

    let t_sh = Instant::now();
    let mut acc_sh = 0usize;
    for _ in 0..10_000 {
        acc_sh += shape_arabic(line).len();
    }
    let dt_sh = t_sh.elapsed();
    println!(
        "ARABIC_SHAPER_10K: {:.3} ms ({:.3} us/line) [chk={acc_sh}]",
        dt_sh.as_secs_f64() * 1000.0,
        dt_sh.as_secs_f64() * 1_000_000.0 / 10_000.0
    );

    // 6. cosmic-text (HarfBuzz/rustybuzz) shaping latency (1,000 lines)
    let mut font_system = FontSystem::new();
    let mut buf = Buffer::new(&mut font_system, Metrics::new(15.0, 21.0));
    buf.set_size(&mut font_system, Some(960.0), Some(40.0));
    let t_ct = Instant::now();
    let mut glyph_total = 0usize;
    for _ in 0..1_000 {
        buf.set_text(
            &mut font_system,
            line,
            Attrs::new().family(Family::Monospace),
            Shaping::Advanced,
        );
        buf.shape_until_scroll(&mut font_system, false);
        glyph_total += buf.layout_runs().map(|r| r.glyphs.len()).sum::<usize>();
    }
    let dt_ct = t_ct.elapsed();
    println!(
        "COSMIC_TEXT_ARABIC_1K: {:.3} ms ({:.3} us/line) [glyphs={glyph_total}]",
        dt_ct.as_secs_f64() * 1000.0,
        dt_ct.as_secs_f64() * 1_000_000.0 / 1_000.0
    );
}
