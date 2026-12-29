# Feature Parity & Migration Matrix — H-Terminal → H-TerminalRust

Status values: `PARITY` (verified equivalent or better), `PARTIAL` (implemented in Rust with gaps being closed in this pass), `MISSING` (not yet implemented in Rust), `HARDENED` (intentionally redesigned for security/Rust-native safety).

> Updated incrementally as each migration phase lands and passes tests.

## 1. Core Engine & Parsing

| Feature | Original (`H-Terminal`) | Rust Target (`H-TerminalRust`) | Crate / Module | Initial Status | Target Status | Tests Required |
| --- | --- | --- | --- | --- | --- | --- |
| Streaming VT500/xterm parser | `VtParser.cs` | `parser.rs` | `hterminal-engine` | `PARTIAL` (subparam `:` bug, intermediates dropped, no C1/ASCII batch) | `PARITY` | Fragmented UTF-8/CSI/OSC, subparams, C1, malformed input |
| Primary & alternate screen (`?47/?1047/?1049`) | `TerminalState.cs` | `state.rs` | `hterminal-engine` | `PARITY` | `PARITY` | Alt-screen save/restore cursor & content |
| Cursor movement & margins (`DECSTBM`, `DECSC`/`DECRC`) | `TerminalState.cs` | `state.rs` | `hterminal-engine` | `PARTIAL` (no `DECOM`, CUU/CUD margin checks) | `PARITY` | Margin scrolling, save/restore |
| `ED`/`EL`/`IL`/`DL`/`ICH`/`DCH`/`ECH`/`REP` + BCE | `TerminalState.cs`/`Buffer.cs` | `state.rs`/`buffer.rs` | `hterminal-engine` | `PARTIAL` (wide-char pair cleanup incomplete in `buffer.rs`) | `PARITY` | BCE erase, `is_wrapped` reset, wide-char cleanup |
| DEC Special Graphics (`ESC ( 0`/`B`, `SO`/`SI`) | `TerminalState.cs` | `state.rs` | `hterminal-engine` | `MISSING` | `PARITY` | Box-drawing characters via G0/G1 |
| `DECSCUSR` (`CSI Ps SP q` cursor shape) | `TerminalState.cs` | `state.rs` | `hterminal-engine` | `MISSING` | `PARITY` | Block/underline/bar escape dispatch |
| SGR attributes (Bold..Strike, DoubleUnderline, 16/256/Truecolor, `38:2::R:G:B`) | `TerminalState.cs` | `state.rs` | `hterminal-engine` | `PARTIAL` (`38:2::R:G:B` ordering bug, no `4:2`/`21`/`4:3`) | `PARITY` | All SGR variants incl. ISO 8613-6 colon form |
| OSC `0`/`2` title, `7` cwd, `8` hyperlinks, `9;9;<cwd>` | `TerminalState.cs` | `state.rs` | `hterminal-engine` | `PARTIAL` (hyperlink eviction wipes live cells) | `HARDENED` | Safe URL allowlist, bounded live-preserving eviction |
| Mouse tracking (`?1000/?1002/?1003/?1006`) & focus (`?1004`) | `TerminalState.cs` | `state.rs` + `app.rs` | `hterminal-engine` | `MISSING` (state flags missing) | `PARITY` | SGR mouse encoding + mode toggles |
| Bracketed paste (`?2004`) & sync output (`?2026`) | `TerminalState.cs` | `state.rs` + `input.rs` | `hterminal-engine` | `PARITY` | `HARDENED` | Breakout stripping + CRLF normalization |
| Wide chars (CJK/emoji) + zero-width attachments (VS, skin tone, ZWJ) | `TerminalState.cs` | `state.rs` | `hterminal-engine` | `PARTIAL` (missing VS1-16, skin tone, VS supplement) | `PARITY` | Combining mark cap, emoji/VS, Arabic harakat |
| Scrollback ring buffer & resize reflow | `TerminalBuffer.cs` | `buffer.rs` | `hterminal-engine` | `PARTIAL` (no soft-wrap reflow, `remove(0)` shifts Vec) | `PARITY+` | Scrollback cap, soft-wrap reflow, alt-screen non-reflow |
| Buffer search (case-sensitive/insensitive, cell col mapping) | `TerminalBuffer.cs` | `buffer.rs` | `hterminal-engine` | `PARTIAL` (combining/wide col drift on search) | `PARITY` | Arabic, combining marks, wide chars, case sensitivity |
| Input encoder (modifiers, Alt+key, F1..F12, Break) | `InputEncoder.cs` | `input.rs` | `hterminal-engine` | `PARTIAL` (no Shift/Ctrl/Alt modifiers) | `PARITY` | All modified keys, app cursor keys, Alt+char |
| Row dirty/revision tracking for render cache | `TerminalLine.Revision` | `buffer.rs` | `hterminal-engine` | `PARTIAL` (bool `dirty`, unused in renderer) | `PARITY` | Revision increments on every cell mutation |

