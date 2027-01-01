mod dialogs;
mod tabs;
mod widgets;

pub use dialogs::run_already_running_dialog;

use crate::config::Config;
use crate::i18n;
use crate::icons::{
    ICON_BOOK_OPEN, ICON_CHECK, ICON_FILE_TEXT, ICON_FOLDER, ICON_INFO, ICON_KEYBOARD,
    ICON_SCISSORS, ICON_SETTINGS, ICON_SQUARE,
};
use crate::win_util::{is_autostart_enabled, is_windows_dark_theme, set_autostart};
use eframe::egui::{
    self, Align, Color32, FontData, FontDefinitions, FontFamily, Frame, Layout, Margin, RichText,
    Stroke, Vec2,
};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};
use widgets::{action_button, sidebar_nav_item, ButtonKind, ThemePalette};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW};

#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    General,
    Capture,
    Window,
    Hotkeys,
    Saving,
    Logs,
    Guide,
    About,
}

pub struct SettingsApp {
    config: Config,
    active_tab: SettingsTab,
    save_dir_text: String,
    image_format: String,
    jpeg_quality: u8,
    filename_prefix: String,
    filename_format: String,
    hotkey_mode: String,
    hotkey_key: String,
    listening_for_key: bool,
    key_was_down: [bool; 256],
    mod_alt: bool,
    mod_ctrl: bool,
    mod_shift: bool,
    mod_win: bool,
    capture_cursor: bool,
    restore_focus: bool,
    auto_copy: bool,
    run_as_admin: bool,
    debug_log: bool,
    window_inset_mode: String,
    window_inset_px: u8,
    window_corner_mode: String,
    window_corner_radius: u8,
    window_corner_fill: String,
    apply_corners_on_copy: bool,
    crop_titlebar: bool,
    autostart: bool,
    saved_autostart: bool,
    theme: String,
    language: String,
    applied_theme: Option<egui::Theme>,
    applied_title: &'static str,
    system_dark: bool,
    last_theme_check: Instant,
    saved_notice: bool,
    icon_texture: Option<egui::TextureHandle>,
    log_content: String,
    log_size_bytes: u64,
    log_loaded: bool,
    log_copied_at: Option<Instant>,
}

impl SettingsApp {
    fn new() -> Self {
        Self::from_config(Config::load())
    }

    fn from_config(config: Config) -> Self {
        let mut mod_alt = false;
        let mut mod_ctrl = false;
        let mut mod_shift = false;
        let mut mod_win = false;
        for m in &config.hotkey_modifiers {
            match m.to_ascii_lowercase().as_str() {
                "alt" => mod_alt = true,
                "ctrl" | "control" => mod_ctrl = true,
                "shift" => mod_shift = true,
                "win" | "windows" | "super" => mod_win = true,
                _ => {}
            }
        }

        let hotkey_mode = if config.hotkey_mode.eq_ignore_ascii_case("single")
            || (!config.hotkey_mode.eq_ignore_ascii_case("combo")
                && config.hotkey_modifiers.is_empty())
        {
            "single".to_string()
        } else {
            "combo".to_string()
        };

        let language = {
            let code = config.language.trim().to_ascii_lowercase();
            if code.is_empty() || code == i18n::AUTO_LANG || code == "auto" {
                i18n::AUTO_LANG.to_string()
            } else if i18n::available_languages()
                .iter()
                .any(|(c, _)| c == &code)
            {
                code
            } else {
                i18n::AUTO_LANG.to_string()
            }
        };
        let initial_title = i18n::tr_setting(&language).set_window_title;
        let autostart = is_autostart_enabled();

        Self {
            active_tab: SettingsTab::General,
            icon_texture: None,
            save_dir_text: config.save_directory.clone(),
            image_format: if config.image_format.eq_ignore_ascii_case("jpg")
                || config.image_format.eq_ignore_ascii_case("jpeg")
            {
                "jpg".to_string()
            } else {
                "png".to_string()
            },
            jpeg_quality: config.jpeg_quality.clamp(10, 100),
            filename_prefix: config.filename_prefix.clone(),
            filename_format: if config.filename_format.eq_ignore_ascii_case("counter") {
                "counter".to_string()
            } else {
                "timestamp".to_string()
            },
            hotkey_mode,
            hotkey_key: config.hotkey_key.clone(),
            listening_for_key: false,
            key_was_down: [false; 256],
            mod_alt,
            mod_ctrl,
            mod_shift,
            mod_win,
            capture_cursor: config.capture_cursor,
            restore_focus: config.restore_focus,
            auto_copy: config.auto_copy_on_double_click,
            run_as_admin: config.run_as_admin,
            debug_log: config.debug_log,
            window_inset_mode: if config.window_inset_mode.eq_ignore_ascii_case("manual") {
                "manual".to_string()
            } else {
                "auto".to_string()
            },
            window_inset_px: config.window_inset_px.clamp(0, 20),
            window_corner_mode: match config.window_corner_mode.to_ascii_lowercase().as_str() {
                "none" | "off" => "none".to_string(),
                "custom" => "custom".to_string(),
                _ => "auto".to_string(),
            },
            window_corner_radius: config.window_corner_radius.clamp(0, 32),
            window_corner_fill: if config.window_corner_fill.eq_ignore_ascii_case("auto_color")
                || config.window_corner_fill.eq_ignore_ascii_case("color")
            {
                "auto_color".to_string()
            } else {
                "transparent".to_string()
            },
            apply_corners_on_copy: config.apply_corners_on_copy,
            crop_titlebar: config.crop_titlebar,
            autostart,
            saved_autostart: autostart,
            theme: match config.theme.as_str() {
                "light" | "system" | "dark" => config.theme.clone(),
                _ => "dark".to_string(),
            },
            language,
            applied_theme: None,
            applied_title: initial_title,
            system_dark: is_windows_dark_theme(),
            last_theme_check: Instant::now(),
            config,
            saved_notice: false,
            log_content: String::new(),
            log_size_bytes: 0,
            log_loaded: false,
            log_copied_at: None,
        }
    }

