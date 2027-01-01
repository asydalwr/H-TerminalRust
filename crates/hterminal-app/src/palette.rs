use hterminal_core::{TerminalProfile, TerminalTheme, UiLanguage};
use hterminal_plugins::PluginManager;

#[derive(Debug, Clone)]
pub enum PaletteAction {
    NewTab,
    DuplicateTab,
    NextTab,
    PrevTab,
    TogglePinTab,
    RenameTab,
    SplitVertical,
    SplitHorizontal,
    ClosePane,
    ToggleSearch,
    TogglePalette,
    CycleTheme,
    Copy,
    Paste,
    ClearTerminal,
    SendCtrlC,
    SendCtrlBreak,
    KillSession,
    ExportText,
    ExportHtml,
    ExportMarkdown,
    ClearHistory,
    NewWindow,
    OpenSettings,
    OpenAbout,
    ToggleQuickBar,
    ToggleFullscreen,
    ToggleLanguage,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    SelectTheme(String),
    LaunchProfile(String),
    PluginCommand {
        plugin_id: String,
        command_id: String,
    },
}

#[derive(Debug, Clone)]
pub struct PaletteEntry {
    pub label: String,
    pub action: PaletteAction,
}

pub fn build_palette_entries(
    lang: UiLanguage,
    themes: &[TerminalTheme],
    profiles: &[TerminalProfile],
    plugins: &PluginManager,
) -> Vec<PaletteEntry> {
    let ar = lang == UiLanguage::Arabic;
    let t = |a: &str, e: &str| if ar { a } else { e }.to_string();
    let mut entries = vec![
        PaletteEntry {
            label: t("تبويب جديد (New Tab)", "New Tab (Ctrl+Shift+T)"),
            action: PaletteAction::NewTab,
        },
        PaletteEntry {
            label: t("نسخ التبويب الحالي (Duplicate Tab)", "Duplicate Active Tab"),
            action: PaletteAction::DuplicateTab,
        },
        PaletteEntry {
            label: t("التبويب التالي (Next Tab)", "Next Tab (Ctrl+Tab)"),
            action: PaletteAction::NextTab,
        },
        PaletteEntry {
            label: t(
                "التبويب السابق (Previous Tab)",
                "Previous Tab (Ctrl+Shift+Tab)",
            ),
            action: PaletteAction::PrevTab,
        },
        PaletteEntry {
            label: t(
                "تثبيت / إلغاء تثبيت التبويب (Pin Tab)",
                "Pin / Unpin Active Tab",
            ),
            action: PaletteAction::TogglePinTab,
        },
        PaletteEntry {
            label: t("إعادة تسمية التبويب (Rename Tab)", "Rename Active Tab"),
            action: PaletteAction::RenameTab,
        },
        PaletteEntry {
            label: t(
                "تقسيم عمودي (Split Vertical)",
                "Split Vertical (Alt+Shift+D)",
            ),
            action: PaletteAction::SplitVertical,
        },
        PaletteEntry {
            label: t(
                "تقسيم أفقي (Split Horizontal)",
                "Split Horizontal (Alt+Shift+E)",
            ),
            action: PaletteAction::SplitHorizontal,
        },
        PaletteEntry {
            label: t(
                "إغلاق اللوحة النشطة (Close Pane)",
                "Close Active Pane (Ctrl+Shift+W)",
            ),
            action: PaletteAction::ClosePane,
        },
        PaletteEntry {
            label: t("بحث في الطرفية (Search)", "Search Buffer (Ctrl+Shift+F)"),
            action: PaletteAction::ToggleSearch,
        },
        PaletteEntry {
            label: t("نسخ النص المحدد (Copy)", "Copy Selection (Ctrl+Shift+C)"),
            action: PaletteAction::Copy,
        },
        PaletteEntry {
            label: t("لصق آمن (Paste)", "Safe Paste (Ctrl+Shift+V)"),
            action: PaletteAction::Paste,
        },
        PaletteEntry {
            label: t(
                "مسح الشاشة والسجل (Clear)",
                "Clear Screen & Scrollback (Ctrl+Shift+K)",
            ),
            action: PaletteAction::ClearTerminal,
        },
        PaletteEntry {
            label: t("إرسال Ctrl+C للمقاطعة", "Send Interrupt (Ctrl+C)"),
            action: PaletteAction::SendCtrlC,
        },
        PaletteEntry {
            label: t("إرسال Ctrl+Break للمقاطعة", "Send Break (ETX)"),
            action: PaletteAction::SendCtrlBreak,
        },
        PaletteEntry {
            label: t(
                "إيقاف العملية العالقة (Kill Session)",
                "Terminate Stuck Session",
            ),
            action: PaletteAction::KillSession,
        },
        PaletteEntry {
            label: t("تصدير نصي (Export TXT)", "Export Logical Output (TXT)"),
            action: PaletteAction::ExportText,
        },
        PaletteEntry {
            label: t("تصدير HTML آمن (Export HTML)", "Export Safe HTML"),
            action: PaletteAction::ExportHtml,
        },
        PaletteEntry {
            label: t("تصدير Markdown (Export MD)", "Export Safe Markdown"),
            action: PaletteAction::ExportMarkdown,
        },
        PaletteEntry {
            label: t(
                "مسح سجل الأوامر المحلي (Clear History)",
                "Clear Local Command History",
            ),
            action: PaletteAction::ClearHistory,
        },
        PaletteEntry {
            label: t("نافذة جديدة (New Window)", "New Window (Ctrl+Shift+N)"),
            action: PaletteAction::NewWindow,
        },
        PaletteEntry {
            label: t(
                "إظهار / إخفاء شريط الأوامر السريع",
                "Toggle Quick Command Bar",
            ),
            action: PaletteAction::ToggleQuickBar,
        },
        PaletteEntry {
            label: t("ملء الشاشة (Fullscreen)", "Toggle Fullscreen (F11)"),
            action: PaletteAction::ToggleFullscreen,
        },
        PaletteEntry {
            label: t(
                "تبديل لغة الواجهة (العربية / English)",
                "Switch UI Language (Arabic / English)",
            ),
            action: PaletteAction::ToggleLanguage,
        },
        PaletteEntry {
            label: t("تكبير الخط (Zoom In)", "Zoom In (Ctrl++)"),
            action: PaletteAction::ZoomIn,
        },
        PaletteEntry {
            label: t("تصغير الخط (Zoom Out)", "Zoom Out (Ctrl+-)"),
            action: PaletteAction::ZoomOut,
        },
        PaletteEntry {
            label: t("إعادة ضبط الخط (Zoom Reset)", "Reset Zoom (Ctrl+0)"),
            action: PaletteAction::ZoomReset,
        },
        PaletteEntry {
            label: t("الإعدادات (Settings)", "Open Settings (Ctrl+,)"),
            action: PaletteAction::OpenSettings,
        },
        PaletteEntry {
            label: t("حول H-TerminalRust (About)", "About H-TerminalRust"),
            action: PaletteAction::OpenAbout,
        },
    ];

    for theme in themes {
        let label = if ar {
            format!("سمة: {}", theme.name)
        } else {
            format!("Theme: {}", theme.name)
        };
        entries.push(PaletteEntry {
            label,
            action: PaletteAction::SelectTheme(theme.id.clone()),
        });
    }

    for prof in profiles {
        let label = if ar {
            format!("فتح Shell: {}", prof.name)
        } else {
            format!("Open Profile: {}", prof.name)
        };
        entries.push(PaletteEntry {
            label,
            action: PaletteAction::LaunchProfile(prof.id.clone()),
        });
    }

    for cmd in plugins.commands() {
        entries.push(PaletteEntry {
            label: cmd.display_name.clone(),
            action: PaletteAction::PluginCommand {
                plugin_id: cmd.plugin_id.clone(),
                command_id: cmd.command_id.clone(),
            },
        });
    }

    entries
}

