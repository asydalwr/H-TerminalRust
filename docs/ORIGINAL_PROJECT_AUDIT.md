# Original Project Audit — H-Terminal (C# / .NET 8 Reference)

> Read-only reference repository: `https://github.com/asydalwr/H-Terminal`  
> Audited commit: shallow clone (`HEAD` as of 2026-12-29)  
> Scope: Source-code verified inventory (16,799 lines across `src/` and `tests/`). Features are listed **only** when backed by actual implementation code.

## 1. Repository & Stack Overview

| Component | Original Technology | Lines (src) | Primary Responsibility |
| --- | --- | ---: | --- |
| `src/HTerminal.Core` | C# / .NET 8 class library | 534 | `AppMetadata`, `AppPaths`, `TerminalCell`, `TerminalColor`, `TerminalProfile`, `AppSettings`, `PtyAbstractions` / `PtyBackendRegistry` |
| `src/HTerminal.Arabic` | C# / .NET 8 class library | 1,073 | `ArabicUnicode`, `ArabicJoiningTable`, `ArabicShaper`, `BidiEngine` (UAX #9 + N0 + tech-token mask), `ArabicTextLayoutEngine` |
| `src/HTerminal.Engine` | C# / .NET 8 class library | 2,108 | `VtParser` (VT500 streaming), `TerminalState`, `TerminalBuffer` (ring scrollback), `InputEncoder`, `TerminalSession`, `IVtActionHandler` |
| `src/HTerminal.Configuration` | C# / .NET 8 class library | 451 | `SettingsService`, `SessionRestoreService`, `HistoryService`, `ThemeCatalog` |
| `src/HTerminal.Diagnostics` | C# / .NET 8 class library | 98 | `StructuredLogger` (local JSONL logs) |
| `src/HTerminal.Services` | C# / .NET 8 class library | 239 | `SecurityGuard`, `UrlDetector`, `ProfileService`, `ExportService` |
| `src/HTerminal.Plugins` | C# / .NET 8 class library | 166 | `IHTerminalPlugin`, `IPluginContext`, `PluginManager`, `SystemDiagnosticsPlugin`, `TimestampInsertPlugin` |
| `src/HTerminal.Platform.Windows` | C# / .NET 8 P/Invoke | 1,156 | `ConPtyProcess` (ConPTY + Job Object + pipe fallback), `ShellDiscovery` (Registry + WSL), `WindowsVersionCompatibility`, `DwmBackdropHelper`, `DirectWriteInterop`, `NativeMethods` |
| `src/HTerminal.Platform.Linux` | C# / .NET 8 P/Invoke | 1,375 | `LinuxPtyProcess` (openpty/posix_openpt + fork/execve + poll), `LinuxNativeMethods` (`IUTF8` termios), `LinuxEnvironmentDetector`, `LinuxShellDiscovery` (`/etc/shells` + `$SHELL`), `LinuxPlatformBootstrapper` |
| `src/HTerminal.Rendering` | WPF + DirectWrite | 1,119 | `TerminalViewportControl` (cached DirectWrite `TextLine`, hit-testing, IME, SGR mouse, URL Ctrl+Click, search highlight) |
| `src/HTerminal.App` | WPF Desktop App | 2,404 | `MainWindow`, `SettingsWindow`, `AboutWindow`, `SplashWindow`, `PaneNode`, `SplitPaneHost` |
| `src/HTerminal.Linux.App` | Avalonia + SkiaSharp + HarfBuzz | 3,341 | `MainWindow`, `SettingsWindow`, `AboutWindow`, `SplashWindow`, `LinuxTerminalControl`, `HarfBuzzArabicRenderer`, `LinuxTabModels` |

Test projects in original repo: `HTerminal.ArabicTests`, `HTerminal.AvaloniaTests`, `HTerminal.IntegrationTests`, `HTerminal.LinuxPlatformTests`, `HTerminal.PerformanceTests`, `HTerminal.UnitTests`.

## 2. Verified Feature Inventory (Source-Backed)

