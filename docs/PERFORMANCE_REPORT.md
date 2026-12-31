# Performance Report — H-TerminalRust (v3.1.0)

> All measurements below were actually executed inside this Linux `x86_64` VM. No values are extrapolated or estimated.

## Measurement Environment

- **Host**: Ubuntu 24.04 (`x86_64-unknown-linux-gnu`), headless remote VM (with `fonts-noto-core` installed for the 2026-12-31 re-run)
- **Compiler**: `rustc 1.100.0 (0ef1bc386 2026-11-09)`, `cargo 1.100.0 (3acc79c0c 2026-11-05)` (`--release`: `opt-level = 3`, `lto = "thin"`, `codegen-units = 1`, `strip = true`)
- **Commands executed**:
  ```bash
  cargo build --release --workspace --bin h-terminal
  cargo test --release -p hterminal-app --test perf_bench -- --ignored --nocapture
  ldd target/release/h-terminal
  ```

## Release Binary & Linkage

- **Linux local executable**: `target/release/h-terminal` (stripped ELF 64-bit LSB pie executable, x86-64)
- **Windows `x86_64` CI executable (Run `53046918325`)**: `H-TerminalRust.exe` (`10,825,728` bytes, PE32+ GUI Subsystem `2`)
- **Windows `ARM64` CI executable (Run `53046918325`)**: `H-TerminalRust-arm64.exe` (`9,553,408` bytes, PE32+ `0xAA64` GUI Subsystem `2`)
- **Direct Linux dynamic links (`ldd`)**:
  - `linux-vdso.so.1`
  - `libc.so.6`
  - `ld-linux-x86-64.so.2`
  - `libgcc_s.so.1`
  - `libm.so.6`
- Note: Display/GPU/font libraries (Wayland, X11, Vulkan, fontconfig, etc.) load dynamically at runtime via `dlopen` when opening a GUI window. Zero `.NET`, CoreCLR, or Mono linkage exists (`DOTNET_FOUND=0`).

## Measured Micro-Benchmarks (`tests/perf/perf_bench.rs`)

| Benchmark | Workload | Initial (`2026-12-29`) | Pre-hardening (`2026-12-29`) | Final (`2026-12-31`, post-fix `33c2478` code) |
| --- | --- | ---: | ---: | ---: |
| `VT_ASCII_SGR` | 20,000 lines with 24-bit truecolor SGR (`1.91 MiB`) | `0.165 s` (`11.56 MiB/s`) | `0.120 s` (`15.87 MiB/s`) | **`0.122 s` (`15.57 MiB/s`)** |
| `VT_ARABIC_UTF8` | 10,000 mixed Arabic + diacritics + UTF-8 lines (`1.25 MiB`) | `0.133 s` (`9.38 MiB/s`) | `0.105 s` (`11.89 MiB/s`) | **`0.107 s` (`11.64 MiB/s`)** |
| `SCROLLBACK_SEARCH_10K` | Case-insensitive search over 10,000 rows (`10,039` hits) | `26.921 ms` | `18.924 ms` | **`19.885 ms`** |
| `RESIZE_REFLOW_20X` | 20 soft-wrap reflow resizes (`120↔80`, 10,000-row scrollback) | `700.542 ms` (`35.027 ms/resize`) | `515.006 ms` (`25.750 ms/resize`) | **`585.851 ms` (`29.293 ms/resize`)** |
| `ARABIC_BIDI_10K` | 10,000 `VisualLineLayout::from_logical` calls on mixed AR/EN/diacritics | `150.994 ms` (`15.099 µs/line`) | `126.410 ms` (`12.641 µs/line`) | **`122.614 ms` (`12.261 µs/line`)** |
| `ARABIC_SHAPER_10K` | 10,000 `shape_arabic` fallback shaper calls | `80.570 ms` (`8.057 µs/line`) | `64.442 ms` (`6.444 µs/line`) | **`61.348 ms` (`6.135 µs/line`)** |
| `COSMIC_TEXT_ARABIC_1K` | 1,000 uncached `cosmic-text` HarfBuzz/`rustybuzz` shaping calls (`68,000` glyphs) | `159.716 ms` (`159.716 µs/line`) | `148.353 ms` (`148.353 µs/line`) | **`265.201 ms` (`265.202 µs/line`)** |

*(Note: `COSMIC_TEXT_ARABIC_1K` reflects `fonts-noto-core` Arabic OpenType shaping installed for live visual QA; `RESIZE_REFLOW_20X` reflects cursor-aware tracking added in `resize_with_cursor`.)*

## Engineering Takeaways & Not-Yet-Measured Areas

- Uncached `cosmic-text` Arabic shaping with full `Noto Sans Arabic` OpenType tables costs ~`265 µs/line`, reinforcing the value of `GpuRenderer`'s **512-entry LRU row shaping cache** keyed by `TerminalLine::revision` and keeping pure ASCII rows on a direct cell-aligned fast path.
- `RESIZE_REFLOW` costs ~`29 ms/resize` on a 10,000-line Arabic/UTF-8 scrollback buffer with exact cursor tracking.
- **NOT VERIFIED**: End-to-end hardware GPU frame latency, VRAM/RSS memory footprint under real Wayland/X11/DX12 sessions, tab-switch latency, Windows ConPTY throughput, and input-to-photon latency. Those require physical desktop hardware.
