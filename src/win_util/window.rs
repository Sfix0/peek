use std::mem::size_of;
use windows::core::{BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, SetFocus, VK_CONTROL, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::*;

#[link(name = "user32")]
unsafe extern "system" {
    fn SetProcessDpiAwarenessContext(value: isize) -> BOOL;
    fn GetDpiForWindow(hwnd: HWND) -> u32;
    fn GetDpiForSystem() -> u32;
}

/// DWMWA_WINDOW_CORNER_PREFERENCE (Windows 11, attribute ID 33).
const DWMWA_WINDOW_CORNER_PREFERENCE_ATTR: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(33);

/// Return the visual bounds of a window with a 1–2 px inset on non-maximized
/// windows to exclude DWM's outer border/bleed-through pixels.
pub fn get_window_visual_rect(hwnd: HWND) -> RECT {
    unsafe {
        let mut rect = RECT::default();
        let res = DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut rect as *mut _ as _,
            size_of::<RECT>() as u32,
        );
        if res.is_err() {
            let _ = GetWindowRect(hwnd, &mut rect);
        }

        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        if w > 10 && h > 10 && !IsZoomed(hwnd).as_bool() {
            let dpi = GetDpiForWindow(hwnd);
            let inset = if dpi >= 120 { 2 } else { 1 };
            rect.left += inset;
            rect.top += inset;
            rect.right -= inset;
            rect.bottom -= inset;
        }
        rect
    }
}

/// Return the Windows 11 DWM corner radius in physical pixels for a window.
pub fn get_window_corner_radius(hwnd: HWND) -> f32 {
    unsafe {
        if IsZoomed(hwnd).as_bool() {
            return 0.0;
        }
        let dpi = GetDpiForWindow(hwnd);
        let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };

        let mut pref: u32 = 0;
        let hr = DwmGetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE_ATTR,
            &mut pref as *mut _ as _,
            size_of::<u32>() as u32,
        );
        if hr.is_ok() {
            match pref {
                1 => return 0.0,            // DWMWCP_DONOTROUND
                2 => return 8.0 * scale,    // DWMWCP_ROUND
                3 => return 4.0 * scale,    // DWMWCP_ROUNDSMALL
                _ => {}                     // DWMWCP_DEFAULT (0)
            }
        }

        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        if (style & (WS_CAPTION.0 | WS_THICKFRAME.0)) != 0 {
            8.0 * scale
        } else {
            0.0
        }
    }
}

/// DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2
const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;

/// Enable Per-Monitor DPI Awareness V2 before any window or screen metrics calls.
pub fn enable_dpi_awareness() {
    unsafe {
        if !SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2).as_bool() {
            let _ = SetProcessDPIAware();
        }
    }
}

static mut PREV_WNDPROC: Option<WNDPROC> = None;
static mut OVERLAY_BOUNDS: [i32; 4] = [0, 0, 0, 0];

unsafe extern "system" fn overlay_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTCLIENT as isize),
        WM_SYSCOMMAND => {
            let cmd = wparam.0 as u32 & 0xFFF0;
            if cmd == SC_MOVE || cmd == SC_SIZE || cmd == SC_MAXIMIZE || cmd == SC_MINIMIZE {
                LRESULT(0)
            } else {
                unsafe {
                    if let Some(prev) = PREV_WNDPROC {
                        CallWindowProcW(prev, hwnd, msg, wparam, lparam)
                    } else {
                        DefWindowProcW(hwnd, msg, wparam, lparam)
                    }
                }
            }
        }
        WM_WINDOWPOSCHANGING => {
            unsafe {
                let wp = &mut *(lparam.0 as *mut WINDOWPOS);
                wp.x = OVERLAY_BOUNDS[0];
                wp.y = OVERLAY_BOUNDS[1];
                wp.cx = OVERLAY_BOUNDS[2];
                wp.cy = OVERLAY_BOUNDS[3];
                wp.flags &= !SWP_NOMOVE;
                wp.flags &= !SWP_NOSIZE;
            }
            LRESULT(0)
        }
        _ => unsafe {
            if let Some(prev) = PREV_WNDPROC {
                CallWindowProcW(prev, hwnd, msg, wparam, lparam)
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        },
    }
}

