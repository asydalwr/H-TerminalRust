use crate::workspace::Rect;
use hterminal_core::AppSettings;

#[derive(Debug, Clone)]
pub struct HitRegion {
    pub rect: Rect,
    pub target: HitTarget,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HitTarget {
    TabSelect(usize),
    TabClose(usize),
    NewTab,
    ProfileDropdown,
    ThemeChip,
    Toolbar(String),
    SearchCaseToggle,
    SearchPrev,
    SearchNext,
    SearchClose,
    PaletteItem(usize),
    QuickInputFocus,
    QuickSuggestion(String),
    QuickSend,
    QuickCtrlC,
    QuickClear,
    QuickExport,
    QuickKill,
    ModalBackdrop,
    ModalClose,
    PasteConfirmProceed,
    PasteConfirmCancel,
    AboutToggleNotices,
    ExportFormat(&'static str),
    SettingsTab(usize),
    SettingsSave,
    SettingsCancel,
    SettingsAction(SettingsAction),
    ContextItem(ContextAction),
    ProfileMenuItem(String),
    RenameConfirm,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsAction {
    CycleTheme,
    DeleteCustomTheme,
    SaveCustomTheme,
    CycleBackdrop,
    CycleCursorShape,
    CycleLanguage,
    FontSizeDelta(i32),
    LineHeightDelta(i32),
    OpacityDelta(i32),
    ScrollbackDelta(i32),
    ToggleArabicShaping,
    ToggleBidi,
    ToggleCopyOnSelect,
    ToggleMultiLineWarn,
    ToggleLargePasteWarn,
    ToggleClickableUrls,
    ToggleCommandSuggestions,
    ToggleQuickBar,
    ToggleRestoreSessions,
    ClearHistory,
    ToggleToolbarItem(String),
    SelectProfile(usize),
    SetDefaultProfile,
    DeleteProfile,
    AddProfileFromDraft,
    ResetShortcuts,
    ExportSettingsJson,
    FocusField(SettingsField),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsField {
    FontFamily,
    ArabicFont,
    BgImagePath,
    CustomThemeName,
    CustomThemeBg,
    CustomThemeAccent,
    ProfileName,
    ProfileCmd,
    ProfileArgs,
    ProfileDir,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContextAction {
    TabRename(usize),
    TabTogglePin(usize),
    TabDuplicate(usize),
    TabSplitV(usize),
    TabSplitH(usize),
    TabCloseOthers(usize),
    TabClose(usize),
    PaneCopy,
    PanePaste,
    PaneClear,
    PaneSplitV,
    PaneSplitH,
    PaneExport,
    PaneClose,
}

#[derive(Debug, Clone)]
pub struct CustomThemeDraft {
    pub name: String,
    pub bg_hex: String,
    pub accent_hex: String,
}

#[derive(Debug, Clone)]
pub struct ProfileDraft {
    pub name: String,
    pub cmd: String,
    pub args: String,
    pub dir: String,
}

#[derive(Debug, Clone)]
pub enum ModalState {
    None,
    PasteConfirm {
        text: String,
        warning: String,
    },
    About {
        show_notices: bool,
    },
    ExportPicker,
    RenameTab {
        tab_idx: usize,
        text: String,
    },
    ProfileMenu,
    TabContextMenu {
        tab_idx: usize,
        x: f32,
        y: f32,
    },
    PaneContextMenu {
        x: f32,
        y: f32,
    },
    Settings {
        active_tab: usize,
        draft: Box<AppSettings>,
        focused_field: Option<SettingsField>,
        selected_profile_idx: usize,
        theme_draft: CustomThemeDraft,
        profile_draft: ProfileDraft,
        feedback: Option<String>,
    },
}

impl ModalState {
    pub fn is_open(&self) -> bool {
        !matches!(self, ModalState::None)
    }

    pub fn new_settings(settings: &AppSettings) -> Self {
        let profile_draft = settings
            .profiles
            .first()
            .map(|p| ProfileDraft {
                name: p.name.clone(),
                cmd: p.command_line.clone(),
                args: p.arguments.join(" "),
                dir: p.working_directory.clone(),
            })
            .unwrap_or_else(|| ProfileDraft {
                name: if cfg!(windows) {
                    "PowerShell".into()
                } else {
                    "Bash".into()
                },
                cmd: if cfg!(windows) {
                    "powershell.exe".into()
                } else {
                    "/bin/bash".into()
                },
                args: if cfg!(windows) {
                    "-NoLogo".into()
                } else {
                    "-l".into()
                },
                dir: if cfg!(windows) {
                    "%USERPROFILE%".into()
                } else {
                    "~".into()
                },
            });
        ModalState::Settings {
            active_tab: 0,
            draft: Box::new(settings.clone()),
            focused_field: None,
            selected_profile_idx: 0,
            theme_draft: CustomThemeDraft {
                name: "Custom OLED".into(),
                bg_hex: "#0F172A".into(),
                accent_hex: "#38BDF8".into(),
            },
            profile_draft,
            feedback: None,
        }
    }
}
