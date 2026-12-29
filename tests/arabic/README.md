# Arabic RTL & Unicode Regression Suite

This directory contains the deterministic 20-scenario regression suite covering Arabic bidirectional layout (UAX #9), contextual shaping, combining marks/diacritics, Quranic marks, extended Arabic letters, terminal VT parsing, cursor mapping, grapheme-safe selection, copy/paste round-trip, history, scrollback search, resize reflow, OpenType shaping via `cosmic-text` (`rustybuzz`), and ZWJ emoji mixed with Arabic.

## Running

```bash
cargo test -p hterminal-app --test arabic_matrix
```

Or as part of the full workspace suite:

```bash
cargo test --workspace
```

## Notes on Visual Verification

Automated tests in this directory verify logical-text preservation, BiDi mappings, cluster-safe extraction, VT/buffer invariants, and `cosmic-text` glyph production. They do **not** replace manual screenshot inspection on real Windows and Linux desktop displays (see `docs/ARABIC_RTL_IMPLEMENTATION.md`).
