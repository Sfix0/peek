mod widgets;

use crate::config::Config;
use crate::i18n;
use crate::win_util::{
    is_autostart_enabled, is_windows_dark_theme, poll_pressed_key, prompt_select_folder,
    set_autostart, snapshot_key_states,
};
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Frame, Layout,
    Margin, RichText, Stroke, Vec2,
};
use egui_material_icons::icons::{
    ICON_CONTENT_CUT, ICON_FOLDER, ICON_INFO, ICON_KEYBOARD, ICON_SETTINGS,
};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};
use widgets::{
    action_button, card_frame, chip_toggle, custom_dropdown, custom_slider, row_divider,
    segmented_control, setting_row, sidebar_nav_item, text_field, toggle_switch, ButtonKind,
    ThemePalette,
};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW};

#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    General,
    Capture,
    Hotkeys,
    Saving,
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
    auto_copy: bool,
    autostart: bool,
    theme: String,
    language: String,
    applied_theme: Option<egui::Theme>,
    applied_title: &'static str,
    system_dark: bool,
    last_theme_check: Instant,
    saved_notice: bool,
    icon_texture: Option<egui::TextureHandle>,
}

impl SettingsApp {
    pub fn new() -> Self {
        Self::from_config(Config::load())
    }

    fn from_config(config: Config) -> Self {
        let mod_alt = config
            .hotkey_modifiers
            .iter()
            .any(|m| m.eq_ignore_ascii_case("alt"));
        let mod_ctrl = config
            .hotkey_modifiers
            .iter()
            .any(|m| m.eq_ignore_ascii_case("ctrl") || m.eq_ignore_ascii_case("control"));
        let mod_shift = config
            .hotkey_modifiers
            .iter()
            .any(|m| m.eq_ignore_ascii_case("shift"));
        let mod_win = config
            .hotkey_modifiers
            .iter()
            .any(|m| m.eq_ignore_ascii_case("win") || m.eq_ignore_ascii_case("super"));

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
            auto_copy: config.auto_copy_on_double_click,
            autostart: is_autostart_enabled(),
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
        }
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
        self.config.auto_copy_on_double_click = self.auto_copy;
        self.config.theme = self.theme.clone();
        self.config.language = self.language.clone();

        let _ = self.config.save();
        let _ = set_autostart(self.autostart);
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
        if self.mod_ctrl {
            parts.push("CTRL");
        }
        if self.mod_alt {
            parts.push("ALT");
        }
        if self.mod_shift {
            parts.push("SHIFT");
        }
        if self.mod_win {
            parts.push("WIN");
        }
        let upper = key.to_uppercase();
        parts.push(&upper);
        parts.join(" + ")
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