## 2. Arabic RTL & Unicode Pipeline

| Feature | Original (`H-Terminal`) | Rust Target (`H-TerminalRust`) | Crate / Module | Initial Status | Target Status | Tests Required |
| --- | --- | --- | --- | --- | --- | --- |
| Arabic Unicode blocks, letters, diacritics, digits, punctuation | `ArabicUnicode.cs` | `unicode.rs` | `hterminal-arabic` | `PARTIAL` (missing digits, punctuation, NFC, Extended-C) | `PARITY` | Full 20-case Arabic matrix |
| Grapheme cluster segmentation & cluster-aligned selection | `ArabicUnicode.cs` / `LayoutEngine` | `unicode.rs` / `bidi.rs` | `hterminal-arabic` | `MISSING` (`unicode-segmentation` not used) | `PARITY` | Emoji ZWJ, base+diacritics, surrogate/scalar safety |
| Contextual Arabic shaping (incl. Persian/Urdu/Kurdish + Lam-Alef) | `ArabicShaper.cs` / `JoiningTable` | `shaper.rs` | `hterminal-arabic` | `PARTIAL` (`U+06C3` bug, no span map) | `PARITY` | All forms, `U+06C3`, ZWNJ/ZWJ, diacritics |
| UAX #9 BiDi layout, N0 brackets, `visual_to_logical` & `logical_to_visual` | `BidiEngine.cs` | `bidi.rs` | `hterminal-arabic` | `PARTIAL` (no `logical_to_visual`, no `VisualRun` segments, no tech-token mask) | `PARITY` | Mixed AR/EN, numbers, brackets, Windows/Unix paths, URLs |
| Logical text preservation (never reversed in buffer/input) | All layers | Engine + Arabic + App | Workspace | `PARITY` | `PARITY` | End-to-end PTY echo + copy/paste tests |
| OpenType GSUB/GPOS shaping (HarfBuzz/`rustybuzz` via `cosmic-text`) | `HarfBuzzArabicRenderer.cs` / `DirectWrite` | `renderer.rs` | `hterminal-app` | `PARTIAL` (no shaping cache, combining color bug, no attr rendering) | `PARITY` | Cache hit tests, color mapping, visual inspection |
| Configured font family & Arabic fallback font chain | `HarfBuzzArabicRenderer.cs` | `renderer.rs` | `hterminal-app` | `MISSING` (hardcoded `Monospace`/`SansSerif`) | `PARITY` | Font resolution tests + live preview |

## 3. Native Platforms & PTY

