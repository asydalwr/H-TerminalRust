# Performance Report — H-TerminalRust (v3.1.0)

> All measurements below were actually executed inside this Linux `x86_64` VM on 2026-12-29. No values are extrapolated or estimated.

## Measurement Environment

- **Host**: Ubuntu 24.04 (`x86_64-unknown-linux-gnu`), headless remote VM
- **Compiler**: `rustc 1.100.0` (`--release`: `opt-level = 3`, `lto = "thin"`, `codegen-units = 1`, `strip = true`)
- **Command**:
  ```bash
  cargo build --release --bin h-terminal
  cargo test --release -p hterminal-app --test perf_bench -- --ignored --nocapture
  ```

## Release Binary & Linkage

- **Executable**: `target/release/h-terminal`
- **Size**: **13 MB** (stripped, thin LTO)
- **Direct dynamic links (`ldd`)**:
  - `linux-vdso.so.1`
  - `libc.so.6`
  - `ld-linux-x86-64.so.2`
  - `libgcc_s.so.1`
  - `libm.so.6`
- Note: Display/GPU/font libraries (Wayland, X11, Vulkan, fontconfig, etc.) are loaded dynamically at runtime via `dlopen` when opening a GUI window. Zero `.NET`, CoreCLR, or Mono linkage exists.

## Measured Micro-Benchmarks (`tests/perf/perf_bench.rs`)

| Benchmark | Workload | Measured Time | Measured Throughput / Latency |
| --- | --- | ---: | ---: |
| `VT_ASCII_SGR` | 20,000 lines with 24-bit truecolor SGR (`1.91 MiB`) | `0.165 s` | **`11.56 MiB/s`** |
| `VT_ARABIC_UTF8` | 10,000 mixed Arabic + diacritics + UTF-8 lines (`1.25 MiB`) | `0.133 s` | **`9.38 MiB/s`** |
| `SCROLLBACK_SEARCH_10K` | Case-insensitive search across 10,000 scrollback rows (`10,039` hits) | `26.921 ms` | `26.92 ms` total |
| `RESIZE_REFLOW_20X` | 20 soft-wrap reflow resizes (`120↔80`, 10,000-row scrollback) | `700.542 ms` | **`35.03 ms/resize`** |
| `ARABIC_BIDI_10K` | 10,000 `VisualLineLayout::from_logical` calls on mixed AR/EN/diacritics | `150.994 ms` | **`15.10 µs/line`** |
| `ARABIC_SHAPER_10K` | 10,000 `shape_arabic` fallback shaper calls | `80.570 ms` | **`8.06 µs/line`** |
| `COSMIC_TEXT_ARABIC_1K` | 1,000 uncached `cosmic-text` HarfBuzz/`rustybuzz` shaping calls (`68,000` glyphs) | `159.716 ms` | **`159.72 µs/line`** |

## Engineering Takeaways & Not-Yet-Measured Areas

- Uncached `cosmic-text` shaping costs ~`160 µs/line`, confirming why `GpuRenderer` keys a **512-entry LRU row shaping cache** by `TerminalLine::revision` and keeps pure ASCII rows on a direct cell-aligned fast path.
- `RESIZE_REFLOW_20X` takes `35 ms/resize` when reflowing a full 10,000-line Arabic/UTF-8 scrollback buffer — acceptable for interactive window resize ends, and a future optimization target (incremental visible-first reflow) if profiling shows stalls on huge buffers during continuous drag-resize.
- **Not yet measured**: End-to-end GPU frame latency, VRAM/RSS memory footprint under real Wayland/X11/DX12 sessions, tab-switch latency, Windows ConPTY throughput, and input-to-photon latency. Those require interactive desktop hardware with a real display/GPU.
