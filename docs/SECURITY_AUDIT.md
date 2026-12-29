# Security Audit — H-TerminalRust (v3.1.0)

## Audit Scope

Repository-wide security review covering:
- Production `.NET`/C# removal verification
- `unsafe` block isolation and safety invariants
- Process spawning, shell quoting, and PTY lifecycle
- Terminal escape sequence handling (OSC 8, OSC 52, oversized OSC, combining flood)
- Paste, clipboard, URL, path, background image, and export protections
- Configuration import/migration and session restore hardening
- Plugin architecture and privilege boundaries
- Dependency licensing and advisory checking status

## 1. Zero Managed Runtime / `.NET` Scan

Command executed across repository (excluding audit docs and `target/`):
```bash
rg -n "csproj|\.sln|Avalonia|WPF|NuGet|dotnet" --glob '!docs/*.md' --glob '!target/**' .
```
Result: **0 production code matches.** The sole historical reference in `assets/branding/README.md` was updated to clarify that derived assets are checked in directly and require no `.NET` tooling.

## 2. `unsafe` Block Inventory

Command: `rg -n "unsafe |todo!\(|unimplemented!\(" crates/`

- **`todo!()` / `unimplemented!()` in `crates/`**: **0 occurrences.**
- **Total `unsafe` blocks**: **100% isolated inside `crates/hterminal-platform`**. Zero `unsafe` in `core`, `arabic`, `engine`, `pty`, `plugins`, or `app`.

| File | Location | Purpose | Safety Invariant |
| --- | --- | --- | --- |
| `hterminal-platform/src/linux.rs` | `enable_pty_iutf8` | `tcgetattr`/`tcsetattr` to enable `IUTF8` | `termios` struct initialized by `tcgetattr` before mutation and written back to same fd. |
| `hterminal-platform/src/linux.rs` | `signal_process_group` | `libc::kill(-pid, sig)` | Targets child process group created by `setsid`. |
| `hterminal-platform/src/windows.rs` | `query_windows_version` | `RtlGetVersion` via `ntdll` | Valid zeroed `OSVERSIONINFOW` with `dwOSVersionInfoSize` populated. |
| `hterminal-platform/src/windows.rs` | `apply_windows_backdrop` | `DwmSetWindowAttribute` | Valid `HWND` and matching integer payload size. |
| `hterminal-platform/src/windows.rs` | `ChildJobObject` `Send`/`Sync` | Thread-safe Job Object handle wrapper | Kernel handle transferable; immutable shared handle reads after creation. |
| `hterminal-platform/src/windows.rs` | `ChildJobObject::assign_pid` | `CreateJobObjectW` + `SetInformationJobObject` + `OpenProcess` + `AssignProcessToJobObject` | Temp process handle closed after assignment. |
| `hterminal-platform/src/windows.rs` | `ChildJobObject::drop` | `CloseHandle` | Handle closed exactly once on `Drop`. |
| `hterminal-platform/src/windows.rs` | `discover_windows_shells` (2 blocks) | Win32 Registry queries | Null-terminated UTF-16 buffers with bounded lengths. |

## 3. Security Controls & Hardening

| Threat Vector | Mitigation | Test Coverage |
| --- | --- | --- |
| Bracketed paste breakout (`\x1b[201~`, `\u{009B}201~`) | Stripped in `InputEncoder::sanitize_paste_text`; bilingual blocking confirmation modal (`ModalState::PasteConfirm`) in `app.rs` | `core_tests::paste_guard_catches_escape_and_csi_breakouts_bilingual`, `engine_tests::paste_encoder_strips_breakout_sequences_and_normalizes_newlines`, `arabic_matrix::s16` |
| Unsafe `OSC 8` / Ctrl+Click URLs (`javascript:`, `file:`, `data:`, `userinfo`, backslash) | Strict `http`/`https` allowlist in `SecurityGuard::is_safe_http_url`; shell-free launch via `hterminal_platform::open_safe_url` | `core_tests::safe_http_url_rejects_userinfo_backslash_and_control`, `engine_tests::osc8_allows_https_and_rejects_javascript_and_osc52_blocked`, `platform_tests::opener_rejects_unsafe_url_schemes` |
| Untrusted clipboard manipulation (`OSC 52`) | Explicitly ignored/blocked inside `TerminalState` | `engine_tests::osc8_allows_https_and_rejects_javascript_and_osc52_blocked` |
| Combining-mark / oversized OSC DoS | Combining mark count capped per cell; oversized OSC strings discarded safely | `engine_tests::combining_mark_flood_is_capped`, `engine_tests::oversized_osc_is_discarded_safely` |
| Arbitrary plugin code execution (old `.dll` `AssemblyLoadContext`) | Replaced with declarative `.hterminal-plugin.json` manifests (API v1, 64 KB cap, symlink refusal, explicit permissions, raw ESC rejection, optional SHA-256 `trusted_plugin_hashes` allowlist) | `plugin_tests::validates_permissions_api_version_escape_and_hash_allowlist` |
| Malicious settings/session import | 5 MB settings cap, 2 MB session cap, symlink refusal, strips `startup_command`, unsafe executables/dirs, UNC/invalid background images, and `trusted_plugin_hashes`; clamps numeric fields against `NaN`/`Inf` | `core_tests::settings_import_sanitizes_dangerous_fields`, `core_tests::session_restore_round_trips_and_clamps_split_ratios` |
| Export XSS / CSS / Markdown breakout | HTML entity escaping, strict hex color validation, dynamic backtick fencing | `core_tests::export_html_escapes_xss_and_invalid_colors` |
| Secret leakage in command history | Regex secret filtering (API keys, tokens, bearer headers, passwords), symlink refusal, `0600` Unix perms | `core_tests::history_service_filters_secrets_sorts_and_clears` |
| Drag-and-drop shell injection | OS-specific quoting (`quote_posix_shell_path` / `quote_windows_shell_path`) | `core_tests::unc_shell_substitution_and_background_image_guards` |
| No privilege elevation / No telemetry | Inno Setup `PrivilegesRequired=lowest`; `telemetry_enabled` forced `false` in settings | Verified in `H-TerminalRust.iss` & `settings.rs` |
| Local logs exposure | `StructuredLogger` scrubs control chars, rotates at 5 MB, uses `0600`/`0700` Unix permissions | Verified in `logger.rs` |

## 4. Dependency Vulnerability Audit Status

- **`cargo-audit` / `cargo-deny` in this local container**: **Not preinstalled**; therefore no local RustSec advisory database scan was executed inside this VM.
- **CI Enforcement**: `.github/workflows/ci-release.yml` includes a mandatory `security-audit` job using `rustsec/audit-check@v2` (no `continue-on-error`), which blocks `publish-release` on any vulnerability failure.
- **License Audit**: All 403 external crates in `Cargo.lock` were inspected via `cargo metadata` (see [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md)). No copyleft-only crates exist; `r-efi` and `self_cell` are used under their permissive dual licenses (`MIT`/`Apache-2.0`), and `option-ext` is unmodified `MPL-2.0`.

## 5. Remaining Security Recommendations

- Run `cargo audit` (via CI or local `cargo install cargo-audit`) on `Cargo.lock` before tagging v3.1.0.
- Enable GitHub branch protection requiring `security-audit`, `test-and-build-linux`, and `test-and-build-windows` checks to pass before merging to `main`.
- Perform manual security testing on Windows ConPTY (`ChildJobObject` + `H-TerminalRustSetup.exe` smart-screen/per-user install verification).