/// Locks the overlay window to prevent moving, dragging, snapping, or resizing.
pub fn lock_overlay_window(hwnd: HWND, vx: i32, vy: i32, vw: u32, vh: u32) {
    unsafe {
        OVERLAY_BOUNDS = [vx, vy, vw as i32, vh as i32];

        let mut style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        style &= !(WS_CAPTION.0
            | WS_THICKFRAME.0
            | WS_MINIMIZEBOX.0
            | WS_MAXIMIZEBOX.0
            | WS_SYSMENU.0);
        style |= WS_POPUP.0 | WS_VISIBLE.0;
        let _ = SetWindowLongW(hwnd, GWL_STYLE, style as i32);

        let mut ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        ex_style |= WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0;
        let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, ex_style as i32);

        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            vx,
            vy,
            vw as i32,
            vh as i32,
            SWP_FRAMECHANGED | SWP_SHOWWINDOW,
        );

        let old_proc = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, overlay_wndproc as *const () as isize);
        if old_proc != 0 && old_proc != overlay_wndproc as *const () as isize {
            PREV_WNDPROC = Some(std::mem::transmute::<isize, WNDPROC>(old_proc));
        }

        focus_window(hwnd);
    }
}

/// Actively bring the overlay window to the foreground and give it keyboard focus,
/// even when launched from a background daemon process.
pub fn focus_window(hwnd: HWND) {
    unsafe {
        let fg = GetForegroundWindow();
        if fg == hwnd {
            let _ = SetFocus(Some(hwnd));
            return;
        }

        let fg_thread = if !fg.is_invalid() {
            GetWindowThreadProcessId(fg, None)
        } else {
            0
        };
        let cur_thread = GetCurrentThreadId();

        if fg_thread != 0 && fg_thread != cur_thread {
            let attached = AttachThreadInput(fg_thread, cur_thread, true).as_bool();
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
            let _ = SetFocus(Some(hwnd));
            if attached {
                let _ = AttachThreadInput(fg_thread, cur_thread, false);
            }
        } else {
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
            let _ = SetFocus(Some(hwnd));
        }
    }
}

/// Show or hide the overlay window (used when opening native modal dialogs).
pub fn set_overlay_visible(hwnd: HWND, visible: bool) {
    unsafe {
        if visible {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                OVERLAY_BOUNDS[0],
                OVERLAY_BOUNDS[1],
                OVERLAY_BOUNDS[2],
                OVERLAY_BOUNDS[3],
                SWP_SHOWWINDOW,
            );
            focus_window(hwnd);
        } else {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
}

#[repr(C)]
#[allow(non_snake_case)]
struct SYSTEMTIME {
    wYear: u16,
    wMonth: u16,
    wDayOfWeek: u16,
    wDay: u16,
    wHour: u16,
    wMinute: u16,
    wSecond: u16,
    wMilliseconds: u16,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLocalTime(lpSystemTime: *mut SYSTEMTIME);
    fn GetUserDefaultUILanguage() -> u16;
}

/// Returns true if Windows UI language is Ukrainian (`LANG_UKRAINIAN == 0x22`).
pub fn is_system_ukrainian() -> bool {
    let lang_id = unsafe { GetUserDefaultUILanguage() };
    (lang_id & 0x03FF) == 0x22
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegOpenKeyExW(
        hKey: isize,
        lpSubKey: PCWSTR,
        ulOptions: u32,
        samDesired: u32,
        phkResult: *mut isize,
    ) -> i32;
    fn RegQueryValueExW(
        hKey: isize,
        lpValueName: PCWSTR,
        lpReserved: *mut u32,
        lpType: *mut u32,
        lpData: *mut u8,
        lpcbData: *mut u32,
    ) -> i32;
    fn RegSetValueExW(
        hKey: isize,
        lpValueName: PCWSTR,
        Reserved: u32,
        dwType: u32,
        lpData: *const u8,
        cbData: u32,
    ) -> i32;
    fn RegDeleteValueW(hKey: isize, lpValueName: PCWSTR) -> i32;
    fn RegCloseKey(hKey: isize) -> i32;
}

const HKEY_CURRENT_USER: isize = -2147483647i32 as isize;
const KEY_READ: u32 = 0x20019;
const KEY_WRITE: u32 = 0x20006;
const REG_SZ: u32 = 1;
const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0";
const RUN_VALUE: &str = "Peek\0";

fn sanitize_filename_prefix(prefix: &str) -> String {
    let clean: String = prefix
        .trim()
        .chars()
        .filter(|c| !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect();
    if clean.is_empty() {
        "peek".to_string()
    } else {
        clean
    }
}

/// Build a readable local-time filename such as `peek_2026-11-25_17-55-03.png`.
pub fn format_timestamp_filename(prefix: &str, ext: &str) -> String {
    let p = sanitize_filename_prefix(prefix);

    let mut st = SYSTEMTIME {
        wYear: 0,
        wMonth: 0,
        wDayOfWeek: 0,
        wDay: 0,
        wHour: 0,
        wMinute: 0,
        wSecond: 0,
        wMilliseconds: 0,
    };
    unsafe {
        GetLocalTime(&mut st);
    }
    format!(
        "{}_{:04}-{:02}-{:02}_{:02}-{:02}-{:02}.{}",
        p, st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond, ext
    )
}

/// Build a sequentially numbered filename such as `peek_1.png`, `peek_2.png`,
/// scanning `dir` for existing `<prefix>_<N>.<ext>` files (case-insensitive)
/// and picking `max(N) + 1`.
pub fn format_numbered_filename(dir: &std::path::Path, prefix: &str, ext: &str) -> String {
    let p = sanitize_filename_prefix(prefix);
    let p_lower = p.to_ascii_lowercase();
    let ext_lower = ext.to_ascii_lowercase();

    let mut max_n: u32 = 0;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name_str) = name.to_str() else {
                continue;
            };
            let lower = name_str.to_ascii_lowercase();
            let Some(rest) = lower.strip_prefix(&p_lower) else {
                continue;
            };
            let Some(rest) = rest.strip_prefix('_') else {
                continue;
            };
            let Some(num_part) = rest.strip_suffix(&format!(".{ext_lower}")) else {
                continue;
            };
            if let Ok(n) = num_part.parse::<u32>() {
                max_n = max_n.max(n);
            }
        }
    }

    let mut next_n = max_n.saturating_add(1);
    while dir.join(format!("{p}_{next_n}.{ext}")).exists() {
        next_n = next_n.saturating_add(1);
    }
    format!("{p}_{next_n}.{ext}")
}

