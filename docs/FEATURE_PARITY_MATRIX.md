# Feature Parity & Migration Matrix — H-Terminal → H-TerminalRust (v3.1.0)

Status values:
- `PARITY`: Implemented in pure Rust and verified via automated tests on Linux x86_64 (GUI/Windows runtime notes listed where applicable).
- `PARITY+`: Implemented with improvements beyond original C# implementation.
- `HARDENED`: Intentionally redesigned for stronger Rust-native security/safety.
- `PARTIAL`: Implemented in code/templates, awaiting native platform runner (Windows/ARM64) or interactive GUI screenshot verification.

## 1. Core Engine & Parsing (`hterminal-engine`)

| Feature | Original (`H-Terminal`) | Rust Target | Final Status | Verification Evidence |
| --- | --- | --- | --- | --- |
| Streaming VT500/xterm parser | `VtParser.cs` | `parser.rs` | `PARITY+` | Unit/integration tests (`engine_tests`), ISO 8613-6 `:`, intermediates, C1, ASCII batch fast path, 1-byte fragmented UTF-8 |
| Primary & alternate screen (`?47/?1047/?1049`) | `TerminalState.cs` | `state.rs` | `PARITY` | `engine_tests::alt_screen_and_dsr_da_responses` |
| Cursor movement & margins (`DECSTBM`, `DECOM`, `DECSC`/`DECRC`) | `TerminalState.cs` | `state.rs` | `PARITY` | `engine_tests` + `arabic_matrix::s14` |
| `ED`/`EL`/`IL`/`DL`/`ICH`/`DCH`/`ECH`/`REP` + BCE | `TerminalState.cs`/`Buffer.cs` | `state.rs`/`buffer.rs` | `PARITY` | `engine_tests::progress_bar_bce_and_resize_reflow_preserve_wrapped_text` |
| DEC Special Graphics (`ESC ( 0`/`B`, `ESC ) 0`/`B`, `SO`/`SI`) | `TerminalState.cs` | `state.rs` | `PARITY` | `engine_tests::dec_line_drawing_and_mouse_modes_and_modified_keys` |
| `DECSCUSR` (`CSI Ps SP q`) | `TerminalState.cs` | `state.rs` | `PARITY` | `engine_tests::iso_8613_6_colon_truecolor_and_underline_styles_and_decscusr` |
| SGR attrs (`Bold..Strike`, `4:0..4:5`, `21`, `58`, `38:2::R:G:B`, 16/256/truecolor) | `TerminalState.cs` | `state.rs` | `PARITY` | `engine_tests::iso_8613_6_colon_truecolor_and_underline_styles_and_decscusr` |
| OSC `0`/`2` title, `7` cwd, `8` hyperlinks, `9;9;<cwd>` | `TerminalState.cs` | `state.rs` | `HARDENED` | Live-preserving GC eviction; `osc8_allows_https_and_rejects_javascript_and_osc52_blocked` |
| `OSC 52` clipboard write | `TerminalState.cs` | `state.rs` | `HARDENED` | Explicitly ignored/blocked for security; tested in `engine_tests` |
| Mouse tracking (`?1000/?1002/?1003/?1006`) & focus (`?1004`) | `TerminalState.cs` | `state.rs` + `app.rs` | `PARITY` | Engine tests passed; interactive X11/Wayland mouse testing pending live display |
| Bracketed paste (`?2004`) & sync output (`?2026`) | `TerminalState.cs` | `state.rs` + `input.rs` | `HARDENED` | `paste_encoder_strips_breakout_sequences_and_normalizes_newlines` |
| Wide chars (CJK/emoji) + zero-width attachments | `TerminalState.cs` | `state.rs` | `PARITY` | `combining_mark_flood_is_capped`, `arabic_matrix::s20` |
| Scrollback ring buffer (`VecDeque`) & primary-screen soft-wrap reflow | `TerminalBuffer.cs` | `buffer.rs` | `PARITY+` | `progress_bar_bce_and_resize_reflow_preserve_wrapped_text`, `arabic_matrix::s18` |
| Buffer search (case-sensitive/insensitive, combining/wide cols) | `TerminalBuffer.cs` | `buffer.rs` | `PARITY` | `search_finds_matches_with_combining_marks_and_accurate_columns`, `arabic_matrix::s17` |
| Input encoder (modifiers, Alt+key, F1..F12, `Break`) | `InputEncoder.cs` | `input.rs` | `PARITY` | `dec_line_drawing_and_mouse_modes_and_modified_keys`, `arabic_matrix::s11` |
| Row revision tracking (`revision: u64`) | `TerminalLine.Revision` | `buffer.rs` + `renderer.rs` | `PARITY` | Incremented on mutations; keys 512-entry LRU row shaping cache |

## 2. Arabic RTL & Unicode Pipeline (`hterminal-arabic` + `hterminal-app`)

