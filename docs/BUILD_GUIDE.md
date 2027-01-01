# Build Guide — H-TerminalRust (v3.1.0)

H-TerminalRust builds purely with **stable Rust** (`rust-toolchain.toml`). No `.NET SDK`, C#, Node.js, or NuGet packages are required.

## Prerequisites

### All Platforms
- Rust stable toolchain with `rustfmt` and `clippy` (auto-selected via `rust-toolchain.toml`)
- Git

### Linux (Ubuntu / Debian)
```bash
sudo apt-get update
sudo apt-get install -y --no-install-recommends \
  pkg-config cmake gcc g++ \
  libxkbcommon-dev libwayland-dev \
  libxcb-shape0-dev libxcb-xfixes0-dev \
  libfontconfig1-dev libfreetype6-dev \
  desktop-file-utils dpkg-dev
```

Recommended Arabic fonts at runtime:
```bash
sudo apt-get install -y fonts-noto-core fonts-dejavu-core
```

### Windows (x86_64)
- Rust stable (`x86_64-pc-windows-msvc`)
- Visual Studio Build Tools ("Desktop development with C++")
- Optional for installer generation: Inno Setup 6 (`choco install innosetup -y`)

## Build & Quality Commands

```bash
# Format check
cargo fmt --all -- --check

# Strict lint across all 7 crates and test targets
cargo clippy --workspace --all-targets -- -D warnings

# Run all unit, integration, and 20-scenario Arabic regression tests
cargo test --workspace

# Run Arabic matrix explicitly
cargo test -p hterminal-app --test arabic_matrix

# Run release-mode micro-benchmarks
cargo test --release -p hterminal-app --test perf_bench -- --ignored --nocapture

# Build optimized release binary (opt-level 3, thin LTO, stripped)
cargo build --release --bin h-terminal
```

## Output Binaries

- Linux: `target/release/h-terminal` (packaged as `h-terminal-rust` in `.deb`, `.AppImage`, `.tar.gz`)
- Windows: `target/release/h-terminal.exe` (packaged as `H-TerminalRust.exe`, portable `.zip`, and `H-TerminalRustSetup.exe`)

## Packaging

- **Linux `.deb` / `.AppImage` / `.tar.gz`**: Built automatically in `.github/workflows/ci-release.yml`.
- **Linux RPM / Arch / Flatpak**: Pure-Rust templates are maintained under `packaging/linux/rpm/h-terminal.spec`, `packaging/linux/arch/PKGBUILD`, and `packaging/linux/flatpak/io.github.hayderfuad.HTerminal.yml` (verify on native target distros before publishing).
- **Windows Setup**: Run `iscc installer/H-TerminalRust.iss` after staging `dist/portable/H-TerminalRust.exe`.

## Cross-Compilation & ARM64 Notes

- `x86_64-unknown-linux-gnu` is built and runtime-tested (library/unit/PTY/Arabic tests) on this Ubuntu 24.04 environment.
- `x86_64-pc-windows-msvc` CI build/test/packaging runs on GitHub Actions `windows-latest` runners (v3.0.0 verified green; v3.1.0 pending push/CI run).
- **Windows ARM64 and Linux ARM64 are NOT yet built or runtime-verified** and must not be advertised as verified until tested on ARM64 runners.
