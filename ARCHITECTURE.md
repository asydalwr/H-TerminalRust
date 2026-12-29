# H-TerminalRust Architecture (v3.1.0)

## Workspace Dependency Graph

```mermaid
flowchart TD
    app["hterminal-app (winit + wgpu + cosmic-text)"]
    pty["hterminal-pty (portable-pty sessions)"]
    plugins["hterminal-plugins (JSON manifest loader)"]
    engine["hterminal-engine (VT parser + state + buffer + input)"]
    platform["hterminal-platform (Linux / Windows native APIs)"]
    arabic["hterminal-arabic (Unicode + shaping + UAX #9 BiDi)"]
    core["hterminal-core (config, themes, security, export, history, logs)"]

    app --> core
    app --> arabic
    app --> engine
    app --> platform
    app --> pty
    app --> plugins
    pty --> core
    pty --> engine
    pty --> platform
    plugins --> core
    platform --> core
    engine --> core
    engine --> arabic
```

No circular dependencies exist. Every crate compiles cleanly in isolation and owns a distinct technical boundary.

## Crate Responsibilities

1. **`hterminal-core`** — Pure domain & persistence layer:
   - `AppMetadata` (`metadata.rs`), `AppPaths` (`paths.rs`) with legacy config detection and `~`/`%VAR%`/`$VAR` expansion.
   - `AppSettings` (`settings.rs`) with v1/v2 PascalCase legacy import, `settings.json.v{N}.bak` backup-before-migration, telemetry forced off, and field validation/clamping.
   - `ThemeCatalog` (`theme.rs`) with built-ins, custom themes, and legacy v2 ID aliasing (`dark-fluent` -> `oled-dark`, `light-fluent` -> `fluent-light`, `arabic-midnight` -> `midnight-gold`).
   - `SessionRestoreService` & `ProfileService` (`session_restore.rs`) with recursive split tree snapshots (2 MB cap, symlink refusal, ratio clamping).
   - `SecurityGuard` (`security.rs`), `ExportService` (`export.rs`), `HistoryService` (`history.rs`), and `StructuredLogger` (`logger.rs`).

2. **`hterminal-arabic`** — Logical-preserving Unicode & RTL layer:
   - Extended Arabic block predicates, Arabic-Indic digits, Arabic punctuation, combining/Quranic/VS/skin-tone/bidi-mark checks, NFC normalization, and extended grapheme cluster spans (`unicode.rs`).
   - Contextual Arabic/Persian/Urdu/Maghrebi shaping table & Lam-Alef ligatures with `U+06C3` fix and `ShapedArabicResult` spans (`shaper.rs`).
   - UAX #9 BiDi layout via `unicode-bidi` with `VisualRun`, `visual_to_logical`, `logical_to_visual`, grapheme-safe RTL reversal, bracket mirroring, and `extract_logical_selection_by_cell_cols` (`bidi.rs`).

3. **`hterminal-engine`** — Terminal state machine & streaming VT parser:
   - `VtParser` (`parser.rs`): ISO 8613-6 `:` subparameters, `csi_intermediates`/`esc_intermediates`, ground ASCII batch fast path, safe C1 controls outside UTF-8 sequences, bounded OSC/DCS/APC handling.
   - `TerminalState` (`state.rs`): primary & alternate screen, `DECSTBM`, `DECOM`, `DECSC`/`DECRC`, `DECSCUSR`, DEC Special Graphics (`ESC ( 0`/`B`, `SO`/`SI`), mouse (`?1000/?1002/?1003/?1006`) & focus (`?1004`), SGR 16/256/truecolor/`38:2::R:G:B`/`4:0..4:5`/`21`/`58`, safe OSC 8 hyperlinks with live-preserving GC eviction, `OSC 52` intentionally ignored/blocked.
   - `TerminalBuffer` (`buffer.rs`): `VecDeque` scrollback, `revision: u64` per `TerminalLine`, wide-char pair cleanup, soft-wrap-aware primary screen resize reflow, accurate search across combining/wide chars.
   - `InputEncoder` (`input.rs`): xterm modifier encoding, Alt+key, `SpecialKey::Break`, paste breakout stripping, and CRLF/LF -> CR normalization.

