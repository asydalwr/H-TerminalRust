# H-TerminalRust (v3.1.0)

Arabic-first, GPU-accelerated, memory-safe terminal emulator rewritten completely in **Rust** (`winit` + `wgpu` + `cosmic-text` + `portable-pty` + native platform APIs). Zero `.NET`, C#, WPF, or Avalonia runtime dependencies.

[العربية (Arabic README)](README_AR.md)

## Key Capabilities

- **GPU-Accelerated Rendering (`wgpu` + `cosmic-text`)**: Instanced WGSL quad pipeline with dynamic glyph atlas, software adapter fallback, 512-entry LRU row shaping cache, merged full-height row backgrounds, SGR decorations (underline, double underline, curly underline, strikethrough), validated background image rendering, and real HarfBuzz/`rustybuzz` Arabic shaping.
- **Arabic-First & UAX #9 BiDi Engine**: Preserves original logical Unicode character order inside terminal buffers, search, history, copy/paste, and shell input. Includes cell-column-aware visual-to-logical selection extraction, extended Arabic/Persian/Urdu/Maghrebi/Extended-C support (including `U+06C3` fix), Lam-Alef ligatures, bracket mirroring, diacritic/Quranic mark preservation, and ZWJ emoji safety.
- **Hardened Security by Default**: Blocking bilingual paste confirmation modal, bracketed paste breakout stripping (`\x1b`, `\u{009B}`, `200~`/`201~`), safe OSC 8 `http`/`https` allowlist (`OSC 52` blocked), UNC & shell-substitution guards, image extension allowlist, XSS-safe HTML export, dynamic-fence Markdown export, secret-filtering command history, and sanitized settings import with v1/v2 backup-before-migration.
- **Native Cross-Platform Backends (`hterminal-platform` + `hterminal-pty`)**:
  - **Linux**: POSIX PTY with explicit `IUTF8`, process-group signal cleanup (`SIGHUP`/`SIGKILL`/`SIGTERM`), `/etc/os-release` & Wayland/X11 detection, `/etc/shells` usrmerge deduplication.
  - **Windows**: ConPTY + `ChildJobObject` kill-on-close wrapper, `RtlGetVersion` gating, DWM Mica/Acrylic/Dark/Rounded backdrop support, registry/WSL shell discovery.
- **Desktop Workspace UI (`hterminal-app`)**: Multi-window (`Ctrl+Shift+N`), multi-tab bar with pinning/drag-reorder/middle-click/context menu, recursive vertical/horizontal split panes with draggable dividers, customizable toolbar, profile selector dropdown, incremental search bar (`Aa`, prev/next, count), interactive command palette, quick command assist bar with local history chips, 4-tab Settings dialog (Appearance & Fonts + Custom Theme creator + Background Image, Arabic & Behavior, Shell Profiles CRUD, Shortcuts & Toolbar), About dialog with Third-Party Notices, and bilingual Arabic/English UI.
- **Sandboxed Declarative Plugins (`hterminal-plugins`)**: Safe `.hterminal-plugin.json` manifest loader (API v1, 64 KB cap, symlink refusal, permission checks, raw ESC rejection, optional SHA-256 allowlist) plus built-in diagnostic/timestamp commands. Replaces unsafe dynamic `.dll` loading.

## Workspace Architecture (7 Crates)

| Crate | Responsibility |
| --- | --- |
| `hterminal-core` | Paths, metadata, themes + legacy aliases, settings + v1/v2 migration/backup, session restore, profiles, security guards, export, history, JSONL logger |
| `hterminal-arabic` | Arabic Unicode ranges, grapheme segmentation, contextual shaper, Lam-Alef ligatures, UAX #9 BiDi layout, cell-column selection mapping |
| `hterminal-engine` | Streaming VT500/xterm/ISO 8613-6/OSC-8 parser, terminal state machine (BCE, `DECOM`, `DECSCUSR`, DEC graphics, mouse/focus modes), reflow ring buffer, input encoder |
| `hterminal-platform` | OS capability detection, Linux `/etc/os-release`/DE/shells/`IUTF8`/pgrp signals, Windows `RtlGetVersion`/DWM/Job Objects/shells, shell-free safe URL opener |
| `hterminal-pty` | Cross-platform shell discovery re-exports & `portable-pty` session host with bounded cleanup |
| `hterminal-plugins` | Declarative JSON plugin loader, permissions, SHA-256 verification, built-in commands |
| `hterminal-app` | `winit` + `wgpu` + `cosmic-text` GPU terminal desktop application (`h-terminal`) |

## Keyboard Shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+Shift+T` | New tab |
| `Ctrl+Shift+W` | Close active pane / tab |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / Previous tab |
| `Ctrl+Shift+N` | New window |
| `Alt+Shift+D` / `Alt+Shift+E` | Split vertical / horizontal |
| `Ctrl+Shift+F` | Toggle incremental search bar |
| `Ctrl+Shift+P` | Toggle command palette |
| `Ctrl+Shift+C` / `V` | Logical copy / guarded bracketed paste |
| `Ctrl+Shift+K` | Clear screen & scrollback |
| `Ctrl+Shift+M` | Cycle theme |
| `Ctrl+,` | Open Settings dialog |
| `Ctrl+Plus` / `Minus` / `0` | Zoom in / out / reset (`14.0pt`) |
| `F11` | Toggle borderless fullscreen |
| `Ctrl+Click` (URL) | Open validated `http`/`https` link safely |

## Quick Build & Verification

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release --bin h-terminal
```

## Documentation

- Architecture: [ARCHITECTURE.md](ARCHITECTURE.md) | [ARCHITECTURE_AR.md](ARCHITECTURE_AR.md)
- Recovery & Audits: [MIGRATION_RECOVERY_AUDIT.md](docs/MIGRATION_RECOVERY_AUDIT.md), [ORIGINAL_PROJECT_AUDIT.md](docs/ORIGINAL_PROJECT_AUDIT.md), [FEATURE_PARITY_MATRIX.md](docs/FEATURE_PARITY_MATRIX.md), [RUST_MIGRATION_REPORT.md](docs/RUST_MIGRATION_REPORT.md)
- Guides: [BUILD_GUIDE.md](docs/BUILD_GUIDE.md), [INSTALLATION_WINDOWS.md](docs/INSTALLATION_WINDOWS.md), [INSTALLATION_LINUX.md](docs/INSTALLATION_LINUX.md)
- Technical Reports: [ARABIC_RTL_IMPLEMENTATION.md](docs/ARABIC_RTL_IMPLEMENTATION.md), [SECURITY_AUDIT.md](docs/SECURITY_AUDIT.md), [PERFORMANCE_REPORT.md](docs/PERFORMANCE_REPORT.md), [TESTING_REPORT.md](docs/TESTING_REPORT.md)
- Release & Notices: [CHANGELOG.md](CHANGELOG.md), [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md), [SECURITY.md](SECURITY.md)

## License

MIT License — see [LICENSE](LICENSE).
