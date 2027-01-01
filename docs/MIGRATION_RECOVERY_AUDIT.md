# Migration Recovery Audit — H-TerminalRust

> Target repository: `https://github.com/asydalwr/H-TerminalRust.git`  
> Reference repository (read-only): `https://github.com/asydalwr/H-Terminal.git`  
> Branch created: `migration/rust-native-finalization` (branched safely from `main` @ `49f5d84`, tag `v3.0.0`)  
> Working tree at start: clean, zero untracked/modified files.  
> Toolchain: `rustc 1.100.0`, `cargo 1.100.0`, `x86_64-unknown-linux-gnu` (Ubuntu 24.04, glibc 2.39).

## 1. Initial Repository State

`H-TerminalRust` already underwent a prior Rust v3.0 rewrite (`05844af`, `49f5d84`). There are **no C#/.cs/.csproj/.sln/WPF/Avalonia production files** remaining in `H-TerminalRust`; all application code is pure Rust in a 5-crate workspace:
- `crates/hterminal-core`
- `crates/hterminal-arabic`
- `crates/hterminal-engine`
- `crates/hterminal-pty`
- `crates/hterminal-app`

GitHub Actions history confirms `CI & Release (H-TerminalRust)` passed on `v3.0.0` (both Linux x64 and Windows x64 jobs on 2026-12-27).

## 2. Baseline Verification Results (Before Modifications)

| Check | Result | Details |
| --- | --- | --- |
| `cargo check --workspace --all-targets` | **PASS** | 0 errors (1m 03s cold compile) |
| `cargo test --workspace` | **PASS** | 21 passed, 0 failed (`hterminal-arabic`: 3, `hterminal-core`: 9, `hterminal-engine`: 8, `hterminal-pty`: 1, `hterminal-app`: 0) |
| `cargo clippy --workspace --all-targets -- -D warnings` | **FAIL** | Loop-index lint in `hterminal-arabic/src/bidi.rs`, `sort_by_key` lint in `hterminal-core/src/history.rs` (stopped before checking downstream crates) |
| `cargo fmt --all -- --check` | **FAIL** | Formatting diffs in multiple files |
| `cargo audit` / `cargo deny` | **NOT INSTALLED** | Will install or audit via `Cargo.lock` / advisory check where network permits |

## 3. Module Classification Inventory

