# Testing Report — H-TerminalRust (v3.1.0)

## Environments Verified (Run `53046918325`, commit `33c2478`)

- **Linux `x86_64` (Local VM)**: Ubuntu 24.04 (`x86_64-unknown-linux-gnu`), glibc 2.39, `rustc 1.100.0`, `cargo 1.100.0`, plus live `Xvfb :97` (`1280x800x24`) + Mesa `llvmpipe`/`Lavapipe` (`lvp_icd.json`) + `fonts-noto-core`.
- **Linux `x86_64` (GitHub Actions `ubuntu-latest`)**: [Run 53046918325](https://github.com/asydalwr/H-TerminalRust/actions/runs/53046918325), job `164259688810` (1m27s).
- **Linux `ARM64` (GitHub Actions `ubuntu-24.04-arm`)**: [Run 53046918325](https://github.com/asydalwr/H-TerminalRust/actions/runs/53046918325), job `164259688882` (1m38s).
- **Windows `x86_64` (GitHub Actions `windows-latest`)**: [Run 53046918325](https://github.com/asydalwr/H-TerminalRust/actions/runs/53046918325), job `164259688625` (2m29s).
- **Windows `ARM64` (GitHub Actions `windows-11-arm`)**: [Run 53046918325](https://github.com/asydalwr/H-TerminalRust/actions/runs/53046918325), job `164259689086` (6m01s).

## Static Analysis & Quality Gates

| Check | Status | Evidence |
| --- | --- | --- |
| `cargo fmt --all -- --check` | **PASS** | Local Linux, CI `ubuntu-latest`, CI `windows-latest` |
| `cargo check --workspace --all-targets` | **PASS** | Local Linux (`0` errors, `0` warnings) |
| `cargo clippy --workspace --all-targets -- -D warnings` | **PASS** | Local Linux + all 4 CI platform jobs (`x64` & `ARM64`) |
| `todo!()` / `unimplemented!()` scan | **PASS** | `0` occurrences inside `crates/` |
| `.NET` production code / binary scan | **PASS** | `0` production files; `ldd` clean on Linux; zero managed DLL refs in x64/ARM64 PE binaries |
| `rustsec/audit-check@v2` (`Cargo.lock`) | **PASS** | Job `164259688818`: `0` vulnerabilities (`1,720` advisories, `410` deps, `8` non-blocking unmaintained warnings) |
| Direct `index.crates.io` yanked-crate scan | **PASS** | `0` yanked out of `403` registry crates in `Cargo.lock` |
| `desktop-file-validate` | **PASS** | `0` errors, `0` hints (local & CI) |
| `appstreamcli validate` & `validate-tree` | **PASS** | `0` errors, `0` warnings (`1` pedantic CID uppercase note; local & CI) |
| Local `cargo-audit` / `cargo-deny` | **NOT VERIFIED** | Not preinstalled in local container; covered by CI `security-audit` |

## Automated Test Suite Results (`cargo test --workspace`)

| Crate / Target | Linux `x64` | Linux `ARM64` | Windows `x64` | Windows `ARM64` | Scope |
| --- | ---: | ---: | ---: | ---: | --- |
| `hterminal-core` (`tests/core_tests.rs`) | **12 passed** | **12 passed** | **12 passed** | **12 passed** | Colors, paste guard, paths, HTML XSS escaping, URL allowlist, session restore, settings sanitization, v2 migration + backup, theme aliases, UNC/bg-image guards, URL trimming, history secrets |
| `hterminal-arabic` (`tests/arabic_tests.rs`) | **3 passed** | **3 passed** | **3 passed** | **3 passed** | Extended Unicode blocks/digits/diacritics, contextual shaping (`U+06C3`, Lam-Alef), BiDi matrix & clusters |
| `hterminal-engine` (`tests/engine_tests.rs`) | **11 passed** | **11 passed** | **11 passed** | **11 passed** | Alt-screen + DSR/DA, combining flood cap, DEC line drawing + mouse + modified keys, colon truecolor + underlines + `DECSCUSR`, paste breakout stripping, `OSC 8`/`OSC 52`, BCE + resize reflow, **cursor-row tracking on shrink reflow (`resize_shrink_reflow_tracks_cursor_row`)**, oversized OSC, combining-aware search columns, chunked UTF-8 Arabic |
| `hterminal-platform` (`tests/platform_tests.rs`) | **5 passed** | **5 passed** | **5 passed** | **5 passed** | DE/display server, Linux shell discovery + usrmerge dedup, safe URL scheme rejection, `/etc/os-release`, Windows capability gates |
| `hterminal-plugins` (`tests/plugin_tests.rs`) | **2 passed** | **2 passed** | **2 passed** | **2 passed** | Built-ins, manifest validation (permissions, API v1, ESC rejection, SHA-256 allowlist) |
| `hterminal-pty` (`tests/pty_tests.rs`) | **2 passed** | **2 passed** | **1 passed** | **1 passed** | Unix: POSIX PTY Arabic echo + resize + exit, unsafe launch rejection + kill. Windows: `windows_conpty_discovery_and_lifecycle` |
| `hterminal-app` (unit tests) | **5 passed** | **5 passed** | **5 passed** | **5 passed** | Default keybindings, gesture matching, `Rect::contains`, bilingual palette, cross-platform workspace tab/split/snapshot lifecycle |
| `tests/arabic/arabic_matrix.rs` | **20 passed** | **20 passed** | **20 passed** | **20 passed** | All 20 Arabic/BiDi/Unicode/OpenType/cursor/selection/copy-paste/history/scrollback/reflow/emoji ZWJ scenarios |
| `tests/perf/perf_bench.rs` | 1 ignored (run locally in release) | 1 ignored | 1 ignored | 1 ignored | Micro-benchmarks (`docs/PERFORMANCE_REPORT.md`) |
| **TOTAL** | **60 passed, 0 failed, 1 ignored** | **60 passed, 0 failed, 1 ignored** | **59 passed, 0 failed, 1 ignored** | **59 passed, 0 failed, 1 ignored** | **PASS on all 4 native platforms** |

## Live Visual QA (Linux `Xvfb :97` + `wgpu`/Lavapipe)

Executed against `target/release/h-terminal` (`WM_CLASS(STRING) = "h-terminal-rust", "H-TerminalRust"`), driving real bash output and shortcuts via `xdotool`, captured with `scrot`, and visually inspected:

| Evidence Screenshot | What Was Visually Verified | Status |
| --- | --- | --- |
| [`docs/screenshots/linux_xvfb_arabic_qa.png`](screenshots/linux_xvfb_arabic_qa.png) | Joining & Lam-Alef (`لا لأ لإ لآ`), full diacritics, Quranic marks (`الرَّحْمَٰنِ ۖ ۗ`), mixed AR/EN, Arabic-Indic numbers/punct, mirrored brackets, extended Arabic, color emoji (`🚀`, `👨‍💻`, `🎉`), aligned SGR `Underline`/`Double`/`Curly`/`Strike`, `OSC 8` link, clean ASCII banner (no word overlap), Arabic prompt, unclipped `H-Terminal OLED Dark (v3.0)` chip | **PASS** |
| [`docs/screenshots/linux_xvfb_command_palette.png`](screenshots/linux_xvfb_command_palette.png) | Bilingual `Ctrl+Shift+P` Command Palette RTL alignment and readability | **PASS** |
| [`docs/screenshots/linux_xvfb_settings.png`](screenshots/linux_xvfb_settings.png) | `Ctrl+,` Settings 4-tab modal, centered Arabic button labels, theme preview | **PASS** |
| [`docs/screenshots/linux_xvfb_search_arabic.png`](screenshots/linux_xvfb_search_arabic.png) | `Ctrl+Shift+F` search highlight (`cargo`) aligned directly behind the matching word inside a mixed Arabic row | **PASS** |
| [`docs/screenshots/linux_xvfb_split_reflow.png`](screenshots/linux_xvfb_split_reflow.png) | Vertical split (`Alt+Shift+D`) resized to `960×600` (`53×24` panes), clean wrap reflow, zero overwritten prompt line, intact `OSC 8` & SGR styles | **PASS** |

## Remaining Verification Gaps

- **Windows interactive GUI / DWM Mica & Acrylic visual QA**: Compiled, GUI-subsystem checked (`PE Subsystem 2`), and ConPTY-tested on both x64 and ARM64 CI runners; live desktop screenshot inspection and `MessageBoxW` fault UX remain **NOT VERIFIED**.
- **Physical Wayland / hardware GPU / IME composition / drag-and-drop**: **NOT VERIFIED** (live QA ran on software Lavapipe under `Xvfb` X11).
- **Fedora RPM / Arch PKGBUILD / Flatpak**: Templates only — **NOT VERIFIED** on native distros.
