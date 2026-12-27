# Security Policy — H-TerminalRust

## Security Architecture

H-TerminalRust inherits and hardens all security guarantees from H-Terminal v2.0 in memory-safe Rust:

- **Bracketed Paste Breakout Protection**: `SecurityGuard::evaluate_paste` and `InputEncoder::sanitize_paste_text` detect and strip `\x1b`, `\u{009B}`, `\x1b[200~`, `\x1b[201~`, `\u{009B}200~`, and `\u{009B}201~` before bytes reach the PTY.
- **Safe Hyperlinks (OSC 8 & Ctrl+Click)**: Only `http` / `https` URLs without `UserInfo`, whitespace, control characters, or backslashes are accepted. Schemes such as `javascript:`, `file:`, and `data:` are rejected.
- **Path & Shell Guardrails**: Rejects UNC paths (`\\server\share`, `//server/share`), shell substitution (`$(...)`, backticks, pipes, redirects), and oversized background images (>25 MB). Drag-and-drop paths are quoted with POSIX single-quote escaping.
- **Settings Import Sanitization**: Imported JSON files are capped at 5 MB, symlinks are refused, `startup_command` / `background_image_path` / `trusted_plugin_hashes` are stripped, and numeric fields are clamped against `NaN`/`Inf`.
- **HTML/Markdown Export Escaping**: Escapes HTML entities, validates hex colors to block CSS injection, and uses dynamic backtick fencing for Markdown exports.
- **Secret Filtering in History**: `HistoryService` filters tokens, API keys, passwords, and bearer headers before writing `history.json` with `0600` permissions on Unix.
- **Local-Only Logs**: `StructuredLogger` writes JSONL locally with 5 MB rotation, control-character scrubbing, and `0600`/`0700` Unix permissions.

## Reporting a Vulnerability

Please report security issues privately via GitHub Security Advisories on `asydalwr/H-TerminalRust`.
