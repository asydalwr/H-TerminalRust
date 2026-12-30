# Security Audit — H-TerminalRust (v3.1.0)

## Audit Scope

- Production `.NET`/C# removal verification (source + compiled ELF & PE binaries)
- `unsafe` block isolation and safety invariants
- Process spawning, shell quoting, URL opener, and PTY lifecycle
- Terminal escape sequence handling (`OSC 8`, `OSC 52`, oversized OSC, combining flood)
- Paste, clipboard, path, background image, and export protections
- Configuration import/migration and session restore hardening
- Plugin permissions and SHA-256 allowlist boundaries
- Dependency vulnerabilities (`rustsec/audit-check@v2`) and SPDX licensing (`cargo metadata`)

## 1. Zero Managed Runtime / `.NET` Scan

- **Source scan**: `rg -n "csproj|\.sln|Avalonia|WPF|NuGet|dotnet" --glob '!docs/*.md' --glob '!target/**' --glob '!assets/branding/README.md' .` returned **0 production code matches** (only prose describing zero `.NET` dependency in README/CHANGELOG/metainfo).
- **Linux ELF (`ldd target/release/h-terminal`)**: **PASS** — links only `linux-vdso.so.1`, `libc.so.6`, `ld-linux-x86-64.so.2`, `libgcc_s.so.1`, `libm.so.6`.
- **Windows PE (`H-TerminalRust.exe` scan)**: **PASS** — zero occurrences of `mscoree.dll`, `coreclr.dll`, `hostfxr.dll`, `clrjit.dll`, `avalonia`, `system.windows.forms`.

## 2. `unsafe` Block Inventory

- **`todo!()` / `unimplemented!()` in `crates/`**: **0 occurrences.**
- **Total `unsafe` blocks**: **100% isolated inside `crates/hterminal-platform`** (`linux.rs` and `windows.rs`) with explicit `// SAFETY:` comments. Zero `unsafe` in `core`, `arabic`, `engine`, `pty`, `plugins`, or `app`.

| File | Location | Purpose | Safety Invariant |
| --- | --- | --- | --- |
| `hterminal-platform/src/linux.rs` | `enable_pty_iutf8` | `tcgetattr`/`tcsetattr` to enable `IUTF8` | `termios` initialized by `tcgetattr` before mutation and written back to same fd. |
| `hterminal-platform/src/linux.rs` | `signal_process_group` | `libc::kill(-pid, sig)` | Targets child process group created by `setsid`. |
| `hterminal-platform/src/windows.rs` | `query_windows_version` | `RtlGetVersion` via `ntdll` (`c"ntdll.dll"`, `c"RtlGetVersion"`) | Valid zeroed `OSVERSIONINFOW` with `dwOSVersionInfoSize` set. |
| `hterminal-platform/src/windows.rs` | `apply_windows_backdrop` | `DwmSetWindowAttribute` | Valid `HWND` and matching integer payload size. |
| `hterminal-platform/src/windows.rs` | `ChildJobObject` `Send`/`Sync` | Thread-safe Job Object handle wrapper | Kernel handle transferable; immutable shared handle reads after creation. |
| `hterminal-platform/src/windows.rs` | `ChildJobObject::attach_pid` | `CreateJobObjectW` + `SetInformationJobObject` + `OpenProcess` + `AssignProcessToJobObject` | Temp process handle closed after assignment; requires `Win32_Security` (fixed in `764a5ac`). |
| `hterminal-platform/src/windows.rs` | `ChildJobObject::drop` | `CloseHandle` | Handle closed exactly once on `Drop`. |
| `hterminal-platform/src/windows.rs` | `read_git_install_path` / `read_wsl_distros` | Win32 Registry queries | Null-terminated UTF-16 buffers with bounded lengths. |

## 3. Security Controls & Hardening