    pub(super) fn refresh_log_view(&mut self) {
        let (text, total) = crate::win_util::read_log_tail(256 * 1024);
        self.log_content = text;
        self.log_size_bytes = total;
        self.log_loaded = true;
    }

    fn save_to_config(&mut self) {
        let mut mods = Vec::new();
        if self.mod_alt {
            mods.push("alt".to_string());
        }
        if self.mod_ctrl {
            mods.push("ctrl".to_string());
        }
        if self.mod_shift {
            mods.push("shift".to_string());
        }
        if self.mod_win {
            mods.push("win".to_string());
        }

        self.config.hotkey_mode = self.hotkey_mode.clone();
        self.config.hotkey_modifiers = if self.hotkey_mode == "single" {
            Vec::new()
        } else {
            mods
        };
        let trimmed_key = self.hotkey_key.trim();
        self.config.hotkey_key = if trimmed_key.is_empty() {
            self.hotkey_key = "F1".to_string();
            "F1".to_string()
        } else if trimmed_key.to_ascii_uppercase().starts_with("VK_0X") {
            trimmed_key.to_ascii_uppercase()
        } else {
            trimmed_key.to_string()
        };
        self.config.save_directory = self.save_dir_text.trim().to_string();
        self.config.image_format = self.image_format.clone();
        self.config.jpeg_quality = self.jpeg_quality.clamp(10, 100);
        let prefix = self.filename_prefix.trim();
        self.config.filename_prefix = if prefix.is_empty() {
            "peek".to_string()
        } else {
            prefix.to_string()
        };
        self.config.filename_format = self.filename_format.clone();
        self.config.capture_cursor = self.capture_cursor;
        self.config.restore_focus = self.restore_focus;
        self.config.auto_copy_on_double_click = self.auto_copy;
        self.config.run_as_admin = self.run_as_admin;
        self.config.debug_log = self.debug_log;
        self.config.window_inset_mode = self.window_inset_mode.clone();
        self.config.window_inset_px = self.window_inset_px.clamp(0, 20);
        self.config.window_corner_mode = self.window_corner_mode.clone();
        self.config.window_corner_radius = self.window_corner_radius.clamp(0, 32);
        self.config.window_corner_fill = self.window_corner_fill.clone();
        self.config.apply_corners_on_copy = self.apply_corners_on_copy;
        self.config.crop_titlebar = self.crop_titlebar;
        crate::win_util::set_log_enabled(self.debug_log);
        self.config.theme = self.theme.clone();
        self.config.language = self.language.clone();

        let _ = self.config.save();
        let _ = set_autostart(self.autostart);
        self.saved_autostart = self.autostart;
        unsafe {
            if let Ok(hwnd) = FindWindowW(windows::core::w!("PeekTrayWindow"), PCWSTR::null()) {
                if !hwnd.is_invalid() {
                    let _ = PostMessageW(
                        Some(hwnd),
                        crate::WM_RELOAD_CONFIG,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }
        }
        self.saved_notice = true;
    }

    fn has_unsaved_changes(&self) -> bool {
        let mut mods = Vec::new();
        if self.hotkey_mode != "single" {
            if self.mod_alt {
                mods.push("alt".to_string());
            }
            if self.mod_ctrl {
                mods.push("ctrl".to_string());
            }
            if self.mod_shift {
                mods.push("shift".to_string());
            }
            if self.mod_win {
                mods.push("win".to_string());
            }
        }
        let cfg_mods: Vec<String> = self
            .config
            .hotkey_modifiers
            .iter()
            .map(|m| m.to_ascii_lowercase())
            .collect();
        let cfg_mode = if self.config.hotkey_mode.eq_ignore_ascii_case("single")
            || (!self.config.hotkey_mode.eq_ignore_ascii_case("combo")
                && self.config.hotkey_modifiers.is_empty())
        {
            "single"
        } else {
            "combo"
        };
        let trimmed_key = self.hotkey_key.trim();
        let normalized_key = if trimmed_key.is_empty() {
            "F1".to_string()
        } else if trimmed_key.to_ascii_uppercase().starts_with("VK_0X") {
            trimmed_key.to_ascii_uppercase()
        } else {
            trimmed_key.to_string()
        };
        let cfg_fmt = if self.config.image_format.eq_ignore_ascii_case("jpg")
            || self.config.image_format.eq_ignore_ascii_case("jpeg")
        {
            "jpg"
        } else {
            "png"
        };
        let cfg_fn_fmt = if self.config.filename_format.eq_ignore_ascii_case("counter") {
            "counter"
        } else {
            "timestamp"
        };
        let trimmed_prefix = self.filename_prefix.trim();
        let normalized_prefix = if trimmed_prefix.is_empty() {
            "peek"
        } else {
            trimmed_prefix
        };
        let cfg_lang = {
            let c = self.config.language.trim().to_ascii_lowercase();
            if c.is_empty() || c == "auto" {
                i18n::AUTO_LANG.to_string()
            } else {
                c
            }
        };

        self.save_dir_text.trim() != self.config.save_directory.trim()
            || self.image_format != cfg_fmt
            || self.jpeg_quality.clamp(10, 100) != self.config.jpeg_quality.clamp(10, 100)
            || normalized_prefix != self.config.filename_prefix.trim()
            || self.filename_format != cfg_fn_fmt
            || self.hotkey_mode != cfg_mode
            || mods != cfg_mods
            || !normalized_key.eq_ignore_ascii_case(&self.config.hotkey_key)
            || self.capture_cursor != self.config.capture_cursor
            || self.restore_focus != self.config.restore_focus
            || self.auto_copy != self.config.auto_copy_on_double_click
            || self.run_as_admin != self.config.run_as_admin
            || self.debug_log != self.config.debug_log
            || self.window_inset_mode != self.config.window_inset_mode
            || self.window_inset_px.clamp(0, 20) != self.config.window_inset_px.clamp(0, 20)
            || self.window_corner_mode != self.config.window_corner_mode
            || self.window_corner_radius.clamp(0, 32)
                != self.config.window_corner_radius.clamp(0, 32)
            || self.window_corner_fill != self.config.window_corner_fill
            || self.apply_corners_on_copy != self.config.apply_corners_on_copy
            || self.crop_titlebar != self.config.crop_titlebar
            || self.autostart != self.saved_autostart
            || self.theme != self.config.theme
            || self.language != cfg_lang
    }

    fn reset_to_defaults(&mut self) {
        let tab = self.active_tab;
        *self = Self::from_config(Config::default());
        self.active_tab = tab;
        self.saved_notice = false;
    }

    fn trigger_screenshot(&self, ctx: &egui::Context) {
        let current_exe =
            std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("peek.exe"));
        let _ = Command::new(&current_exe).arg("--overlay").spawn();
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn preview_hotkey(&self) -> String {
        let key = if self.hotkey_key.trim().is_empty() {
            "F1"
        } else {
            self.hotkey_key.trim()
        };
        if self.hotkey_mode == "single" {
            return key.to_uppercase();
        }
        let mut parts = Vec::new();
        if self.mod_win {
            parts.push("Win");
        }
        if self.mod_shift {
            parts.push("Shift");
        }
        if self.mod_ctrl {
            parts.push("Ctrl");
        }
        if self.mod_alt {
            parts.push("Alt");
        }
        let upper = key.to_uppercase();
        parts.push(&upper);
        parts.join(" + ")
    }
}

pub(super) fn apply_window_style(
    ctx: &egui::Context,
    theme: &str,
    system_dark: bool,
    applied_theme: &mut Option<egui::Theme>,
    p: &ThemePalette,
) {
    let is_dark = match theme {
        "light" => false,
        "system" => system_dark,
        _ => true,
    };
    let target_theme = if is_dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };

    if *applied_theme != Some(target_theme) {
        let mut style = (*ctx.style_of(target_theme)).clone();
        style.visuals.panel_fill = p.bg_content;
        style.visuals.window_fill = p.bg_content;
        style.visuals.override_text_color = Some(p.text_primary);
        style.interaction.selectable_labels = false;
        style.spacing.scroll = egui::style::ScrollStyle {
            floating: true,
            bar_width: 6.0,
            handle_min_length: 24.0,
            bar_inner_margin: 4.0,
            bar_outer_margin: 4.0,
            floating_width: 5.0,
            floating_allocated_width: 0.0,
            foreground_color: false,
            ..egui::style::ScrollStyle::floating()
        };
        let thumb_col = if is_dark {
            Color32::from_white_alpha(65)
        } else {
            Color32::from_black_alpha(65)
        };
        style.visuals.widgets.inactive.bg_fill = thumb_col;
        style.visuals.widgets.hovered.bg_fill = p.accent;
        style.visuals.widgets.active.bg_fill = p.accent;
        ctx.set_style_of(target_theme, style);
        ctx.set_theme(target_theme);
        crate::win_util::set_thread_windows_titlebar_dark(is_dark);
        *applied_theme = Some(target_theme);
    }
}

impl eframe::App for SettingsApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let t = i18n::tr_setting(&self.language);
        if self.applied_title != t.set_window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(t.set_window_title.to_string()));
            self.applied_title = t.set_window_title;
        }
        if self.theme == "system" && self.last_theme_check.elapsed() >= Duration::from_secs(2) {
            self.system_dark = is_windows_dark_theme();
            self.last_theme_check = Instant::now();
        }
        let p = ThemePalette::for_theme(&self.theme, self.system_dark);

        // Apply style only when theme changes so window dragging stays responsive.
        apply_window_style(&ctx, &self.theme, self.system_dark, &mut self.applied_theme, &p);

        // Left sidebar
        egui::Panel::left("settings_sidebar")
            .exact_size(185.0)
            .resizable(false)
            .frame(
                Frame::NONE
                    .fill(p.bg_sidebar)
                    .stroke(Stroke::new(1.0, p.border))
                    .inner_margin(Margin::symmetric(12, 16)),
            )
            .show(ui, |ui| {
                let nav_items = [
                    (SettingsTab::General, ICON_SETTINGS, t.set_nav_general),
                    (SettingsTab::Capture, ICON_SCISSORS, t.set_nav_capture),
                    (SettingsTab::Window, ICON_SQUARE, t.set_nav_window),
                    (SettingsTab::Hotkeys, ICON_KEYBOARD, t.set_nav_hotkeys),
                    (SettingsTab::Saving, ICON_FOLDER, t.set_nav_saving),
                    (SettingsTab::Logs, ICON_FILE_TEXT, t.set_nav_logs),
                    (SettingsTab::Guide, ICON_BOOK_OPEN, t.set_nav_guide),
                    (SettingsTab::About, ICON_INFO, t.set_nav_about),
                ];

                ui.spacing_mut().item_spacing.y = 6.0;
                for (tab, icon, label) in nav_items {
                    if sidebar_nav_item(ui, icon, label, self.active_tab == tab, &p) {
                        self.active_tab = tab;
                        self.listening_for_key = false;
                        if tab == SettingsTab::Logs {
                            self.refresh_log_view();
                        }
                    }
                }

                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    ui.label(
                        RichText::new(format!("{} {}", t.set_version_prefix, env!("CARGO_PKG_VERSION")))
                            .size(11.5)
                            .color(p.text_secondary),
                    );
                });
            });

        // Bottom action bar
        egui::Panel::bottom("settings_bottom_bar")
            .exact_size(58.0)
            .resizable(false)
            .frame(
                Frame::NONE
                    .fill(p.bg_content)
                    .inner_margin(Margin::symmetric(24, 10)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    if action_button(ui, t.set_reset, ButtonKind::Ghost, Vec2::new(76.0, 32.0), &p)
                        .clicked()
                    {
                        self.reset_to_defaults();
                    }

                    if self.saved_notice {
                        ui.add_space(10.0);
                        let green = Color32::from_rgb(74, 222, 128);
                        let saved_text = t
                            .set_saved
                            .trim_start_matches(|c: char| c == '✓' || c.is_whitespace());
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            ui.label(ICON_CHECK.rich_text(14.0).color(green));
                            ui.label(RichText::new(saved_text).size(12.5).color(green));
                        });
                    }

                    let has_changes = self.has_unsaved_changes();
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;

                        ui.add_enabled_ui(has_changes, |ui| {
                            if action_button(
                                ui,
                                t.set_apply,
                                ButtonKind::Primary,
                                Vec2::new(112.0, 34.0),
                                &p,
                            )
                            .clicked()
                            {
                                self.save_to_config();
                            }
                        });

                        if action_button(
                            ui,
                            t.set_cancel,
                            ButtonKind::Secondary,
                            Vec2::new(96.0, 34.0),
                            &p,
                        )
                        .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                });
            });

        // Main content area
        egui::CentralPanel::default()
            .frame(
                Frame::NONE
                    .fill(p.bg_content)
                    .inner_margin(Margin {
                        left: 24,
                        right: 10,
                        top: 20,
                        bottom: 20,
                    }),
            )
            .show(ui, |ui| {
                if self.active_tab == SettingsTab::Window {
                    Frame::NONE
                        .inner_margin(Margin {
                            left: 0,
                            right: 14,
                            top: 0,
                            bottom: 8,
                        })
                        .show(ui, |ui| {
                            self.render_window_header_and_preview(ui, &t, &p);
                        });
                    egui::ScrollArea::vertical()
                        .id_salt("window_tab_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            Frame::NONE
                                .inner_margin(Margin {
                                    left: 0,
                                    right: 14,
                                    top: 4,
                                    bottom: 0,
                                })
                                .show(ui, |ui| {
                                    self.render_window_controls(ui, &t, &p);
                                });
                        });
                } else {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            Frame::NONE
                                .inner_margin(Margin {
                                    left: 0,
                                    right: 14,
                                    top: 0,
                                    bottom: 0,
                                })
                                .show(ui, |ui| match self.active_tab {
                                    SettingsTab::General => {
                                        self.render_general_tab(ui, &ctx, &t, &p)
                                    }
                                    SettingsTab::Capture => self.render_capture_tab(ui, &t, &p),
                                    SettingsTab::Window => {}
                                    SettingsTab::Hotkeys => {
                                        self.render_hotkeys_tab(ui, &ctx, &t, &p)
                                    }
                                    SettingsTab::Saving => self.render_saving_tab(ui, &t, &p),
                                    SettingsTab::Logs => self.render_logs_tab(ui, &t, &p),
                                    SettingsTab::Guide => self.render_guide_tab(ui, &t, &p),
                                    SettingsTab::About => self.render_about_tab(ui, &ctx, &t, &p),
                                });
                        });
                }
            });
    }
}

