#[cfg(windows)]
use crate::capabilities::PlatformCapabilityReport;
use crate::DiscoveredShell;
use hterminal_core::BackdropMaterial;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowsCapabilityReport {
    pub major: u32,
    pub minor: u32,
    pub build: u32,
    pub friendly_release_name: String,
    pub architecture: String,
    pub is_windows_11_or_greater: bool,
    pub supports_conpty: bool,
    pub supports_rounded_corners: bool,
    pub supports_immersive_dark_mode: bool,
    pub supports_system_backdrop: bool,
    pub fallback_diagnostic: Option<String>,
}

pub fn windows_capability_summary(major: u32, minor: u32, build: u32) -> WindowsCapabilityReport {
    let is_win11 = major >= 10 && build >= 22000;
    let supports_conpty = major >= 10 && build >= 17763;
    let supports_dark = major >= 10 && build >= 19041;
    let supports_round = is_win11 && supports_dark;
    let supports_backdrop = major >= 10 && build >= 22621 && supports_dark;
    let friendly = match build {
        b if b >= 26100 => "Windows 11 24H2+".to_string(),
        b if b >= 22631 => "Windows 11 23H2".to_string(),
        b if b >= 22621 => "Windows 11 22H2".to_string(),
        b if b >= 22000 => "Windows 11 21H2".to_string(),
        b if b >= 19041 => "Windows 10 (2004+)".to_string(),
        b => format!("Windows Build {b}"),
    };
    let diag = if !supports_conpty {
        Some("ConPTY requires Windows 10 1809 (Build 17763) or later.".to_string())
    } else if !supports_backdrop {
        Some("DWM Mica/Acrylic requires Windows 11 22H2 (Build 22621) or later; using solid Fluent surface.".to_string())
    } else {
        None
    };

    WindowsCapabilityReport {
        major,
        minor,
        build,
        friendly_release_name: friendly,
        architecture: std::env::consts::ARCH.to_string(),
        is_windows_11_or_greater: is_win11,
        supports_conpty,
        supports_rounded_corners: supports_round,
        supports_immersive_dark_mode: supports_dark,
        supports_system_backdrop: supports_backdrop,
        fallback_diagnostic: diag,
    }
}

#[cfg(windows)]
pub fn detect_windows_capabilities() -> PlatformCapabilityReport {
    let report = query_windows_version();
    PlatformCapabilityReport {
        platform_name: "Windows".to_string(),
        os_version: format!("{}.{}.{}", report.major, report.minor, report.build),
        release_name: report.friendly_release_name,
        architecture: report.architecture,
        desktop_environment: "Windows Desktop (DWM)".to_string(),
        display_server: "Win32".to_string(),
        pty_backend_name: if report.supports_conpty {
            "Windows ConPTY (with Job Object teardown)".to_string()
        } else {
            "Fallback Pipe Mode".to_string()
        },
        supports_native_pty: report.supports_conpty,
        supports_backdrop_effects: report.supports_system_backdrop,
        supports_rounded_corners: report.supports_rounded_corners,
        supports_dark_mode: report.supports_immersive_dark_mode,
        fallback_diagnostic: report.fallback_diagnostic,
    }
}

#[cfg(windows)]
fn query_windows_version() -> WindowsCapabilityReport {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
    use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;

    type RtlGetVersionFn = unsafe extern "system" fn(*mut OSVERSIONINFOW) -> i32;

    // SAFETY: `RtlGetVersion` is a documented ntdll export taking a valid zeroed OSVERSIONINFOW with `dwOSVersionInfoSize` set.
    unsafe {
        let mut info: OSVERSIONINFOW = std::mem::zeroed();
        info.dwOSVersionInfoSize = std::mem::size_of::<OSVERSIONINFOW>() as u32;
        let ntdll = GetModuleHandleA(c"ntdll.dll".as_ptr().cast());
        if !ntdll.is_null() {
            if let Some(proc_addr) = GetProcAddress(ntdll, c"RtlGetVersion".as_ptr().cast()) {
                let rtl_get_version: RtlGetVersionFn = std::mem::transmute(proc_addr);
                if rtl_get_version(&mut info) == 0 {
                    return windows_capability_summary(
                        info.dwMajorVersion,
                        info.dwMinorVersion,
                        info.dwBuildNumber,
                    );
                }
            }
        }
    }
    windows_capability_summary(10, 0, 19041)
}

