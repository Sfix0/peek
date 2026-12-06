#![cfg_attr(not(test), windows_subsystem = "windows")]

mod cli;
mod config;
mod grid;
mod i18n;
mod icon;
mod overlay;
mod settings;
mod tray;
mod win_util;

use config::Config;
use overlay::ScreenshotOverlay;
use std::env;
use std::path::PathBuf;
use std::process::Command;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const HOTKEY_ID: i32 = 1001;
pub const WM_RELOAD_CONFIG: u32 = WM_APP + 2;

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
    let t = i18n::tr_setting(&config.language);

    // 1. Capture desktop screenshot
    let (desktop_img, vx, vy, vw, vh) = match win_util::capture_desktop(config.capture_cursor) {
        Some(res) => res,
        None => {
            show_error(t.err_capture_screen);
            return;
        }
    };

    // 2. Scan visible windows and calculate occlusion
    let windows = win_util::get_visible_windows(None);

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

    let app = ScreenshotOverlay::new(config, desktop_img, vx, vy, vw, vh, windows);

    let _ = eframe::run_native(
        "Peek Overlay",
        native_options,
        Box::new(|cc| {
            egui_material_icons::initialize(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    );
}

fn run_daemon_mode() {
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

    let mut config = Config::load();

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

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_HOTKEY && msg.wParam.0 == HOTKEY_ID as usize {
                // Spawn overlay process and wait for it, so a second hotkey press
                // cannot open a second overlay on top of the first one.
                let status = Command::new(&current_exe).arg("--overlay").status();

                if let Err(e) = status {
                    let t = i18n::tr_setting(&config.language);
                    show_error(&t.err_spawn_overlay_fmt.replace("{err}", &e.to_string()));
                }
            } else if msg.message == WM_RELOAD_CONFIG {
                let _ = UnregisterHotKey(None, HOTKEY_ID);
                config = Config::load();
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

        let _ = UnregisterHotKey(None, HOTKEY_ID);
        if let Some(h) = mutex_handle {
            let _ = CloseHandle(h);
        }
    }
}