        let is_dark = match self.theme.as_str() {
            "light" => false,
            "system" => self.system_dark,
            _ => true,
        };
        let target_theme = if is_dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        };

        // Apply style only when theme changes so window dragging stays responsive.
        if self.applied_theme != Some(target_theme) {
            let mut style = (*ctx.style_of(target_theme)).clone();
            style.visuals.panel_fill = p.bg_content;
            style.visuals.window_fill = p.bg_content;
            style.visuals.override_text_color = Some(p.text_primary);
            style.interaction.selectable_labels = false;
            ctx.set_style_of(target_theme, style);
            ctx.set_theme(target_theme);
            crate::win_util::set_thread_windows_titlebar_dark(is_dark);
            self.applied_theme = Some(target_theme);
        }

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
                    (SettingsTab::Capture, ICON_CONTENT_CUT, t.set_nav_capture),
                    (SettingsTab::Hotkeys, ICON_KEYBOARD, t.set_nav_hotkeys),
                    (SettingsTab::Saving, ICON_FOLDER, t.set_nav_saving),
                    (SettingsTab::About, ICON_INFO, t.set_nav_about),
                ];

                ui.spacing_mut().item_spacing.y = 6.0;
                for (tab, icon, label) in nav_items {
                    if sidebar_nav_item(ui, icon, label, self.active_tab == tab, &p) {
                        self.active_tab = tab;
                        self.listening_for_key = false;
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

        // Bottom action bar (Reset / Cancel / Apply)
        egui::Panel::bottom("settings_footer")
            .exact_size(58.0)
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
                        ui.label(
                            RichText::new(t.set_saved)
                                .size(12.5)
                                .color(Color32::from_rgb(74, 222, 128)),
                        );
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;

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
                    .inner_margin(Margin::symmetric(24, 20)),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.active_tab {
                        SettingsTab::General => {
                            ui.label(
                                RichText::new(t.set_nav_general)
                                    .size(20.0)
                                    .color(p.text_primary)
                                    .strong(),
                            );
                            ui.label(
                                RichText::new(t.set_general_sub)
                                    .size(12.5)
                                    .color(p.text_secondary),
                            );
                            ui.add_space(16.0);

                            card_frame(&p).show(ui, |ui| {
                                setting_row(
                                    ui,
                                    t.set_autostart,
                                    Some(t.set_autostart_sub),
                                    70.0,
                                    &p,
                                    |ui| {
                                        if toggle_switch(ui, "sw_autostart", &mut self.autostart, &p)
                                            .changed()
                                        {
                                            self.saved_notice = false;
                                        }
                                    },
                                );
                                row_divider(ui, &p);
                                setting_row(
                                    ui,
                                    t.set_language,
                                    Some(t.set_language_sub),
                                    190.0,
                                    &p,
                                    |ui| {
                                        let mut lang_options: Vec<(&str, &str)> = Vec::with_capacity(
                                            1 + i18n::available_languages().len(),
                                        );
                                        lang_options.push((i18n::AUTO_LANG, t.set_lang_auto));
                                        for (code, display) in i18n::available_languages() {
                                            lang_options.push((code.as_str(), display.as_str()));
                                        }
                                        if custom_dropdown(
                                            ui,
                                            "lang_dd",
                                            &mut self.language,
                                            &lang_options,
                                            168.0,
                                            &p,
                                        ) {
                                            self.saved_notice = false;
                                        }
                                    },
                                );
                                row_divider(ui, &p);
                                setting_row(
                                    ui,
                                    t.set_theme,
                                    Some(t.set_theme_sub),
                                    230.0,
                                    &p,
                                    |ui| {
                                        if segmented_control(
                                            ui,
                                            "theme_seg",
                                            &mut self.theme,
                                            &[
                                                ("dark", t.set_theme_dark),
                                                ("light", t.set_theme_light),
                                                ("system", t.set_theme_system),
                                            ],
                                            &p,
                                        ) {
                                            self.applied_theme = None;
                                            self.saved_notice = false;
                                        }
                                    },
                                );
                                row_divider(ui, &p);
                                setting_row(
                                    ui,
                                    t.set_quick_capture,
                                    Some(t.set_quick_capture_sub),
                                    140.0,
                                    &p,
                                    |ui| {
                                        if action_button(
                                            ui,
                                            t.set_take_shot,
                                            ButtonKind::Primary,
                                            Vec2::new(124.0, 32.0),
                                            &p,
                                        )
                                        .clicked()
                                        {
                                            self.save_to_config();
                                            self.trigger_screenshot(&ctx);
                                        }
                                    },
                                );
                            });
                        }
                        SettingsTab::Capture => {
                            ui.label(
                                RichText::new(t.set_nav_capture)
                                    .size(20.0)
                                    .color(p.text_primary)
                                    .strong(),
                            );
                            ui.label(
                                RichText::new(t.set_capture_sub)
                                    .size(12.5)
                                    .color(p.text_secondary),
                            );
                            ui.add_space(16.0);

                            card_frame(&p).show(ui, |ui| {
                                setting_row(
                                    ui,
                                    t.set_cursor,
                                    Some(t.set_cursor_sub),
                                    70.0,
                                    &p,
                                    |ui| {
                                        if toggle_switch(
                                            ui,
                                            "sw_capture_cursor",
                                            &mut self.capture_cursor,
                                            &p,
                                        )
                                        .changed()
                                        {
                                            self.saved_notice = false;
                                        }
                                    },
                                );
                                row_divider(ui, &p);
                                setting_row(
                                    ui,
                                    t.set_autocopy,
                                    Some(t.set_autocopy_sub),
                                    70.0,
                                    &p,
                                    |ui| {
                                        if toggle_switch(ui, "sw_auto_copy", &mut self.auto_copy, &p)
                                            .changed()
                                        {
                                            self.saved_notice = false;
                                        }
                                    },
                                );
                            });
                        }
                        SettingsTab::Hotkeys => {
                            ui.label(
                                RichText::new(t.set_nav_hotkeys)
                                    .size(20.0)
                                    .color(p.text_primary)
                                    .strong(),
                            );
                            ui.label(
                                RichText::new(t.set_hotkeys_sub)
                                    .size(12.5)
                                    .color(p.text_secondary),
                            );
                            ui.add_space(16.0);

                            card_frame(&p).show(ui, |ui| {
                                setting_row(
                                    ui,
                                    t.set_hotkey_mode,
                                    Some(t.set_hotkey_mode_sub),
                                    160.0,
                                    &p,
                                    |ui| {
                                        if segmented_control(
                                            ui,
                                            "hk_mode_seg",
                                            &mut self.hotkey_mode,
                                            &[
                                                ("single", t.set_hotkey_single),
                                                ("combo", t.set_hotkey_combo),
                                            ],
                                            &p,
                                        ) {
                                            self.listening_for_key = false;
                                            self.saved_notice = false;
                                        }
                                    },
                                );
                                row_divider(ui, &p);

                                if self.hotkey_mode == "single" {
                                    if self.listening_for_key {
                                        if let Some(vk) = poll_pressed_key(&mut self.key_was_down) {
                                            if vk == windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE.0 as u32 {
                                                self.listening_for_key = false;
                                            } else {
                                                self.hotkey_key = Config::vk_to_key_name(vk);
                                                self.listening_for_key = false;
                                                self.saved_notice = false;
                                            }
                                        }
                                        ctx.request_repaint_after(Duration::from_millis(30));
                                    }

                                    setting_row(
                                        ui,
                                        t.set_single_key,
                                        Some(t.set_single_key_sub),
                                        230.0,
                                        &p,
                                        |ui| {
                                            let box_w = 220.0;
                                            let box_h = 34.0;
                                            let (rect, resp) = ui.allocate_exact_size(
                                                Vec2::new(box_w, box_h),
                                                egui::Sense::click(),
                                            );
                                            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                                            if resp.clicked() {
                                                self.listening_for_key = !self.listening_for_key;
                                                if self.listening_for_key {
                                                    snapshot_key_states(&mut self.key_was_down);
                                                }
                                            }

                                            let (fill, stroke, text, text_col) =
                                                if self.listening_for_key {
                                                    (
                                                        p.accent_tint,
                                                        Stroke::new(1.5, p.accent),
                                                        t.set_press_any_key.to_string(),
                                                        p.accent,
                                                    )
                                                } else {
                                                    let cur = if self.hotkey_key.trim().is_empty() {
                                                        "F1"
                                                    } else {
                                                        self.hotkey_key.trim()
                                                    };
                                                    (
                                                        if resp.hovered() {
                                                            p.bg_hover
                                                        } else {
                                                            p.bg_control
                                                        },
                                                        Stroke::new(1.0, p.border),
                                                        format!("{}  ·  {}", cur.to_uppercase(), t.set_click_to_bind),
                                                        p.text_primary,
                                                    )
                                                };

                                            ui.painter().rect_filled(
                                                rect,
                                                CornerRadius::same(8),
                                                fill,
                                            );
                                            ui.painter().rect_stroke(
                                                rect,
                                                CornerRadius::same(8),
                                                stroke,
                                                egui::StrokeKind::Inside,
                                            );
                                            ui.painter().text(
                                                rect.center(),
                                                egui::Align2::CENTER_CENTER,
                                                text,
                                                egui::FontId::proportional(12.5),
                                                text_col,
                                            );
                                        },
                                    );
                                } else {
                                    setting_row(
                                        ui,
                                        t.set_modifiers,
                                        Some(t.set_modifiers_sub),
                                        270.0,
                                        &p,
                                        |ui| {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 6.0;
                                                for (id, flag, label) in [
                                                    ("mod_win", &mut self.mod_win, "Win"),
                                                    ("mod_shift", &mut self.mod_shift, "Shift"),
                                                    ("mod_ctrl", &mut self.mod_ctrl, "Ctrl"),
                                                    ("mod_alt", &mut self.mod_alt, "Alt"),
                                                ] {
                                                    if chip_toggle(ui, id, flag, label, &p) {
                                                        self.saved_notice = false;
                                                    }
                                                }
                                            });
                                        },
                                    );
                                    row_divider(ui, &p);
                                    setting_row(
                                        ui,
                                        t.set_main_key,
                                        Some(t.set_main_key_sub),
                                        165.0,
                                        &p,
                                        |ui| {
                                            let keys = [
                                                ("Insert", "Insert"),
                                                ("PrintScreen", "PrintScreen"),
                                                ("F1", "F1"),
                                                ("F2", "F2"),
                                                ("F3", "F3"),
                                                ("F4", "F4"),
                                                ("F5", "F5"),
                                                ("F6", "F6"),
                                                ("F7", "F7"),
                                                ("F8", "F8"),
                                                ("F9", "F9"),
                                                ("F10", "F10"),
                                                ("F11", "F11"),
                                                ("F12", "F12"),
                                                ("Delete", "Delete"),
                                                ("Home", "Home"),
                                                ("End", "End"),
                                                ("Pause", "Pause"),
                                                ("S", "S"),
                                                ("A", "A"),
                                                ("Space", "Space"),
                                            ];
                                            if custom_dropdown(
                                                ui,
                                                "hotkey_dd",
                                                &mut self.hotkey_key,
                                                &keys,
                                                145.0,
                                                &p,
                                            ) {
                                                self.saved_notice = false;
                                            }
                                        },
                                    );
                                    row_divider(ui, &p);
                                    setting_row(ui, t.set_current_combo, None, 160.0, &p, |ui| {
                                        Frame::NONE
                                            .fill(p.bg_control)
                                            .stroke(Stroke::new(1.0, p.border))
                                            .corner_radius(CornerRadius::same(8))
                                            .inner_margin(Margin::symmetric(12, 6))
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new(self.preview_hotkey())
                                                        .size(12.5)
                                                        .color(p.accent)
                                                        .strong(),
                                                );
                                            });
                                    });
                                }
                            });
                        }
                        SettingsTab::Saving => {
                            ui.label(
                                RichText::new(t.set_nav_saving)
                                    .size(20.0)
                                    .color(p.text_primary)
                                    .strong(),
                            );
                            ui.label(
                                RichText::new(t.set_saving_sub)
                                    .size(12.5)
                                    .color(p.text_secondary),
                            );
                            ui.add_space(16.0);

                            card_frame(&p).show(ui, |ui| {
                                ui.label(
                                    RichText::new(t.set_save_folder)
                                        .size(13.5)
                                        .color(p.text_primary)
                                        .strong(),
                                );
                                ui.label(
                                    RichText::new(t.set_save_folder_sub)
                                        .size(11.5)
                                        .color(p.text_secondary),
                                );
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    if text_field(
                                        ui,
                                        &mut self.save_dir_text,
                                        t.set_save_folder_hint,
                                        305.0,
                                        &p,
                                    ) {
                                        self.saved_notice = false;
                                    }

                                    if action_button(
                                        ui,
                                        t.set_browse,
                                        ButtonKind::Secondary,
                                        Vec2::new(82.0, 32.0),
                                        &p,
                                    )
                                    .clicked()
                                    {
                                        if let Some(folder) =
                                            prompt_select_folder(t.dlg_folder_title)
                                        {
                                            self.save_dir_text =
                                                folder.to_string_lossy().to_string();
                                            self.saved_notice = false;
                                        }
                                    }
                                });

                                row_divider(ui, &p);

                                setting_row(
                                    ui,
                                    t.set_format,
                                    Some(t.set_format_sub),
                                    165.0,
                                    &p,
                                    |ui| {
                                        if segmented_control(
                                            ui,
                                            "fmt_seg",
                                            &mut self.image_format,
                                            &[("png", "PNG"), ("jpg", "JPG")],
                                            &p,
                                        ) {
                                            self.saved_notice = false;
                                        }
                                    },
                                );

                                if self.image_format == "jpg" {
                                    row_divider(ui, &p);
                                    setting_row(
                                        ui,
                                        t.set_jpeg_quality,
                                        Some(t.set_jpeg_quality_sub),
                                        200.0,
                                        &p,
                                        |ui| {
                                            if custom_slider(
                                                ui,
                                                "jpeg_q",
                                                &mut self.jpeg_quality,
                                                10,
                                                100,
                                                &p,
                                            ) {
                                                self.saved_notice = false;
                                            }
                                        },
                                    );
                                }

                                row_divider(ui, &p);
                                setting_row(
                                    ui,
                                    t.set_filename_mode,
                                    Some(t.set_filename_mode_sub),
                                    165.0,
                                    &p,
                                    |ui| {
                                        if segmented_control(
                                            ui,
                                            "fname_fmt_seg",
                                            &mut self.filename_format,
                                            &[
                                                ("timestamp", t.set_filename_mode_date),
                                                ("counter", t.set_filename_mode_num),
                                            ],
                                            &p,
                                        ) {
                                            self.saved_notice = false;
                                        }
                                    },
                                );

                                row_divider(ui, &p);
                                let prefix_sub = if self.filename_format == "counter" {
                                    t.set_filename_prefix_num_sub
                                } else {
                                    t.set_filename_prefix_sub
                                };
                                setting_row(
                                    ui,
                                    t.set_filename_prefix,
                                    Some(prefix_sub),
                                    175.0,
                                    &p,
                                    |ui| {
                                        if text_field(
                                            ui,
                                            &mut self.filename_prefix,
                                            "peek",
                                            145.0,
                                            &p,
                                        ) {
                                            self.saved_notice = false;
                                        }
                                    },
                                );
                            });
                        }
                        SettingsTab::About => {
                            ui.label(
                                RichText::new(t.set_nav_about)
                                    .size(20.0)
                                    .color(p.text_primary)
                                    .strong(),
                            );
                            ui.label(
                                RichText::new(t.set_about_sub)
                                    .size(12.5)
                                    .color(p.text_secondary),
                            );
                            ui.add_space(16.0);

                            let icon_tex = self.icon_texture.get_or_insert_with(|| {
                                let rgba = crate::icon::generate_icon_rgba(64);
                                let img = egui::ColorImage::from_rgba_unmultiplied([64, 64], &rgba);
                                ctx.load_texture("settings_about_icon", img, egui::TextureOptions::LINEAR)
                            });
                            let icon_id = icon_tex.id();

                            card_frame(&p).show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 12.0;
                                    ui.add(
                                        egui::Image::new((icon_id, Vec2::splat(40.0)))
                                            .corner_radius(CornerRadius::same(8)),
                                    );
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new("Peek")
                                                    .size(16.0)
                                                    .color(p.text_primary)
                                                    .strong(),
                                            );
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} {}",
                                                    t.set_version_prefix,
                                                    env!("CARGO_PKG_VERSION")
                                                ))
                                                .size(12.0)
                                                .color(p.accent),
                                            );
                                        });
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(t.set_about_desc)
                                                    .size(11.5)
                                                    .color(p.text_secondary),
                                            )
                                            .wrap(),
                                        );
                                    });
                                });

                                row_divider(ui, &p);

                                setting_row(ui, t.set_about_author, None, 180.0, &p, |ui| {
                                    ui.hyperlink_to(
                                        RichText::new("Rafik Akhmedov (@Sfix0)")
                                            .size(12.5)
                                            .color(p.accent),
                                        "https://github.com/Sfix0",
                                    );
                                });

                                row_divider(ui, &p);

                                setting_row(ui, t.set_about_repo, None, 180.0, &p, |ui| {
                                    ui.hyperlink_to(
                                        RichText::new("github.com/Sfix0/peek")
                                            .size(12.5)
                                            .color(p.accent),
                                        "https://github.com/Sfix0/peek",
                                    );
                                });

                                row_divider(ui, &p);

                                setting_row(ui, t.set_about_config, None, 120.0, &p, |ui| {
                                    if action_button(
                                        ui,
                                        t.set_about_open_folder,
                                        ButtonKind::Secondary,
                                        Vec2::new(112.0, 30.0),
                                        &p,
                                    )
                                    .clicked()
                                    {
                                        let cfg_path = Config::config_path();
                                        let arg = if cfg_path.exists() {
                                            format!("/select,{}", cfg_path.display())
                                        } else {
                                            cfg_path
                                                .parent()
                                                .map(|d| d.display().to_string())
                                                .unwrap_or_default()
                                        };
                                        if !arg.is_empty() {
                                            let _ = Command::new("explorer").arg(arg).spawn();
                                        }
                                    }
                                });
                            });

                            ui.add_space(12.0);

                            card_frame(&p).show(ui, |ui| {
                                ui.label(
                                    RichText::new(t.set_about_tips_title)
                                        .size(13.5)
                                        .color(p.text_primary)
                                        .strong(),
                                );
                                ui.add_space(8.0);

                                let tips = [
                                    (t.set_about_tip_dblclick_k, t.set_about_tip_dblclick_v),
                                    (t.set_about_tip_wheel_k, t.set_about_tip_wheel_v),
                                    (t.set_about_tip_rmb_k, t.set_about_tip_rmb_v),
                                    (t.set_about_tip_cs_k, t.set_about_tip_cs_v),
                                    (t.set_about_tip_az_k, t.set_about_tip_az_v),
                                    (t.set_about_tip_esc_k, t.set_about_tip_esc_v),
                                ];
                                for (i, (key, desc)) in tips.iter().enumerate() {
                                    if i > 0 {
                                        row_divider(ui, &p);
                                    }
                                    ui.horizontal(|ui| {
                                        ui.allocate_ui_with_layout(
                                            Vec2::new(135.0, 20.0),
                                            Layout::left_to_right(Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(*key)
                                                        .size(12.0)
                                                        .color(p.accent)
                                                        .strong(),
                                                );
                                            },
                                        );
                                        ui.label(
                                            RichText::new(*desc)
                                                .size(12.0)
                                                .color(p.text_secondary),
                                        );
                                    });
                                }
                            });
                        }
                    });
            });
    }
}

