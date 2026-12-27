# H-TerminalRust (v3.0)

Arabic-first, GPU-accelerated, memory-safe terminal emulator rewritten completely in **Rust** (`winit` + `wgpu` + `cosmic-text` + `portable-pty`).

[العربية (Arabic README)](README_AR.md)

## Features

- **GPU-Accelerated Rendering (`wgpu` + `cosmic-text`)**: Custom instanced WGSL quad pipeline with a dynamic glyph atlas, delivering seamless full-height merged row backgrounds (zero stripes or vertical seams on PowerShell/progress bars) and genuine HarfBuzz/`rustybuzz` Arabic shaping.
- **Arabic-First & BiDi Ready**: UAX #9 bidirectional layout (`unicode-bidi`), extended Arabic/Persian/Urdu/Kurdish contextual shaping table, Lam-Alef ligatures, bracket mirroring, and diacritic preservation.
- **Hardened Security by Default**: Bracketed paste breakout stripping, OSC 8 safe `http`/`https` allowlist, UNC & shell-substitution guards, XSS-safe HTML export, dynamic-fence Markdown export, secret-filtering command history, and sanitized settings import.
- **Native Cross-Platform PTY (`portable-pty`)**: POSIX PTY on Linux/macOS and ConPTY on Windows with automatic shell discovery (`bash`, `zsh`, `fish`, `sh`, `pwsh`, `powershell`, `cmd`, `git-bash`, `wsl`).
- **Modern Workspace UI**: Multi-tab bar, recursive split panes (`Alt+Shift+D` / `Alt+Shift+E`), search bar (`Ctrl+Shift+F`), command palette (`Ctrl+Shift+P`), built-in themes (`OLED Dark`, `Midnight Gold`, `Fluent Light`, `OLED Pure Black`), drag-and-drop safe path quoting, and status bar.

## Workspace Crates

| Crate | Purpose |
| --- | --- |
| `hterminal-core` | AppPaths, colors, themes, security guards, settings, export, history, JSONL logger |
| `hterminal-arabic` | Arabic Unicode ranges, contextual shaper, Lam-Alef ligatures, UAX #9 BiDi layout |
| `hterminal-engine` | Streaming VT500/xterm/OSC-8 parser, terminal state machine (BCE), ring-buffer scrollback, input encoder |
| `hterminal-pty` | Cross-platform shell discovery & `portable-pty` session host |
| `hterminal-app` | `winit` + `wgpu` + `cosmic-text` GPU terminal application (`h-terminal`) |

## Keyboard Shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+Shift+T` | New tab |
| `Ctrl+Shift+W` | Close active pane / tab |
| `Ctrl+Tab` | Next tab |
| `Alt+Shift+D` | Split pane vertically |
| `Alt+Shift+E` | Split pane horizontally |
| `Ctrl+Shift+F` | Toggle search bar |
| `Ctrl+Shift+P` | Toggle command palette |
| `Ctrl+Shift+C` / `V` | Copy selection / sanitized paste |
| `Ctrl+Shift+K` | Clear screen & scrollback |
| `Ctrl+Shift+M` | Cycle theme |
| `Ctrl+Plus` / `Minus` / `0` | Zoom in / out / reset |
| `F11` | Toggle borderless fullscreen |

## Build & Test

```bash
# Run all tests
cargo test --workspace

# Run release build
cargo build --release --bin h-terminal
```

### Linux Build Dependencies (Ubuntu/Debian)

```bash
sudo apt-get install -y pkg-config libxkbcommon-dev libwayland-dev libxcb-shape0-dev libxcb-xfixes0-dev libasound2-dev libfontconfig1-dev
```

## License

MIT License — see [LICENSE](LICENSE).
