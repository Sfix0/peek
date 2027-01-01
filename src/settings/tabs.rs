use super::widgets::{
    action_button, card_frame, chip_toggle, custom_dropdown, custom_slider, icon_action_button,
    row_divider, segmented_control, setting_row, text_field, toggle_switch, ButtonKind,
    ThemePalette,
};
use super::SettingsApp;
use crate::config::Config;
use crate::i18n::{self, Strings};
use crate::win_util::{poll_pressed_key, prompt_select_folder, snapshot_key_states};
use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Layout, Margin, RichText, Stroke, Vec2,
};
use std::process::Command;
use std::time::{Duration, Instant};

fn tab_header(ui: &mut egui::Ui, title: &str, subtitle: &str, p: &ThemePalette) {
    ui.label(
        RichText::new(title)
            .size(20.0)
            .color(p.text_primary)
            .strong(),
    );
    ui.label(
        RichText::new(subtitle)
            .size(12.5)
            .color(p.text_secondary),
    );
    ui.add_space(16.0);
}

impl SettingsApp {
    pub(super) fn render_general_tab(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        t: &Strings,
        p: &ThemePalette,
    ) {
        tab_header(ui, t.set_nav_general, t.set_general_sub, p);

        card_frame(p).show(ui, |ui| {
            setting_row(
                ui,
                t.set_autostart,
                Some(t.set_autostart_sub),
                70.0,
                p,
                |ui| {
                    if toggle_switch(ui, "sw_autostart", &mut self.autostart, p).changed() {
                        self.saved_notice = false;
                    }
                },
            );
            row_divider(ui, p);
            setting_row(
                ui,
                t.set_language,
                Some(t.set_language_sub),
                190.0,
                p,
                |ui| {
                    let mut lang_options: Vec<(&str, &str)> =
                        Vec::with_capacity(1 + i18n::available_languages().len());
                    lang_options.push((i18n::AUTO_LANG, t.set_lang_auto));
                    for (code, display) in i18n::available_languages() {
                        lang_options.push((code.as_str(), display.as_str()));
                    }
                    if custom_dropdown(ui, "lang_dd", &mut self.language, &lang_options, 168.0, p) {
                        self.saved_notice = false;
                    }
                },
            );
            row_divider(ui, p);
            setting_row(ui, t.set_theme, Some(t.set_theme_sub), 230.0, p, |ui| {
                if segmented_control(
                    ui,
                    "theme_seg",
                    &mut self.theme,
                    &[
                        ("dark", t.set_theme_dark),
                        ("light", t.set_theme_light),
                        ("system", t.set_theme_system),
                    ],
                    p,
                ) {
                    self.applied_theme = None;
                    self.saved_notice = false;
                }
            });
            row_divider(ui, p);
            setting_row(
                ui,
                t.set_quick_capture,
                Some(t.set_quick_capture_sub),
                140.0,
                p,
                |ui| {
                    if action_button(
                        ui,
                        t.set_take_shot,
                        ButtonKind::Primary,
                        Vec2::new(124.0, 32.0),
                        p,
                    )
                    .clicked()
                    {
                        self.save_to_config();
                        self.trigger_screenshot(ctx);
                    }
                },
            );
            row_divider(ui, p);
            setting_row(
                ui,
                t.set_run_as_admin,
                Some(t.set_run_as_admin_sub),
                70.0,
                p,
                |ui| {
                    if toggle_switch(ui, "sw_run_as_admin", &mut self.run_as_admin, p).changed() {
                        self.saved_notice = false;
                    }
                },
            );
        });
    }

