# Linux Installation Guide — H-TerminalRust

H-TerminalRust is a **native Rust binary** with **zero .NET runtime requirement**.

## Runtime Requirements

- Linux `x86_64` or `ARM64` (`aarch64`) with glibc 2.39+ (CI binaries built natively on Ubuntu 24.04 `ubuntu-latest` and `ubuntu-24.04-arm` in run `53046918325`)
- `libfontconfig1`, `libfreetype6`, `libxkbcommon0`
- Wayland or X11 display server (or Mesa Lavapipe software renderer fallback)
- Recommended Arabic fonts: `Noto Sans Arabic`, `DejaVu Sans Mono`, or `FreeSerif` (plus `Noto Color Emoji` for color emoji)

## Option 1: Debian / Ubuntu (`.deb`)

`x86_64` (`amd64`):

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
sudo apt install ./H-TerminalRust-3.1.0-linux-x86_64.deb
h-terminal-rust
```

`ARM64` (`arm64`):

```bash
sudo apt install ./H-TerminalRust-3.1.0-linux-aarch64.deb
h-terminal-rust
```

## Option 2: AppImage (`x86_64`)

```bash
chmod +x H-TerminalRust-3.1.0-linux-x86_64.AppImage
./H-TerminalRust-3.1.0-linux-x86_64.AppImage
```

Desktop & AppStream notes:
- `h-terminal-rust.desktop` sets `StartupWMClass=H-TerminalRust` (matching X11/Wayland `WM_CLASS(STRING) = "h-terminal-rust", "H-TerminalRust"`), includes `Comment[ar]`, and passes `desktop-file-validate` with `0` hints.
- `io.github.hayderfuad.HTerminalRust.metainfo.xml` passes `appstreamcli validate` and `appstreamcli validate-tree` with `0` errors and `0` warnings (`1` pedantic CID uppercase note). Note that `appimagetool` (continuous build 370) still prints a non-fatal hint looking for `h-terminal-rust.appdata.xml` because it expects the desktop basename rather than the AppStream component ID.

## Option 3: Portable Archive (`.tar.gz`)

```bash
tar -xzf H-TerminalRust-3.1.0-linux-x86_64.tar.gz   # or linux-aarch64.tar.gz
./h-terminal-rust
```

## Packaging Templates (Fedora / Arch / Flatpak)

Pure-Rust packaging templates (updated to reference `io.github.hayderfuad.HTerminalRust.metainfo.xml`) are provided under:
- `packaging/linux/rpm/h-terminal.spec`
- `packaging/linux/arch/PKGBUILD`
- `packaging/linux/flatpak/io.github.hayderfuad.HTerminal.yml`

These templates have **not** yet been built/tested inside native Fedora, Arch, or Flatpak sandboxes.

## Configuration & Logs

- Config directory: `${XDG_CONFIG_HOME:-~/.config}/H-Terminal/`
- Logs: local JSONL files with `0600`/`0700` Unix permissions and 5 MB rotation.
- Zero telemetry: `telemetry_enabled` is always forced `false`.

## Verification Status Note (v3.1.0)

- **Linux `x86_64` CI (`ubuntu-latest`, run `53046918325`)**: **PASS** — **60/60** tests, `ldd` clean, `.deb`/`.AppImage`/`.tar.gz` verified.
- **Linux `ARM64` CI (`ubuntu-24.04-arm`, run `53046918325`)**: **PASS** — **60/60** tests, `ldd` clean, `.deb`/`.tar.gz` verified.
- **Live GUI Visual QA (`Xvfb` X11 + Mesa Lavapipe)**: **PASS** (5 screenshots in `docs/screenshots/`).
- **Physical Wayland / hardware GPU / IME**: **NOT VERIFIED**.
