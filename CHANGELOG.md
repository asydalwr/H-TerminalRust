# Changelog

All notable changes to **H-TerminalRust** are documented in this file.

## [3.1.0] — 2026-12-29 (Branch: `migration/rust-native-finalization`)

### Added
- **`hterminal-platform` crate**: Linux `/etc/os-release`/DE/Wayland/X11 detection, `/etc/shells` usrmerge deduplication, `enable_pty_iutf8`, `signal_process_group`; Windows `RtlGetVersion`, DWM Mica/Acrylic/Dark/Rounded backdrop, `ChildJobObject` kill-on-close, Registry/WSL shell discovery; shell-free safe URL opener.
- **`hterminal-plugins` crate**: Declarative `.hterminal-plugin.json` manifest loader (API v1, 64 KB limit, symlink refusal, explicit permissions, raw ESC rejection, optional SHA-256 allowlist) with built-in diagnostic and timestamp commands.
- **`hterminal-core`**: `AppMetadata`, `SessionRestoreService` (recursive split tree persistence + legacy PascalCase v2 migration), `ProfileService`, legacy v1/v2 `SettingsService` migration with `settings.json.v{N}.bak` backup-before-migration, bilingual paste guard, image extension allowlist, legacy theme ID aliasing.
- **`hterminal-app`**: Multi-window (`Ctrl+Shift+N`), tab pinning/drag-reorder/middle-click/context menu, draggable split dividers, profile selector dropdown, customizable toolbar, full incremental search bar (`Aa`, count, prev/next), interactive command palette, quick command assist bar, 4-tab Settings modal (including background image path & custom theme hex fields), About modal with Third-Party Notices, blocking paste confirmation modal, export picker (TXT/HTML/MD), pane context menu, IME support, SGR mouse reporting, Ctrl+Click safe URL open, software GPU adapter fallback, and 512-entry LRU row shaping cache.
- **Arabic regression suite**: `tests/arabic/arabic_matrix.rs` covering all 20 required Arabic/BiDi/Unicode/OpenType/terminal scenarios, plus `tests/perf/perf_bench.rs` release-mode micro-benchmark harness.
- **Linux packaging & CI upgrades**: AppStream `metainfo.xml`, `h-terminal.1` man page, RPM `.spec`, Arch `PKGBUILD`, pure-Rust Flatpak manifest (no `dotnet8`), Windows portable ZIP, strict `rustfmt`/`clippy`/RustSec CI gates, and SHA-256 release checksums.
- **Full AR/EN documentation**: `ARCHITECTURE.md`, `ARCHITECTURE_AR.md`, `MIGRATION_RECOVERY_AUDIT.md`, `ORIGINAL_PROJECT_AUDIT.md`, `FEATURE_PARITY_MATRIX.md`, `RUST_MIGRATION_REPORT.md`, `BUILD_GUIDE.md`, `INSTALLATION_WINDOWS.md`, `INSTALLATION_LINUX.md`, `ARABIC_RTL_IMPLEMENTATION.md`, `SECURITY_AUDIT.md`, `PERFORMANCE_REPORT.md`, `TESTING_REPORT.md`, `THIRD_PARTY_NOTICES.md`.

### Fixed
- `hterminal-engine`: ISO 8613-6 `:` subparameter grouping, `38:2::R:G:B` ordering, `csi_intermediates`/`esc_intermediates` forwarding, `DECSCUSR`, DEC Special Graphics (`ESC ( 0`/`B`, `SO`/`SI`), `DECOM`, mouse/focus modes, wide-char pair cleanup, primary-screen soft-wrap resize reflow, live-preserving `OSC 8` hyperlink GC eviction, explicit `OSC 52` ignore/block, combining/wide-aware search columns, modified key encoding.
- `hterminal-arabic`: Fixed `U+06C3` (Teh Marbuta Goal) shaping bug (distinct from `U+06C0`), added Extended-C block, Arabic-Indic digits/punctuation, NFC normalization, grapheme-cluster-safe RTL reversal, `logical_to_visual`, `VisualRun`, and cell-column-aware selection (`extract_logical_selection_by_cell_cols`).
- `hterminal-app`: Fixed `copy_selection` combining/wide-char drift and `scroll_offset` bug, boxed `ModalState::Settings.draft`, prevented Settings Tab 0 footer overlap, fixed `ZoomReset` and cross-platform drop quoting, removed dead code, and passed strict `clippy -D warnings`.

## [3.0.0] — 2026-12-27

- Initial pure Rust rewrite (`winit` + `wgpu` + `cosmic-text` + `portable-pty`) with 5 workspace crates, CI builds for Linux x64 (`.deb`, `.AppImage`, `.tar.gz`) and Windows x64 (`.exe`, Inno Setup `.exe`).