/// Load Windows native Segoe UI font so Cyrillic and Latin text render crisply.
fn setup_fonts(ctx: &egui::Context) {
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
            egui_material_icons::initialize(&cc.egui_ctx);
            if (ui_scale - 1.0).abs() > f32::EPSILON {
                cc.egui_ctx.set_zoom_factor(ui_scale);
            }
            Ok(Box::new(app))
        }),
    );
}

struct AlreadyRunningApp {
    theme: String,
    language: String,
    system_dark: bool,
    applied_theme: Option<egui::Theme>,
    icon_texture: Option<egui::TextureHandle>,
}

impl AlreadyRunningApp {
    fn new() -> Self {
        let config = Config::load();
        Self {
            theme: config.theme,
            language: config.language,
            system_dark: is_windows_dark_theme(),
            applied_theme: None,
            icon_texture: None,
        }
    }

    fn spawn_and_close(&self, arg: &str, ctx: &egui::Context) {
        let exe = std::env::current_exe()
            .unwrap_or_else(|_| std::path::PathBuf::from("peek.exe"));
        let _ = Command::new(exe).arg(arg).spawn();
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

impl eframe::App for AlreadyRunningApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        let p = ThemePalette::for_theme(&self.theme, self.system_dark);
        let is_dark = match self.theme.as_str() {
            "light" => false,
            "system" => self.system_dark,
            _ => true,
        };
        let target_theme = if is_dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        };

