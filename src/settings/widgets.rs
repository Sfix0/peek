use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Frame, Id, Layout, Margin, Pos2, Rect,
    Response, RichText, Sense, Stroke, Vec2,
};

pub struct ThemePalette {
    pub bg_sidebar: Color32,
    pub bg_content: Color32,
    pub bg_card: Color32,
    pub bg_control: Color32,
    pub bg_hover: Color32,
    pub border: Color32,
    pub divider: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_tint: Color32,
    pub nav_active_bg: Color32,
    pub nav_active_border: Color32,
    pub toggle_off: Color32,
}

impl ThemePalette {
    pub fn dark() -> Self {
        Self {
            bg_sidebar: Color32::from_rgb(13, 17, 26),
            bg_content: Color32::from_rgb(17, 23, 35),
            bg_card: Color32::from_rgb(22, 29, 43),
            bg_control: Color32::from_rgb(30, 38, 56),
            bg_hover: Color32::from_rgb(40, 50, 72),
            border: Color32::from_rgb(38, 48, 68),
            divider: Color32::from_rgb(32, 41, 59),
            text_primary: Color32::from_rgb(241, 245, 249),
            text_secondary: Color32::from_rgb(139, 149, 167),
            accent: Color32::from_rgb(249, 115, 22),
            accent_hover: Color32::from_rgb(251, 146, 60),
            accent_tint: Color32::from_rgba_unmultiplied(249, 115, 22, 42),
            nav_active_bg: Color32::from_rgb(24, 32, 48),
            nav_active_border: Color32::from_rgb(226, 232, 240),
            toggle_off: Color32::from_rgb(45, 55, 72),
        }
    }

    pub fn light() -> Self {
        Self {
            bg_sidebar: Color32::from_rgb(241, 245, 249),
            bg_content: Color32::from_rgb(248, 250, 252),
            bg_card: Color32::WHITE,
            bg_control: Color32::from_rgb(236, 238, 243),
            bg_hover: Color32::from_rgb(226, 229, 237),
            border: Color32::from_rgb(203, 213, 225),
            divider: Color32::from_rgb(226, 232, 240),
            text_primary: Color32::from_rgb(15, 23, 42),
            text_secondary: Color32::from_rgb(100, 116, 139),
            accent: Color32::from_rgb(249, 115, 22),
            accent_hover: Color32::from_rgb(234, 88, 12),
            accent_tint: Color32::from_rgba_unmultiplied(249, 115, 22, 36),
            nav_active_bg: Color32::WHITE,
            nav_active_border: Color32::from_rgb(249, 115, 22),
            toggle_off: Color32::from_rgb(203, 213, 225),
        }
    }

    pub fn for_theme(theme: &str, _ctx: &egui::Context) -> Self {
        match theme {
            "light" => Self::light(),
            "system" => {
                if crate::win_util::is_windows_dark_theme() {
                    Self::dark()
                } else {
                    Self::light()
                }
            }
            _ => Self::dark(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgba_unmultiplied(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t).round() as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t).round() as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t).round() as u8,
        (a.a() as f32 + (b.a() as f32 - a.a() as f32) * t).round() as u8,
    )
}

/// Pill-shaped toggle switch with stretch-on-press knob (ported from Ref.html `.sw`).
pub fn toggle_switch(ui: &mut egui::Ui, on: &mut bool, p: &ThemePalette) -> Response {
    let desired_size = Vec2::new(46.0, 26.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response = response.on_hover_cursor(CursorIcon::PointingHand);

    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool_responsive(response.id, *on);
        let pressed = response.is_pointer_button_down_on();
        let press_t = ui
            .ctx()
            .animate_bool_with_time(response.id.with("press"), pressed, 0.12);

        let track_off = if response.hovered() {
            p.bg_hover
        } else {
            p.toggle_off
        };
        let bg = lerp_color(track_off, p.accent, how_on);
        let radius = rect.height() * 0.5;
        ui.painter().rect_filled(rect, radius, bg);

        let knob_h = rect.height() - 6.0;
        let knob_w = knob_h + 6.0 * press_t;
        let x_left = rect.left() + 3.0;
        let x_right = rect.right() - 3.0 - knob_w;
        let knob_x = x_left + (x_right - x_left) * how_on;
        let knob_rect = Rect::from_min_size(
            Pos2::new(knob_x, rect.top() + 3.0),
            Vec2::new(knob_w, knob_h),
        );
        ui.painter()
            .rect_filled(knob_rect, knob_h * 0.5, Color32::WHITE);
    }
    response
}

