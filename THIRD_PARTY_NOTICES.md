# Third-Party Notices — H-TerminalRust

H-TerminalRust is distributed under the **MIT License** (see [LICENSE](LICENSE)).

## Direct Workspace Dependencies

| Crate | Version (Cargo.toml) | License | Role |
| --- | --- | --- | --- |
| `arboard` | 3.4 | MIT OR Apache-2.0 | Cross-platform clipboard |
| `bytemuck` | 1.21 | Zlib OR Apache-2.0 OR MIT | Zero-copy GPU buffer casting |
| `chrono` | 0.4 | MIT OR Apache-2.0 | UTC/local timestamps |
| `cosmic-text` | 0.12 | MIT OR Apache-2.0 | Font discovery, fallback, HarfBuzz/`rustybuzz` shaping, `swash` rasterization |
| `dirs` | 5.0 | MIT OR Apache-2.0 | Standard OS config/home paths |
| `env_logger` | 0.11 | MIT OR Apache-2.0 | Logging sink initialization |
| `image` | 0.25 | MIT OR Apache-2.0 | PNG/ICO/JPEG/BMP/WEBP decoding for icon & validated background images |
| `libc` | 0.2 | MIT OR Apache-2.0 | Unix `termios` `IUTF8` and process-group `kill` |
| `log` | 0.4 | MIT OR Apache-2.0 | Logging facade |
| `pollster` | 0.4 | Apache-2.0 OR MIT | Minimal executor for `wgpu` adapter/device init |
| `portable-pty` | 0.8 | MIT | Cross-platform POSIX PTY and Windows ConPTY wrapper |
| `regex` | 1.11 | MIT OR Apache-2.0 | History secret filtering and URL detection |
| `serde` / `serde_json` | 1.0 | MIT OR Apache-2.0 | Settings, session, history, and plugin manifest serialization |
| `sha2` | 0.10 | MIT OR Apache-2.0 | Optional SHA-256 plugin allowlist verification |
| `thiserror` | 2.0 | MIT OR Apache-2.0 | Typed error definitions |
| `unicode-bidi` | 0.3 | MIT OR Apache-2.0 | UAX #9 Unicode Bidirectional Algorithm |
| `unicode-normalization` | 0.1 | MIT/Apache-2.0 | Logical NFC normalization |
| `unicode-segmentation` | 1.12 | MIT OR Apache-2.0 | Extended grapheme cluster segmentation |
| `unicode-width` | 0.2 | MIT OR Apache-2.0 | Terminal cell width calculations |
| `url` | 2.5 | MIT OR Apache-2.0 | Strict URL parsing and validation |
| `wgpu` | 24.0 | MIT OR Apache-2.0 | Cross-platform GPU rendering (Vulkan/DX12/Metal/GL/software) |
| `windows-sys` | 0.59 | MIT OR Apache-2.0 | Win32 `RtlGetVersion`, DWM backdrop, Job Objects, Registry |
| `winit` | 0.30 | Apache-2.0 | Windowing, events, IME, multi-window support |

## Transitive License Summary (`cargo metadata`, 2026-12-29)

Total external crates resolved in `Cargo.lock`: **403**.

| SPDX Expression | Count |
| --- | --- |
| `MIT OR Apache-2.0` / `Apache-2.0 OR MIT` / `MIT/Apache-2.0` / `Apache-2.0/MIT` | 240 |
| `MIT` | 81 |
| `Unicode-3.0` | 18 |
| `Apache-2.0` | 11 |
| `Unlicense OR MIT` | 8 |
| `Zlib OR Apache-2.0 OR MIT` / `MIT OR Apache-2.0 OR Zlib` / `MIT OR Zlib OR Apache-2.0` | 16 |
| `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | 5 |
| `Zlib` | 3 |
| `(MIT OR Apache-2.0) AND Unicode-3.0` | 3 |
| `BSD-3-Clause` / `BSD-3-Clause OR ...` / `BSD-2-Clause` / `BSD-2-Clause OR ...` | 9 |
| `BSL-1.0` | 2 |
| `0BSD OR MIT OR Apache-2.0` | 1 |
| `Apache-2.0 AND MIT` | 1 |
| `CC0-1.0` | 1 |
| `ISC` | 1 |
| `MPL-2.0` | 1 |
| `MIT OR Apache-2.0 OR LGPL-2.1-or-later` | 1 |
| `Apache-2.0 OR GPL-2.0-only` | 1 |

### Notable Non-MIT/Apache Transitive Crates

- `clipboard-win 5.5.1` (`BSL-1.0`) — Windows clipboard backend via `arboard`
- `error-code 3.4.1` (`BSL-1.0`) — transitive dependency of `clipboard-win`
- `option-ext 0.2.0` (`MPL-2.0`) — transitive dependency of `dirs-sys` (used unmodified under MPL-2.0 file-level terms)
- `r-efi 7.2.0` (`MIT OR Apache-2.0 OR LGPL-2.1-or-later`) — used under permissive MIT/Apache-2.0 option
- `self_cell 1.3.0` (`Apache-2.0 OR GPL-2.0-only`) — used under permissive Apache-2.0 option

To inspect the complete transitive list locally:

```bash
cargo metadata --format-version 1
```
