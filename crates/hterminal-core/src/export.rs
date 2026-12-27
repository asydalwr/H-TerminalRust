use crate::color::{ColorKind, TerminalColor};
use crate::paths::AppPaths;
use std::fs;
use std::io;
use std::path::Path;

pub fn export_as_text(logical_dump: &str, path: &Path) -> io::Result<()> {
    ensure_safe_path(path)?;
    fs::write(path, logical_dump)?;
    AppPaths::restrict_file_permissions_to_user(path);
    Ok(())
}

pub fn export_as_html(
    logical_dump: &str,
    title: &str,
    bg_hex: &str,
    fg_hex: &str,
    path: &Path,
) -> io::Result<()> {
    ensure_safe_path(path)?;
    let bg = TerminalColor::from_hex(bg_hex);
    let fg = TerminalColor::from_hex(fg_hex);
    let safe_bg = if bg.kind == ColorKind::Rgb {
        format!("#{:02X}{:02X}{:02X}", bg.r, bg.g, bg.b)
    } else {
        "#060A13".to_string()
    };
    let safe_fg = if fg.kind == ColorKind::Rgb {
        format!("#{:02X}{:02X}{:02X}", fg.r, fg.g, fg.b)
    } else {
        "#F8FAFC".to_string()
    };

    let safe_title = html_escape(title);
    let safe_body = html_escape(logical_dump);
    let html = format!(
        "<!DOCTYPE html>\n<html dir=\"auto\">\n<head>\n  <meta charset=\"utf-8\" />\n  \
         <title>{safe_title} - H-TerminalRust Export</title>\n  <style>\n    \
         body {{ background: {safe_bg}; color: {safe_fg}; font-family: 'JetBrains Mono', 'IBM Plex Sans Arabic', 'Noto Sans Arabic', monospace; padding: 24px; line-height: 1.5; }}\n    \
         pre {{ white-space: pre-wrap; word-break: break-word; unicode-bidi: plaintext; }}\n  \
         </style>\n</head>\n<body>\n  <h2>{safe_title}</h2>\n  <pre dir=\"auto\">{safe_body}</pre>\n</body>\n</html>\n"
    );
    fs::write(path, html)?;
    AppPaths::restrict_file_permissions_to_user(path);
    Ok(())
}

pub fn export_as_markdown(logical_dump: &str, title: &str, path: &Path) -> io::Result<()> {
    ensure_safe_path(path)?;
    let mut max_run = 2usize;
    let mut cur = 0usize;
    for ch in logical_dump.chars() {
        if ch == '`' {
            cur += 1;
            max_run = max_run.max(cur);
        } else {
            cur = 0;
        }
    }
    let fence = "`".repeat(max_run + 1);
    let safe_title = title.replace(['\r', '\n'], " ").trim().to_string();
    let content = format!("# {safe_title}\n\n{fence}text\n{logical_dump}\n{fence}\n");
    fs::write(path, content)?;
    AppPaths::restrict_file_permissions_to_user(path);
    Ok(())
}

fn ensure_safe_path(path: &Path) -> io::Result<()> {
    if AppPaths::is_symlink(path) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Refusing to overwrite symlink",
        ));
    }
    Ok(())
}

fn html_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}
