use std::collections::HashSet;
#[cfg(windows)]
use std::ffi::OsStr;
#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;

use crate::config::constants::SHELL_TRAY_WND_CLASS;
use crate::config::settings::TaskbarPlacement;
use crate::domain::layout::{
    compute_flyout_rect_for_strip, compute_strip_local_rect, flyout_metrics, infer_taskbar_edge,
    PixelRect, SlotKind, TaskbarEdge, TaskbarGeometry,
};
use crate::models::provider::{ProviderId, ProviderSnapshot};

#[cfg(windows)]
fn rect_to_pixel(r: windows::Win32::Foundation::RECT) -> PixelRect {
    PixelRect {
        x: r.left,
        y: r.top,
        width: r.right - r.left,
        height: r.bottom - r.top,
    }
}

#[cfg(windows)]
fn read_taskbar_centered_alignment() -> bool {
    use std::ffi::c_void;
    use windows::core::w;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

    let mut value: u32 = 1;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    let ok = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced"),
            w!("TaskbarAl"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast::<c_void>()),
            Some(&mut size),
        )
        .is_ok()
    };
    if ok {
        value != 0
    } else {
        true
    }
}

/// Queries full Windows taskbar geometry (4 edges, monitor bounds, tray/buttons bands, alignment).
#[cfg(windows)]
pub fn query_taskbar_geometry() -> Option<(windows::Win32::Foundation::HWND, TaskbarGeometry)> {
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, FindWindowW, GetWindowRect};

    let class_name: Vec<u16> = OsStr::new(SHELL_TRAY_WND_CLASS)
        .encode_wide()
        .chain(Some(0))
        .collect();

    unsafe {
        let hwnd = FindWindowW(PCWSTR(class_name.as_ptr()), PCWSTR::null()).ok()?;
        let mut raw_rect = RECT::default();
        GetWindowRect(hwnd, &mut raw_rect).ok()?;
        let taskbar = rect_to_pixel(raw_rect);

        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mon_info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let monitor = if GetMonitorInfoW(hmon, &mut mon_info).as_bool() {
            rect_to_pixel(mon_info.rcMonitor)
        } else {
            PixelRect {
                x: 0,
                y: 0,
                width: taskbar.width.max(1920),
                height: taskbar.height.max(1080),
            }
        };

        let dpi = GetDpiForWindow(hwnd);
        let scale = if dpi > 0 { f64::from(dpi) / 96.0 } else { 1.0 };
        let edge = infer_taskbar_edge(taskbar, monitor);
        let is_centered = match edge {
            TaskbarEdge::Bottom | TaskbarEdge::Top => read_taskbar_centered_alignment(),
            TaskbarEdge::Left | TaskbarEdge::Right => false,
        };

        let mut tray_notify = None;
        if let Ok(tn) = FindWindowExW(Some(hwnd), None, w!("TrayNotifyWnd"), PCWSTR::null()) {
            let mut tr = RECT::default();
            if GetWindowRect(tn, &mut tr).is_ok() && (tr.right - tr.left) > 0 {
                tray_notify = Some(rect_to_pixel(tr));
            }
        }

        let mut taskbar_buttons = None;
        if let Ok(rb) = FindWindowExW(Some(hwnd), None, w!("ReBarWindow32"), PCWSTR::null()) {
            let mut rr = RECT::default();
            if GetWindowRect(rb, &mut rr).is_ok() && (rr.right - rr.left) > 0 {
                let mut pr = rect_to_pixel(rr);
                // Windows 11 places the centered Start button just left of ReBarWindow32.
                if let Ok(st) = FindWindowExW(Some(hwnd), None, w!("Start"), PCWSTR::null()) {
                    let mut sr = RECT::default();
                    if GetWindowRect(st, &mut sr).is_ok() && (sr.right - sr.left) > 0 {
                        let min_x = pr.x.min(sr.left);
                        pr.width = (pr.x + pr.width) - min_x;
                        pr.x = min_x;
                    }
                }
                taskbar_buttons = Some(pr);
            }
        }

        Some((
            hwnd,
            TaskbarGeometry {
                taskbar,
                monitor,
                edge,
                is_centered,
                tray_notify,
                taskbar_buttons,
                scale,
            },
        ))
    }
}

/// Queries the Windows taskbar (`Shell_TrayWnd`) handle, screen rectangle, and DPI scale factor.
#[cfg(windows)]
pub fn query_taskbar_info() -> Option<(windows::Win32::Foundation::HWND, PixelRect, f64)> {
    query_taskbar_geometry().map(|(hwnd, g)| (hwnd, g.taskbar, g.scale))
}

/// Returns `true` when a fullscreen game, video, or presentation mode is active.
#[cfg(windows)]
pub fn is_fullscreen_active() -> bool {
    use windows::Win32::UI::Shell::{
        SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE,
        QUNS_RUNNING_D3D_FULL_SCREEN,
    };

    unsafe {
        match SHQueryUserNotificationState() {
            Ok(state) => {
                state == QUNS_BUSY
                    || state == QUNS_RUNNING_D3D_FULL_SCREEN
                    || state == QUNS_PRESENTATION_MODE
            }
            Err(_) => false,
        }
    }
}

