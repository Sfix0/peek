mod widgets;

use crate::config::Config;
use crate::i18n;
use crate::win_util::{
    is_autostart_enabled, is_windows_dark_theme, prompt_select_folder, set_autostart,
};
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Frame, Layout,
    Margin, RichText, Stroke, Vec2,
};
use std::process::Command;
use std::sync::Arc;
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
}

pub struct SettingsApp {
    config: Config,
    active_tab: SettingsTab,
    save_dir_text: String,
    image_format: String,
    jpeg_quality: u8,
    filename_prefix: String,
    hotkey_key: String,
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
    saved_notice: bool,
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

        Self {
            active_tab: SettingsTab::General,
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
            hotkey_key: config.hotkey_key.clone(),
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
            language: match config.language.as_str() {
                "uk" | "en" | "system" => config.language.clone(),
                _ => "system".to_string(),
            },
            applied_theme: None,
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

        self.config.hotkey_modifiers = mods;
        self.config.hotkey_key = self.hotkey_key.trim().to_uppercase();
        if self.config.hotkey_key.is_empty() {
            self.config.hotkey_key = "F1".to_string();
            self.hotkey_key = "F1".to_string();
        }
        self.config.save_directory = self.save_dir_text.trim().to_string();
        self.config.image_format = self.image_format.clone();
        self.config.jpeg_quality = self.jpeg_quality.clamp(10, 100);
        let prefix = self.filename_prefix.trim();
        self.config.filename_prefix = if prefix.is_empty() {
            "peek".to_string()
        } else {
            prefix.to_string()
        };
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
        let key = if self.hotkey_key.trim().is_empty() {
            "F1"
        } else {
            self.hotkey_key.trim()
        };
        parts.push(key);
        parts.join(" + ")
    }
}

impl eframe::App for SettingsApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let t = i18n::tr_setting(&self.language);
        let p = ThemePalette::for_theme(&self.theme, &ctx);

        let is_dark = match self.theme.as_str() {
            "light" => false,
            "system" => is_windows_dark_theme(),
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
                    (SettingsTab::General, "☀", t.set_nav_general),
                    (SettingsTab::Capture, "✂", t.set_nav_capture),
                    (SettingsTab::Hotkeys, "⌨", t.set_nav_hotkeys),
                    (SettingsTab::Saving, "📁", t.set_nav_saving),
                ];

                ui.spacing_mut().item_spacing.y = 6.0;
                for (tab, icon, label) in nav_items {
                    if sidebar_nav_item(ui, icon, label, self.active_tab == tab, &p) {
                        self.active_tab = tab;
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
                                        if toggle_switch(ui, &mut self.autostart, &p).changed() {
                                            self.saved_notice = false;
                                        }
                                    },
                                );
                                row_divider(ui, &p);
                                setting_row(
                                    ui,
                                    t.set_language,
                                    Some(t.set_language_sub),
                                    230.0,
                                    &p,
                                    |ui| {
                                        if segmented_control(
                                            ui,
                                            "lang_seg",
                                            &mut self.language,
                                            &[
                                                ("system", t.set_lang_auto),
                                                ("uk", "Укр"),
                                                ("en", "Eng"),
                                            ],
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
                                        if toggle_switch(ui, &mut self.capture_cursor, &p).changed()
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
                                        if toggle_switch(ui, &mut self.auto_copy, &p).changed() {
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
                                            "Insert",
                                            "PrintScreen",
                                            "F1",
                                            "F2",
                                            "F3",
                                            "F4",
                                            "F5",
                                            "F6",
                                            "F7",
                                            "F8",
                                            "F9",
                                            "F10",
                                            "F11",
                                            "F12",
                                            "Delete",
                                            "Home",
                                            "End",
                                            "Pause",
                                            "S",
                                            "A",
                                            "Space",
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
                                    t.set_filename_prefix,
                                    Some(t.set_filename_prefix_sub),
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

pub fn run_settings_window() {
    let app = SettingsApp::new();
    let title = i18n::tr_setting(&app.language).set_window_title;

    let icon_rgba = crate::icon::generate_icon_rgba(64);
    let icon_data = egui::IconData {
        rgba: icon_rgba,
        width: 64,
        height: 64,
    };

    let native_options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([700.0, 480.0])
            .with_min_inner_size([640.0, 420.0])
            .with_maximize_button(false)
            .with_resizable(true)
            .with_icon(Arc::new(icon_data))
            .with_title(title),
        ..Default::default()
    };

    let _ = eframe::run_native(
        title,
        native_options,
        Box::new(|cc| {
            setup_fonts(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    );
}
