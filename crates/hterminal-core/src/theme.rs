use crate::color::{ColorKind, ColorPalette, Rgb, TerminalColor};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TerminalTheme {
    pub id: String,
    pub name: String,
    pub is_dark: bool,
    pub background_hex: String,
    pub surface_hex: String,
    pub chrome_hex: String,
    pub foreground_hex: String,
    pub muted_foreground_hex: String,
    pub accent_hex: String,
    pub border_hex: String,
    pub cursor_hex: String,
    pub selection_hex: String,
    pub ansi16_hex: Vec<String>,
}

impl TerminalTheme {
    pub fn to_palette(&self) -> ColorPalette {
        let fallback = ColorPalette::default();
        let mut ansi16 = fallback.ansi16;
        for (i, hex) in self.ansi16_hex.iter().take(16).enumerate() {
            let c = TerminalColor::from_hex(hex);
            if c.kind == ColorKind::Rgb {
                ansi16[i] = Rgb::new(c.r, c.g, c.b);
            }
        }
        let pick = |hex: &str, default: Rgb| {
            let c = TerminalColor::from_hex(hex);
            if c.kind == ColorKind::Rgb {
                Rgb::new(c.r, c.g, c.b)
            } else {
                default
            }
        };
        ColorPalette {
            foreground: pick(&self.foreground_hex, fallback.foreground),
            background: pick(&self.background_hex, fallback.background),
            cursor: pick(&self.cursor_hex, fallback.cursor),
            selection: pick(&self.selection_hex, fallback.selection),
            ansi16,
        }
    }
}

pub struct ThemeCatalog;

impl ThemeCatalog {
    pub fn built_in_themes() -> Vec<TerminalTheme> {
        vec![
            TerminalTheme {
                id: "oled-dark".into(),
                name: "H-Terminal OLED Dark (v3.0)".into(),
                is_dark: true,
                background_hex: "#060A13".into(),
                surface_hex: "#131C31".into(),
                chrome_hex: "#0A0F1C".into(),
                foreground_hex: "#F8FAFC".into(),
                muted_foreground_hex: "#94A3B8".into(),
                accent_hex: "#38BDF8".into(),
                border_hex: "#1E293B".into(),
                cursor_hex: "#22D3EE".into(),
                selection_hex: "#1E3A5F".into(),
                ansi16_hex: vec![],
            },
            TerminalTheme {
                id: "midnight-gold".into(),
                name: "Midnight Gold".into(),
                is_dark: true,
                background_hex: "#09090D".into(),
                surface_hex: "#14141C".into(),
                chrome_hex: "#0D0D13".into(),
                foreground_hex: "#F5F3EE".into(),
                muted_foreground_hex: "#A8A29E".into(),
                accent_hex: "#F59E0B".into(),
                border_hex: "#27272A".into(),
                cursor_hex: "#FBBF24".into(),
                selection_hex: "#451A03".into(),
                ansi16_hex: vec![],
            },
            TerminalTheme {
                id: "fluent-light".into(),
                name: "H-Terminal Fluent Light".into(),
                is_dark: false,
                background_hex: "#F8FAFC".into(),
                surface_hex: "#FFFFFF".into(),
                chrome_hex: "#E2E8F0".into(),
                foreground_hex: "#0F172A".into(),
                muted_foreground_hex: "#475569".into(),
                accent_hex: "#0284C7".into(),
                border_hex: "#CBD5E1".into(),
                cursor_hex: "#0284C7".into(),
                selection_hex: "#BAE6FD".into(),
                ansi16_hex: vec![
                    "#0F172A".into(),
                    "#DC2626".into(),
                    "#16A34A".into(),
                    "#CA8A04".into(),
                    "#2563EB".into(),
                    "#9333EA".into(),
                    "#0891B2".into(),
                    "#475569".into(),
                    "#64748B".into(),
                    "#EF4444".into(),
                    "#22C55E".into(),
                    "#EAB308".into(),
                    "#3B82F6".into(),
                    "#A855F7".into(),
                    "#06B6D4".into(),
                    "#1E293B".into(),
                ],
            },
            TerminalTheme {
                id: "oled-black".into(),
                name: "OLED Pure Black".into(),
                is_dark: true,
                background_hex: "#000000".into(),
                surface_hex: "#0A0A0D".into(),
                chrome_hex: "#000000".into(),
                foreground_hex: "#F1F5F9".into(),
                muted_foreground_hex: "#8B95A5".into(),
                accent_hex: "#06B6D4".into(),
                border_hex: "#1E222B".into(),
                cursor_hex: "#22D3EE".into(),
                selection_hex: "#0891B2".into(),
                ansi16_hex: vec![],
            },
        ]
    }

    pub fn normalize_theme_id(theme_id: &str) -> &str {
        match theme_id.trim().to_ascii_lowercase().as_str() {
            "dark-fluent" => "oled-dark",
            "light-fluent" => "fluent-light",
            "arabic-midnight" => "midnight-gold",
            _ => theme_id.trim(),
        }
    }

    pub fn all_themes(custom_themes: &[TerminalTheme]) -> Vec<TerminalTheme> {
        Self::built_in_themes()
            .into_iter()
            .chain(custom_themes.iter().cloned())
            .collect()
    }

    pub fn resolve(theme_id: &str, custom_themes: &[TerminalTheme]) -> TerminalTheme {
        let normalized = Self::normalize_theme_id(theme_id);
        Self::all_themes(custom_themes)
            .into_iter()
            .find(|t| t.id.eq_ignore_ascii_case(theme_id) || t.id.eq_ignore_ascii_case(normalized))
            .unwrap_or_else(|| Self::built_in_themes().remove(0))
    }
}
