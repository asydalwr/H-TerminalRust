# Linux Installation Guide — H-TerminalRust

H-TerminalRust is a **native Rust binary** with **zero .NET runtime requirement**.

## Runtime Requirements

- Linux `x86_64` with glibc 2.39+ (for release binaries built on Ubuntu 24.04; `ARM64` is not yet verified)
- `libfontconfig1`, `libfreetype6`, `libxkbcommon0`
- Wayland or X11 display server (or software renderer fallback)
- Recommended Arabic fonts: `Noto Sans Arabic`, `DejaVu Sans Mono`, or `FreeSerif`

## Option 1: Debian / Ubuntu (`.deb`)

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
sudo apt install ./H-TerminalRust-3.1.0-linux-x86_64.deb
h-terminal-rust
```

## Option 2: AppImage

```bash
chmod +x H-TerminalRust-3.1.0-linux-x86_64.AppImage
./H-TerminalRust-3.1.0-linux-x86_64.AppImage
```

## Option 3: Portable Archive (`.tar.gz`)

```bash
tar -xzf H-TerminalRust-3.1.0-linux-x86_64.tar.gz
./h-terminal-rust
```

## Packaging Templates (Fedora / Arch / Flatpak)

Pure-Rust packaging templates are provided under:
- `packaging/linux/rpm/h-terminal.spec`
- `packaging/linux/arch/PKGBUILD`
- `packaging/linux/flatpak/io.github.hayderfuad.HTerminal.yml`

These templates are provided as community starting points and have **not** yet been built/tested inside Fedora, Arch, or Flatpak sandboxes.

## Configuration & Logs

- Config directory: `${XDG_CONFIG_HOME:-~/.config}/H-Terminal/`
- Logs: local JSONL files with `0600`/`0700` Unix permissions and 5 MB rotation.
- Zero telemetry: `telemetry_enabled` is always forced `false`.