/// Animated segmented control with sliding thumb (ported from Ref.html `.seg`).
pub fn segmented_control(
    ui: &mut egui::Ui,
    id_salt: &str,
    value: &mut String,
    options: &[(&str, &str)],
    p: &ThemePalette,
) -> bool {
    let mut changed = false;
    let count = options.len().max(1);
    let seg_w = 72.0;
    let seg_h = 28.0;
    let pad = 3.0;
    let total_size = Vec2::new(seg_w * count as f32 + pad * 2.0, seg_h + pad * 2.0);

    let (outer_rect, _) = ui.allocate_exact_size(total_size, Sense::hover());
    ui.painter()
        .rect_filled(outer_rect, CornerRadius::same(10), p.bg_control);
    ui.painter().rect_stroke(
        outer_rect,
        CornerRadius::same(10),
        Stroke::new(1.0, p.border),
        egui::StrokeKind::Inside,
    );

    let selected_idx = options
        .iter()
        .position(|(id, _)| *id == value)
        .unwrap_or(0);
    let anim_idx = ui.ctx().animate_value_with_time(
        Id::new(id_salt).with("seg_idx"),
        selected_idx as f32,
        0.18,
    );

    let thumb_x = outer_rect.left() + pad + anim_idx * seg_w;
    let thumb_rect = Rect::from_min_size(
        Pos2::new(thumb_x, outer_rect.top() + pad),
        Vec2::new(seg_w, seg_h),
    );
    ui.painter()
        .rect_filled(thumb_rect, CornerRadius::same(8), p.accent);

    for (i, (id, label)) in options.iter().enumerate() {
        let btn_rect = Rect::from_min_size(
            Pos2::new(outer_rect.left() + pad + i as f32 * seg_w, outer_rect.top() + pad),
            Vec2::new(seg_w, seg_h),
        );
        let resp = ui
            .interact(btn_rect, Id::new(id_salt).with(i), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);

        let selected = i == selected_idx;
        let text_col = if selected {
            Color32::WHITE
        } else if resp.hovered() {
            p.text_primary
        } else {
            p.text_secondary
        };

        ui.painter().text(
            btn_rect.center(),
            egui::Align2::CENTER_CENTER,
            *label,
            egui::FontId::proportional(12.5),
            text_col,
        );

        if resp.clicked() && !selected {
            *value = (*id).to_string();
            changed = true;
        }
    }

    changed
}

/// Custom button with hover highlight, press scale, and pointing-hand cursor (ported from Ref.html `.btn`).
pub fn action_button(
    ui: &mut egui::Ui,
    label: &str,
    kind: ButtonKind,
    min_size: Vec2,
    p: &ThemePalette,
) -> Response {
    let font = egui::FontId::proportional(13.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE);
    let desired = Vec2::new(
        (galley.size().x + 26.0).max(min_size.x),
        (galley.size().y + 14.0).max(min_size.y),
    );

    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);

    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let pressed = response.is_pointer_button_down_on();
        let press_t = ui
            .ctx()
            .animate_bool_with_time(response.id.with("press"), pressed, 0.08);
        let draw_rect = rect.shrink(1.2 * press_t);

        let (fill, stroke, text_col) = match kind {
            ButtonKind::Primary => (
                if hovered { p.accent_hover } else { p.accent },
                Stroke::NONE,
                Color32::WHITE,
            ),
            ButtonKind::Secondary => (
                if hovered { p.bg_hover } else { p.bg_control },
                Stroke::new(1.0, p.border),
                p.text_primary,
            ),
            ButtonKind::Ghost => (
                if hovered {
                    p.bg_control
                } else {
                    Color32::TRANSPARENT
                },
                Stroke::NONE,
                if hovered {
                    p.text_primary
                } else {
                    p.text_secondary
                },
            ),
        };

        let radius = CornerRadius::same(9);
        ui.painter().rect_filled(draw_rect, radius, fill);
        if stroke != Stroke::NONE {
            ui.painter()
                .rect_stroke(draw_rect, radius, stroke, egui::StrokeKind::Inside);
        }
        ui.painter().text(
            draw_rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            font,
            text_col,
        );
    }

    response
}