### 2.1 Core Terminal Engine (`HTerminal.Engine`)
- **Streaming VT500/xterm parser** (`VtParser.cs`): ground ASCII batch fast-path, incremental UTF-8 decoding safe against `0x9C` continuation bytes, `CAN`/`SUB` abort, `ESC` intermediates (`(`, `)`), `CSI` with private markers (`<`, `=`, `>`, `?`), intermediates (e.g. `SP`), and `:` sub-parameters (ISO 8613-6), `OSC` capped at 4096 bytes terminated by `BEL` or `ESC \` or safe `0x9C`, `DCS`/`SOS`/`PM`/`APC` safely ignored.
- **State machine** (`TerminalState.cs`):
  - Primary and alternate screen buffers (`?47`, `?1047`, `?1049`) with save/restore cursor (`DECSC`/`DECRC`, `CSI s`/`u`).
  - Cursor positioning (`CUU`, `CUD`, `CUF`, `CUB`, `CNL`, `CPL`, `CHA`, `HPA`, `CUP`, `HVP`, `VPA`, `CHT`, `CBT`, `IND`, `NEL`, `RI`), scrolling regions (`DECSTBM`), `SU`/`SD`, `IL`/`DL`, `ICH`/`DCH`, `ECH`, `ED` (`0..3`), `EL` (`0..2`), `REP` (`b`).
  - DEC Special Graphics line drawing (`ESC ( 0`/`B`, `ESC ) 0`/`B`, `SO`/`SI`).
  - `DECSCUSR` (`CSI Ps SP q`) cursor shape (`Block`, `Underline`, `Bar`).
  - `DECKPAM`/`DECKPNM` (`ESC =`/`>`), `DECCKM` (`?1`), `DECAWM` (`?7`), `DECTCEM` (`?25`), `2004` bracketed paste, `2026` synchronized output.
  - Mouse tracking (`?1000`, `?1002`, `?1003`), focus reporting (`?1004`), SGR mouse mode (`?1006`).
  - `DA1` (`CSI c`), `DA2` (`CSI > c`), `DSR` (`CSI 5n`, `CSI 6n`), `RIS` (`ESC c`), `BEL` event.
  - SGR attributes: Bold, Dim, Italic, Underline (`4`, `4:0`, `4:2`), DoubleUnderline (`21`, `4:2`), Blink, Reverse, Hidden, Strikethrough, reset codes (`22..29`), ANSI 16 (`30..37`, `40..47`, `90..97`, `100..107`), xterm-256 (`38;5;n`, `48;5;n`), Truecolor (`38;2;R;G;B`, `48;2;R;G;B`, `38:2:CS:R:G:B`).
  - OSC sequences: `0`/`2` title, `7` `file://` cwd, `8` hyperlinks, `9;9;<cwd>`.
  - Zero-width attachment: Arabic diacritics, combining marks, ZWNJ/ZWJ/LRM/RLM/ALM, variation selectors (`U+FE00..FE0F`, `U+E0100..E01EF`), emoji skin-tone modifiers (`U+1F3FB..1F3FF`).
  - Wide character tracking (CJK + emoji ranges) with `WideContinuation` cleanup on overwrite/erase/insert/delete.
- **Buffer & Scrollback** (`TerminalBuffer.cs`): O(1) circular ring buffer (configurable 500..100,000 lines), `ClearRange` wide-char safety, `DumpAllLogicalText`, case-sensitive/insensitive `Search` returning `(abs_line, col, len)` mapped from logical char index to cell column.
  - *Note*: Original `TerminalBuffer.Resize` does **not** perform soft-wrap reflow (truncates/pads rows). Rust target can improve upon this.
- **Input Encoding** (`InputEncoder.cs`): UTF-8 logical text (never reversed), bracketed paste with CRLF/LF -> CR normalization, control chars (`Ctrl+A..Z`), special keys (`Enter`, `Tab`/`BackTab`, `Backspace`, `Escape`, Arrows, `Home`/`End`, `Insert`/`Delete`, `PageUp`/`PageDown`, `Break` -> `0x03`, `F1..F12`) with full xterm modifier encoding (`Shift`/`Alt`/`Control`), `Alt+Enter`, `Alt+Backspace`, `Ctrl+Backspace`, SGR mouse encoding.

