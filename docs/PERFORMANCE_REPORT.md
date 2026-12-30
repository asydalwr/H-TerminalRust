# Performance Report — H-TerminalRust (v3.1.0)

> All measurements below were actually executed inside this Linux `x86_64` VM on 2026-12-29. No values are extrapolated or estimated.

## Measurement Environment

- **Host**: Ubuntu 24.04 (`x86_64-unknown-linux-gnu`), headless remote VM
- **Compiler**: `rustc 1.100.0 (0ef1bc386 2026-11-09)`, `cargo 1.100.0 (3acc79c0c 2026-11-05)` (`--release`: `opt-level = 3`, `lto = "thin"`, `codegen-units = 1`, `strip = true`)
- **Commands executed**:
  ```bash
  cargo build --release --workspace --bin h-terminal
  cargo test --release -p hterminal-app --test perf_bench -- --ignored --nocapture
  ldd target/release/h-terminal
  ```

## Release Binary & Linkage

- **Linux local executable**: `target/release/h-terminal` (**13 MB**, stripped ELF 64-bit LSB pie executable, x86-64, BuildID `66fa60326bd08292e90a4c67931e589880dc5f85`)
- **Linux CI executable (`.deb`)**: `/usr/bin/h-terminal-rust` (`12,688,344` bytes)
- **Windows CI executable**: `H-TerminalRust.exe` (`10,812,928` bytes, PE32+ x86-64)
- **Direct Linux dynamic links (`ldd`)**:
  - `linux-vdso.so.1`
  - `libc.so.6`
  - `ld-linux-x86-64.so.2`
  - `libgcc_s.so.1`
  - `libm.so.6`
- Note: Display/GPU/font libraries (Wayland, X11, Vulkan, fontconfig, etc.) load dynamically at runtime via `dlopen` when opening a GUI window. Zero `.NET`, CoreCLR, or Mono linkage exists.

## Measured Micro-Benchmarks (`tests/perf/perf_bench.rs`)

Two actual release-mode executions were recorded on 2026-12-29:

| Benchmark | Workload | Initial Run (`task-371`) | Final Re-run (`2026-12-29T15:19`) |
| --- | --- | ---: | ---: |
| `VT_ASCII_SGR` | 20,000 lines with 24-bit truecolor SGR (`1.91 MiB`) | `0.165 s` (`11.56 MiB/s`) | **`0.120 s` (`15.87 MiB/s`)** |
| `VT_ARABIC_UTF8` | 10,000 mixed Arabic + diacritics + UTF-8 lines (`1.25 MiB`) | `0.133 s` (`9.38 MiB/s`) | **`0.105 s` (`11.89 MiB/s`)** |
| `SCROLLBACK_SEARCH_10K` | Case-insensitive search over 10,000 rows (`10,039` hits) | `26.921 ms` | **`18.924 ms`** |
| `RESIZE_REFLOW_20X` | 20 soft-wrap reflow resizes (`120↔80`, 10,000-row scrollback) | `700.542 ms` (`35.027 ms/resize`) | **`515.006 ms` (`25.750 ms/resize`)** |
| `ARABIC_BIDI_10K` | 10,000 `VisualLineLayout::from_logical` calls on mixed AR/EN/diacritics | `150.994 ms` (`15.099 µs/line`) | **`126.410 ms` (`12.641 µs/line`)** |
| `ARABIC_SHAPER_10K` | 10,000 `shape_arabic` fallback shaper calls | `80.570 ms` (`8.057 µs/line`) | **`64.442 ms` (`6.444 µs/line`)** |
| `COSMIC_TEXT_ARABIC_1K` | 1,000 uncached `cosmic-text` HarfBuzz/`rustybuzz` shaping calls (`68,000` glyphs) | `159.716 ms` (`159.716 µs/line`) | **`148.353 ms` (`148.353 µs/line`)** |

## Engineering Takeaways & Not-Yet-Measured Areas

- Uncached `cosmic-text` shaping costs ~`148–160 µs/line`, confirming the value of `GpuRenderer`'s **512-entry LRU row shaping cache** keyed by `TerminalLine::revision` and keeping pure ASCII rows on a direct cell-aligned fast path.
- `RESIZE_REFLOW` costs ~`26–35 ms/resize` when reflowing a full 10,000-line Arabic/UTF-8 scrollback buffer — acceptable for resize completion, with incremental visible-first reflow available as a future optimization.
- **NOT VERIFIED**: End-to-end GPU frame latency, VRAM/RSS memory footprint under real Wayland/X11/DX12 sessions, tab-switch latency, Windows ConPTY throughput, and input-to-photon latency. Those require interactive desktop hardware with a real display/GPU.
