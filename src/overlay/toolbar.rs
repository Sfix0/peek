use super::annotations::{self, AnnotationTool, PALETTE_COLORS, SIZE_PRESETS};
use super::ScreenshotOverlay;
use crate::icons::{
    LucideIcon, ICON_ARROW_DOWN_LEFT, ICON_COPY, ICON_GRID_3X3, ICON_HIGHLIGHTER, ICON_PEN,
    ICON_REFRESH_CW, ICON_SAVE, ICON_SQUARE, ICON_TYPE, ICON_UNDO_2, ICON_X,
};
use eframe::egui::{self, Color32, CursorIcon, Frame, Pos2, Rect, Sense, Stroke, Vec2};

fn toolbar_icon_btn(
    ui: &mut egui::Ui,
    id_salt: &str,
    icon: LucideIcon,
    tip: &str,
    active: bool,
    enabled: bool,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(30.0, 26.0), Sense::click());
    let resp = if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    };
    let hovered = enabled && resp.hovered();

    let hover_t = ui
        .ctx()
        .animate_bool_responsive(egui::Id::new(id_salt).with("hover"), hovered);
    let active_t = ui
        .ctx()
        .animate_bool_responsive(egui::Id::new(id_salt).with("active"), active);

    let bg = if active {
        if hovered {
            Color32::from_rgb(251, 132, 46)
        } else {
            Color32::from_rgb(249, 115, 22)
        }
    } else if hovered {
        Color32::from_rgb(50, 55, 70)
    } else {
        Color32::from_rgb(36, 39, 48)
    };

    ui.painter().rect_filled(rect, 6.0, bg);
    if active {
        ui.painter().rect_stroke(
            rect,
            6.0,
            Stroke::new(1.0, Color32::from_white_alpha(70)),
            egui::StrokeKind::Inside,
        );
    }

    let icon_color = if !enabled {
        Color32::from_gray(95)
    } else if active || hovered {
        Color32::WHITE
    } else {
        Color32::from_rgb(220, 224, 232)
    };

    let size = 16.0 + 2.5 * hover_t.max(active_t);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        icon.0,
        crate::icons::font_id(size),
        icon_color,
    );

    resp.on_hover_text(tip).clicked() && enabled
}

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
        let bar_w = buttons as f32 * 34.0 + 10.0;
        let bar_h = if is_occluded && !has_render { 56.0 } else { 40.0 };
        let tools_w = 42.0;
        let tools_h = 296.0;

        let screen_w = screen_rect.width();
        let screen_h = screen_rect.height();
        let margin = 8.0;
        let gap = 6.0;

        // Horizontal bar Y: prefer below selection, flip above if needed, or tuck inside bottom.
        enum VSide {
            OutsideBottom,
            OutsideTop,
            InsideBottom,
        }
        let (action_y, v_side) = if sel.bottom() + gap + bar_h <= screen_h - margin {
            (sel.bottom() + gap, VSide::OutsideBottom)
        } else if sel.top() - gap - bar_h >= margin {
            (sel.top() - gap - bar_h, VSide::OutsideTop)
        } else {
            (
                (sel.bottom() - gap - bar_h).clamp(margin, (screen_h - bar_h - margin).max(margin)),
                VSide::InsideBottom,
            )
        };

        // Vertical bar X: prefer right of selection, flip left if needed, or tuck inside right.
        enum HSide {
            OutsideRight,
            OutsideLeft,
            InsideRight,
        }
        let (tools_x, h_side) = if sel.right() + gap + tools_w <= screen_w - margin {
            (sel.right() + gap, HSide::OutsideRight)
        } else if sel.left() - gap - tools_w >= margin {
            (sel.left() - gap - tools_w, HSide::OutsideLeft)
        } else {
            (
                (sel.right() - gap - tools_w)
                    .clamp(margin, (screen_w - tools_w - margin).max(margin)),
                HSide::InsideRight,
            )
        };

        // Align horizontal & vertical bars at the same corner so they form a tight L-shape.
        let action_x = match h_side {
            HSide::OutsideRight => {
                (sel.right() - bar_w).clamp(margin, (screen_w - bar_w - margin).max(margin))
            }
            HSide::OutsideLeft => sel.left().clamp(margin, (screen_w - bar_w - margin).max(margin)),
            HSide::InsideRight => (tools_x - gap - bar_w)
                .clamp(margin, (screen_w - bar_w - margin).max(margin)),
        };

        let tools_y = match v_side {
            VSide::OutsideBottom => {
                (sel.bottom() - tools_h).clamp(margin, (screen_h - tools_h - margin).max(margin))
            }
            VSide::OutsideTop => sel.top().clamp(margin, (screen_h - tools_h - margin).max(margin)),
            VSide::InsideBottom => (action_y + bar_h - tools_h)
                .clamp(margin, (screen_h - tools_h - margin).max(margin)),
        };

        let toolbar_pos = Pos2::new(action_x, action_y);
        let tools_pos = Pos2::new(tools_x, tools_y);
        self.toolbar_rect = Some(Rect::from_min_size(toolbar_pos, Vec2::new(bar_w, bar_h)));

        let icon_btn = |ui: &mut egui::Ui, id: &str, icon: LucideIcon, tip: &str| -> bool {
            toolbar_icon_btn(ui, id, icon, tip, false, true)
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

                            if icon_btn(ui, "act_copy", ICON_COPY, t.ov_tip_copy) {
                                self.commit_pending_text();
                                self.copy_selection_to_clipboard(ctx);
                            }
                            if icon_btn(ui, "act_save", ICON_SAVE, t.ov_tip_save) {
                                self.commit_pending_text();
                                self.save_selection_to_file(ctx);
                            }
                            if is_occluded && icon_btn(ui, "act_rerender", ICON_REFRESH_CW, t.ov_tip_rerender) {
                                self.render_snapped_window(ctx);
                            }
                            if icon_btn(ui, "act_close", ICON_X, t.ov_tip_close) {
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

        self.render_tools_toolbar(ctx, tools_pos, tools_w, screen_rect);
    }

    fn render_tools_toolbar(
        &mut self,
        ctx: &egui::Context,
        tools_pos: Pos2,
        bar_w: f32,
        screen_rect: Rect,
    ) {
        let screen_w = screen_rect.width();
        let screen_h = screen_rect.height();

        let t = crate::i18n::tr_setting(&self.config.language);
        let tools = [
            ("tool_pen", AnnotationTool::Pen, ICON_PEN, t.ov_tool_pen),
            ("tool_arrow", AnnotationTool::Arrow, ICON_ARROW_DOWN_LEFT, t.ov_tool_arrow),
            ("tool_rect", AnnotationTool::Rect, ICON_SQUARE, t.ov_tool_rect),
            ("tool_hl", AnnotationTool::Highlighter, ICON_HIGHLIGHTER, t.ov_tool_highlighter),
            ("tool_text", AnnotationTool::Text, ICON_TYPE, t.ov_tool_text),
            ("tool_pix", AnnotationTool::Pixelate, ICON_GRID_3X3, t.ov_tool_pixelate),
        ];

        let mut color_btn_rect = Rect::NOTHING;
        let resp = egui::Area::new(egui::Id::new("tools_toolbar"))
            .fixed_pos(tools_pos)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(Color32::from_rgb(26, 28, 34))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(58, 62, 76)))
                    .corner_radius(10.0)
                    .inner_margin(6.0)
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(0.0, 4.0);

                            for (id, tool, icon, tip) in tools {
                                let active = self.active_tool == Some(tool);
                                if toolbar_icon_btn(ui, id, icon, tip, active, true) {
                                    self.commit_pending_text();
                                    self.active_tool = if active { None } else { Some(tool) };
                                    self.color_picker_open = false;
                                }
                            }

                            ui.add_space(2.0);
                            ui.separator();
                            ui.add_space(2.0);

                            // Unified color swatch button
                            let (rect, c_resp) =
                                ui.allocate_exact_size(Vec2::new(30.0, 26.0), egui::Sense::click());
                            color_btn_rect = rect;
                            let hovered = c_resp.hovered();
                            ui.painter().rect_filled(
                                rect,
                                6.0,
                                if hovered {
                                    Color32::from_rgb(46, 50, 62)
                                } else {
                                    Color32::from_rgb(36, 39, 48)
                                },
                            );
                            ui.painter().circle_filled(rect.center(), 8.0, self.stroke_color);
                            ui.painter().circle_stroke(
                                rect.center(),
                                8.0,
                                Stroke::new(1.5, Color32::from_white_alpha(200)),
                            );
                            if c_resp.on_hover_text(t.ov_tip_color).clicked() {
                                self.color_picker_open = !self.color_picker_open;
                            }

                            // Unified size preset button (cycles S / M / L; scroll wheel adjusts smoothly)
                            let (s_rect, s_resp) =
                                ui.allocate_exact_size(Vec2::new(30.0, 26.0), egui::Sense::click());
                            let s_hovered = s_resp.hovered();
                            ui.painter().rect_filled(
                                s_rect,
                                6.0,
                                if s_hovered {
                                    Color32::from_rgb(46, 50, 62)
                                } else {
                                    Color32::from_rgb(36, 39, 48)
                                },
                            );
                            let dot_r = (self.tool_size * 1.1).clamp(2.5, 9.0);
                            ui.painter()
                                .circle_filled(s_rect.center(), dot_r, Color32::from_gray(230));
                            let size_tip = format!("{} ({:.1})", t.ov_tip_size, self.tool_size);
                            if s_resp.on_hover_text(size_tip).clicked() {
                                let next = SIZE_PRESETS
                                    .iter()
                                    .copied()
                                    .find(|&p| p > self.tool_size + 0.2)
                                    .unwrap_or(SIZE_PRESETS[0]);
                                self.tool_size = next;
                            }

                            // Undo button
                            let can_undo = !self.annotations.is_empty();
                            if toolbar_icon_btn(ui, "tool_undo", ICON_UNDO_2, t.ov_tip_undo, false, can_undo) {
                                self.annotations.pop();
                            }
                        });
                    });
            });

        self.tools_toolbar_rect = Some(resp.response.rect);

        if self.color_picker_open {
            let pop_w = 186.0;
            let pop_h = 38.0;
            let pop_x = if tools_pos.x + bar_w + 8.0 + pop_w <= screen_w {
                tools_pos.x + bar_w + 6.0
            } else {
                (tools_pos.x - pop_w - 6.0).max(8.0)
            };
            let pop_y = color_btn_rect
                .top()
                .clamp(8.0, (screen_h - pop_h - 8.0).max(8.0));

            let pop_resp = egui::Area::new(egui::Id::new("color_palette_popup"))
                .fixed_pos(Pos2::new(pop_x, pop_y))
                .order(egui::Order::Tooltip)
                .show(ctx, |ui| {
                    Frame::NONE
                        .fill(Color32::from_rgb(26, 28, 34))
                        .stroke(Stroke::new(1.0, Color32::from_rgb(58, 62, 76)))
                        .corner_radius(8.0)
                        .inner_margin(6.0)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
                                for &c in &PALETTE_COLORS {
                                    let (r, resp) = ui.allocate_exact_size(
                                        Vec2::splat(22.0),
                                        egui::Sense::click(),
                                    );
                                    ui.painter().circle_filled(r.center(), 9.0, c);
                                    let border = if self.stroke_color == c {
                                        Stroke::new(2.0, Color32::from_rgb(249, 115, 22))
                                    } else {
                                        Stroke::new(1.0, Color32::from_white_alpha(120))
                                    };
                                    ui.painter().circle_stroke(r.center(), 9.0, border);
                                    if resp.clicked() {
                                        self.stroke_color = c;
                                        self.color_picker_open = false;
                                    }
                                }
                            });
                        });
                });
            self.color_popup_rect = Some(pop_resp.response.rect);
        } else {
            self.color_popup_rect = None;
        }

        // Subtle live size/color badge when a drawing tool is active
        if self.active_tool.is_some() {
            let _ = annotations::text_font_size(self.tool_size);
        }
    }
}