/// Load Windows native Segoe UI font so Cyrillic and Latin text render crisply.
pub(super) fn setup_fonts(ctx: &egui::Context) {
    if let Ok(bytes) = std::fs::read("C:\\Windows\\Fonts\\segoeui.ttf") {
        let mut fonts = FontDefinitions::default();
        fonts
            .font_data
            .insert("segoe_ui".to_string(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "segoe_ui".to_string());
        ctx.set_fonts(fonts);
    }
}

/// Disable vsync so dragging the settings window stays responsive.
///
/// Windows sends a `Moved` event for every mouse move while the native title bar
/// is being dragged, and eframe repaints on each of them. With vsync enabled,
/// every swap blocks until the next vblank, stalling the winit event loop and
/// making the window lag behind the cursor in visible steps.
pub fn run_settings_window() {
    let app = SettingsApp::new();
    let title = i18n::tr_setting(&app.language).set_window_title;

    let icon_rgba = crate::icon::generate_icon_rgba(64);
    let icon_data = egui::IconData {
        rgba: icon_rgba,
        width: 64,
        height: 64,
    };

    let (mon_w, mon_h) = crate::win_util::get_primary_monitor_logical_size();
    let ui_scale = (mon_w / 1920.0).min(mon_h / 1080.0).clamp(1.0, 1.5);

    let native_options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([700.0 * ui_scale, 480.0 * ui_scale])
            .with_minimize_button(false)
            .with_maximize_button(false)
            .with_resizable(false)
            .with_icon(Arc::new(icon_data))
            .with_title(title),
        glow_options: eframe::egui_glow::GlowConfiguration {
            vsync: false,
            ..Default::default()
        },
        ..Default::default()
    };

    let _ = eframe::run_native(
        title,
        native_options,
        Box::new(move |cc| {
            setup_fonts(&cc.egui_ctx);
            crate::icons::initialize(&cc.egui_ctx);
            if (ui_scale - 1.0).abs() > f32::EPSILON {
                cc.egui_ctx.set_zoom_factor(ui_scale);
            }
            Ok(Box::new(app))
        }),
    );
}