#[cfg(windows)]
pub fn apply_windows_backdrop(
    hwnd: isize,
    is_dark_theme: bool,
    material: BackdropMaterial,
) -> bool {
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    };

    if hwnd == 0 {
        return false;
    }
    let caps = query_windows_version();
    let mut applied = false;
    let raw_hwnd = hwnd as *mut core::ffi::c_void;

    // SAFETY: Calling DwmSetWindowAttribute on a valid window HWND with matching integer payload sizes.
    unsafe {
        if caps.supports_immersive_dark_mode {
            let dark: i32 = if is_dark_theme { 1 } else { 0 };
            applied |= DwmSetWindowAttribute(
                raw_hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                (&dark as *const i32).cast(),
                std::mem::size_of::<i32>() as u32,
            ) == 0;
        }
        if caps.supports_rounded_corners {
            let corner: i32 = DWMWCP_ROUND;
            applied |= DwmSetWindowAttribute(
                raw_hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&corner as *const i32).cast(),
                std::mem::size_of::<i32>() as u32,
            ) == 0;
        }
        if caps.supports_system_backdrop {
            // DWMSBT_NONE=1, DWMSBT_MAINWINDOW(Mica)=2, DWMSBT_TRANSIENTWINDOW(Acrylic)=3, DWMSBT_TABBEDWINDOW(MicaAlt)=4
            let sbt: i32 = match material {
                BackdropMaterial::None => 1,
                BackdropMaterial::Mica => 2,
                BackdropMaterial::Acrylic => 3,
                BackdropMaterial::MicaAlt => 4,
            };
            applied |= DwmSetWindowAttribute(
                raw_hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE as u32,
                (&sbt as *const i32).cast(),
                std::mem::size_of::<i32>() as u32,
            ) == 0;
        }
    }
    applied
}

#[cfg(not(windows))]
pub fn apply_windows_backdrop(
    _hwnd: isize,
    _is_dark_theme: bool,
    _material: BackdropMaterial,
) -> bool {
    false
}

/// Kill-on-close Windows Job Object wrapper ensuring child process trees are cleaned up when sessions close.
#[cfg(windows)]
pub struct ChildJobObject {
    handle: *mut core::ffi::c_void,
}

#[cfg(windows)]
// SAFETY: A Job Object kernel handle is safe to transfer across threads.
unsafe impl Send for ChildJobObject {}
#[cfg(windows)]
// SAFETY: Only shared immutable handle reads occur after creation, and Win32 handle calls are thread-safe.
unsafe impl Sync for ChildJobObject {}

#[cfg(windows)]
impl ChildJobObject {
    pub fn attach_pid(pid: u32) -> Option<Self> {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
        };

        // SAFETY: Creating a kill-on-close job object, assigning the spawned child PID handle, and closing the temp process handle.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return None;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok == 0 {
                CloseHandle(job);
                return None;
            }
            let proc_handle = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
            if proc_handle.is_null() {
                CloseHandle(job);
                return None;
            }
            let assigned = AssignProcessToJobObject(job, proc_handle);
            CloseHandle(proc_handle);
            if assigned == 0 {
                CloseHandle(job);
                return None;
            }
            Some(Self { handle: job })
        }
    }
}

#[cfg(windows)]
impl Drop for ChildJobObject {
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::CloseHandle;
        if !self.handle.is_null() {
            // SAFETY: Handle was returned by CreateJobObjectW and is closed exactly once on Drop.
            unsafe {
                CloseHandle(self.handle);
            }
            self.handle = std::ptr::null_mut();
        }
    }
}

