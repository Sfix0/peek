#![cfg_attr(not(test), windows_subsystem = "windows")]

mod cli;
mod config;
mod grid;
mod i18n;
mod icon;
mod icons;
mod overlay;
mod settings;
mod tray;
mod win_util;

use config::Config;
use overlay::ScreenshotOverlay;
use std::env;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const HOTKEY_ID: i32 = 1001;
pub const WM_RELOAD_CONFIG: u32 = WM_APP + 2;
const WM_LL_HOTKEY: u32 = WM_APP + 3;

static HOOK_TARGET_VK: AtomicU32 = AtomicU32::new(0);
static HOOK_TARGET_MODS: AtomicU32 = AtomicU32::new(0);
static DAEMON_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static OVERLAY_ACTIVE: AtomicBool = AtomicBool::new(false);

fn update_hook_hotkey(config: &Config) {
    let mods = config.get_win_modifiers().0;
    let vk = config.get_win_vk();
    HOOK_TARGET_MODS.store(mods, Ordering::Relaxed);
    HOOK_TARGET_VK.store(vk, Ordering::Relaxed);
}

unsafe extern "system" fn ll_keyboard_proc(
    n_code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        if n_code == HC_ACTION as i32
            && (wparam.0 == WM_KEYDOWN as usize || wparam.0 == WM_SYSKEYDOWN as usize)
            && !OVERLAY_ACTIVE.load(Ordering::Relaxed)
        {
            let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            let target_vk = HOOK_TARGET_VK.load(Ordering::Relaxed);
            if target_vk != 0 && kb.vkCode == target_vk {
                let target_mods = HOOK_TARGET_MODS.load(Ordering::Relaxed);
                let ctrl_down = (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                let alt_down = (GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0;
                let shift_down = (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
                let win_down = (GetAsyncKeyState(VK_LWIN.0 as i32) as u16 & 0x8000) != 0
                    || (GetAsyncKeyState(VK_RWIN.0 as i32) as u16 & 0x8000) != 0;

                let want_ctrl = (target_mods & MOD_CONTROL.0) != 0;
                let want_alt = (target_mods & MOD_ALT.0) != 0;
                let want_shift = (target_mods & MOD_SHIFT.0) != 0;
                let want_win = (target_mods & MOD_WIN.0) != 0;

                if ctrl_down == want_ctrl
                    && alt_down == want_alt
                    && shift_down == want_shift
                    && win_down == want_win
                {
                    let tid = DAEMON_THREAD_ID.load(Ordering::Relaxed);
                    if tid != 0 {
                        let _ = PostThreadMessageW(tid, WM_LL_HOTKEY, WPARAM(0), LPARAM(0));
                    }
                }
            }
        }

        // Always pass the event through untouched so games and apps behave normally.
        CallNextHookEx(None, n_code, wparam, lparam)
    }
}

fn main() {
    win_util::enable_dpi_awareness();

    let args: Vec<String> = env::args().collect();

    if let Some(exit_code) = cli::try_run(&args) {
        if exit_code != 0 {
            std::process::exit(exit_code);
        }
        return;
    }

    // Check if launched in overlay mode
    if args.iter().any(|a| a == "--overlay" || a == "-o") {
        run_overlay_mode();
        return;
    }

    // Check if launched in settings mode
    if args.iter().any(|a| a == "--settings" || a == "-s") {
        settings::run_settings_window();
        return;
    }

    // Default: run daemon mode (background hotkey listener)
    run_daemon_mode();
}

/// Мінімальний спосіб показати помилку без консольного вікна.
fn show_error(message: &str) {
    let msg: Vec<u16> = message.encode_utf16().chain(std::iter::once(0)).collect();
    let title: Vec<u16> = "Peek"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    unsafe {
        MessageBoxW(
            None,
            PCWSTR(msg.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONERROR,
        );
    }
}

fn run_overlay_mode() {
    let config = Config::load();
    win_util::set_log_enabled(config.debug_log);
    win_util::debug_log("overlay: started");
    let t = i18n::tr_setting(&config.language);
    let prev_hwnd = win_util::get_foreground_window_hwnd();
    if let Some(h) = prev_hwnd {
        win_util::debug_log(&format!(
            "overlay: foreground before capture = {}",
            win_util::describe_window_for_log(h)
        ));
    }

    // 1. Capture desktop screenshot
    let (desktop_img, vx, vy, vw, vh) = match win_util::capture_desktop(config.capture_cursor) {
        Some(res) => res,
        None => {
            win_util::debug_log("overlay: capture_desktop returned None");
            show_error(t.err_capture_screen);
            return;
        }
    };

    // 2. Scan visible windows and calculate occlusion
    let windows = win_util::get_visible_windows(None);
    win_util::debug_log(&format!("overlay: opening window {vw}x{vh} at ({vx},{vy}), {} windows", windows.len()));

    // 3. Configure fullscreen borderless overlay
    let native_options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_decorations(false)
            .with_resizable(false)
            .with_always_on_top()
            .with_inner_size([vw as f32, vh as f32])
            .with_position([vx as f32, vy as f32])
            .with_active(true)
            .with_taskbar(false)
            .with_title("Peek Overlay"),
        glow_options: eframe::egui_glow::GlowConfiguration {
            vsync: false,
            ..Default::default()
        },
        ..Default::default()
    };

    let restore_focus = config.restore_focus;
    let app = ScreenshotOverlay::new(config, desktop_img, vx, vy, vw, vh, windows);

    let res = eframe::run_native(
        "Peek Overlay",
        native_options,
        Box::new(|cc| {
            icons::initialize(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    );
    win_util::debug_log(&format!("overlay: eframe exited: {res:?}"));
    if restore_focus {
        if let Some(h) = prev_hwnd {
            win_util::debug_log(&format!(
                "overlay: restoring focus to {}",
                win_util::describe_window_for_log(h)
            ));
            win_util::restore_foreground_window(h);
        }
    }
}

fn run_daemon_mode() {
    let mut config = Config::load();
    win_util::set_log_enabled(config.debug_log);

    // If the user enabled "Run as Administrator", elevate before claiming the single-instance mutex.
    if config.run_as_admin && !win_util::is_process_elevated() {
        win_util::debug_log("daemon: run_as_admin enabled, relaunching elevated");
        if win_util::relaunch_as_admin() {
            return;
        }
        win_util::debug_log("daemon: relaunch_as_admin declined or failed, continuing unelevated");
    }

    let mutex_handle = unsafe {
        let handle = CreateMutexW(None, false, w!("Local\\PeekScreenshotDaemonMutex"));
        if let Ok(h) = handle {
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(h);
                settings::run_already_running_dialog();
                return;
            }
            Some(h)
        } else {
            None
        }
    };

    win_util::debug_log(&format!(
        "daemon: started with hotkey {}, elevated={}",
        config.display_hotkey(),
        win_util::is_process_elevated()
    ));

    // No console window: the only UI is the tray icon.
    let mut tray = tray::Tray::new(&format!("Peek — {}", config.display_hotkey()));

    unsafe {
        let registered = RegisterHotKey(
            None,
            HOTKEY_ID,
            config.get_win_modifiers(),
            config.get_win_vk(),
        );
        if registered.is_err() {
            let t = i18n::tr_setting(&config.language);
            show_error(&t.err_register_hotkey_fmt.replace("{hotkey}", &config.display_hotkey()));
            return;
        }

        let current_exe = env::current_exe().unwrap_or_else(|_| PathBuf::from("peek.exe"));

        // Install a passive low-level keyboard hook as a backup for games
        // that capture keyboard input via DirectInput and suppress WM_HOTKEY.
        DAEMON_THREAD_ID.store(GetCurrentThreadId(), Ordering::Relaxed);
        update_hook_hotkey(&config);
        let ll_hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(ll_keyboard_proc), None, 0);
        match &ll_hook {
            Ok(_) => win_util::debug_log("daemon: WH_KEYBOARD_LL hook installed"),
            Err(e) => win_util::debug_log(&format!("daemon: WH_KEYBOARD_LL hook failed: {e:?}")),
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let is_hotkey_trigger =
                (msg.message == WM_HOTKEY && msg.wParam.0 == HOTKEY_ID as usize)
                    || msg.message == WM_LL_HOTKEY;

            if is_hotkey_trigger {
                let source = if msg.message == WM_LL_HOTKEY {
                    "WH_KEYBOARD_LL"
                } else {
                    "WM_HOTKEY"
                };
                win_util::debug_log(&format!("daemon: {source} received, spawning --overlay"));
                OVERLAY_ACTIVE.store(true, Ordering::Relaxed);

                // Spawn overlay process and wait for it, so a second hotkey press
                // cannot open a second overlay on top of the first one.
                let status = Command::new(&current_exe).arg("--overlay").status();
                win_util::debug_log(&format!("daemon: --overlay exited with {status:?}"));

                // Drain any hotkey messages queued while the overlay was open
                // (e.g. repeated hotkey presses or tray clicks).
                let mut stale = MSG::default();
                while PeekMessageW(&mut stale, None, WM_HOTKEY, WM_HOTKEY, PM_REMOVE).as_bool() {}
                while PeekMessageW(&mut stale, None, WM_LL_HOTKEY, WM_LL_HOTKEY, PM_REMOVE).as_bool() {}
                OVERLAY_ACTIVE.store(false, Ordering::Relaxed);

                if let Err(e) = status {
                    let t = i18n::tr_setting(&config.language);
                    show_error(&t.err_spawn_overlay_fmt.replace("{err}", &e.to_string()));
                }
            } else if msg.message == WM_RELOAD_CONFIG {
                let _ = UnregisterHotKey(None, HOTKEY_ID);
                config = Config::load();
                win_util::set_log_enabled(config.debug_log);
                win_util::debug_log(&format!(
                    "daemon: config reloaded (hotkey={}, debug_log={}, run_as_admin={}, restore_focus={})",
                    config.display_hotkey(),
                    config.debug_log,
                    config.run_as_admin,
                    config.restore_focus
                ));
                update_hook_hotkey(&config);
                if RegisterHotKey(
                    None,
                    HOTKEY_ID,
                    config.get_win_modifiers(),
                    config.get_win_vk(),
                )
                .is_err()
                {
                    let t = i18n::tr_setting(&config.language);
                    show_error(
                        &t.err_reregister_hotkey_fmt
                            .replace("{hotkey}", &config.display_hotkey()),
                    );
                } else if let Some(t) = &mut tray {
                    t.update_tooltip(&format!("Peek — {}", config.display_hotkey()));
                }
            }

            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if let Ok(hook) = ll_hook {
            let _ = UnhookWindowsHookEx(hook);
        }
        let _ = UnregisterHotKey(None, HOTKEY_ID);
        if let Some(h) = mutex_handle {
            let _ = CloseHandle(h);
        }
    }
}
