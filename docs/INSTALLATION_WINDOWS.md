# Windows Installation Guide — H-TerminalRust

H-TerminalRust is a **native Rust GUI binary** (`windows_subsystem = "windows"` in release builds, PE Subsystem `2`) with **zero .NET runtime requirement**.

## Requirements

- Windows 10 (1809+) or Windows 11 (`x86_64` or `ARM64` — both CI-verified in run `53046918325`)
- GPU driver with DX12/Vulkan/OpenGL support (falls back to software adapter automatically if hardware GPU is unavailable)
- No administrator privileges required (default install is per-user under `%LOCALAPPDATA%\Programs\H-TerminalRust`)

## Option 1: Installer (`H-TerminalRustSetup.exe`, `x86_64`)

1. Download `H-TerminalRustSetup.exe` from the release artifacts and verify its SHA-256 hash against `SHA256SUMS.txt`.
2. Run `H-TerminalRustSetup.exe` (supports English and Arabic wizard languages).
3. Launch **H-TerminalRust** from the Start Menu, Desktop shortcut (optional), or `Win+R` → `H-TerminalRust`.

Upgrades preserve user configuration under `%APPDATA%\H-Terminal\`.

## Option 2: Portable Binary / ZIP (`x86_64` and `ARM64`)

1. Download `H-TerminalRust-3.1.0-windows-x86_64.zip` (or `H-TerminalRust-3.1.0-windows-arm64.zip` on ARM64 PCs).
2. Extract to any user-writable directory.
3. Run `H-TerminalRust.exe` (no console window opens behind the GUI in release builds).

## Startup Diagnostics & Logs

- Release builds suppress the stray console window via `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`.
- Fatal startup failures (`EventLoop`, window creation, `wgpu` initialization, or panics) are written to the structured JSONL logs under `%LOCALAPPDATA%\H-Terminal\logs\` (fallback `%APPDATA%\H-Terminal\logs\`) and surfaced via a native Win32 `MessageBoxW` error dialog showing the log directory path.
- Debug builds retain the console subsystem for interactive developer logs.

## Migrating from H-Terminal v2 (C# / .NET)

- On startup, `SettingsService` detects legacy PascalCase v1/v2 `settings.json` files, saves a backup (`settings.json.v{N}.bak`), and migrates recognized settings safely.
- Legacy theme IDs are automatically aliased (`dark-fluent` → `oled-dark`, `light-fluent` → `fluent-light`, `arabic-midnight` → `midnight-gold`).

## Detected Shells

H-TerminalRust checks Windows installations for PowerShell 7 (`pwsh`), Windows PowerShell 5.1, CMD (UTF-8), Git Bash, and registered WSL distributions via the Windows Registry.

## Verification Status Note (v3.1.0)

- **Windows `x86_64` CI (`windows-latest`, run `53046918325`)**: **PASS** — `fmt`, `clippy -D warnings`, **59/59** tests (incl. 20/20 Arabic matrix & `windows_conpty_discovery_and_lifecycle`), PE32+ `0x8664` GUI Subsystem `2`, zero `.NET` DLL references, portable ZIP (`testzip=None`), and `H-TerminalRustSetup.exe`.
- **Windows `ARM64` CI (`windows-11-arm`, run `53046918325`)**: **PASS** — `clippy -D warnings`, **59/59** tests (incl. native ARM64 ConPTY), PE32+ `0xAA64` GUI Subsystem `2`, zero `.NET` DLL references, and portable ZIP (`testzip=None`).
- **Interactive Windows GUI / DWM Mica & Acrylic visual appearance**: **NOT VERIFIED** — requires launching the app on an interactive Windows 10/11 desktop.