#[cfg(windows)]
pub fn discover_windows_shells() -> Vec<DiscoveredShell> {
    use std::path::Path;
    use std::path::PathBuf;

    let mut out = Vec::new();
    let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    let program_files =
        std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_string());
    let program_w6432 = std::env::var("ProgramW6432").ok();
    let program_files_x86 = std::env::var("ProgramFiles(x86)").ok();
    let local_app_data = std::env::var("LOCALAPPDATA").ok();

    let find_on_path = |exe: &str| -> Option<String> {
        let path_env = std::env::var_os("PATH")?;
        for dir in std::env::split_paths(&path_env) {
            let candidate = dir.join(exe);
            if candidate.is_file() {
                return Some(candidate.to_string_lossy().into_owned());
            }
        }
        None
    };

    let first_existing = |candidates: Vec<Option<PathBuf>>| -> Option<String> {
        for c in candidates.into_iter().flatten() {
            if c.is_file() {
                return Some(c.to_string_lossy().into_owned());
            }
        }
        None
    };

    // 1. PowerShell 7+
    let pwsh_candidates = vec![
        Some(PathBuf::from(&program_files).join(r"PowerShell\7\pwsh.exe")),
        program_w6432
            .as_ref()
            .map(|p| PathBuf::from(p).join(r"PowerShell\7\pwsh.exe")),
        Some(PathBuf::from(&program_files).join(r"PowerShell\7-preview\pwsh.exe")),
        local_app_data
            .as_ref()
            .map(|p| PathBuf::from(p).join(r"Microsoft\WindowsApps\pwsh.exe")),
        find_on_path("pwsh.exe").map(PathBuf::from),
    ];
    if let Some(pwsh) = first_existing(pwsh_candidates) {
        out.push(DiscoveredShell {
            id: "pwsh-7".into(),
            name: "PowerShell 7".into(),
            executable: pwsh,
            arguments: vec!["-NoLogo".into()],
            is_default: true,
        });
    }

    // 2. Windows PowerShell 5.1
    if let Some(ps) = first_existing(vec![
        Some(PathBuf::from(&sys_root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe")),
        find_on_path("powershell.exe").map(PathBuf::from),
    ]) {
        let is_default = out.is_empty();
        out.push(DiscoveredShell {
            id: "windows-powershell".into(),
            name: "Windows PowerShell 5.1".into(),
            executable: ps,
            arguments: vec!["-NoLogo".into()],
            is_default,
        });
    }

    // 3. CMD with UTF-8 code page 65001
    if let Some(cmd) = first_existing(vec![
        Some(PathBuf::from(&sys_root).join(r"System32\cmd.exe")),
        find_on_path("cmd.exe").map(PathBuf::from),
    ]) {
        let is_default = out.is_empty();
        out.push(DiscoveredShell {
            id: "cmd".into(),
            name: "Command Prompt".into(),
            executable: cmd,
            arguments: vec!["/K".into(), "chcp 65001 >nul".into()],
            is_default,
        });
    }

    // 4. Git Bash
    let mut git_candidates = vec![
        Some(PathBuf::from(&program_files).join(r"Git\bin\bash.exe")),
        program_files_x86
            .as_ref()
            .map(|p| PathBuf::from(p).join(r"Git\bin\bash.exe")),
        local_app_data
            .as_ref()
            .map(|p| PathBuf::from(p).join(r"Programs\Git\bin\bash.exe")),
    ];
    if let Some(reg_path) = read_git_install_path() {
        git_candidates.insert(0, Some(PathBuf::from(reg_path).join(r"bin\bash.exe")));
    }
    if let Some(git_bash) = first_existing(git_candidates) {
        out.push(DiscoveredShell {
            id: "git-bash".into(),
            name: "Git Bash".into(),
            executable: git_bash,
            arguments: vec!["--login".into(), "-i".into()],
            is_default: false,
        });
    }

    // 5. WSL + registered distros
    let wsl_path = PathBuf::from(&sys_root).join(r"System32\wsl.exe");
    let wsl = if wsl_path.is_file() {
        Some(wsl_path.to_string_lossy().into_owned())
    } else {
        find_on_path("wsl.exe")
    };
    if let Some(wsl_exe) = wsl {
        let distros = read_wsl_distros();
        if distros.is_empty() {
            if Path::new(&wsl_exe).is_file() {
                out.push(DiscoveredShell {
                    id: "wsl".into(),
                    name: "WSL (Linux)".into(),
                    executable: wsl_exe,
                    arguments: vec![],
                    is_default: false,
                });
            }
        } else {
            for d in distros {
                let id = format!("wsl-{}", d.to_ascii_lowercase().replace(' ', "-"));
                out.push(DiscoveredShell {
                    id,
                    name: format!("WSL • {d}"),
                    executable: wsl_exe.clone(),
                    arguments: vec!["-d".into(), d],
                    is_default: false,
                });
            }
        }
    }

    out
}

#[cfg(windows)]
fn read_git_install_path() -> Option<String> {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
        KEY_READ,
    };

    for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        let subkey: Vec<u16> = "SOFTWARE\\GitForWindows\0".encode_utf16().collect();
        let val_name: Vec<u16> = "InstallPath\0".encode_utf16().collect();
        let mut hkey = std::ptr::null_mut();
        // SAFETY: Standard Win32 registry read with null-terminated UTF-16 strings and bounded buffer.
        unsafe {
            if RegOpenKeyExW(root, subkey.as_ptr(), 0, KEY_READ, &mut hkey) == 0 {
                let mut buf = [0u16; 512];
                let mut byte_len = (buf.len() * 2) as u32;
                let mut kind = 0u32;
                let rc = RegQueryValueExW(
                    hkey,
                    val_name.as_ptr(),
                    std::ptr::null(),
                    &mut kind,
                    buf.as_mut_ptr().cast(),
                    &mut byte_len,
                );
                RegCloseKey(hkey);
                if rc == 0 && byte_len >= 2 {
                    let chars = (byte_len as usize / 2).min(buf.len());
                    let s = String::from_utf16_lossy(&buf[..chars]);
                    let trimmed = s.trim_end_matches('\0').trim();
                    if !trimmed.is_empty() {
                        return Some(trimmed.to_string());
                    }
                }
            }
        }
    }
    None
}

