# Testing Report — H-TerminalRust (v3.1.0)

## Environments Verified

- **Linux `x86_64` (Local VM)**: Ubuntu 24.04 (`x86_64-unknown-linux-gnu`), glibc 2.39, `rustc 1.100.0 (0ef1bc386 2026-11-09)`, `cargo 1.100.0 (3acc79c0c 2026-11-05)`, headless container.
- **Linux `x86_64` (GitHub Actions `ubuntu-latest`)**: [Run 52673844094](https://github.com/asydalwr/H-TerminalRust/actions/runs/52673844094), job `163011269393` (commit `69c36bc`).
- **Windows `x86_64` (GitHub Actions `windows-latest`)**: [Run 52673844094](https://github.com/asydalwr/H-TerminalRust/actions/runs/52673844094), job `163011269995` (commit `69c36bc`).

## Static Analysis & Quality Gates

| Check | Status | Evidence |
| --- | --- | --- |
| `cargo fmt --all -- --check` | **PASS** | Local Linux, CI `ubuntu-latest`, and CI `windows-latest` |
| `cargo check --workspace --all-targets` | **PASS** | Local Linux (`0` errors, `0` warnings) |
| `cargo clippy --workspace --all-targets -- -D warnings` | **PASS** | Local Linux, CI `ubuntu-latest`, and CI `windows-latest` (`0` errors, `0` warnings) |
| `todo!()` / `unimplemented!()` scan | **PASS** | `0` occurrences inside `crates/` |
| `.NET` production code / binary scan | **PASS** | `0` production hits; `ldd` clean on Linux; zero managed DLL refs in `H-TerminalRust.exe` |
| `rustsec/audit-check@v2` (`Cargo.lock`) | **PASS** | CI job `163011269783`: `0` vulnerabilities (8 unmaintained warnings, 4 yanked crates) |
| `cargo-audit` / `cargo-deny` (local VM) | **NOT VERIFIED** | Not preinstalled in local container; covered by CI `security-audit` |
| `desktop-file-validate` | **PASS** | Executed in CI `ubuntu-latest` `.deb` packaging step |
| `metainfo.xml` XML parse | **PASS** | `ElementTree.parse` OK locally |

## Automated Test Suite Results (`cargo test --workspace`)

| Crate / Target | Linux (Local & CI) | Windows (CI `windows-latest`) | Scope |
| --- | ---: | ---: | --- |
| `hterminal-core` (`tests/core_tests.rs`) | **12 passed** | **12 passed** | Colors, bilingual paste guard, path expansion, HTML XSS/CSS escaping, URL allowlist, session restore & clamping, settings sanitization, v2 PascalCase migration & backup, theme aliasing, UNC/shell-sub/bg-image guards, URL trimming, history secret filter/sort/clear |
| `hterminal-arabic` (`tests/arabic_tests.rs`) | **3 passed** | **3 passed** | Extended Unicode blocks/digits/diacritics, contextual shaping & `U+06C3` fix & Lam-Alef, BiDi matrix & clusters |
| `hterminal-engine` (`tests/engine_tests.rs`) | **10 passed** | **10 passed** | Alt-screen + DSR/DA, combining flood cap, DEC line drawing + mouse modes + modified keys, ISO 8613-6 colon truecolor + underline styles + `DECSCUSR`, paste breakout stripping, `OSC 8` allowlist & `OSC 52` blocked, BCE + resize reflow, oversized OSC discard, combining-aware search columns, chunked UTF-8 Arabic |
| `hterminal-platform` (`tests/platform_tests.rs`) | **5 passed** | **5 passed** | DE/display server detection, Linux shell discovery + usrmerge dedup, safe URL opener scheme rejection, `/etc/os-release` parsing, Windows version capability gates |
| `hterminal-plugins` (`tests/plugin_tests.rs`) | **2 passed** | **2 passed** | Built-in commands registration/execution, manifest validation (permissions, API v1, ESC rejection, SHA-256 allowlist) |
| `hterminal-pty` (`tests/pty_tests.rs`) | **2 passed** (Unix) | **1 passed** (Windows) | Unix: live POSIX PTY Arabic echo + resize + exit, unsafe launch rejection + kill. Windows: `windows_conpty_discovery_and_lifecycle` (shell discovery, unsafe launch rejection, real ConPTY `cmd.exe` echo + resize + kill) |
| `hterminal-app` (unit tests) | **5 passed** | **5 passed** | Default keybinding action mapping, gesture matching, `Rect::contains`, bilingual palette entries/filtering, cross-platform workspace tab/pin/move/split/divider/session-snapshot lifecycle |
| `tests/arabic/arabic_matrix.rs` | **20 passed** | **20 passed** | All 20 Arabic/BiDi/Unicode/OpenType (`cosmic-text`)/cursor/selection/copy-paste/history/scrollback/reflow/emoji ZWJ scenarios |
| `tests/perf/perf_bench.rs` | 1 ignored (run in release) | 1 ignored | Micro-benchmarks (`docs/PERFORMANCE_REPORT.md`) |
| **TOTAL** | **59 passed, 0 failed, 1 ignored** | **58 passed, 0 failed, 1 ignored** | **PASS on both OSes** |

## Arabic Visual Quality Gate Breakdown (`tests/arabic/arabic_matrix.rs`)

| Category | Scenarios | Status |
| --- | --- | --- |
| Unicode logical-order preservation | `s01`, `s02`, `s08`, `s09`, `s10`, `s11`, `s12`, `s17`, `s18` | **PASS** (automated) |
| BiDi layout & bracket mirroring | `s03`, `s04`, `s05`, `s06`, `s20` | **PASS** (automated) |
| OpenType shaping (`cosmic-text` HarfBuzz/`rustybuzz` glyph production) | `s19` | **PASS** (automated glyph check — Linux & Windows) |
| Cursor mapping across combining marks | `s14` | **PASS** (automated) |
| Selection & cluster boundary safety | `s07`, `s15`, `s20` | **PASS** (automated) |
| Clipboard copy/paste round-trip, history & Arabic paste guard | `s13`, `s16` | **PASS** (automated) |
| **Actual visual desktop screenshot rendering (Wayland/X11/DX12)** | All 20 scenarios visually | **NOT VERIFIED** (requires live interactive desktop) |

## Remaining Verification Gaps

- **Interactive GUI runtime & screenshots**: Window layout, Settings 4-tab modal, IME composition, multi-window, mouse clicks/scrolling, drag-and-drop, and Mica/Acrylic DWM appearance on Windows 11/10 are **NOT VERIFIED**.
- **Linux `ARM64` & Windows `ARM64`**: **NOT VERIFIED** (not compiled or tested).
- **Fedora RPM / Arch PKGBUILD / Flatpak**: Templates only — **NOT VERIFIED** on native distros.