| Feature | Original (`H-Terminal`) | Rust Target (`H-TerminalRust`) | Crate / Module | Initial Status | Target Status | Tests Required |
| --- | --- | --- | --- | --- | --- | --- |
| POSIX PTY (`openpty` + `IUTF8` + process group cleanup) | `LinuxPtyProcess.cs` | `session.rs` + `platform/linux.rs` | `hterminal-pty` / `platform` | `PARTIAL` (no explicit `IUTF8` / pgrp kill) | `PARITY` | Linux PTY echo Arabic, resize, signal, orphan cleanup |
| Windows ConPTY + Job Object kill-on-close | `ConPtyProcess.cs` | `session.rs` + `platform/windows.rs` | `hterminal-pty` / `platform` | `PARTIAL` (relies on `portable-pty`, no Job Object wrapper) | `PARITY` | CI Windows x64 build + tests |
| Linux environment detector (`/etc/os-release`, DE, Wayland/X11) | `LinuxEnvironmentDetector.cs` | `linux.rs` | `hterminal-platform` | `MISSING` | `PARITY` | Unit tests across Ubuntu/Fedora/Arch/Wayland/X11 fixtures |
| Linux shell discovery (`$SHELL`, `/etc/shells`, usrmerge dedup) | `LinuxShellDiscovery.cs` | `linux.rs` | `hterminal-platform` | `PARTIAL` (hardcoded 4 shells only) | `PARITY` | Pure parser unit tests |
| Windows shell discovery (pwsh, 5.1, CMD UTF-8, Git Bash, WSL distros) | `ShellDiscovery.cs` | `windows.rs` | `hterminal-platform` | `PARTIAL` (missing registry/WSL/PATH/`chcp 65001`) | `PARITY` | Pure logic + Windows CI check |
| Windows version compatibility & DWM Mica/Acrylic/Rounded/Dark | `WindowsVersionCompatibility.cs` / `DwmBackdropHelper.cs` | `windows.rs` | `hterminal-platform` | `MISSING` | `PARITY` | Windows CI compile + runtime gate |
| Cross-platform path quoting (POSIX + Windows) | App drop handler | `security.rs` / `platform` | `hterminal-core` | `PARTIAL` (POSIX only) | `PARITY` | Spaces, quotes, Arabic filenames |

## 4. Configuration, Services & Plugins

| Feature | Original (`H-Terminal`) | Rust Target (`H-TerminalRust`) | Crate / Module | Initial Status | Target Status | Tests Required |
| --- | --- | --- | --- | --- | --- | --- |
| `AppPaths` & env expansion (`~`, `%VAR%`, `$VAR`) | `AppPaths.cs` | `paths.rs` | `hterminal-core` | `PARTIAL` (no legacy dir check, `$USERPROFILE` Unix) | `PARITY` | Unit tests on paths/expansion |
| `SettingsService` + v1/v2 PascalCase migration + backup | `SettingsService.cs` | `settings.rs` | `hterminal-core` | `PARTIAL` (no PascalCase v1/v2 import, missing fields) | `PARITY+` | Real v2 fixture migration & backup test |
| `ThemeCatalog` (built-ins + custom + legacy aliases) | `ThemeCatalog.cs` | `theme.rs` | `hterminal-core` | `PARTIAL` (legacy IDs not aliased, `app.rs` ignores custom themes) | `PARITY` | Resolution tests for v2 & v3 IDs & custom themes |
| `SessionRestoreService` (`session.json` recursive pane tree) | `SessionRestoreService.cs` | `session_restore.rs` | `hterminal-core` | `MISSING` | `PARITY` | Save/load/corrupt recovery + symlink refusal |
| `HistoryService` (secret filtering, clear, recent, suggestions) | `HistoryService.cs` | `history.rs` | `hterminal-core` | `PARTIAL` (missing `clear()`, `recent()`, timestamp) | `PARITY+` | Secret filters, cap, frequency/recency sort |
| `ProfileService` (merge user + discovered + fallback) | `ProfileService.cs` | `profiles.rs` | `hterminal-core` / `pty` | `MISSING` | `PARITY` | Merge & default resolution tests |
| `SecurityGuard` (paste breakout, URLs, UNC, shell sub, bg img) | `SecurityGuard.cs` | `security.rs` | `hterminal-core` | `PARITY+` (add image ext allowlist + EN/AR messages) | `HARDENED` | Full security test suite |
| `ExportService` (TXT, XSS-safe HTML, dynamic-fence Markdown) | `ExportService.cs` | `export.rs` | `hterminal-core` | `PARITY+` | `HARDENED` | XSS, CSS injection, dynamic fence, symlink |
| `StructuredLogger` (local JSONL, 5 MB rotation, 0600/0700) | `StructuredLogger.cs` | `logger.rs` | `hterminal-core` | `PARITY+` | `HARDENED` | Rotation & control-char scrub test |
| Plugin system (discovery, metadata, lifecycle, permissions, built-ins) | `IHTerminalPlugin.cs` | `hterminal-plugins` | `hterminal-plugins` | `MISSING` | `HARDENED` (declarative JSON manifest + built-ins, no unsafe `dlopen`) | Invalid manifest, perms, API version, oversized, symlink |

## 5. Desktop UI (`hterminal-app`)

