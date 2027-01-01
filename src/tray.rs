//! Мінімальний System Tray (замість консольного вікна).
//!
//! Лівий клік по іконці — знімок, правий — контекстне меню (знімок / вихід).

use std::mem::size_of;
use std::process::{Child, Command};
use std::sync::Mutex;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

static SETTINGS_CHILD: Mutex<Option<Child>> = Mutex::new(None);

const WM_TRAYICON: u32 = WM_APP + 1;
const TRAY_ID: u32 = 1;
pub const CMD_CAPTURE: usize = 1;
pub const CMD_SETTINGS: usize = 2;
const CMD_EXIT: usize = 3;

/// Route a command through the running daemon's tray window so the daemon
/// owns and tracks the spawned child process (e.g. Settings or Overlay).
pub fn post_tray_command(cmd: usize) -> bool {
    unsafe {
        let Ok(hwnd) = FindWindowW(w!("PeekTrayWindow"), PCWSTR::null()) else {
            return false;
        };
        if hwnd.is_invalid() {
            return false;
        }
        PostMessageW(Some(hwnd), WM_COMMAND, WPARAM(cmd), LPARAM(0)).is_ok()
    }
}

pub struct Tray {
    hwnd: HWND,
    nid: NOTIFYICONDATAW,
    custom_icon: Option<HICON>,
}

impl Tray {
    /// Створює приховане вікно-приймач повідомлень і додає іконку в трей.
    pub fn new(tooltip: &str) -> Option<Self> {
        unsafe {
            let instance = GetModuleHandleW(None).ok()?;
            let class_name = w!("PeekTrayWindow");

            let wc = WNDCLASSW {
                lpfnWndProc: Some(tray_wndproc),
                hInstance: instance.into(),
                lpszClassName: class_name,
                ..Default::default()
            };
            // ERROR_CLASS_ALREADY_EXISTS не є проблемою
            let _ = RegisterClassW(&wc);

            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class_name,
                w!("Peek"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance.into()),
                None,
            )
            .ok()?;

            let custom_icon = crate::icon::create_hicon(32);
            let icon = custom_icon.or_else(|| LoadIconW(None, IDI_APPLICATION).ok());

            let mut nid = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: TRAY_ID,
                uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
                uCallbackMessage: WM_TRAYICON,
                hIcon: icon.unwrap_or_default(),
                ..Default::default()
            };
            copy_wide(&mut nid.szTip, tooltip);

            if !Shell_NotifyIconW(NIM_ADD, &nid).as_bool() {
                if let Some(h) = custom_icon {
                    let _ = DestroyIcon(h);
                }
                let _ = DestroyWindow(hwnd);
                return None;
            }

            Some(Self {
                hwnd,
                nid,
                custom_icon,
            })
        }
    }

    pub fn update_tooltip(&mut self, tooltip: &str) {
        copy_wide(&mut self.nid.szTip, tooltip);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &self.nid);
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        close_settings();
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.nid);
            if let Some(h) = self.custom_icon {
                let _ = DestroyIcon(h);
            }
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn copy_wide(dst: &mut [u16], src: &str) {
    let mut len = 0;
    for (i, ch) in src.encode_utf16().take(dst.len().saturating_sub(1)).enumerate() {
        dst[i] = ch;
        len = i + 1;
    }
    dst[len] = 0;
}

unsafe extern "system" fn tray_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_TRAYICON => {
                match lparam.0 as u32 {
                    // Лівий клік — одразу знімок
                    WM_LBUTTONUP => post_capture(hwnd),
                    // Правий — меню
                    WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(hwnd),
                    _ => {}
                }
                LRESULT(0)
            }
            WM_COMMAND => {
                match wparam.0 & 0xffff {
                    CMD_CAPTURE => post_capture(hwnd),
                    CMD_SETTINGS => open_settings(),
                    CMD_EXIT => {
                        close_settings();
                        PostQuitMessage(0);
                    }
                    _ => {}
                }
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

fn open_settings() {
    let mut guard = match SETTINGS_CHILD.lock() {
        Ok(g) => g,
        Err(e) => e.into_inner(),
    };
    if let Some(child) = guard.as_mut() {
        if let Ok(None) = child.try_wait() {
            // Settings window is already open; avoid spawning a duplicate.
            return;
        }
        *guard = None;
    }

    let current_exe = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("peek.exe"));
    if let Ok(child) = Command::new(&current_exe).arg("--settings").spawn() {
        *guard = Some(child);
    }
}

fn close_settings() {
    let mut guard = match SETTINGS_CHILD.lock() {
        Ok(g) => g,
        Err(e) => e.into_inner(),
    };
    if let Some(mut child) = guard.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Використовуємо той самий шлях, що й гаряча клавіша.
unsafe fn post_capture(hwnd: HWND) {
    unsafe {
        let _ = PostMessageW(
            Some(hwnd),
            WM_HOTKEY,
            WPARAM(crate::HOTKEY_ID as usize),
            LPARAM(0),
        );
    }
}

unsafe fn show_menu(hwnd: HWND) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };

        let cfg = crate::config::Config::load();
        let t = crate::i18n::tr_setting(&cfg.language);
        let hotkey = cfg.display_hotkey();
        let capture_label: Vec<u16> = format!("{}\t{hotkey}", t.tray_capture)
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let settings_label: Vec<u16> = t
            .tray_settings
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let exit_label: Vec<u16> = t
            .tray_exit
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();

        let _ = AppendMenuW(menu, MF_STRING, CMD_CAPTURE, PCWSTR(capture_label.as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, CMD_SETTINGS, PCWSTR(settings_label.as_ptr()));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, CMD_EXIT, PCWSTR(exit_label.as_ptr()));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);

        // Обов'язково перед TrackPopupMenu, інакше меню не закриється по кліку поза ним
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_NONOTIFY,
            pt.x,
            pt.y,
            Some(0),
            hwnd,
            None,
        );
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
    }
}