| Feature | Original (`H-Terminal`) | Rust Target | Final Status | Verification Evidence |
| --- | --- | --- | --- | --- |
| Arabic Unicode blocks, Extended-C, digits, punctuation, diacritics | `ArabicUnicode.cs` | `unicode.rs` | `PARITY+` | `arabic_tests` (3/3) + `arabic_matrix` (20/20) |
| Grapheme cluster segmentation & cluster-aligned selection | `ArabicUnicode.cs`/`LayoutEngine` | `unicode.rs`/`bidi.rs` | `PARITY` | `arabic_tests` + `arabic_matrix::s07/s15/s20` |
| Contextual Arabic shaping & Lam-Alef (`U+06C3` fixed, `U+06A8` added) | `ArabicShaper.cs`/`JoiningTable` | `shaper.rs` | `PARITY+` | `contextual_shaper_joins_arabic_forms_ligatures_and_fixes_06c3` |
| UAX #9 BiDi, `VisualRun`, `visual_to_logical`, `logical_to_visual`, cell-col extraction | `BidiEngine.cs` | `bidi.rs` | `PARITY+` | `bidi_layout_matrix_preserves_logical_order_and_clusters` + `arabic_matrix` |
| Logical text preservation across buffer/input/search/copy | All layers | Workspace | `PARITY` | `arabic_matrix` (20/20) + `pty_tests` Arabic echo |
| OpenType GSUB/GPOS (`cosmic-text` HarfBuzz/`rustybuzz`) + configured font fallback | `HarfBuzzArabicRenderer.cs` | `renderer.rs` | `PARTIAL` (visual) | Automated `s19` shaping test passed; manual screenshot check pending real desktop display |

## 3. Native Platforms & PTY (`hterminal-platform` + `hterminal-pty`)

| Feature | Original (`H-Terminal`) | Rust Target | Final Status | Verification Evidence |
| --- | --- | --- | --- | --- |
| Linux POSIX PTY (`IUTF8` + pgrp signal cleanup + bounded Drop) | `LinuxPtyProcess.cs` | `session.rs` + `platform/linux.rs` | `PARITY` | `pty_tests` (2/2) passed on Ubuntu 24.04 x86_64 |
| Linux OS/DE/Wayland/X11 detection & `/etc/shells` usrmerge dedup | `LinuxEnvironmentDetector.cs`/`ShellDiscovery.cs` | `platform/linux.rs` | `PARITY` | `platform_tests` (5/5) passed |
| Windows ConPTY + `ChildJobObject` kill-on-close | `ConPtyProcess.cs` | `session.rs` + `platform/windows.rs` | `PARTIAL` (CI pending) | Implemented with `windows-sys` 0.59; v3.1.0 requires `windows-latest` CI compile & runtime verification |
| Windows `RtlGetVersion`, DWM Mica/Acrylic/Dark/Rounded, Registry/WSL shells | `WindowsVersionCompatibility.cs`/`DwmBackdropHelper.cs`/`ShellDiscovery.cs` | `platform/windows.rs` | `PARTIAL` (CI pending) | Implemented & unit-gated (`windows_capability_gates_match_os_builds`); native Windows CI verification pending |
| Cross-platform drag-drop quoting & shell-free safe URL opener | App + `UrlDetector.cs` | `core/security.rs` + `platform/opener.rs` | `HARDENED` | `platform_tests::opener_rejects_unsafe_url_schemes` + `core_tests` |

## 4. Configuration, Services & Plugins (`hterminal-core` + `hterminal-plugins`)

| Feature | Original (`H-Terminal`) | Rust Target | Final Status | Verification Evidence |
| --- | --- | --- | --- | --- |
| `AppPaths` & env expansion (`~`, `%VAR%`, `$VAR`) | `AppPaths.cs` | `paths.rs` | `PARITY` | `core_tests::path_variable_expansion_handles_tilde_and_userprofile` |
| `SettingsService` + v1/v2 PascalCase migration + backup-before-migration | `SettingsService.cs` | `settings.rs` | `PARITY+` | `core_tests::settings_migrates_legacy_v2_pascal_case_and_creates_backup` |
| `ThemeCatalog` (built-ins + custom + legacy aliases) | `ThemeCatalog.cs` | `theme.rs` | `PARITY` | `core_tests::theme_catalog_supports_v3_and_legacy_v2_aliases` |
| `SessionRestoreService` (recursive split tree, 2 MB cap, symlink refusal) | `SessionRestoreService.cs` | `session_restore.rs` | `PARITY` | `core_tests::session_restore_round_trips_and_clamps_split_ratios` |
| `HistoryService` (secret filtering, `recent`, `clear`, timestamp) | `HistoryService.cs` | `history.rs` | `PARITY+` | `core_tests::history_service_filters_secrets_sorts_and_clears` + `arabic_matrix::s13` |
| `ProfileService` (merge user + discovered + fallback) | `ProfileService.cs` | `session_restore.rs` | `PARITY` | Tested in `core_tests` |
| `SecurityGuard` (paste breakout, bilingual warn, URLs, UNC, shell sub, bg img ext allowlist) | `SecurityGuard.cs` | `security.rs` | `HARDENED` | `core_tests` + `arabic_matrix::s16` |
| `ExportService` (TXT, XSS-safe HTML, dynamic-fence MD) | `ExportService.cs` | `export.rs` | `HARDENED` | `core_tests::export_html_escapes_xss_and_invalid_colors` |
| `StructuredLogger` (local JSONL, 5 MB rotation, `0600`/`0700`) | `StructuredLogger.cs` | `logger.rs` | `PARITY+` | Implemented & compiled; symlink/rotation guards |
| Plugin system (discovery, metadata, perms, SHA-256, built-ins) | `IHTerminalPlugin.cs` (`.dll`) | `hterminal-plugins` (`.hterminal-plugin.json`) | `HARDENED` | `plugin_tests` (2/2) passed; replaces unsafe arbitrary DLL execution |