| Feature | Original (`H-Terminal`) | Rust Target (`H-TerminalRust`) | Initial Status | Target Status |
| --- | --- | --- | --- | --- |
| Multi-tab bar (brand, active bar, close, `+`, middle-click) | Yes | Partial (no brand logo, no middle-click) | `PARTIAL` | `PARITY` |
| Tab drag-and-drop reorder, pinning, tab context menu (Rename/Dup/Split/Close Others) | Yes | Missing (`pinned` field unused) | `MISSING` | `PARITY` |
| Profile selector dropdown `▾` | Yes | Missing | `MISSING` | `PARITY` |
| Customizable toolbar (`Search`, `Palette`, `SplitV`, `SplitH`, `NewWindow`, `Settings`, `About`) | Yes | Missing (only theme chip) | `MISSING` | `PARITY` |
| Multi-window (`Ctrl+Shift+N`) | Yes | Missing | `MISSING` | `PARITY` |
| Recursive split panes + focus border + draggable dividers | Yes | Partial (no divider drag) | `PARTIAL` | `PARITY` |
| Search bar (`Aa` case toggle, match counter, Prev/Next, Close) | Yes | Partial (query box only, no `Aa`/Prev/Next/count) | `PARTIAL` | `PARITY` |
| Command Palette overlay (filter, list, arrows/Enter/Esc/mouse, plugins, themes, profiles) | Yes | Partial (5 hardcoded keyword actions, no list UI) | `PARTIAL` | `PARITY` |
| Quick Command Assist bar (input, history chips, Send, Ctrl+C, Clear, Export, Kill) | Yes | Missing | `MISSING` | `PARITY` |
| Settings Dialog (4 tabs: Appearance/Theme creator/Font preview, Arabic/Behavior, Profiles CRUD, Shortcuts/Toolbar/Import-Export) | Yes | Missing | `MISSING` | `PARITY` |
| About Dialog (branding, version, Hayder Fuad, OS/PTY report, Third-Party Notices) | Yes | Missing | `MISSING` | `PARITY` |
| Paste confirmation modal (blocking Cancel vs Sanitize & Paste) | Yes | Partial (only status hint, pastes anyway!) | `PARTIAL` | `HARDENED` |
| Export format picker / action (TXT, HTML, MD) | Yes | Missing in UI | `MISSING` | `PARITY` |
| Pane context menu (Copy/Paste/Select All/Clear/Split/Export/Close) | Yes | Missing | `MISSING` | `PARITY` |
| Selection (drag, double-click word, triple-click line, Arabic combining-safe copy) | Yes | Partial (bugs: ignores `scroll_offset`, drops combining marks) | `PARTIAL` | `PARITY` |
| Clickable URLs (`OSC 8` + detected URLs with Ctrl+Click) | Yes | Missing in renderer/app | `MISSING` | `PARITY` |
| Background opacity & validated background image rendering | Yes | Missing in renderer | `MISSING` | `PARITY` |
| Software GPU adapter fallback | N/A | Missing | `MISSING` | `PARITY+` |
| IME composition events (`WindowEvent::Ime`) | Yes | Missing | `MISSING` | `PARITY` |
| Bilingual UI strings (Arabic + English) | AR primary | Mixed EN/AR | `PARTIAL` | `PARITY` |

## 6. Packaging, CI & Docs

| Feature | Original | Rust Target | Initial Status | Target Status |
| --- | --- | --- | --- | --- |
| Linux CI (fmt, check, clippy, test, release, deb, AppImage, tar.gz) | Yes | Partial (no fmt/clippy/audit, no rpm/metainfo/man) | `PARTIAL` | `PARITY+` |
| Windows CI (test, portable exe, Inno Setup installer) | Yes | Present (no fmt/clippy/ZIP) | `PARTIAL` | `PARITY+` |
| ARM64 CI / packaging configs | Documented | Missing | `MISSING` | `PARTIAL` (add workflow/scripts; do not claim runtime verified without native runner) |
| Packaging metadata (`rpm` spec, `metainfo.xml`, `man` page, Flatpak manifest, Arch `PKGBUILD`) | Yes | Missing (only `.iss` + `.desktop`) | `MISSING` | `PARITY` |
| Full AR/EN engineering docs | Yes | Partial (`README`, `README_AR`, `SECURITY`) | `PARTIAL` | `PARITY` |