/// Check whether Windows is currently using dark mode for apps (`AppsUseLightTheme == 0`).
pub fn is_windows_dark_theme() -> bool {
    let subkey: Vec<u16> =
        "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
            .encode_utf16()
            .collect();
    let val_name: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();
    unsafe {
        let mut hkey: isize = 0;
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        ) != 0
        {
            return true;
        }
        let mut data: u32 = 1;
        let mut size: u32 = size_of::<u32>() as u32;
        let ok = RegQueryValueExW(
            hkey,
            PCWSTR(val_name.as_ptr()),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut data as *mut u32 as *mut u8,
            &mut size,
        ) == 0;
        RegCloseKey(hkey);
        if ok {
            data == 0
        } else {
            true
        }
    }
}

/// Check whether Peek is registered in `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
pub fn is_autostart_enabled() -> bool {
    let subkey: Vec<u16> = RUN_SUBKEY.encode_utf16().collect();
    let val_name: Vec<u16> = RUN_VALUE.encode_utf16().collect();
    unsafe {
        let mut hkey: isize = 0;
        if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(subkey.as_ptr()), 0, KEY_READ, &mut hkey) != 0 {
            return false;
        }
        let mut size: u32 = 0;
        let exists = RegQueryValueExW(
            hkey,
            PCWSTR(val_name.as_ptr()),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        ) == 0;
        RegCloseKey(hkey);
        exists
    }
}

/// Enable or disable Peek autostart in Windows Registry (`HKCU\...\Run`).
pub fn set_autostart(enabled: bool) -> bool {
    let subkey: Vec<u16> = RUN_SUBKEY.encode_utf16().collect();
    let val_name: Vec<u16> = RUN_VALUE.encode_utf16().collect();
    unsafe {
        let mut hkey: isize = 0;
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_WRITE,
            &mut hkey,
        ) != 0
        {
            return false;
        }
        let ok = if enabled {
            let exe = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("peek.exe"));
            let cmd = format!("\"{}\"\0", exe.display());
            let wide: Vec<u16> = cmd.encode_utf16().collect();
            let byte_len = (wide.len() * 2) as u32;
            RegSetValueExW(
                hkey,
                PCWSTR(val_name.as_ptr()),
                0,
                REG_SZ,
                wide.as_ptr() as *const u8,
                byte_len,
            ) == 0
        } else {
            let res = RegDeleteValueW(hkey, PCWSTR(val_name.as_ptr()));
            // ERROR_FILE_NOT_FOUND (2) means already absent
            res == 0 || res == 2
        };
        RegCloseKey(hkey);
        ok
    }
}