### 2.2 Arabic RTL & Unicode Engine (`HTerminal.Arabic`)
- **Unicode helpers** (`ArabicUnicode.cs`): Arabic blocks (`0600..06FF`, `0750..077F`, `08A0..08FF`, `FB50..FDFF`, `FE70..FEFF`), Arabic letters, diacritics/Harakat, combining marks, Arabic-Indic digits (`0660..0669`, `06F0..06F9`), Arabic punctuation, NFC normalization, extended grapheme cluster spans.
- **Contextual Shaping** (`ArabicShaper.cs`, `ArabicJoiningTable.cs`): Isolated/Initial/Medial/Final forms for Arabic + Persian/Urdu/Kurdish/Maghrebi extended letters (`پ`, `چ`, `ڤ`, `ڨ`, `ک`, `ڭ`, `گ`, `ھ`, `ہ`, `ی`, `ڈ`, `ڑ`, `ژ`, `ۆ`, `ے`, `ە`, `ٱ`), mandatory Lam-Alef ligatures (`لا`, `لأ`, `لإ`, `لآ`) across transparent diacritics, Tatweel/ZWJ joining, logical-to-shaped glyph span tracking.
- **BiDi Layout** (`BidiEngine.cs`): Paragraph direction detection, weak rules W1–W5, N0 paired bracket algorithm, N1/N2 neutrals, I1/I2 embedding levels, trailing whitespace reset, technical LTR token masking (Windows paths, UNC paths, Unix paths, URLs), grapheme-cluster-safe reordering, bidirectional `VisualToLogical` and `LogicalToVisual` maps.
- **Platform HarfBuzz / DirectWrite Rendering**: Bounded 256-entry line layout cache keyed by `TerminalLine` revision, OpenType shaping (HarfBuzz on Linux, DirectWrite on Windows), fallback font chains, logical selection extraction.

### 2.3 Platform Backends
- **Windows** (`HTerminal.Platform.Windows`):
  - `ConPtyProcess`: `CreatePseudoConsole`, `CreatePipe`, `STARTUPINFOEX` with `PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE`, `CreateProcessW`, kill-on-close Job Object for child process tree teardown, redirected pipe fallback for Windows < 1809.
  - `ShellDiscovery`: PowerShell 7 (`pwsh.exe`, preview, WindowsApps, PATH), Windows PowerShell 5.1, CMD (`/K chcp 65001 >nul`), Git Bash (HKLM/HKCU registry + common paths), WSL + individual registry `Lxss` distros.
  - `WindowsVersionCompatibility`: `RtlGetVersion`, capability flags for ConPTY (>=17763), dark mode (>=19041), rounded corners (>=22000), Mica/Acrylic (>=22621).
  - `DwmBackdropHelper`: `DwmSetWindowAttribute` for dark mode, rounded corners, Mica/MicaAlt/Acrylic.
- **Linux** (`HTerminal.Platform.Linux`):
  - `LinuxPtyProcess`: `openpty` with `posix_openpt`/`grantpt`/`unlockpt`/`ptsname_r` fallback, `IUTF8` termios flag, `fork`/`setsid`/`TIOCSCTTY`/`execve`, wakeup pipe + `poll`, child exit monitor.
  - `LinuxShellDiscovery`: `$SHELL`, `/etc/shells`, fallback paths (`bash`, `zsh`, `fish`, `nu`, `pwsh`, `dash`, `ksh`, `mksh`, `tcsh`, `csh`, `sh`) with usrmerge deduplication.
  - `LinuxEnvironmentDetector`: `/etc/os-release` parsing (Ubuntu, Debian, Mint, Pop!_OS, Zorin, elementary, Kali, Fedora, RHEL, Rocky, AlmaLinux, openSUSE, Arch, Manjaro + derivatives), desktop environment detection (GNOME, KDE, XFCE, Cinnamon, Pantheon, COSMIC, MATE, LXQt, Hyprland, Sway), display server detection (Wayland, XWayland, X11, TTY).

### 2.4 Configuration, Services & Diagnostics
- `AppPaths`: Windows `%LOCALAPPDATA%\HTerminal`, Linux `$XDG_CONFIG_HOME/hterminal`, `$XDG_DATA_HOME/hterminal`, env-var expansion (`~`, `%VAR%`, `$VAR`).
- `SettingsService`: `settings.json` (PascalCase schema v1), atomic write (`.tmp` rename), import/export JSON, bounds clamping (`font_size` 8..48, `line_height` 1.0..2.0, `background_opacity` 0.3..1.0, `background_image_opacity` 0.05..0.9, `scrollback_lines` 500..100000, `large_paste_threshold_chars` 128..100000), default keybindings.
- `ThemeCatalog`: 4 built-ins (`dark-fluent`, `oled-black`, `light-fluent`, `arabic-midnight`) + `CustomThemes`.
- `SessionRestoreService`: `session.json` saving recursive `SavedPaneState` tree, active tab index, tab title, pinned flag, profile ID, working directory.
- `HistoryService`: `history.json` (max 2000), frequency + recency ranking, secret filtering (`password`, `passwd`, `secret`, `apikey`, `api_key`, `token=`, `bearer `, `authorization:`, `connectionstring`, `pwd=`, `gh_token`, `aws_secret`), `Clear()`.
- `ProfileService`: merges user profiles with auto-discovered shells, default fallback.
- `SecurityGuard`: paste safety evaluation (multi-line, large paste), `http`/`https` URL allowlist, working directory validation, executable validation, background image path & extension validation.
- `UrlDetector`: regex detection of `http`/`https` URLs trimming trailing punctuation.
- `ExportService`: UTF-8 TXT and XSS-safe HTML export with validated hex colors.
- `StructuredLogger`: local-only JSONL logging.