        if self.applied_theme != Some(target_theme) {
            let mut style = (*ctx.style_of(target_theme)).clone();
            style.visuals.panel_fill = p.bg_content;
            style.visuals.window_fill = p.bg_content;
            style.visuals.override_text_color = Some(p.text_primary);
            style.interaction.selectable_labels = false;
            ctx.set_style_of(target_theme, style);
            ctx.set_theme(target_theme);
            crate::win_util::set_thread_windows_titlebar_dark(is_dark);
            self.applied_theme = Some(target_theme);
        }

        let icon_tex = self
            .icon_texture
            .get_or_insert_with(|| {
                let rgba = crate::icon::generate_icon_rgba(64);
                let color_img = egui::ColorImage::from_rgba_unmultiplied([64, 64], &rgba);
                ctx.load_texture("peek_already_icon", color_img, egui::TextureOptions::LINEAR)
            })
            .clone();

        let t = i18n::tr_setting(&self.language);

        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(p.bg_content).inner_margin(Margin::same(18)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.image((icon_tex.id(), Vec2::splat(34.0)));
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(t.already_running_msg)
                                    .size(13.5)
                                    .color(p.text_primary),
                            )
                            .wrap(),
                        );
                    });
                });

                ui.add_space(18.0);

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if action_button(
                        ui,
                        t.already_running_settings,
                        ButtonKind::Secondary,
                        Vec2::new(165.0, 34.0),
                        &p,
                    )
                    .clicked()
                    {
                        self.spawn_and_close("--settings", &ctx);
                    }
                    ui.add_space(6.0);
                    if action_button(
                        ui,
                        t.already_running_capture,
                        ButtonKind::Primary,
                        Vec2::new(145.0, 34.0),
                        &p,
                    )
                    .clicked()
                    {
                        self.spawn_and_close("--overlay", &ctx);
                    }
                });
            });
    }
}

/// Show a compact dialog when `peek.exe` is launched while a daemon is already running.
pub fn run_already_running_dialog() {
    let app = AlreadyRunningApp::new();
    let title = i18n::tr_setting(&app.language).already_running_title;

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
            .with_inner_size([390.0 * ui_scale, 132.0 * ui_scale])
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
            egui_material_icons::initialize(&cc.egui_ctx);
            if (ui_scale - 1.0).abs() > f32::EPSILON {
                cc.egui_ctx.set_zoom_factor(ui_scale);
            }
            Ok(Box::new(app))
        }),
    );
}