| Threat Vector | Mitigation | Status |
| --- | --- | --- |
| Bracketed paste breakout (`\x1b[201~`, `\u{009B}201~`) | Stripped in `InputEncoder::sanitize_paste_text`; bilingual blocking modal (`ModalState::PasteConfirm`) | **PASS** (unit & integration tested) |
| Unsafe `OSC 8` / Ctrl+Click URLs | Strict `http`/`https` allowlist in `SecurityGuard::is_safe_http_url`; direct `Command::new` (`xdg-open` / `open` / `rundll32 url.dll,FileProtocolHandler`) with zero shell invocation in `opener.rs` | **PASS** (unit & integration tested) |
| Untrusted clipboard manipulation (`OSC 52`) | Explicitly ignored/blocked inside `TerminalState` | **PASS** (`engine_tests`) |
| Combining-mark / oversized OSC DoS | Combining mark count capped per cell; oversized OSC strings discarded safely | **PASS** (`engine_tests`) |
| Arbitrary plugin code execution | Declarative `.hterminal-plugin.json` manifests (API v1, 64 KB cap, symlink refusal, explicit permissions, raw ESC rejection, optional SHA-256 `trusted_plugin_hashes` allowlist) | **PASS** (`plugin_tests`) |
| Malicious settings/session import | 5 MB settings cap, 2 MB session cap, symlink refusal, strips `startup_command`, unsafe executables/dirs, UNC/invalid images, `trusted_plugin_hashes`; clamps numeric fields against `NaN`/`Inf` | **PASS** (`core_tests`) |
| Export XSS / CSS / Markdown breakout | HTML entity escaping, strict hex color validation, dynamic backtick fencing | **PASS** (`core_tests`) |
| Secret leakage in command history | Regex secret filtering, symlink refusal, `0600` Unix perms | **PASS** (`core_tests`) |
| Drag-and-drop shell injection | OS-specific quoting (`quote_posix_shell_path` / `quote_windows_shell_path`) | **PASS** (`core_tests`) |
| No privilege elevation / No telemetry | Inno Setup `PrivilegesRequired=lowest`; `telemetry_enabled` forced `false` | **PASS** (verified in code/script) |
| Local logs exposure | `StructuredLogger` scrubs control chars, rotates at 5 MB, applies `0600`/`0700` Unix perms | **PASS** (code audited) |

## 4. Dependency Vulnerability & License Audit

- **`cargo-audit` / `cargo-deny` (local VM)**: **NOT VERIFIED** (not preinstalled locally).
- **GitHub Actions `Security Audit (Cargo.lock)` (`rustsec/audit-check@v2`, `rustsec v0.34.0`)**:
  - **Run**: [52673844094 / job 163011269783](https://github.com/asydalwr/H-TerminalRust/actions/runs/52673844094)
  - **Result**: **PASS** — **`0` vulnerabilities found** (`lockfile.dependency-count = 410`, advisory DB `55fbfd28e673c42dbf029e5ad0271f8b8c68d22f`, `1,711` advisories).
  - **Informational `unmaintained` warnings (8, non-blocking)**:
    1. `chrono 0.4.46` (`RUSTSEC-2026-0543` — direct dep; future migration candidate to `jiff`/`time`)
    2. `paste 1.0.15` (`RUSTSEC-2024-0436` — transitive)
    3. `pin-utils 0.1.1` (`RUSTSEC-2026-0441` — transitive)
    4. `rustybuzz 0.14.1` (`RUSTSEC-2026-0206` — transitive via `cosmic-text`; future alternative `harfrust`)
    5. `serial 0.4.0` (`RUSTSEC-2017-0008` — transitive via `portable-pty`)
    6. `ttf-parser 0.20.0`, `0.21.1`, `0.25.1` (`RUSTSEC-2026-0192` — transitive)
  - **Yanked lockfile crate warnings (4, non-blocking)**: `pin-project-lite v0.2.17`, `serde_core v1.0.229`, `serde v1.0.229`, `serde_derive v1.0.229` (recommended future `cargo update` cleanup).
- **License Audit**: All 403 external crates in `Cargo.lock` inspected via `cargo metadata` (see [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md)). No copyleft-only crates exist.