    pub(super) fn render_capture_tab(&mut self, ui: &mut egui::Ui, t: &Strings, p: &ThemePalette) {
        tab_header(ui, t.set_nav_capture, t.set_capture_sub, p);

        card_frame(p).show(ui, |ui| {
            setting_row(ui, t.set_cursor, Some(t.set_cursor_sub), 70.0, p, |ui| {
                if toggle_switch(ui, "sw_capture_cursor", &mut self.capture_cursor, p).changed() {
                    self.saved_notice = false;
                }
            });
            row_divider(ui, p);
            setting_row(ui, t.set_autocopy, Some(t.set_autocopy_sub), 70.0, p, |ui| {
                if toggle_switch(ui, "sw_auto_copy", &mut self.auto_copy, p).changed() {
                    self.saved_notice = false;
                }
            });
            row_divider(ui, p);
            setting_row(
                ui,
                t.set_restore_focus,
                Some(t.set_restore_focus_sub),
                70.0,
                p,
                |ui| {
                    if toggle_switch(ui, "sw_restore_focus", &mut self.restore_focus, p).changed() {
                        self.saved_notice = false;
                    }
                },
            );
        });
    }

    pub(super) fn render_logs_tab(&mut self, ui: &mut egui::Ui, t: &Strings, p: &ThemePalette) {
        if !self.log_loaded {
            self.refresh_log_view();
        }
        tab_header(ui, t.set_nav_logs, t.set_logs_sub, p);

        let log_path_display = crate::win_util::log_path().to_string_lossy().into_owned();
        let size_kb = self.log_size_bytes as f64 / 1024.0;
        let path_tooltip = format!("{log_path_display}  ·  {size_kb:.1} KB");

        card_frame(p).show(ui, |ui| {
            setting_row(
                ui,
                t.set_debug_log,
                Some(t.set_debug_log_sub),
                70.0,
                p,
                |ui| {
                    if toggle_switch(ui, "sw_debug_log", &mut self.debug_log, p).changed() {
                        self.saved_notice = false;
                    }
                },
            );
            row_divider(ui, p);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                // Reserve right side for the 5 compact icon buttons (5*30 + 4*6 = 174px).
                let buttons_w = 174.0;
                let path_max_w = (ui.available_width() - buttons_w - 8.0).max(80.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(path_max_w, 30.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(&log_path_display)
                                    .size(11.5)
                                    .color(p.text_secondary),
                            )
                            .truncate(),
                        )
                        .on_hover_text(&path_tooltip);
                    },
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    if icon_action_button(
                        ui,
                        crate::icons::ICON_TRASH_2,
                        t.set_log_clear,
                        false,
                        p,
                    )
                    .clicked()
                    {
                        crate::win_util::clear_log();
                        self.refresh_log_view();
                    }

                    if icon_action_button(
                        ui,
                        crate::icons::ICON_FOLDER,
                        t.set_log_reveal,
                        false,
                        p,
                    )
                    .clicked()
                    {
                        crate::win_util::reveal_log_file();
                    }

                    if icon_action_button(
                        ui,
                        crate::icons::ICON_EXTERNAL_LINK,
                        t.set_log_open,
                        false,
                        p,
                    )
                    .clicked()
                    {
                        crate::win_util::open_log_file();
                    }

                    let just_copied = self
                        .log_copied_at
                        .map(|at| at.elapsed() < Duration::from_secs(2))
                        .unwrap_or(false);
                    if icon_action_button(
                        ui,
                        if just_copied {
                            crate::icons::ICON_CHECK
                        } else {
                            crate::icons::ICON_COPY
                        },
                        if just_copied {
                            t.set_log_copied
                        } else {
                            t.set_log_copy
                        },
                        just_copied,
                        p,
                    )
                    .clicked()
                    {
                        if let Ok(mut cb) = arboard::Clipboard::new() {
                            let _ = cb.set_text(self.log_content.clone());
                            self.log_copied_at = Some(Instant::now());
                        }
                    }

                    if icon_action_button(
                        ui,
                        crate::icons::ICON_REFRESH_CW,
                        t.set_log_refresh,
                        false,
                        p,
                    )
                    .clicked()
                    {
                        self.refresh_log_view();
                    }
                });
            });
        });

        ui.add_space(12.0);

        let viewer_height = (ui.available_height() - 4.0).max(180.0);
        Frame::NONE
            .fill(p.bg_control)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                if self.log_content.is_empty() {
                    ui.set_min_height((viewer_height - 24.0).max(140.0));
                    ui.label(
                        RichText::new(t.set_log_empty)
                            .size(12.5)
                            .color(p.text_secondary),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("logs_viewer_scroll")
                        .max_height((viewer_height - 24.0).max(140.0))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            // Passing `&mut &str` makes egui's TextEdit read-only while
                            // keeping full mouse selection and Ctrl+A / Ctrl+C support.
                            let mut readonly_view: &str = self.log_content.as_str();
                            ui.add(
                                egui::TextEdit::multiline(&mut readonly_view)
                                    .font(egui::TextStyle::Monospace)
                                    .desired_width(f32::INFINITY)
                                    .frame(Frame::NONE)
                                    .text_color(p.text_primary),
                            );
                        });
                }
            });
    }

    pub(super) fn render_hotkeys_tab(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        t: &Strings,
        p: &ThemePalette,
    ) {
        tab_header(ui, t.set_nav_hotkeys, t.set_hotkeys_sub, p);

        card_frame(p).show(ui, |ui| {
            setting_row(
                ui,
                t.set_hotkey_mode,
                Some(t.set_hotkey_mode_sub),
                160.0,
                p,
                |ui| {
                    if segmented_control(
                        ui,
                        "hk_mode_seg",
                        &mut self.hotkey_mode,
                        &[
                            ("single", t.set_hotkey_single),
                            ("combo", t.set_hotkey_combo),
                        ],
                        p,
                    ) {
                        self.listening_for_key = false;
                        self.saved_notice = false;
                    }
                },
            );
            row_divider(ui, p);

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
                    p,
                    |ui| {
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(220.0, 34.0), egui::Sense::click());
                        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        if resp.clicked() {
                            self.listening_for_key = !self.listening_for_key;
                            if self.listening_for_key {
                                snapshot_key_states(&mut self.key_was_down);
                            }
                        }

                        let (fill, stroke, text, text_col) = if self.listening_for_key {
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

                        ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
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
                    p,
                    |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            for (id, flag, label) in [
                                ("mod_win", &mut self.mod_win, "Win"),
                                ("mod_shift", &mut self.mod_shift, "Shift"),
                                ("mod_ctrl", &mut self.mod_ctrl, "Ctrl"),
                                ("mod_alt", &mut self.mod_alt, "Alt"),
                            ] {
                                if chip_toggle(ui, id, flag, label, p) {
                                    self.saved_notice = false;
                                }
                            }
                        });
                    },
                );
                row_divider(ui, p);
                setting_row(
                    ui,
                    t.set_main_key,
                    Some(t.set_main_key_sub),
                    165.0,
                    p,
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
                        if custom_dropdown(ui, "hotkey_dd", &mut self.hotkey_key, &keys, 145.0, p) {
                            self.saved_notice = false;
                        }
                    },
                );
                row_divider(ui, p);
                setting_row(ui, t.set_current_combo, None, 160.0, p, |ui| {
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

    pub(super) fn render_saving_tab(&mut self, ui: &mut egui::Ui, t: &Strings, p: &ThemePalette) {
        tab_header(ui, t.set_nav_saving, t.set_saving_sub, p);

        card_frame(p).show(ui, |ui| {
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
                    p,
                ) {
                    self.saved_notice = false;
                }

                if action_button(
                    ui,
                    t.set_browse,
                    ButtonKind::Secondary,
                    Vec2::new(82.0, 32.0),
                    p,
                )
                .clicked()
                {
                    if let Some(folder) = prompt_select_folder(t.dlg_folder_title) {
                        self.save_dir_text = folder.to_string_lossy().to_string();
                        self.saved_notice = false;
                    }
                }
            });

            row_divider(ui, p);

            setting_row(ui, t.set_format, Some(t.set_format_sub), 165.0, p, |ui| {
                if segmented_control(
                    ui,
                    "fmt_seg",
                    &mut self.image_format,
                    &[("png", "PNG"), ("jpg", "JPG")],
                    p,
                ) {
                    self.saved_notice = false;
                }
            });

            if self.image_format == "jpg" {
                row_divider(ui, p);
                setting_row(
                    ui,
                    t.set_jpeg_quality,
                    Some(t.set_jpeg_quality_sub),
                    200.0,
                    p,
                    |ui| {
                        if custom_slider(ui, "jpeg_q", &mut self.jpeg_quality, 10, 100, "%", p) {
                            self.saved_notice = false;
                        }
                    },
                );
            }

            row_divider(ui, p);
            setting_row(
                ui,
                t.set_filename_mode,
                Some(t.set_filename_mode_sub),
                165.0,
                p,
                |ui| {
                    if segmented_control(
                        ui,
                        "fname_fmt_seg",
                        &mut self.filename_format,
                        &[
                            ("timestamp", t.set_filename_mode_date),
                            ("counter", t.set_filename_mode_num),
                        ],
                        p,
                    ) {
                        self.saved_notice = false;
                    }
                },
            );

            row_divider(ui, p);
            let prefix_sub = if self.filename_format == "counter" {
                t.set_filename_prefix_num_sub
            } else {
                t.set_filename_prefix_sub
            };
            setting_row(ui, t.set_filename_prefix, Some(prefix_sub), 175.0, p, |ui| {
                if text_field(ui, &mut self.filename_prefix, "peek", 145.0, p) {
                    self.saved_notice = false;
                }
            });
        });
    }

    pub(super) fn render_guide_tab(&mut self, ui: &mut egui::Ui, t: &Strings, p: &ThemePalette) {
        tab_header(ui, t.set_nav_guide, t.set_guide_sub, p);

        card_frame(p).show(ui, |ui| {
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
                    row_divider(ui, p);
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

        ui.add_space(12.0);

        card_frame(p).show(ui, |ui| {
            ui.label(
                RichText::new(t.set_guide_cli_title)
                    .size(13.5)
                    .color(p.text_primary)
                    .strong(),
            );
            ui.add_space(8.0);

            let cli_tips = [
                ("peek.exe --overlay", t.set_guide_cli_overlay_v),
                ("peek.exe --settings", t.set_guide_cli_settings_v),
                ("peek.exe windows --json", t.set_guide_cli_list_v),
                ("peek.exe shot --active --clip", t.set_guide_cli_shot_v),
                (
                    "peek.exe shot --window \"App\" --restore --grid",
                    t.set_guide_cli_win_v,
                ),
                ("peek.exe --help", t.set_guide_cli_help_v),
            ];
            for (i, (cmd, desc)) in cli_tips.iter().enumerate() {
                if i > 0 {
                    row_divider(ui, p);
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(
                        RichText::new(*cmd)
                            .size(12.0)
                            .monospace()
                            .color(p.accent),
                    );
                    ui.label(
                        RichText::new(*desc)
                            .size(11.5)
                            .color(p.text_secondary),
                    );
                });
            }
        });
    }

    pub(super) fn render_about_tab(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        t: &Strings,
        p: &ThemePalette,
    ) {
        tab_header(ui, t.set_nav_about, t.set_about_sub, p);

        let icon_tex = self.icon_texture.get_or_insert_with(|| {
            let rgba = crate::icon::generate_icon_rgba(64);
            let img = egui::ColorImage::from_rgba_unmultiplied([64, 64], &rgba);
            ctx.load_texture("settings_about_icon", img, egui::TextureOptions::LINEAR)
        });
        let icon_id = icon_tex.id();

        card_frame(p).show(ui, |ui| {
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

            row_divider(ui, p);

            setting_row(ui, t.set_about_author, None, 180.0, p, |ui| {
                ui.hyperlink_to(
                    RichText::new("Rafik Akhmedov (@Sfix0)")
                        .size(12.5)
                        .color(p.accent),
                    "https://github.com/Sfix0",
                );
            });

            row_divider(ui, p);

            setting_row(ui, t.set_about_repo, None, 180.0, p, |ui| {
                ui.hyperlink_to(
                    RichText::new("github.com/Sfix0/peek")
                        .size(12.5)
                        .color(p.accent),
                    "https://github.com/Sfix0/peek",
                );
            });

            row_divider(ui, p);

            setting_row(ui, t.set_about_config, None, 120.0, p, |ui| {
                if action_button(
                    ui,
                    t.set_about_open_folder,
                    ButtonKind::Secondary,
                    Vec2::new(112.0, 30.0),
                    p,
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

        card_frame(p).show(ui, |ui| {
            ui.label(
                RichText::new(t.set_about_deps_title)
                    .size(13.5)
                    .color(p.text_primary)
                    .strong(),
            );
            ui.add_space(8.0);

            let deps: [(&str, &str, &str, Option<&str>); 6] = [
                (
                    t.set_about_deps_icons,
                    "Lucide Icons",
                    "ISC",
                    Some("https://lucide.dev"),
                ),
                (
                    t.set_about_deps_ui,
                    "eframe / egui v0.35.0",
                    "MIT OR Apache-2.0",
                    Some("https://github.com/emilk/egui"),
                ),
                (
                    t.set_about_deps_clipboard,
                    "arboard v3.7.0",
                    "MIT OR Apache-2.0",
                    Some("https://github.com/1Password/arboard"),
                ),
                (
                    t.set_about_deps_image,
                    "image v0.25.10",
                    "MIT OR Apache-2.0",
                    Some("https://github.com/image-rs/image"),
                ),
                (
                    t.set_about_deps_config,
                    "serde v1.0.229 / toml v1.2.1",
                    "MIT OR Apache-2.0",
                    None,
                ),
                (
                    t.set_about_deps_win,
                    "windows-rs v0.62.2",
                    "MIT OR Apache-2.0",
                    Some("https://github.com/microsoft/windows-rs"),
                ),
            ];
            for (i, (role, name, license, url)) in deps.iter().enumerate() {
                if i > 0 {
                    row_divider(ui, p);
                }
                setting_row(ui, role, None, 260.0, p, |ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("({license})"))
                                .size(11.5)
                                .color(p.text_secondary),
                        );
                        if let Some(link) = url {
                            ui.hyperlink_to(
                                RichText::new(*name).size(12.5).color(p.accent),
                                *link,
                            );
                        } else {
                            ui.label(
                                RichText::new(*name)
                                    .size(12.5)
                                    .color(p.text_primary),
                            );
                        }
                    });
                });
            }
        });
    }

    pub(super) fn render_window_header_and_preview(
        &mut self,
        ui: &mut egui::Ui,
        t: &Strings,
        p: &ThemePalette,
    ) {
        ui.label(
            RichText::new(t.set_nav_window)
                .size(20.0)
                .color(p.text_primary)
                .strong(),
        );
        ui.label(
            RichText::new(t.set_window_sub)
                .size(12.5)
                .color(p.text_secondary),
        );
        ui.add_space(10.0);

        // Pinned live visual preview card
        card_frame(p).show(ui, |ui| {
            self.paint_window_preview(ui, t, p);
        });
    }

    pub(super) fn render_window_controls(
        &mut self,
        ui: &mut egui::Ui,
        t: &Strings,
        p: &ThemePalette,
    ) {
        // Window inset & titlebar card
        card_frame(p).show(ui, |ui| {
            setting_row(
                ui,
                t.set_win_inset_mode,
                Some(t.set_win_inset_mode_sub),
                170.0,
                p,
                |ui| {
                    if segmented_control(
                        ui,
                        "win_inset_seg",
                        &mut self.window_inset_mode,
                        &[
                            ("auto", t.set_win_mode_auto),
                            ("manual", t.set_win_mode_manual),
                        ],
                        p,
                    ) {
                        self.saved_notice = false;
                    }
                },
            );
            if self.window_inset_mode == "manual" {
                row_divider(ui, p);
                setting_row(
                    ui,
                    t.set_win_inset_px,
                    Some(t.set_win_inset_px_sub),
                    200.0,
                    p,
                    |ui| {
                        if custom_slider(
                            ui,
                            "win_inset_sl",
                            &mut self.window_inset_px,
                            0,
                            20,
                            " px",
                            p,
                        ) {
                            self.saved_notice = false;
                        }
                    },
                );
            }
            row_divider(ui, p);
            setting_row(
                ui,
                t.set_win_crop_titlebar,
                Some(t.set_win_crop_titlebar_sub),
                70.0,
                p,
                |ui| {
                    if toggle_switch(ui, "sw_crop_titlebar", &mut self.crop_titlebar, p).changed() {
                        self.saved_notice = false;
                    }
                },
            );
        });

        ui.add_space(12.0);

        // Corners & fill card
        card_frame(p).show(ui, |ui| {
            setting_row(
                ui,
                t.set_win_corner_mode,
                Some(t.set_win_corner_mode_sub),
                230.0,
                p,
                |ui| {
                    if segmented_control(
                        ui,
                        "win_corner_seg",
                        &mut self.window_corner_mode,
                        &[
                            ("auto", t.set_win_mode_auto),
                            ("none", t.set_win_mode_none),
                            ("custom", t.set_win_mode_custom),
                        ],
                        p,
                    ) {
                        self.saved_notice = false;
                    }
                },
            );
            if self.window_corner_mode == "custom" {
                row_divider(ui, p);
                setting_row(
                    ui,
                    t.set_win_corner_radius,
                    Some(t.set_win_corner_radius_sub),
                    200.0,
                    p,
                    |ui| {
                        if custom_slider(
                            ui,
                            "win_corner_sl",
                            &mut self.window_corner_radius,
                            0,
                            32,
                            " px",
                            p,
                        ) {
                            self.saved_notice = false;
                        }
                    },
                );
            }
            row_divider(ui, p);
            setting_row(
                ui,
                t.set_win_corner_fill,
                Some(t.set_win_corner_fill_sub),
                180.0,
                p,
                |ui| {
                    if segmented_control(
                        ui,
                        "win_fill_seg",
                        &mut self.window_corner_fill,
                        &[
                            ("transparent", t.set_win_fill_transparent),
                            ("auto_color", t.set_win_fill_color),
                        ],
                        p,
                    ) {
                        self.saved_notice = false;
                    }
                },
            );
            if self.image_format == "jpg" && self.window_corner_fill == "transparent" {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(t.set_win_fill_jpg_note)
                        .size(11.5)
                        .color(Color32::from_rgb(251, 146, 60)),
                );
            }
            row_divider(ui, p);
            setting_row(
                ui,
                t.set_win_apply_on_copy,
                Some(t.set_win_apply_on_copy_sub),
                70.0,
                p,
                |ui| {
                    if toggle_switch(ui, "sw_corners_copy", &mut self.apply_corners_on_copy, p)
                        .changed()
                    {
                        self.saved_notice = false;
                    }
                },
            );
        });
    }

    fn paint_window_preview(&self, ui: &mut egui::Ui, t: &Strings, p: &ThemePalette) {
        let desired_w = ui.available_width().max(320.0);
        let desired_h = 136.0;
        let (canvas, _) =
            ui.allocate_exact_size(Vec2::new(desired_w, desired_h), egui::Sense::hover());
        let painter = ui.painter_at(canvas);

        // Clean theme-matched canvas background (no checkerboard on main preview)
        painter.rect_filled(canvas, CornerRadius::same(8), p.bg_control);

        let top_pad = 10.0;
        let label_gap = 10.0;
        let caption_h = 18.0;
        let content_h = (desired_h - top_pad - label_gap - caption_h - 6.0).max(74.0);
        let gap = 24.0;
        let corner_box_size = content_h.clamp(78.0, 92.0);
        let win_w = (desired_w - corner_box_size - gap - 36.0).clamp(180.0, 268.0);
        let total_w = win_w + gap + corner_box_size;
        let start_x = canvas.center().x - total_w * 0.5;

        let win_rect = egui::Rect::from_min_size(
            egui::Pos2::new(start_x, canvas.top() + top_pad),
            Vec2::new(win_w, content_h),
        );
        let corner_rect = egui::Rect::from_min_size(
            egui::Pos2::new(win_rect.right() + gap, canvas.top() + top_pad),
            Vec2::splat(corner_box_size),
        );

        let inset_px = if self.window_inset_mode == "manual" {
            self.window_inset_px as f32
        } else {
            2.0
        };
        let visual_inset = (inset_px * 0.75).clamp(0.0, 14.0);
        let cropped_rect = egui::Rect::from_min_max(
            win_rect.min + Vec2::splat(visual_inset),
            win_rect.max - Vec2::splat(visual_inset),
        );

        let title_h = 22.0;
        let active_rect = if self.crop_titlebar {
            egui::Rect::from_min_max(
                egui::Pos2::new(
                    cropped_rect.left(),
                    (cropped_rect.top() + title_h).min(cropped_rect.bottom() - 20.0),
                ),
                cropped_rect.max,
            )
        } else {
            cropped_rect
        };

        let radius_f = match self.window_corner_mode.as_str() {
            "none" => 0.0,
            "custom" => self.window_corner_radius as f32,
            _ => 8.0,
        };
        let radius_u8 = radius_f.clamp(0.0, 32.0).round() as u8;
        let win_cr = CornerRadius::same(radius_u8);

        // --- Left: full mock window (fixed size; only the crop frame shrinks inward) ---
        let win_body_color = egui::Color32::from_rgb(24, 31, 46);
        let win_bar_color = egui::Color32::from_rgb(38, 48, 70);
        let is_auto_color = self.window_corner_fill == "auto_color";

        if is_auto_color {
            painter.rect_filled(win_rect, CornerRadius::ZERO, win_bar_color);
        }

        // Full window body stays fixed at win_rect
        painter.rect_filled(win_rect, win_cr, win_body_color);

        // Titlebar is always drawn so the user clearly sees what stays outside the crop frame
        let tb_rect = egui::Rect::from_min_max(
            win_rect.min,
            egui::Pos2::new(
                win_rect.right(),
                (win_rect.top() + title_h).min(win_rect.bottom()),
            ),
        );
        painter.rect_filled(
            tb_rect,
            CornerRadius {
                nw: radius_u8,
                ne: radius_u8,
                sw: 0,
                se: 0,
            },
            win_bar_color,
        );
        let cy = tb_rect.center().y;
        for i in 0..3 {
            painter.circle_filled(
                egui::Pos2::new(tb_rect.right() - 11.0 - i as f32 * 11.0, cy),
                2.4,
                egui::Color32::from_white_alpha(140),
            );
        }
        let pill = egui::Rect::from_min_size(
            egui::Pos2::new(tb_rect.left() + 10.0, cy - 2.8),
            Vec2::new(56.0, 5.6),
        );
        painter.rect_filled(pill, CornerRadius::same(3), egui::Color32::from_white_alpha(105));

        let content_top = win_rect.top() + title_h + 10.0;
        for (idx, frac) in [0.42_f32, 0.78, 0.56, 0.66].iter().enumerate() {
            let y = content_top + idx as f32 * 12.0;
            if y + 6.0 < win_rect.bottom() - 4.0 {
                let line_rect = egui::Rect::from_min_size(
                    egui::Pos2::new(win_rect.left() + 14.0, y),
                    Vec2::new((win_rect.width() - 28.0) * frac, 5.5),
                );
                painter.rect_filled(
                    line_rect,
                    CornerRadius::same(3),
                    egui::Color32::from_white_alpha(65),
                );
            }
        }

        // Subtle dim over the cropped-out margin between win_rect and active_rect
        let dim = egui::Color32::from_black_alpha(115);
        if active_rect.top() > win_rect.top() {
            painter.rect_filled(
                egui::Rect::from_min_max(
                    win_rect.min,
                    egui::Pos2::new(win_rect.right(), active_rect.top()),
                ),
                CornerRadius::ZERO,
                dim,
            );
        }
        if active_rect.bottom() < win_rect.bottom() {
            painter.rect_filled(
                egui::Rect::from_min_max(
                    egui::Pos2::new(win_rect.left(), active_rect.bottom()),
                    win_rect.max,
                ),
                CornerRadius::ZERO,
                dim,
            );
        }
        if active_rect.left() > win_rect.left() {
            painter.rect_filled(
                egui::Rect::from_min_max(
                    egui::Pos2::new(win_rect.left(), active_rect.top()),
                    egui::Pos2::new(active_rect.left(), active_rect.bottom()),
                ),
                CornerRadius::ZERO,
                dim,
            );
        }
        if active_rect.right() < win_rect.right() {
            painter.rect_filled(
                egui::Rect::from_min_max(
                    egui::Pos2::new(active_rect.right(), active_rect.top()),
                    egui::Pos2::new(win_rect.right(), active_rect.bottom()),
                ),
                CornerRadius::ZERO,
                dim,
            );
        }

        // Orange outline wraps the kept area (shrinking inward on inset/titlebar crop)
        painter.rect_stroke(
            active_rect,
            win_cr,
            Stroke::new(1.6, p.accent),
            egui::StrokeKind::Inside,
        );

        // Info text cleanly spaced below the mock window (no overlap)
        let caption_y = win_rect.bottom() + label_gap + 12.0;
        let badge = format!("{}: {:.0} px", t.set_win_preview_inset, inset_px);
        painter.text(
            egui::Pos2::new(win_rect.center().x, caption_y),
            egui::Align2::CENTER_BOTTOM,
            badge,
            egui::FontId::proportional(11.0),
            p.text_secondary,
        );

        // --- Right: zoomed corner preview showing real radius ---
        let corner_painter = ui.painter_at(corner_rect);
        let box_cr = CornerRadius::same(10);

        if is_auto_color {
            corner_painter.rect_filled(corner_rect, box_cr, win_bar_color);
        } else {
            // Subtle dark/light theme-matched grid inside the zoomed corner box only
            let is_dark = p.bg_card.r() < 128;
            let (c_a, c_b) = if is_dark {
                (
                    egui::Color32::from_rgb(46, 54, 70),
                    egui::Color32::from_rgb(33, 40, 54),
                )
            } else {
                (
                    egui::Color32::from_rgb(220, 226, 235),
                    egui::Color32::from_rgb(198, 206, 218),
                )
            };
            let cell = 7.0;
            let mut y = corner_rect.top();
            let mut row = 0usize;
            while y < corner_rect.bottom() {
                let mut x = corner_rect.left();
                let mut col = 0usize;
                while x < corner_rect.right() {
                    let r = egui::Rect::from_min_max(
                        egui::Pos2::new(x, y),
                        egui::Pos2::new(
                            (x + cell).min(corner_rect.right()),
                            (y + cell).min(corner_rect.bottom()),
                        ),
                    );
                    corner_painter.rect_filled(
                        r,
                        CornerRadius::ZERO,
                        if (row + col) % 2 == 0 { c_a } else { c_b },
                    );
                    x += cell;
                    col += 1;
                }
                y += cell;
                row += 1;
            }
        }

        // Draw zoomed top-left corner extending past the right and bottom of corner_rect
        let zoomed_r = (radius_f * 3.5).clamp(0.0, corner_box_size * 0.72).round() as u8;
        let zoomed_off = 14.0 + (inset_px * 0.35).clamp(0.0, 6.0);
        let zoomed_win = egui::Rect::from_min_max(
            egui::Pos2::new(corner_rect.left() + zoomed_off, corner_rect.top() + zoomed_off),
            egui::Pos2::new(corner_rect.right() + 40.0, corner_rect.bottom() + 40.0),
        );
        corner_painter.rect_filled(
            zoomed_win,
            CornerRadius {
                nw: zoomed_r,
                ne: 0,
                sw: 0,
                se: 0,
            },
            win_bar_color,
        );
        corner_painter.rect_stroke(
            zoomed_win,
            CornerRadius {
                nw: zoomed_r,
                ne: 0,
                sw: 0,
                se: 0,
            },
            Stroke::new(3.5, p.accent),
            egui::StrokeKind::Inside,
        );

        // Clean border around the zoomed corner box
        painter.rect_stroke(
            corner_rect,
            box_cr,
            Stroke::new(1.0, p.border),
            egui::StrokeKind::Inside,
        );

        // Dynamic radius label cleanly spaced below the zoomed corner box
        let corner_label = format!("{} · {:.0} px", t.set_win_preview_corner, radius_f);
        painter.text(
            egui::Pos2::new(corner_rect.center().x, caption_y),
            egui::Align2::CENTER_BOTTOM,
            corner_label,
            egui::FontId::proportional(11.0),
            p.text_secondary,
        );
    }
}