/// Pill chip toggle with animated checkmark and accent tint (ported from Ref.html `.chip`).
pub fn chip_toggle(
    ui: &mut egui::Ui,
    id_salt: &str,
    selected: &mut bool,
    label: &str,
    p: &ThemePalette,
) -> bool {
    let font = egui::FontId::proportional(12.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE);
    let check_w = 13.0;
    let anim = ui
        .ctx()
        .animate_bool_with_time(Id::new(id_salt).with("chip"), *selected, 0.16);
    let extra_w = (check_w + 5.0) * anim;
    let desired = Vec2::new((galley.size().x + 22.0 + extra_w).max(52.0), 28.0);

    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);

    let pressed = response.is_pointer_button_down_on();
    let press_t = ui
        .ctx()
        .animate_bool_with_time(response.id.with("press"), pressed, 0.08);
    let draw_rect = rect.shrink(1.0 * press_t);

    let fill = if *selected {
        p.accent_tint
    } else if response.hovered() {
        p.bg_hover
    } else {
        p.bg_control
    };
    let border_col = if *selected { p.accent } else { p.border };
    let text_col = if *selected {
        p.accent
    } else if response.hovered() {
        p.text_primary
    } else {
        p.text_secondary
    };

    let radius = draw_rect.height() * 0.5;
    ui.painter().rect_filled(draw_rect, radius, fill);
    ui.painter().rect_stroke(
        draw_rect,
        radius,
        Stroke::new(1.0, border_col),
        egui::StrokeKind::Inside,
    );

    if anim > 0.05 {
        let cx = draw_rect.left() + 11.0;
        let cy = draw_rect.center().y;
        let check_col = Color32::from_rgba_unmultiplied(
            p.accent.r(),
            p.accent.g(),
            p.accent.b(),
            (255.0 * anim).round() as u8,
        );
        let stroke = Stroke::new(1.8, check_col);
        ui.painter().line_segment(
            [Pos2::new(cx, cy + 0.5), Pos2::new(cx + 3.0, cy + 3.5)],
            stroke,
        );
        ui.painter().line_segment(
            [Pos2::new(cx + 3.0, cy + 3.5), Pos2::new(cx + 8.5, cy - 3.0)],
            stroke,
        );
    }

    let text_x = draw_rect.center().x + extra_w * 0.35;
    ui.painter().text(
        Pos2::new(text_x, draw_rect.center().y),
        egui::Align2::CENTER_CENTER,
        label,
        font,
        text_col,
    );

    if response.clicked() {
        *selected = !*selected;
        true
    } else {
        false
    }
}

/// Custom dropdown selector with styled popup menu (ported from Ref.html `.dd`).
pub fn custom_dropdown(
    ui: &mut egui::Ui,
    id_salt: &str,
    selected: &mut String,
    options: &[&str],
    width: f32,
    p: &ThemePalette,
) -> bool {
    let mut changed = false;
    let popup_id = Id::new(id_salt).with("popup");
    let mut is_open = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(popup_id))
        .unwrap_or(false);

    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);

    if response.clicked() {
        is_open = !is_open;
    }

    let fill = if is_open || response.hovered() {
        p.bg_hover
    } else {
        p.bg_control
    };
    let border_col = if is_open { p.accent } else { p.border };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(9), fill);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(1.0, border_col),
        egui::StrokeKind::Inside,
    );

    ui.painter().text(
        Pos2::new(rect.left() + 12.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        selected.as_str(),
        egui::FontId::proportional(12.5),
        p.text_primary,
    );

    // Chevron arrow
    let ch_x = rect.right() - 16.0;
    let ch_y = rect.center().y;
    let ch_stroke = Stroke::new(1.6, p.text_secondary);
    if is_open {
        ui.painter()
            .line_segment([Pos2::new(ch_x - 4.0, ch_y + 2.0), Pos2::new(ch_x, ch_y - 2.0)], ch_stroke);
        ui.painter()
            .line_segment([Pos2::new(ch_x, ch_y - 2.0), Pos2::new(ch_x + 4.0, ch_y + 2.0)], ch_stroke);
    } else {
        ui.painter()
            .line_segment([Pos2::new(ch_x - 4.0, ch_y - 2.0), Pos2::new(ch_x, ch_y + 2.0)], ch_stroke);
        ui.painter()
            .line_segment([Pos2::new(ch_x, ch_y + 2.0), Pos2::new(ch_x + 4.0, ch_y - 2.0)], ch_stroke);
    }

    if is_open {
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            is_open = false;
        }

        let area_resp = egui::Area::new(popup_id.with("area"))
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::new(rect.left(), rect.bottom() + 6.0))
            .show(ui.ctx(), |ui| {
                Frame::NONE
                    .fill(p.bg_card)
                    .stroke(Stroke::new(1.0, p.border))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::same(5))
                    .show(ui, |ui| {
                        ui.set_width(width - 10.0);
                        egui::ScrollArea::vertical()
                            .max_height(210.0)
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                for &opt in options {
                                    let is_sel = selected == opt;
                                    let (item_rect, item_resp) = ui.allocate_exact_size(
                                        Vec2::new(ui.available_width(), 28.0),
                                        Sense::click(),
                                    );
                                    let item_resp =
                                        item_resp.on_hover_cursor(CursorIcon::PointingHand);

                                    if item_resp.hovered() {
                                        ui.painter().rect_filled(
                                            item_rect,
                                            CornerRadius::same(7),
                                            p.bg_control,
                                        );
                                    }

                                    ui.painter().text(
                                        Pos2::new(item_rect.left() + 10.0, item_rect.center().y),
                                        egui::Align2::LEFT_CENTER,
                                        opt,
                                        egui::FontId::proportional(12.5),
                                        if is_sel {
                                            p.text_primary
                                        } else {
                                            p.text_secondary
                                        },
                                    );

                                    if is_sel {
                                        ui.painter().circle_filled(
                                            Pos2::new(
                                                item_rect.right() - 12.0,
                                                item_rect.center().y,
                                            ),
                                            3.5,
                                            p.accent,
                                        );
                                    }

                                    if item_resp.clicked() {
                                        if selected != opt {
                                            *selected = opt.to_string();
                                            changed = true;
                                        }
                                        is_open = false;
                                    }
                                }
                            });
                    });
            });

        if ui.input(|i| i.pointer.any_click())
            && !response.hovered()
            && !area_resp.response.hovered()
        {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                if !area_resp.response.rect.contains(pos) && !rect.contains(pos) {
                    is_open = false;
                }
            }
        }
    }

    ui.ctx().data_mut(|d| d.insert_temp(popup_id, is_open));
    changed
}

