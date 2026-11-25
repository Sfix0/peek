use std::mem::size_of;
use windows::core::{BOOL, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, SetFocus, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::*;

#[link(name = "user32")]
unsafe extern "system" {
    fn SetProcessDpiAwarenessContext(value: isize) -> BOOL;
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

/// Build a readable local-time filename such as `peek_2026-11-25_17-55-03.png`.
pub fn format_timestamp_filename(prefix: &str, ext: &str) -> String {
    let clean_prefix: String = prefix
        .trim()
        .chars()
        .filter(|c| !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect();
    let p = if clean_prefix.is_empty() {
        "peek"
    } else {
        clean_prefix.as_str()
    };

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

#[derive(Debug, Clone)]
pub struct WindowInfo {
    pub hwnd: HWND,
    pub rect: [i32; 4], // [left, top, right, bottom]
    pub is_occluded: bool,
}

impl WindowInfo {
    pub fn contains_point(&self, x: i32, y: i32) -> bool {
        x >= self.rect[0] && x < self.rect[2] && y >= self.rect[1] && y < self.rect[3]
    }
}

/// Enumerate visible top-level windows in Z-order and calculate occlusion.
pub fn get_visible_windows(our_hwnd: Option<HWND>) -> Vec<WindowInfo> {
    let mut windows_list: Vec<WindowInfo> = Vec::new();

    unsafe {
        let lparam = &mut windows_list as *mut Vec<WindowInfo> as isize;
        let _ = EnumWindows(Some(enum_windows_proc), LPARAM(lparam));
    }

    if let Some(own) = our_hwnd {
        windows_list.retain(|w| w.hwnd != own);
    }

    for i in 0..windows_list.len() {
        let (rect_i_left, rect_i_top, rect_i_right, rect_i_bottom) = (
            windows_list[i].rect[0],
            windows_list[i].rect[1],
            windows_list[i].rect[2],
            windows_list[i].rect[3],
        );

        let mut occluded = false;
        for j in 0..i {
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

unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }

        if IsIconic(hwnd).as_bool() {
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

        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;

        if width < 30 || height < 30 {
            return BOOL(1);
        }

        let list = &mut *(lparam.0 as *mut Vec<WindowInfo>);
        list.push(WindowInfo {
            hwnd,
            rect: [rect.left, rect.top, rect.right, rect.bottom],
            is_occluded: false,
        });

        BOOL(1)
    }
}