4. **`hterminal-platform`** — Isolated OS integration boundary:
   - All `unsafe` blocks in the entire workspace live exclusively in `linux.rs` and `windows.rs` with explicit `// SAFETY:` comments.
   - Linux: `/etc/os-release` parser, DE & Wayland/X11 detection, `/etc/shells` + `$SHELL` usrmerge dedup, `enable_pty_iutf8`, `signal_process_group`.
   - Windows: `RtlGetVersion` check, DWM Mica/Acrylic/Dark/Rounded backdrop, `ChildJobObject` kill-on-close, Registry + WSL shell discovery.
   - `opener.rs`: shell-free `open_safe_url` gated by `SecurityGuard::is_safe_http_url`.

5. **`hterminal-pty`** — PTY lifecycle & shell hosting:
   - Wraps `portable-pty` with UTF-8 `LANG` check, `IUTF8` (Unix) / `ChildJobObject` (Windows), startup command/CWD handling, `PtySignal`, and non-hanging 500 ms bounded `Drop`.

6. **`hterminal-plugins`** — Safe declarative extensibility:
   - Loads `.hterminal-plugin.json` manifests (API v1, 64 KB cap, symlink refusal, explicit permissions `InsertText`/`ShowNotification`/`ReadPlatformInfo`, raw ESC rejection, optional SHA-256 `trusted_plugin_hashes` allowlist).
   - Ships built-in `hterminal.builtin.diagnostics` and `hterminal.builtin.timestamp` commands.

7. **`hterminal-app`** — GPU desktop UI (`h-terminal`):
   - `winit` multi-window event loop (`app.rs`), `wgpu` + WGSL instanced renderer (`renderer.rs`, `shader.wgsl`) with software adapter fallback and 512-entry LRU row shaping cache, `Workspace`/`PaneNode` (`workspace.rs`), `HitRegion`/`ModalState` single source of truth (`ui_state.rs`), and dynamic bilingual command palette (`palette.rs`).

## Key Architecture Decision Records (ADRs)

| ADR | Decision | Rationale |
| --- | --- | --- |
| ADR-01 | Retain `winit` + `wgpu` + `cosmic-text` instead of switching to `iced`/`egui`/`Slint` | Existing v3.0 baseline already compiled and passed CI on Linux & Windows; gives direct control over merged full-height row backgrounds, hybrid ASCII/HarfBuzz Arabic shaping, and custom glyph atlas. |
| ADR-02 | Keep `portable-pty` augmented with `hterminal-platform` native hooks (`IUTF8`, pgrp kill, `ChildJobObject`, DWM) | Preserves battle-tested ConPTY/POSIX framing while closing original H-Terminal lifecycle and OS-integration gaps. |
| ADR-03 | Replace `.dll` `AssemblyLoadContext` plugins with declarative JSON manifests + SHA-256 allowlist | Eliminates unrestricted native code execution while preserving discovery, metadata, permissions, error reporting, and palette commands. |
| ADR-04 | Preserve 5 existing crate names and add `hterminal-platform` + `hterminal-plugins` (7 total) | Avoids creating empty placeholder crates while cleanly isolating `unsafe` OS APIs and plugin sandboxing. |
| ADR-05 | Store `AppSettings` inside `Box<AppSettings>` in `ModalState::Settings` | Shrinks `ModalState` enum size from >=512 bytes to avoid needless stack bloat during modal transitions. |
| ADR-06 | Block `OSC 52` clipboard writes silently | Prevents untrusted terminal output from overwriting or exfiltrating host clipboard contents. |

## Concurrency & Threading Model

- One background reader thread per PTY session reads bytes, feeds `VtParser` under `Arc<Mutex<TerminalState>>`, writes DSR/DA replies back to PTY stdin, and flips an `AtomicBool` dirty flag so the UI thread never blocks on heavy output.
- The `winit` UI thread wakes only when dirty flags or input events fire, shapes visible rows using the `revision`-keyed 512-entry LRU cache, and renders via `wgpu`.
- On shutdown, `Drop` sends termination signals to the child process group (Unix) or closes the kill-on-close Job Object (Windows) with a bounded 500 ms wait.