| Module / File | Classification | Evidence & Action |
| --- | --- | --- |
| `crates/hterminal-core/src/color.rs` | `VERIFIED` | Clean sRGB→linear, ANSI16/256/Truecolor, hex parsing (`#RGB`, `#RRGGBB`, `#RRGGBBAA`). Unit tested. |
| `crates/hterminal-core/src/export.rs` | `VERIFIED` | XSS-safe HTML export with color validation, dynamic-fence Markdown export, symlink refusal, `0600` perms. |
| `crates/hterminal-core/src/logger.rs` | `VERIFIED` | Local JSONL logger, 5 MB rotation, control-char scrubbing, symlink check, `0600`/`0700` Unix permissions. |
| `crates/hterminal-core/src/paths.rs` | `REPAIR` | Good base; needs `$USERPROFILE` Unix compatibility fallback and legacy `HTerminal` config path detection for seamless migration from v1/v2. |
| `crates/hterminal-core/src/security.rs` | `REPAIR` | Strong paste breakout, OSC 8 URL allowlist, UNC & shell-sub guards. Needs background image extension allowlist, Windows shell argument quoting helper, and bilingual (EN/AR) messages. |
| `crates/hterminal-core/src/history.rs` | `REPAIR` | Secret filtering & atomic write work, but fails clippy (`sort_by_key`), lacks `clear()`, `recent()`, and `timestamp_utc` metadata from original `HistoryService`. |
| `crates/hterminal-core/src/theme.rs` | `REPAIR` | Built-in themes present, but missing legacy v2 theme ID aliases (`dark-fluent`, `light-fluent`, `arabic-midnight`). |
| `crates/hterminal-core/src/settings.rs` | `REPAIR` | Atomic save, bounds clamping, symlink/size caps, and dangerous-field import stripping are sound. Missing v1/v2 PascalCase JSON import migration, backup-before-migration, `background_image_opacity`, `backdrop`, `telemetry_enabled` (false), `ui_language`. Also `core_tests.rs:164` passes `dir.join("settings.json")` instead of `dir`. |
| `crates/hterminal-core/src/session_restore.rs` | `REBUILD` (missing) | Not present in v3.0. Implement recursive `SavedPaneState` tree persistence (`session.json`) matching original `SessionRestoreService`. |
| `crates/hterminal-core/src/profiles.rs` | `REBUILD` (missing) | Not present in v3.0. Implement `ProfileService` merging user profiles + auto-discovered shells. |
| `crates/hterminal-arabic/src/unicode.rs` | `REPAIR` | Good blocks/diacritics. Add Arabic-Indic digits, punctuation, NFC normalization, Extended-C (`0x10EC0..`), and grapheme-cluster segmentation (`unicode-segmentation`). |
| `crates/hterminal-arabic/src/shaper.rs` | `REPAIR` | Bug: `U+06C3` (Teh Marbuta Goal) mistakenly mapped to `U+FBA4`/`U+FBA5` (which belong to `U+06C0`). Add `ShapedArabicResult` with logical-to-shaped span map while retaining `shape_arabic(&str)`. |
| `crates/hterminal-arabic/src/bidi.rs` | `REPAIR` | Clippy lint on byte-to-char loop. Missing `logical_to_visual` map, `VisualRun` segments, grapheme-cluster-aligned selection extraction, and technical LTR path/URL protection. |
| `crates/hterminal-engine/src/cell.rs` | `REPAIR` | Add `DOUBLE_UNDERLINE`, `CURLY_UNDERLINE`, and tighten `is_empty()` to check attributes/colors/hyperlinks. |
| `crates/hterminal-engine/src/parser.rs` | `REPAIR` | Bug: ISO 8613-6 `:` subparameter parsing splits `38:2::R:G:B` into separate param groups. Drops `csi_intermediates` (breaking `DECSCUSR`) and `ESC` intermediates (breaking DEC line drawing). Add fast ASCII batch path & safe C1 handling. |
| `crates/hterminal-engine/src/state.rs` | `REPAIR` | Bugs: `38:2::R:G:B` arm unreachable (`len >= 5` precedes `len >= 6`); `MAX_HYPERLINKS` wipe invalidates active screen cells. Missing DEC line drawing (`ESC ( 0`/`SO`/`SI`), `DECSCUSR`, `DECOM`, mouse tracking (`1000/1002/1003/1006`), focus reporting (`1004`), variation selectors / emoji skin tones. |
| `crates/hterminal-engine/src/buffer.rs` | `REFACTOR` | Sound core, but lacks wide-char cleanup in `clear_range`/`insert_blank_cells`/`delete_cells`, lacks soft-wrap resize reflow, uses `screen.remove(0)` on scroll, and `search()` drifts column indices on combining/wide chars. Add `revision: u64` per line. |
| `crates/hterminal-engine/src/input.rs` | `REPAIR` | Escape-stripping paste sanitization is great. Add `KeyModifiers` (Shift/Alt/Ctrl xterm param), `Alt+char`, `Alt+Enter`, `Alt+Backspace`, `Ctrl+Backspace`, `Break`, and CRLF/LF→CR paste normalization. |
| `crates/hterminal-platform` (new crate) | `REBUILD` (missing) | Consolidate OS detection, Linux `/etc/os-release`/DE/display server detector, Linux `/etc/shells` usrmerge discovery, Linux `IUTF8` termios + pgrp cleanup, Windows version caps, DWM Mica/Acrylic/Dark/Rounded helper, Windows Job Object kill-on-close, and Windows Registry/WSL shell discovery. |
| `crates/hterminal-pty/src/discovery.rs` | `REFACTOR` | Currently hardcoded lists; delegate to `hterminal-platform` for rich cross-platform discovery. |
| `crates/hterminal-pty/src/session.rs` | `REPAIR` | Clean `portable-pty` wrapper, but needs `IUTF8` termios enforcement on Unix, process-group / Windows Job Object cleanup, `send_signal`, `send_key_with_mods`, `startup_command` support, and bounded non-hanging `Drop`. |
| `crates/hterminal-plugins` (new crate) | `REBUILD` (missing) | Implement safe Rust-native declarative plugin system (`.hterminal-plugin.json` manifest with permission checks, size caps, symlink refusal, API version check) + built-in `SystemDiagnosticsPlugin` and `TimestampInsertPlugin`. No unsafe arbitrary DLL loading. |
| `crates/hterminal-app/src/workspace.rs` | `REFACTOR` | Clean tree model, but remove ugly `clone_ref()` in `split_pane`, support divider ratio updates, tab reordering, tab pinning toggle, duplicate tab, close other tabs, and session snapshot export/restore. |
| `crates/hterminal-app/src/shader.wgsl` | `VERIFIED` | Clean instanced WGSL shader (solid, alpha glyph, RGBA emoji, rounded SDF). Will extend mode 4 for background image texture if added. |
| `crates/hterminal-app/src/renderer.rs` | `REFACTOR` | Working `wgpu` + `cosmic-text` renderer with merged full-height backgrounds. Missing: software adapter fallback, bounded LRU row shaping cache, cell-aligned LTR + OpenType RTL hybrid positioning, combining-mark color indexing fix, SGR bold/italic/underline/double-underline/strikethrough/dim/hidden rendering, configured font & Arabic fallback families, `line_height_multiplier`, `background_opacity`/image, URL underline/hover, and full desktop UI chrome/modals/settings/about rendering. |
| `crates/hterminal-app/src/app.rs` | `REFACTOR` | Missing: multi-window (`Ctrl+Shift+N`), blocking paste confirmation modal, full Search bar (`Aa`, count, Prev/Next), selectable Command Palette with plugin/theme/profile commands, Quick Command Assist bar with history chips, 4-tab Settings dialog, About dialog, Export picker (TXT/HTML/MD), tab drag-and-drop & pinning & context menu, profile dropdown, customizable toolbar, divider dragging, pane context menu, SGR mouse reporting, IME events, Windows/POSIX drop quoting, `scroll_offset`-aware selection, Arabic combining-safe copy, `ZoomReset` to 14.0 (not 14.5), custom themes loading, session restore, and configurable keybindings. |
| `.github/workflows/ci-release.yml` | `REPAIR` | Working v3.0 build/release pipeline. Add `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo audit` (advisory check), Windows portable ZIP, Linux `.rpm`/metainfo/man packaging, and ARM64 build support. |
| `installer/` & `packaging/` | `REPAIR` | Keep `H-TerminalRust.iss` & `.desktop`; add AppStream `metainfo.xml`, `man` page, RPM spec, Arch `PKGBUILD`, Flatpak manifest (Rust-native, no dotnet8 SDK!), and packaging helper scripts. |

## 4. Recovery Strategy

1. **Preserve all 5 existing Rust crates** and their working core logic and branding assets (`assets/branding/`).
2. **Add 2 focused crates** (`hterminal-platform`, `hterminal-plugins`) instead of creating empty placeholder crates — yielding a clean 7-crate workspace with zero circular dependencies.
3. **Fix every defect identified above** across `hterminal-core`, `hterminal-arabic`, `hterminal-engine`, `hterminal-pty`, and `hterminal-app`.
4. **Build comprehensive parity, Arabic 20-case matrix, security, and platform unit tests.**
5. **Run full static checks, tests, release build, and document verified evidence honestly** (clearly separating Linux host runtime verification from Windows CI / compile-only checks).
6. **Complete full bilingual AR/EN documentation** and update `FEATURE_PARITY_MATRIX.md`.