/// Returns true if the Escape key is currently held down (works even without window focus).
pub fn is_escape_key_down() -> bool {
    unsafe { (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0 }
}

/// Snapshot current keyboard state into `was_down` (used before starting key capture).
pub fn snapshot_key_states(was_down: &mut [bool; 256]) {
    unsafe {
        for vk in 0x08usize..=0xFEusize {
            was_down[vk] = (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0;
        }
    }
}

/// Poll for a newly pressed non-modifier keyboard key using edge detection.
pub fn poll_pressed_key(was_down: &mut [bool; 256]) -> Option<u32> {
    unsafe {
        for vk in 0x08usize..=0xFEusize {
            // Skip modifier-only keys and IME/packet virtual keys.
            if matches!(
                vk as u16,
                0x10..=0x12 | 0x5B..=0x5D | 0xA0..=0xA5 | 0xE5 | 0xE7
            ) {
                continue;
            }
            let down = (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0;
            let just_pressed = down && !was_down[vk];
            was_down[vk] = down;
            if just_pressed {
                return Some(vk as u32);
            }
        }
        None
    }
}

#[derive(Debug, Clone)]
pub struct WindowInfo {
    pub hwnd: HWND,
    pub rect: [i32; 4], // [left, top, right, bottom]
    pub is_occluded: bool,
    pub is_minimized: bool,
}

impl WindowInfo {
    pub fn contains_point(&self, x: i32, y: i32) -> bool {
        x >= self.rect[0] && x < self.rect[2] && y >= self.rect[1] && y < self.rect[3]
    }
}

/// Enumerate visible top-level windows in Z-order and calculate occlusion.
pub fn get_visible_windows(our_hwnd: Option<HWND>) -> Vec<WindowInfo> {
    get_windows(our_hwnd, false)
}

/// Enumerate visible top-level windows, optionally including minimized ones.
///
/// Minimized windows are not drawn on screen, so they never count as occluders
/// and are always reported as occluded themselves.
pub fn get_windows(our_hwnd: Option<HWND>, include_minimized: bool) -> Vec<WindowInfo> {
    let mut ctx = EnumWindowsCtx {
        list: Vec::new(),
        include_minimized,
    };

    unsafe {
        let lparam = &mut ctx as *mut EnumWindowsCtx as isize;
        let _ = EnumWindows(Some(enum_windows_proc), LPARAM(lparam));
    }

    let mut windows_list = ctx.list;

    if let Some(own) = our_hwnd {
        windows_list.retain(|w| w.hwnd != own);
    }

    for i in 0..windows_list.len() {
        if windows_list[i].is_minimized {
            windows_list[i].is_occluded = true;
            continue;
        }

        let (rect_i_left, rect_i_top, rect_i_right, rect_i_bottom) = (
            windows_list[i].rect[0],
            windows_list[i].rect[1],
            windows_list[i].rect[2],
            windows_list[i].rect[3],
        );

        let mut occluded = false;
        for j in 0..i {
            if windows_list[j].is_minimized {
                continue;
            }

            let (rect_j_left, rect_j_top, rect_j_right, rect_j_bottom) = (
                windows_list[j].rect[0],
                windows_list[j].rect[1],
                windows_list[j].rect[2],
                windows_list[j].rect[3],
            );

            let inter_left = rect_i_left.max(rect_j_left);
            let inter_top = rect_i_top.max(rect_j_top);
            let inter_right = rect_i_right.min(rect_j_right);
            let inter_bottom = rect_i_bottom.min(rect_j_bottom);

            if inter_right > inter_left && inter_bottom > inter_top {
                occluded = true;
                break;
            }
        }
        windows_list[i].is_occluded = occluded;
    }

    windows_list
}

struct EnumWindowsCtx {
    list: Vec<WindowInfo>,
    include_minimized: bool,
}

unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }

        let ctx = &mut *(lparam.0 as *mut EnumWindowsCtx);
        let is_minimized = IsIconic(hwnd).as_bool();
        if is_minimized && !ctx.include_minimized {
            return BOOL(1);
        }

        let mut cloaked: u32 = 0;
        let hr = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut _ as _,
            size_of::<u32>() as u32,
        );
        if hr.is_ok() && cloaked != 0 {
            return BOOL(1);
        }

        let mut class_buf = [0u16; 256];
        let class_len = GetClassNameW(hwnd, &mut class_buf);
        let class_name = if class_len > 0 {
            String::from_utf16_lossy(&class_buf[..class_len as usize])
        } else {
            String::new()
        };

        if class_name == "Progman" || class_name == "WorkerW" || class_name == "Shell_TrayWnd" {
            return BOOL(1);
        }

        // Minimized windows sit at (-32000, -32000); report their normal
        // placement rect instead so the metadata stays meaningful.
        let rect = if is_minimized {
            let mut placement = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            if GetWindowPlacement(hwnd, &mut placement).is_ok() {
                placement.rcNormalPosition
            } else {
                get_window_visual_rect(hwnd)
            }
        } else {
            get_window_visual_rect(hwnd)
        };

        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;

        if width < 30 || height < 30 {
            return BOOL(1);
        }

        ctx.list.push(WindowInfo {
            hwnd,
            rect: [rect.left, rect.top, rect.right, rect.bottom],
            is_occluded: false,
            is_minimized,
        });

        BOOL(1)
    }
}