#[cfg(not(windows))]
pub fn is_fullscreen_active() -> bool {
    false
}

/// Positions the flyout window adjacent to the taskbar strip across all orientations and alignments.
#[cfg(windows)]
pub fn position_flyout_window(
    window: &tauri::WebviewWindow,
    providers: &[ProviderSnapshot],
    settings_open: bool,
    has_update_banner: bool,
    placement: TaskbarPlacement,
    activate: bool,
) {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowRect, IsWindowVisible, SetWindowPos, HWND_TOPMOST, SET_WINDOW_POS_FLAGS,
        SWP_NOACTIVATE, SWP_SHOWWINDOW,
    };

    let Some((_, geom)) = query_taskbar_geometry() else {
        return;
    };
    let slots: Vec<SlotKind> = providers.iter().map(SlotKind::from_provider).collect();
    let strip_local = compute_strip_local_rect(&geom, &slots, placement);
    let metrics = flyout_metrics(providers);
    let flyout = compute_flyout_rect_for_strip(
        &geom,
        strip_local,
        &metrics,
        settings_open,
        has_update_banner,
    );
    if let Ok(hwnd) = window.hwnd() {
        unsafe {
            let already_visible = IsWindowVisible(hwnd).as_bool();
            if already_visible && !activate {
                let mut current = RECT::default();
                if GetWindowRect(hwnd, &mut current).is_ok() && rect_to_pixel(current) == flyout {
                    return;
                }
            }
            let flags = match (already_visible, activate) {
                (true, true) => SET_WINDOW_POS_FLAGS(0),
                (true, false) => SWP_NOACTIVATE,
                (false, true) => SWP_SHOWWINDOW,
                (false, false) => SWP_NOACTIVATE | SWP_SHOWWINDOW,
            };
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                flyout.x,
                flyout.y,
                flyout.width,
                flyout.height,
                flags,
            );
        }
    }
}

#[cfg(not(windows))]
pub fn position_flyout_window(
    _window: &tauri::WebviewWindow,
    _providers: &[ProviderSnapshot],
    _settings_open: bool,
    _has_update_banner: bool,
    _placement: TaskbarPlacement,
    _activate: bool,
) {
}

/// Captures a single lowercase set of all currently running process executable names.
#[cfg(windows)]
pub fn snapshot_running_processes() -> HashSet<String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    let mut names = HashSet::new();
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return names;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_ascii_lowercase();
                if !name.is_empty() {
                    names.insert(name);
                }
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }
    names
}

#[cfg(not(windows))]
pub fn snapshot_running_processes() -> HashSet<String> {
    HashSet::new()
}

