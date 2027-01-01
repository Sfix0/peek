use super::widgets::{action_button, ButtonKind, ThemePalette};
use super::{apply_window_style, setup_fonts};
use crate::config::Config;
use crate::i18n;
use crate::win_util::is_windows_dark_theme;
use eframe::egui::{self, Align, Frame, Layout, Margin, RichText, Vec2};
use std::process::Command;
use std::sync::Arc;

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
        let routed = match arg {
            "--settings" => crate::tray::post_tray_command(crate::tray::CMD_SETTINGS),
            "--overlay" => crate::tray::post_tray_command(crate::tray::CMD_CAPTURE),
            _ => false,
        };
        if !routed {
            let exe =
                std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("peek.exe"));
            let _ = Command::new(exe).arg(arg).spawn();
        }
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
        apply_window_style(&ctx, &self.theme, self.system_dark, &mut self.applied_theme, &p);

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
            crate::icons::initialize(&cc.egui_ctx);
            if (ui_scale - 1.0).abs() > f32::EPSILON {
                cc.egui_ctx.set_zoom_factor(ui_scale);
            }
            Ok(Box::new(app))
        }),
    );
}