### 2.5 Plugins (`HTerminal.Plugins`)
- `IHTerminalPlugin`, `IPluginContext` (`SendTextToActiveSession`, `ShowNotification`, `GetPlatformCapabilities`).
- `PluginManager`: built-in `SystemDiagnosticsPlugin` (`show-platform-info`) and `TimestampInsertPlugin` (`insert-iso-timestamp`), plus local discovery of `*.HTerminalPlugin.dll` via `AssemblyLoadContext`. *(Security audit note: dynamic unmanaged/managed DLL loading without isolation poses arbitrary code execution risk; Rust target should use a safer declarative/sandboxed boundary and document it explicitly.)*

### 2.6 Desktop UI (`HTerminal.App` & `HTerminal.Linux.App`)
- Branded window chrome (`H-Terminal` logo + title) with tab bar, active indicator, close button, middle-click close, drag-and-drop tab reorder, tab pinning (in model), tab context menu (Rename, Duplicate, Split V/H, Close Others, Close).
- `+` new tab button and `▾` profile selector dropdown.
- Customizable toolbar: `Search`, `Palette`, `SplitV`, `SplitH`, `NewWindow`, `Settings`, `About`.
- Recursive horizontal/vertical split panes with focus borders and divider resizing.
- Collapsible search bar: query box, case-sensitivity (`Aa`), match count, Prev/Next, Close.
- Floating Command Palette overlay: filter input, list of workspace actions, themes, profiles, and plugin commands, arrow/Enter/Escape/mouse navigation.
- Quick Command Assist bar: command input, local history suggestion chips, Send, Ctrl+C, Clear, Export, Kill stuck session.
- Status bar: profile/shell, OS & PTY backend, Arabic/BiDi status, CWD, zoom %, grid size.
- Settings Window (4 tabs): Appearance/Fonts/Themes (with custom theme creator & font preview), Arabic & Behavior, Shell Profiles Manager CRUD, Keybindings/Toolbar/Import-Export JSON.
- About Window: version, developer (`Hayder Fuad`), license (MIT), live OS/PTY diagnostics, Third-Party Notices viewer.
- Multi-window launch (`Ctrl+Shift+N`).

### 2.7 Packaging & Assets
- Branding assets (icons 16..1024px, SVGs, Windows `.ico` & Inno Setup wizard bitmaps, Linux hicolor/AppImage/Flatpak icons).
- Windows Inno Setup script (`H-Terminal.iss`).
- Linux packaging templates: portable tarball, `.deb`, `.AppImage`, `.rpm` spec, Arch `PKGBUILD`, Flatpak manifest, `.desktop`, AppStream `.metainfo.xml`, `man` page (`h-terminal.1`).

## 3. Security Gaps Found in Original Reference (Fixed/Hardened in Rust)
1. Original `PluginManager` loads arbitrary `*.HTerminalPlugin.dll` without hash/signature verification or sandboxing.
2. Original `SecurityGuard.EvaluatePaste` did **not** check for ESC (`\x1b`), C1 CSI (`\u009B`), or bracketed-paste breakout (`\x1b[201~`).
3. Original `SecurityGuard.IsSafeHttpUrl` allowed URLs containing `UserInfo`, backslashes, whitespace, or control chars.
4. Original `OscDispatch("8")` did not validate hyperlink URL schemes (allowing `javascript:`, `file:`, `data:`).
5. Original `SettingsService.ImportSettings` did not strip `StartupCommand`, cap file size, or refuse symlinks.
6. Original `ExportService` did not offer dynamic-fence Markdown export and did not reject symlinks.
