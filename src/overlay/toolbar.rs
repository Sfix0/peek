use super::ScreenshotOverlay;
use eframe::egui::{self, Color32, Frame, Pos2, Rect, Stroke, Vec2};

impl ScreenshotOverlay {
    /// Minimal Lightshot-like hint shown while nothing is selected.
    pub(super) fn draw_hint(&self, painter: &egui::Painter, screen_rect: Rect) {
        let t = crate::i18n::tr_setting(&self.config.language);
        let text = t.ov_hint;
        let galley = painter.layout_no_wrap(
            text.to_string(),
            egui::FontId::proportional(13.0),
            Color32::from_white_alpha(210),
        );
        let size = galley.size();
        let bg = Rect::from_center_size(
            Pos2::new(screen_rect.center().x, screen_rect.top() + 18.0 + size.y * 0.5),
            size + Vec2::new(20.0, 10.0),
        );

        painter.rect_filled(bg, 6.0, Color32::from_black_alpha(140));
        painter.galley(bg.center() - size * 0.5, galley, Color32::WHITE);
    }

    pub(super) fn render_action_toolbar(
        &mut self,
        ctx: &egui::Context,
        sel: Rect,
        screen_rect: Rect,
    ) {
        let snapped = self.snapped_window.as_ref().map(|w| (w.hwnd, w.is_occluded));
        let is_occluded = snapped.is_some_and(|(_, occ)| occ);
        let has_render = match (snapped, &self.window_render) {
            (Some((hwnd, _)), Some(render)) => hwnd == render.hwnd,
            _ => false,
        };

        let buttons = if is_occluded { 4 } else { 3 };
        let bar_w = buttons as f32 * 34.0 + 48.0;
        let bar_h = if is_occluded && !has_render { 56.0 } else { 40.0 };

        let screen_w = screen_rect.width();
        let screen_h = screen_rect.height();

        let toolbar_pos = if let Some(anchor) = self.toolbar_anchor {
            let x = if anchor.x + 12.0 + bar_w > screen_w - 8.0 {
                anchor.x - bar_w - 12.0
            } else {
                anchor.x + 12.0
            };
            let y = if anchor.y + 12.0 + bar_h > screen_h - 8.0 {
                anchor.y - bar_h - 12.0
            } else {
                anchor.y + 12.0
            };
            Pos2::new(
                x.clamp(8.0, (screen_w - bar_w - 8.0).max(8.0)),
                y.clamp(8.0, (screen_h - bar_h - 8.0).max(8.0)),
            )
        } else {
            let toolbar_y = if sel.bottom() + bar_h + 12.0 > screen_h {
                (sel.top() - bar_h - 8.0).max(8.0)
            } else {
                sel.bottom() + 8.0
            };
            Pos2::new(
                (sel.right() - bar_w).clamp(8.0, (screen_w - bar_w - 8.0).max(8.0)),
                toolbar_y.clamp(8.0, (screen_h - bar_h - 8.0).max(8.0)),
            )
        };
        self.toolbar_rect = Some(Rect::from_min_size(toolbar_pos, Vec2::new(bar_w, bar_h)));

        let icon_btn = |ui: &mut egui::Ui, icon: &str, tip: &str| -> bool {
            ui.add(
                egui::Button::new(egui::RichText::new(icon).size(15.0))
                    .min_size(Vec2::new(30.0, 26.0)),
            )
            .on_hover_text(tip)
            .clicked()
        };

        let t = crate::i18n::tr_setting(&self.config.language);
        egui::Area::new(egui::Id::new("action_toolbar"))
            .fixed_pos(toolbar_pos)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(Color32::from_rgb(26, 28, 34))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(58, 62, 76)))
                    .corner_radius(10.0)
                    .inner_margin(6.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(4.0, 0.0);

                            if icon_btn(ui, "📋", t.ov_tip_copy) {
                                self.copy_selection_to_clipboard(ctx);
                            }
                            if icon_btn(ui, "💾", t.ov_tip_save) {
                                self.save_selection_to_file(ctx);
                            }
                            if is_occluded && icon_btn(ui, "♻️", t.ov_tip_rerender) {
                                self.render_snapped_window(ctx);
                            }
                            if icon_btn(ui, "✖", t.ov_tip_close) {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                std::process::exit(0);
                            }
                        });

                        if is_occluded && !has_render {
                            ui.label(
                                egui::RichText::new(t.ov_render_unavailable)
                                    .size(11.0)
                                    .color(Color32::from_rgb(255, 180, 50)),
                            );
                        }
                    });
            });
    }
}