pub fn is_ctrl_key_down(ascii_upper: u8) -> bool {
    unsafe {
        (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0
            && (GetAsyncKeyState(ascii_upper as i32) as u16 & 0x8000) != 0
    }
}

/// Return the primary monitor's logical dimensions `(width, height)` in DIPs.
pub fn get_primary_monitor_logical_size() -> (f32, f32) {
    unsafe {
        let px_w = GetSystemMetrics(SM_CXSCREEN).max(1) as f32;
        let px_h = GetSystemMetrics(SM_CYSCREEN).max(1) as f32;
        let dpi = GetDpiForSystem();
        let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
        (px_w / scale, px_h / scale)
    }
}

unsafe extern "system" fn enum_thread_titlebar_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    unsafe {
        let dark = BOOL::from(lparam.0 != 0);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const _ as _,
            size_of::<BOOL>() as u32,
        );
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
        BOOL(1)
    }
}

/// Update `DWMWA_USE_IMMERSIVE_DARK_MODE` on all top-level windows of the current thread.
pub fn set_thread_windows_titlebar_dark(dark: bool) {
    unsafe {
        let tid = GetCurrentThreadId();
        let _ = EnumThreadWindows(
            tid,
            Some(enum_thread_titlebar_proc),
            LPARAM(if dark { 1 } else { 0 }),
        );
    }
}

/// Attach to the parent console process so stdout/stderr work in `windows_subsystem = "windows"`.
pub fn attach_parent_console() {
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

/// Return the currently focused foreground window, if any.
pub fn get_foreground_window_hwnd() -> Option<HWND> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            None
        } else {
            Some(hwnd)
        }
    }
}