/// Custom slider with value pill, accent fill track, and expanding halo thumb (ported from Ref.html `.sl`).
pub fn custom_slider(
    ui: &mut egui::Ui,
    id_salt: &str,
    value: &mut u8,
    min: u8,
    max: u8,
    p: &ThemePalette,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;

        let track_w = 130.0;
        let (track_rect, resp) =
            ui.allocate_exact_size(Vec2::new(track_w, 24.0), Sense::click_and_drag());
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);

        if resp.dragged() || resp.clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let t = ((pos.x - track_rect.left()) / track_rect.width()).clamp(0.0, 1.0);
                let new_val = (min as f32 + t * (max - min) as f32).round() as u8;
                if new_val != *value {
                    *value = new_val;
                    changed = true;
                }
            }
        }

        let frac = ((*value - min) as f32 / (max - min).max(1) as f32).clamp(0.0, 1.0);
        let bar = Rect::from_center_size(track_rect.center(), Vec2::new(track_w, 4.0));
        ui.painter().rect_filled(bar, 2.0, p.bg_control);

        let filled = Rect::from_min_max(bar.min, Pos2::new(bar.left() + bar.width() * frac, bar.max.y));
        ui.painter().rect_filled(filled, 2.0, p.accent);

        let thumb_center = Pos2::new(bar.left() + bar.width() * frac, bar.center().y);
        let active = resp.dragged() || resp.is_pointer_button_down_on();
        let hover_t = ui.ctx().animate_bool_with_time(
            Id::new(id_salt).with("hover"),
            resp.hovered() || active,
            0.12,
        );
        let active_t = ui
            .ctx()
            .animate_bool_with_time(Id::new(id_salt).with("active"), active, 0.12);

        if active_t > 0.05 {
            ui.painter()
                .circle_filled(thumb_center, 8.0 + 6.0 * active_t, p.accent_tint);
        }
        let thumb_r = 7.5 + 1.5 * hover_t + 1.0 * active_t;
        ui.painter().circle_filled(thumb_center, thumb_r, Color32::WHITE);

        // Value badge
        let badge_rect = ui.allocate_exact_size(Vec2::new(46.0, 24.0), Sense::hover()).0;
        ui.painter()
            .rect_filled(badge_rect, CornerRadius::same(7), p.bg_control);
        ui.painter().text(
            badge_rect.center(),
            egui::Align2::CENTER_CENTER,
            format!("{}%", *value),
            egui::FontId::proportional(12.0),
            if active {
                p.text_primary
            } else {
                p.text_secondary
            },
        );
    });
    changed
}

