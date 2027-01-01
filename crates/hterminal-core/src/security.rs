use crate::paths::AppPaths;
use crate::settings::AppSettings;
use regex::Regex;
use std::path::Path;
use std::sync::OnceLock;
use url::Url;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasteSafetyAssessment {
    pub requires_confirmation: bool,
    pub warning_message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedUrl {
    pub url: String,
    pub start: usize,
    pub len: usize,
}

pub struct SecurityGuard;

impl SecurityGuard {
    pub const MAX_BACKGROUND_IMAGE_BYTES: u64 = 25 * 1024 * 1024;
    const ALLOWED_IMAGE_EXTS: &'static [&'static str] = &["png", "jpg", "jpeg", "bmp", "webp"];

    pub fn evaluate_paste(text: &str, settings: &AppSettings) -> PasteSafetyAssessment {
        Self::evaluate_paste_localized(text, settings, true)
    }

    pub fn evaluate_paste_localized(
        text: &str,
        settings: &AppSettings,
        arabic: bool,
    ) -> PasteSafetyAssessment {
        if text.is_empty() {
            return PasteSafetyAssessment {
                requires_confirmation: false,
                warning_message: None,
            };
        }

        let has_escape_or_breakout = text.contains('\x1b')
            || text.contains('\u{009B}')
            || text.contains("\x1b[201~")
            || text.contains("\u{009B}201~");

        if has_escape_or_breakout {
            let msg = if arabic {
                "النص المراد لصقه يحتوي على تسلسلات تحكم أو هروب (ESC/CSI) قد تتجاوز حماية اللصق. هل تريد المتابعة بعد إزالتها؟"
            } else {
                "Pasted text contains ESC/CSI control sequences that could bypass bracketed paste. Sanitize and paste?"
            };
            return PasteSafetyAssessment {
                requires_confirmation: true,
                warning_message: Some(msg.into()),
            };
        }

        let line_count = count_logical_lines(text);
        if settings.warn_on_multi_line_paste && line_count > 1 {
            let msg = if arabic {
                format!("النص المراد لصقه متعدد الأسطر ({line_count} سطر). هل تريد المتابعة؟")
            } else {
                format!("Pasted text spans {line_count} lines and may execute commands. Continue?")
            };
            return PasteSafetyAssessment {
                requires_confirmation: true,
                warning_message: Some(msg),
            };
        }

        let char_count = text.chars().count();
        let byte_count = text.len();
        if settings.warn_on_large_paste
            && (char_count > settings.large_paste_threshold_chars
                || byte_count > settings.large_paste_threshold_chars * 4)
        {
            let msg = if arabic {
                format!(
                    "النص المراد لصقه كبير ({char_count} حرف / {byte_count} بايت). هل تريد المتابعة؟"
                )
            } else {
                format!("Pasted text is large ({char_count} chars / {byte_count} bytes). Continue?")
            };
            return PasteSafetyAssessment {
                requires_confirmation: true,
                warning_message: Some(msg),
            };
        }

        PasteSafetyAssessment {
            requires_confirmation: false,
            warning_message: None,
        }
    }

    pub fn is_safe_http_url(raw: &str) -> bool {
        if raw.is_empty() || raw.len() > 2048 {
            return false;
        }
        if raw
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
        {
            return false;
        }
        let Ok(parsed) = Url::parse(raw) else {
            return false;
        };
        if !matches!(parsed.scheme(), "http" | "https") {
            return false;
        }
        if !parsed.username().is_empty() || parsed.password().is_some() {
            return false;
        }
        parsed.host_str().is_some()
    }

    pub fn is_unc_path(path: &str) -> bool {
        path.starts_with(r"\\") || path.starts_with("//")
    }

    pub fn contains_shell_substitution(input: &str) -> bool {
        input.contains("$(")
            || input.contains('`')
            || input
                .chars()
                .any(|c| matches!(c, '|' | '&' | ';' | '>' | '<' | '\r' | '\n' | '\0'))
    }

    pub fn is_valid_working_dir(path: &str) -> bool {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return false;
        }
        if Self::is_unc_path(trimmed) || Self::contains_shell_substitution(trimmed) {
            return false;
        }
        !AppPaths::is_symlink(Path::new(trimmed))
    }

    pub fn is_valid_executable_path(cmd: &str) -> bool {
        let trimmed = cmd.trim();
        if trimmed.is_empty() {
            return false;
        }
        if Self::is_unc_path(trimmed) || Self::contains_shell_substitution(trimmed) {
            return false;
        }
        !trimmed.chars().any(|c| c.is_control())
    }

    pub fn is_safe_background_image_path(raw: &str) -> bool {
        let trimmed = raw.trim();
        if trimmed.is_empty()
            || Self::is_unc_path(trimmed)
            || Self::contains_shell_substitution(trimmed)
        {
            return false;
        }
        let p = Path::new(trimmed);
        let ext_ok = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| {
                let lower = e.to_ascii_lowercase();
                Self::ALLOWED_IMAGE_EXTS.contains(&lower.as_str())
            })
            .unwrap_or(false);
        if !ext_ok || !p.is_file() || AppPaths::is_symlink(p) {
            return false;
        }
        match std::fs::metadata(p) {
            Ok(meta) => meta.len() > 0 && meta.len() <= Self::MAX_BACKGROUND_IMAGE_BYTES,
            Err(_) => false,
        }
    }

    pub fn quote_posix_shell_path(path: &str) -> String {
        let mut out = String::with_capacity(path.len() + 4);
        out.push('\'');
        for ch in path.chars() {
            if ch == '\'' {
                out.push_str("'\\''");
            } else {
                out.push(ch);
            }
        }
        out.push('\'');
        out
    }

    pub fn quote_windows_shell_path(path: &str) -> String {
        let cleaned: String = path.chars().filter(|c| !c.is_control()).collect();
        if cleaned.contains([' ', '\t', '"', '&', '|', '(', ')', '^']) {
            format!("\"{}\"", cleaned.replace('"', "\"\""))
        } else {
            cleaned
        }
    }

    pub fn quote_shell_path_for_os(path: &str) -> String {
        if cfg!(windows) {
            Self::quote_windows_shell_path(path)
        } else {
            Self::quote_posix_shell_path(path)
        }
    }

    pub fn find_safe_urls(text: &str) -> Vec<DetectedUrl> {
        static URL_RE: OnceLock<Regex> = OnceLock::new();
        let re =
            URL_RE.get_or_init(|| Regex::new(r#"https?://[^\s<>"'`]+"#).expect("valid URL regex"));

        let mut results = Vec::new();
        for m in re.find_iter(text) {
            let mut candidate = m.as_str();
            while let Some(last) = candidate.chars().last() {
                if matches!(
                    last,
                    '.' | ',' | ';' | ':' | '!' | '?' | '،' | '؛' | '؟' | '»' | '«' | ']' | '}'
                ) {
                    candidate = &candidate[..candidate.len() - last.len_utf8()];
                } else if last == ')' {
                    let opens = candidate.chars().filter(|&c| c == '(').count();
                    let closes = candidate.chars().filter(|&c| c == ')').count();
                    if closes > opens {
                        candidate = &candidate[..candidate.len() - 1];
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }
            if Self::is_safe_http_url(candidate) {
                results.push(DetectedUrl {
                    url: candidate.to_string(),
                    start: m.start(),
                    len: candidate.len(),
                });
            }
        }
        results
    }
}

fn count_logical_lines(text: &str) -> usize {
    let mut lines = 1usize;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            lines += 1;
        } else if matches!(c, '\n' | '\u{0085}' | '\u{2028}' | '\u{2029}') {
            lines += 1;
        }
    }
    lines
}
