# Windows Installation Guide — H-TerminalRust

H-TerminalRust is a **native Rust binary** with **zero .NET runtime requirement**.

## Requirements

- Windows 10 (1809+) or Windows 11 (`x86_64` — `ARM64` is not yet verified)
- GPU driver with DX12/Vulkan/OpenGL support (falls back to software adapter automatically if hardware GPU is unavailable)
- No administrator privileges required (default install is per-user under `%LOCALAPPDATA%\Programs\H-TerminalRust`)

## Option 1: Installer (`H-TerminalRustSetup.exe`)

1. Download `H-TerminalRustSetup.exe` from the GitHub Releases page and verify its SHA-256 hash against `SHA256SUMS.txt`.
2. Run `H-TerminalRustSetup.exe` (supports English and Arabic wizard languages).
3. Launch **H-TerminalRust** from the Start Menu, Desktop shortcut (optional), or `Win+R` → `H-TerminalRust`.

Upgrades preserve user configuration under `%APPDATA%\H-Terminal\`.

## Option 2: Portable Binary / ZIP

1. Download `H-TerminalRust-3.1.0-windows-x86_64.zip` (or standalone `H-TerminalRust.exe`).
2. Extract to any user-writable directory.
3. Run `H-TerminalRust.exe`.

## Migrating from H-Terminal v2 (C# / .NET)

- On startup, `SettingsService` detects legacy PascalCase v1/v2 `settings.json` files, saves a backup (`settings.json.v{N}.bak`), and migrates recognized settings safely.
- Legacy theme IDs are automatically aliased (`dark-fluent` → `oled-dark`, `light-fluent` → `fluent-light`, `arabic-midnight` → `midnight-gold`).

## Detected Shells

H-TerminalRust checks Windows installations for PowerShell 7 (`pwsh`), Windows PowerShell 5.1, CMD (UTF-8), Git Bash, and registered WSL distributions via the Windows Registry.

## Verification Status Note

- The v3.0.0 Windows x64 build passed GitHub Actions CI (`windows-latest`).
- v3.1.0 adds `windows-sys` DWM backdrop, `RtlGetVersion`, `ChildJobObject`, and Registry/WSL discovery; **v3.1.0 requires a fresh `windows-latest` CI run to verify compilation and runtime behavior on Windows**.