/// Styled single-line text field with focus ring and clear button (ported from Ref.html `.tf`).
pub fn text_field(
    ui: &mut egui::Ui,
    value: &mut String,
    hint: &str,
    width: f32,
    p: &ThemePalette,
) -> bool {
    let mut changed = false;
    let id = ui.make_persistent_id(hint);
    let has_focus = ui.ctx().memory(|m| m.has_focus(id));

    let fill = if has_focus { p.bg_card } else { p.bg_control };
    let stroke = if has_focus {
        Stroke::new(1.5, p.accent)
    } else {
        Stroke::new(1.0, p.border)
    };

    Frame::NONE
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(width);
            ui.horizontal(|ui| {
                let clr_w = if value.is_empty() { 0.0 } else { 24.0 };
                let edit = egui::TextEdit::singleline(value)
                    .id(id)
                    .hint_text(RichText::new(hint).color(p.text_secondary))
                    .frame(Frame::NONE)
                    .desired_width((width - clr_w - 6.0).max(60.0));
                if ui.add(edit).changed() {
                    changed = true;
                }

                if !value.is_empty() {
                    let (clr_rect, clr_resp) =
                        ui.allocate_exact_size(Vec2::new(20.0, 20.0), Sense::click());
                    let clr_resp = clr_resp.on_hover_cursor(CursorIcon::PointingHand);
                    let clr_bg = if clr_resp.hovered() {
                        p.bg_hover
                    } else {
                        p.border
                    };
                    ui.painter().circle_filled(clr_rect.center(), 9.0, clr_bg);
                    let x_col = if clr_resp.hovered() {
                        p.text_primary
                    } else {
                        p.text_secondary
                    };
                    let s = Stroke::new(1.5, x_col);
                    let c = clr_rect.center();
                    ui.painter()
                        .line_segment([Pos2::new(c.x - 3.5, c.y - 3.5), Pos2::new(c.x + 3.5, c.y + 3.5)], s);
                    ui.painter()
                        .line_segment([Pos2::new(c.x + 3.5, c.y - 3.5), Pos2::new(c.x - 3.5, c.y + 3.5)], s);

                    if clr_resp.clicked() {
                        value.clear();
                        changed = true;
                    }
                }
            });
        });

    changed
}

/// Sidebar navigation pill with hover and active states.
pub fn sidebar_nav_item(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    active: bool,
    p: &ThemePalette,
) -> bool {
    let desired = Vec2::new(ui.available_width(), 36.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);

    let fill = if active {
        p.nav_active_bg
    } else if response.hovered() {
        p.bg_control
    } else {
        Color32::TRANSPARENT
    };
    let stroke = if active {
        Stroke::new(1.2, p.nav_active_border)
    } else {
        Stroke::NONE
    };
    let text_col = if active || response.hovered() {
        p.text_primary
    } else {
        p.text_secondary
    };
    let icon_col = if active { p.accent } else { text_col };

    let radius = CornerRadius::same(9);
    ui.painter().rect_filled(rect, radius, fill);
    if stroke != Stroke::NONE {
        ui.painter()
            .rect_stroke(rect, radius, stroke, egui::StrokeKind::Inside);
    }

    ui.painter().text(
        Pos2::new(rect.left() + 14.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        icon,
        egui::FontId::proportional(14.0),
        icon_col,
    );
    ui.painter().text(
        Pos2::new(rect.left() + 36.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(13.5),
        text_col,
    );

    response.clicked()
}

/// Setting row with wrapped left text column so right-side controls never overlap.
pub fn setting_row(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: Option<&str>,
    right_reserve: f32,
    p: &ThemePalette,
    add_control: impl FnOnce(&mut egui::Ui),
) {
    let total_w = ui.available_width();
    let left_w = (total_w - right_reserve - 12.0).max(140.0);

    ui.horizontal(|ui| {
        ui.set_min_height(38.0);
        ui.allocate_ui_with_layout(
            Vec2::new(left_w, 0.0),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.set_max_width(left_w);
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add(
                    egui::Label::new(
                        RichText::new(title)
                            .size(13.5)
                            .color(p.text_primary)
                            .strong(),
                    )
                    .wrap(),
                );
                if let Some(sub) = subtitle {
                    ui.add(
                        egui::Label::new(
                            RichText::new(sub).size(11.5).color(p.text_secondary),
                        )
                        .wrap(),
                    );
                }
            },
        );
        ui.with_layout(Layout::right_to_left(Align::Center), add_control);
    });
}

pub fn row_divider(ui: &mut egui::Ui, p: &ThemePalette) {
    ui.add_space(6.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, p.divider);
    ui.add_space(6.0);
}

pub fn card_frame(p: &ThemePalette) -> Frame {
    Frame::NONE
        .fill(p.bg_card)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(16, 12))
}