pub fn filter_palette_entries<'a>(
    entries: &'a [PaletteEntry],
    query: &str,
) -> Vec<(usize, &'a PaletteEntry)> {
    let q = query.trim().to_lowercase();
    entries
        .iter()
        .enumerate()
        .filter(|(_, e)| q.is_empty() || e.label.to_lowercase().contains(&q))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use hterminal_core::ThemeCatalog;

    #[test]
    fn builds_bilingual_palette_with_themes_profiles_and_plugins() {
        let themes = ThemeCatalog::built_in_themes();
        let profiles = vec![TerminalProfile {
            id: "test-sh".into(),
            name: "Test Shell".into(),
            command_line: "/bin/sh".into(),
            arguments: vec![],
            working_directory: "~".into(),
            startup_command: None,
            env: std::collections::BTreeMap::new(),
            is_default: true,
        }];
        let mut plugins = PluginManager::new();
        plugins.load_all(
            Some(std::path::Path::new("/nonexistent-hterminal-test-plugins")),
            &[],
        );
        let en = build_palette_entries(UiLanguage::English, &themes, &profiles, &plugins);
        let ar = build_palette_entries(UiLanguage::Arabic, &themes, &profiles, &plugins);
        assert_eq!(en.len(), ar.len());
        assert!(!filter_palette_entries(&en, "Test Shell").is_empty());
        assert!(!filter_palette_entries(&ar, "تقسيم").is_empty());
        assert_eq!(filter_palette_entries(&en, "   ").len(), en.len());
        assert!(en
            .iter()
            .any(|e| matches!(e.action, PaletteAction::PluginCommand { .. })));
    }
}