/// Attempts to focus the top-level visible, uncloaked, unowned window belonging to `provider`.
#[cfg(windows)]
pub fn focus_provider_window(provider: ProviderId) -> Result<(), String> {
    use windows::core::{BOOL, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::System::Threading::{
        AttachThreadInput, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
        PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetForegroundWindow, GetWindow, GetWindowLongPtrW, GetWindowTextLengthW,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow,
        GWL_EXSTYLE, GW_OWNER, SW_RESTORE, WS_EX_TOOLWINDOW,
    };

    let targets: &[&str] = match provider {
        ProviderId::Antigravity => &["Antigravity.exe"],
        ProviderId::Cursor => &["Cursor.exe"],
        ProviderId::Ollama => &["ollama app.exe", "ollama.exe"],
        ProviderId::GeminiCli => &[
            "Gemini.exe",
            "WindowsTerminal.exe",
            "Code.exe",
            "wezterm-gui.exe",
            "alacritty.exe",
            "Warp.exe",
            "tabby.exe",
            "ghostty.exe",
            "OpenConsole.exe",
            "cmd.exe",
            "pwsh.exe",
            "powershell.exe",
        ],
        ProviderId::ClaudeCode | ProviderId::CodexCli => &[
            "WindowsTerminal.exe",
            "Code.exe",
            "wezterm-gui.exe",
            "alacritty.exe",
            "Warp.exe",
            "tabby.exe",
            "ghostty.exe",
            "OpenConsole.exe",
            "cmd.exe",
            "pwsh.exe",
            "powershell.exe",
            "Claude.exe",
        ],
    };

    let preferred_pids = match provider {
        ProviderId::ClaudeCode => collect_ancestor_pids("claude.exe"),
        ProviderId::CodexCli => collect_ancestor_pids("codex.exe"),
        ProviderId::GeminiCli => collect_ancestor_pids("gemini.exe"),
        _ => HashSet::new(),
    };

    struct SearchCtx<'a> {
        targets: &'a [&'a str],
        preferred_pids: &'a HashSet<u32>,
        preferred_matched: Option<HWND>,
        matched: Option<HWND>,
    }

    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut SearchCtx<'_>);
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        if GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.0.is_null()) {
            return BOOL(1);
        }
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if (ex_style & (WS_EX_TOOLWINDOW.0 as isize)) != 0 {
            return BOOL(1);
        }
        if GetWindowTextLengthW(hwnd) == 0 {
            return BOOL(1);
        }
        let mut cloaked: u32 = 0;
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32) as *mut std::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        );
        if cloaked != 0 {
            return BOOL(1);
        }

        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return BOOL(1);
        }
        if ctx.preferred_pids.contains(&pid) {
            ctx.preferred_matched = Some(hwnd);
            return BOOL(0);
        }
        if ctx.matched.is_none() {
            if let Ok(proc_handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let mut buf = [0u16; 512];
                let mut size = buf.len() as u32;
                let ok = QueryFullProcessImageNameW(
                    proc_handle,
                    PROCESS_NAME_WIN32,
                    PWSTR(buf.as_mut_ptr()),
                    &mut size,
                );
                let _ = CloseHandle(proc_handle);
                if ok.is_ok() {
                    let path = String::from_utf16_lossy(&buf[..size as usize]);
                    if let Some(file_name) = path.rsplit('\\').next() {
                        if ctx
                            .targets
                            .iter()
                            .any(|t| file_name.eq_ignore_ascii_case(t))
                        {
                            ctx.matched = Some(hwnd);
                            if ctx.preferred_pids.is_empty() {
                                return BOOL(0);
                            }
                        }
                    }
                }
            }
        }
        BOOL(1)
    }

    let mut ctx = SearchCtx {
        targets,
        preferred_pids: &preferred_pids,
        preferred_matched: None,
        matched: None,
    };

    unsafe {
        let _ = EnumWindows(
            Some(enum_cb),
            LPARAM((&mut ctx as *mut SearchCtx<'_>) as isize),
        );
        if let Some(hwnd) = ctx.preferred_matched.or(ctx.matched) {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            if SetForegroundWindow(hwnd).as_bool() {
                return Ok(());
            }
            let fg_hwnd = GetForegroundWindow();
            let fg_thread = GetWindowThreadProcessId(fg_hwnd, None);
            let cur_thread = GetCurrentThreadId();
            if fg_thread != 0 && fg_thread != cur_thread {
                let attached = AttachThreadInput(cur_thread, fg_thread, true).as_bool();
                let focused = SetForegroundWindow(hwnd).as_bool();
                if attached {
                    let _ = AttachThreadInput(cur_thread, fg_thread, false);
                }
                if focused {
                    return Ok(());
                }
            }
            return Err("Windows denied SetForegroundWindow".to_string());
        }
    }

    Err("Windows failed to bring target window to focus".to_string())
        .or_else(|_| launch_provider(provider))
}

#[cfg(windows)]
fn launch_provider(provider: ProviderId) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    use crate::domain::detector::{resolve_launch_target, FsProbe, LaunchTarget};
    use crate::io::fs_probe::{env_detection_roots, WindowsFsProbe};

    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

    let roots = env_detection_roots();
    let probe = WindowsFsProbe;
    let target = resolve_launch_target(provider, &probe, &roots)
        .ok_or_else(|| format!("No launchable binary found for {}", provider.display_name()))?;

    match target {
        LaunchTarget::GuiApp(exe) => Command::new(&exe)
            .current_dir(&roots.user_profile)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to start {}: {e}", provider.display_name())),
        LaunchTarget::TerminalCli(cli) => {
            let cli_str = cli.to_string_lossy();
            let has_wt_meta =
                cli_str.contains(';') || roots.user_profile.to_string_lossy().contains(';');
            if !has_wt_meta {
                if let Some(wt) = probe.find_in_path("wt.exe") {
                    return Command::new(wt)
                        .arg("-d")
                        .arg(&roots.user_profile)
                        .arg("cmd.exe")
                        .arg("/k")
                        .arg(&cli)
                        .spawn()
                        .map(|_| ())
                        .map_err(|e| format!("Failed to start {}: {e}", provider.display_name()));
                }
            }
            Command::new("cmd.exe")
                .arg("/k")
                .arg(&cli)
                .current_dir(&roots.user_profile)
                .creation_flags(CREATE_NEW_CONSOLE)
                .spawn()
                .map(|_| ())
                .map_err(|e| format!("Failed to start {}: {e}", provider.display_name()))
        }
    }
}

#[cfg(not(windows))]
pub fn focus_provider_window(_provider: ProviderId) -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
fn collect_ancestor_pids(target_exe: &str) -> HashSet<u32> {
    use std::collections::HashMap;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    let mut parents: HashMap<u32, u32> = HashMap::new();
    let mut seeds: Vec<u32> = Vec::new();
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return HashSet::new();
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
                parents.insert(entry.th32ProcessID, entry.th32ParentProcessID);
                if name.eq_ignore_ascii_case(target_exe) {
                    seeds.push(entry.th32ProcessID);
                }
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }

    let mut ancestors = HashSet::new();
    for seed in seeds {
        let mut cur = seed;
        for _ in 0..8 {
            ancestors.insert(cur);
            match parents.get(&cur).copied() {
                Some(parent) if parent != 0 && parent != cur && !ancestors.contains(&parent) => {
                    cur = parent;
                }
                _ => break,
            }
        }
    }
    ancestors
}