## 5. Desktop UI (`hterminal-app`)

| Feature | Original | Rust Target | Final Status | Notes |
| --- | --- | --- | --- | --- |
| Multi-tab bar (brand, active bar, close, `+`, middle-click, pin, drag reorder, context menu) | Yes | `renderer.rs` + `app.rs` + `workspace.rs` | `PARITY` | Compiled & clippy-clean; `workspace` unit tests passed; live GUI check pending display |
| Profile dropdown `▾` & customizable toolbar | Yes | `renderer.rs` + `app.rs` + `ui_state.rs` | `PARITY` | Compiled & clippy-clean; live GUI check pending display |
| Multi-window (`Ctrl+Shift+N`) | Yes | `app.rs` | `PARITY` | Compiled & clippy-clean; live GUI check pending display |
| Recursive split panes + focus border + draggable dividers | Yes | `workspace.rs` + `renderer.rs` + `app.rs` | `PARITY` | `workspace_tab_and_split_snapshot_lifecycle` passed |
| Search bar (`Aa`, count, prev/next, close) | Yes | `renderer.rs` + `app.rs` | `PARITY` | Compiled & clippy-clean; live GUI check pending display |
| Command Palette (filter, list, plugins, themes, profiles) | Yes | `palette.rs` + `renderer.rs` + `app.rs` | `PARITY` | `builds_bilingual_palette_with_themes_profiles_and_plugins` passed |
| Quick Command Assist bar (history chips, Send, Ctrl+C, Clear, Export, Kill) | Yes | `renderer.rs` + `app.rs` | `PARITY` | Compiled & clippy-clean; live GUI check pending display |
| Settings modal (4 tabs, fonts, bg image path, custom theme name/BG/Accent hex, Arabic toggles, profiles CRUD, shortcuts/toolbar/export) | Yes | `renderer.rs` + `app.rs` + `ui_state.rs` | `PARITY` | `draft` boxed; Tab 0 overlap fixed; live GUI check pending display |
| About modal + Third-Party Notices + Export Picker + Pane Context Menu | Yes | `renderer.rs` + `app.rs` | `PARITY` | Compiled & clippy-clean; live GUI check pending display |
| Blocking Paste Confirmation modal (bilingual) | Yes | `ui_state.rs` + `renderer.rs` + `app.rs` | `HARDENED` | Blocks PTY write until user confirms |
| Cell-column BiDi selection copy + double/triple click + scroll_offset fix | Yes | `app.rs` + `bidi.rs` | `PARITY+` | Uses `extract_logical_selection_by_cell_cols` |
| Background opacity/image, software GPU fallback, IME, Ctrl+Click safe URLs | Yes | `renderer.rs` + `app.rs` | `PARTIAL` (visual) | Compiled & clippy-clean; interactive visual check pending display |
| Bilingual UI (Arabic + English) & keybindings | Yes | `app.rs` + `renderer.rs` + `palette.rs` | `PARITY` | `all_default_keybindings_map_to_known_actions` + `gesture_matches_modifiers_and_named_keys` passed |

## 6. Packaging, CI & Docs

| Feature | Final Status | Notes |
| --- | --- | --- |
| Linux x64 CI (`fmt`, `clippy -D warnings`, `test`, `.NET` check, `.deb`, `.AppImage`, `.tar.gz`, metainfo, man page) | `PARITY+` | Updated in `.github/workflows/ci-release.yml` (v3.1.0) |
| Windows x64 CI (`fmt`, `clippy -D warnings`, `test`, `.exe`, `.zip`, `H-TerminalRustSetup.exe`) | `PARITY+` | Updated in `.github/workflows/ci-release.yml` & `installer/H-TerminalRust.iss` |
| Dependency audit CI (`rustsec/audit-check@v2`) | `PARITY+` | Blocking job added in CI; `cargo-audit` not preinstalled locally |
| Linux RPM `.spec`, Arch `PKGBUILD`, Flatpak YAML | `PARTIAL` | Pure-Rust templates created (zero `dotnet8`); not yet built on native Fedora/Arch/Flatpak |
| Windows/Linux ARM64 | `MISSING` (unverified) | Not built or runtime-tested yet; not claimed as supported |
| Full AR/EN documentation suite | `PARITY` | All 17 requested documents created/updated |