#[cfg(windows)]
fn read_wsl_distros() -> Vec<String> {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY_CURRENT_USER, KEY_READ,
    };

    let mut distros = Vec::new();
    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Lxss\0"
        .encode_utf16()
        .collect();
    let mut lxss = std::ptr::null_mut();
    // SAFETY: Standard Win32 registry enumeration with null-terminated UTF-16 buffers.
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut lxss) != 0 {
            return distros;
        }
        let mut idx = 0u32;
        let val_name: Vec<u16> = "DistributionName\0".encode_utf16().collect();
        loop {
            let mut name_buf = [0u16; 256];
            let mut name_len = name_buf.len() as u32;
            let rc = RegEnumKeyExW(
                lxss,
                idx,
                name_buf.as_mut_ptr(),
                &mut name_len,
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            if rc != 0 {
                break;
            }
            idx += 1;
            let mut sub_hkey = std::ptr::null_mut();
            if RegOpenKeyExW(lxss, name_buf.as_ptr(), 0, KEY_READ, &mut sub_hkey) == 0 {
                let mut val_buf = [0u16; 256];
                let mut val_bytes = (val_buf.len() * 2) as u32;
                let mut kind = 0u32;
                if RegQueryValueExW(
                    sub_hkey,
                    val_name.as_ptr(),
                    std::ptr::null(),
                    &mut kind,
                    val_buf.as_mut_ptr().cast(),
                    &mut val_bytes,
                ) == 0
                    && val_bytes >= 2
                {
                    let len = (val_bytes as usize / 2).min(val_buf.len());
                    let s = String::from_utf16_lossy(&val_buf[..len]);
                    let trimmed = s.trim_end_matches('\0').trim();
                    if !trimmed.is_empty() {
                        distros.push(trimmed.to_string());
                    }
                }
                RegCloseKey(sub_hkey);
            }
        }
        RegCloseKey(lxss);
    }
    distros
}

#[cfg(not(windows))]
pub fn discover_windows_shells() -> Vec<DiscoveredShell> {
    Vec::new()
}

/// Displays a native Win32 modal error dialog for fatal startup failures when the
/// release binary uses `windows_subsystem = "windows"` and has no console attached.
#[cfg(windows)]
pub fn show_fatal_error_dialog(title: &str, message: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};

    let title_w: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let msg_w: Vec<u16> = message.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: Both strings are valid NUL-terminated UTF-16 buffers outliving the MessageBoxW call.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            msg_w.as_ptr(),
            title_w.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

#[cfg(not(windows))]
pub fn show_fatal_error_dialog(_title: &str, _message: &str) {}
