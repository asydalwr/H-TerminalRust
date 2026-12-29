# Arabic RTL & Advanced Unicode Implementation — H-TerminalRust

## Core Invariant: Logical Text Order Preservation

H-TerminalRust strictly separates **logical storage** from **visual presentation**:

1. **Terminal buffers** (`hterminal-engine/src/buffer.rs`) store characters in original logical Unicode order.
2. **Shell input** (`InputEncoder`) transmits original logical UTF-8 bytes directly to the PTY — commands are never reversed.
3. **Search, history, and export** operate exclusively on logical Unicode strings.
4. **Copy/paste** maps visual cell-column selections back to original logical order via `VisualLineLayout::extract_logical_selection_by_cell_cols`.

## Pipeline Architecture

```
PTY UTF-8 stream
  → VtParser (fragmented multi-byte safe; ground ASCII fast path)
  → TerminalState (base char + combining attachment cap; wide-char pairs; revision++)
  → TerminalLine (logical Unicode preserved)
  → GpuRenderer:
      • Pure ASCII row  → cell-aligned monospaced glyph placement (fast path)
      • Non-ASCII / RTL → VisualLineLayout (UAX #9 via unicode-bidi)
                        → cosmic-text (HarfBuzz/rustybuzz OpenType GSUB/GPOS)
                        → swash rasterization → dynamic wgpu glyph atlas
                        → 512-entry LRU cache keyed by line revision
```

## Key Components

| Module | Responsibilities |
| --- | --- |
| `crates/hterminal-arabic/src/unicode.rs` | Arabic, Arabic Supplement, Extended-A/B/C (`0x10EC0..=0x10EFF`), Presentation Forms, Arabic-Indic digits, Arabic punctuation, combining/Quranic/VS/skin-tone/bidi marks, NFC normalization, extended grapheme cluster spans (`unicode-segmentation`). |
| `crates/hterminal-arabic/src/shaper.rs` | Contextual isolated/initial/medial/final joining forms, Lam-Alef ligatures, Persian/Urdu/Maghrebi (`U+06A8`) letters, `ShapedGlyph`/`ShapedArabicResult` span output. Fixes the historical `U+06C3` (Teh Marbuta Goal) collision with `U+06C0`. |
| `crates/hterminal-arabic/src/bidi.rs` | UAX #9 paragraph detection (`detect_paragraph_direction`), `VisualRun` segmentation, grapheme-cluster-safe RTL reversal (keeps diacritics and ZWJ emoji intact), bracket mirroring (visual only), `visual_to_logical` & `logical_to_visual` maps, and `extract_logical_selection_by_cell_cols` (`unicode-width`). |
| `crates/hterminal-app/src/renderer.rs` | Hybrid ASCII cell-aligned + `cosmic-text` HarfBuzz/rustybuzz shaping, byte-to-base-cell color mapping (fixes color shift on combining marks), configured `arabic_fallback_font_family`, 512-entry LRU shaping cache. |

## Verification Matrix (`tests/arabic/arabic_matrix.rs`)

All 20 scenarios run automatically under `cargo test --workspace` (passed **20/20** on Linux x86_64):

1. Basic Arabic words (`s01`)
2. Long Arabic sentences (`s02`)
3. Arabic mixed with English (`s03`)
4. Arabic mixed with ASCII & Arabic-Indic numbers (`s04`)
5. Arabic punctuation (`s05`)
6. Parentheses & brackets mirroring with logical recovery (`s06`)
7. Combining marks / Tashkeel diacritics (`s07`)
8. Extended Arabic characters incl. `U+06C3` vs `U+06C0` & `U+10EC2` (`s08`)
9. Quranic annotation marks (`s09`)
10. Arabic terminal prompts (`s10`)
11. Arabic command input & bracketed paste normalization (`s11`)
12. Arabic command output fed 1 byte at a time through `VtParser` (`s12`)
13. Shell history recording & suggestion lookup (`s13`)
14. Cursor column advancement across combining marks (`s14`)
15. Mixed-direction partial selection (`s15`)
16. Copy/paste round-trip & Arabic paste guard message (`s16`)
17. Long Arabic scrolling output & scrollback search (`s17`)
18. Soft-wrap resize reflow preserving Arabic logical text (`s18`)
19. Multi-font `cosmic-text` HarfBuzz/rustybuzz shaping (`s19`)
20. ZWJ emoji sequences mixed with Arabic (`s20`)

## Known Limitations & Visual Verification Status

- **Headless container limitation**: Automated unit/integration tests verify logical invariants, BiDi round-trips, cluster boundaries, VT parsing, and `cosmic-text` glyph output. **Interactive visual screenshot inspection on physical Linux (Wayland/X11) and Windows (DirectWrite/wgpu) displays has not yet been performed in this headless Linux VM.**
- **Font coverage**: Rendering quality for Quranic marks and Extended-C characters depends on installed system fonts (e.g., `Noto Sans Arabic`, `Amiri`, `DejaVu Sans`, `FreeSerif`).
- **Complex interactive shells**: Full interactive cursor navigation inside Arabic ZLE/Readline/PowerShell PSReadLine prompts still requires live desktop manual testing across `bash`, `zsh`, and `pwsh`.