/// Return true when the window is minimized (iconic).
pub fn is_window_minimized(hwnd: HWND) -> bool {
    unsafe { IsIconic(hwnd).as_bool() }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct MonitorInfo {
    pub index: usize,
    pub name: String,
    pub rect: [i32; 4], // [left, top, right, bottom]
    pub width: i32,
    pub height: i32,
    pub is_primary: bool,
}

unsafe extern "system" fn enum_monitors_proc(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    unsafe {
        let list = &mut *(lparam.0 as *mut Vec<MonitorInfo>);
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;

        if GetMonitorInfoW(hmonitor, &mut mi as *mut MONITORINFOEXW as *mut MONITORINFO).as_bool() {
            let r = mi.monitorInfo.rcMonitor;
            let name_len = mi
                .szDevice
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(mi.szDevice.len());
            let name = String::from_utf16_lossy(&mi.szDevice[..name_len]);
            let is_primary = (mi.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0;
            let index = list.len();
            list.push(MonitorInfo {
                index,
                name,
                rect: [r.left, r.top, r.right, r.bottom],
                width: r.right - r.left,
                height: r.bottom - r.top,
                is_primary,
            });
        }
        BOOL(1)
    }
}

/// Enumerate all connected display monitors.
pub fn get_monitors() -> Vec<MonitorInfo> {
    let mut list: Vec<MonitorInfo> = Vec::new();
    unsafe {
        let lparam = &mut list as *mut Vec<MonitorInfo> as isize;
        let _ = EnumDisplayMonitors(None, None, Some(enum_monitors_proc), LPARAM(lparam));
    }
    list
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct WindowDetails {
    pub hwnd: isize,
    pub hwnd_hex: String,
    pub pid: u32,
    pub process_name: String,
    pub title: String,
    pub rect: [i32; 4],
    pub is_occluded: bool,
}

fn get_window_title(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let copied = GetWindowTextW(hwnd, &mut buf);
        if copied > 0 {
            String::from_utf16_lossy(&buf[..copied as usize])
        } else {
            String::new()
        }
    }
}

fn get_process_name(pid: u32) -> String {
    if pid == 0 {
        return String::new();
    }
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let mut buf = vec![0u16; 1024];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
        .is_ok();
        let _ = CloseHandle(handle);

        if ok && size > 0 {
            let full = String::from_utf16_lossy(&buf[..size as usize]);
            std::path::Path::new(&full)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or(full)
        } else {
            String::new()
        }
    }
}

/// Enumerate visible top-level windows with metadata (title, PID, process name, occlusion).
pub fn get_window_details_list() -> Vec<WindowDetails> {
    window_details_from(get_visible_windows(None))
}

/// Like [`get_window_details_list`], but also includes minimized windows.
pub fn get_window_details_list_including_minimized() -> Vec<WindowDetails> {
    window_details_from(get_windows(None, true))
}

fn window_details_from(windows: Vec<WindowInfo>) -> Vec<WindowDetails> {
    windows
        .into_iter()
        .map(|w| {
            let mut pid: u32 = 0;
            unsafe {
                let _ = GetWindowThreadProcessId(w.hwnd, Some(&mut pid));
            }
            let hwnd_val = w.hwnd.0 as isize;
            WindowDetails {
                hwnd: hwnd_val,
                hwnd_hex: format!("0x{:X}", hwnd_val as usize),
                pid,
                process_name: get_process_name(pid),
                title: get_window_title(w.hwnd),
                rect: w.rect,
                is_occluded: w.is_occluded,
            }
        })
        .collect()
}

/// Returns true when the current process is running with elevated (Administrator) privileges.
pub fn is_process_elevated() -> bool {
    use windows::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut _),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

/// Relaunch the current executable with Administrator privileges via UAC (`runas`).
///
/// Returns `true` if Windows accepted the launch request.
pub fn relaunch_as_admin() -> bool {
    use windows::Win32::UI::Shell::ShellExecuteW;

    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let args: String = std::env::args()
        .skip(1)
        .map(|a| {
            if a.contains(' ') {
                format!("\"{a}\"")
            } else {
                a
            }
        })
        .collect::<Vec<_>>()
        .join(" ");

    let wide_op: Vec<u16> = "runas\0".encode_utf16().collect();
    let wide_exe: Vec<u16> = exe
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let wide_args: Vec<u16> = args.encode_utf16().chain(std::iter::once(0)).collect();

    unsafe {
        let res = ShellExecuteW(
            None,
            PCWSTR(wide_op.as_ptr()),
            PCWSTR(wide_exe.as_ptr()),
            if args.is_empty() {
                PCWSTR::null()
            } else {
                PCWSTR(wide_args.as_ptr())
            },
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        (res.0 as isize) > 32
    }
}

/// Restore foreground focus to a previously active window if it still exists.
pub fn restore_foreground_window(hwnd: HWND) {
    unsafe {
        if hwnd.0.is_null() || !IsWindow(Some(hwnd)).as_bool() {
            return;
        }
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Return a short diagnostic description (`process.exe, pid=..., minimized=...`) for a window.
pub fn describe_window_for_log(hwnd: HWND) -> String {
    unsafe {
        let mut pid: u32 = 0;
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let proc_name = get_process_name(pid);
        let minimized = IsIconic(hwnd).as_bool();
        if proc_name.is_empty() {
            format!("hwnd=0x{:X}, pid={pid}, minimized={minimized}", hwnd.0 as usize)
        } else {
            format!(
                "{proc_name} (hwnd=0x{:X}, pid={pid}, minimized={minimized})",
                hwnd.0 as usize
            )
        }
    }
}
