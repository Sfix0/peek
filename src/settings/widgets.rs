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

    pub fn for_theme(theme: &str, system_dark: bool) -> Self {
        match theme {
            "light" => Self::light(),
            "system" => {
                if system_dark {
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

/// Compact square icon-only button for toolbars and card footers.
pub fn icon_action_button(
    ui: &mut egui::Ui,
    icon: crate::icons::LucideIcon,
    tooltip: &str,
    active: bool,
    p: &ThemePalette,
) -> Response {
    let size = Vec2::new(30.0, 30.0);
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    response = response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tooltip);

    if ui.is_rect_visible(rect) {
        let (bg, border, fg) = if active {
            (p.accent, p.accent, Color32::WHITE)
        } else if response.is_pointer_button_down_on() {
            (p.bg_hover, p.border, p.text_primary)
        } else if response.hovered() {
            (p.bg_hover, p.border, p.text_primary)
        } else {
            (p.bg_control, p.border, p.text_secondary)
        };
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(7), bg);
        painter.rect_stroke(
            rect,
            CornerRadius::same(7),
            Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            icon.0,
            crate::icons::font_id(14.5),
            fg,
        );
    }
    response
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
pub fn toggle_switch(
    ui: &mut egui::Ui,
    id_salt: &str,
    on: &mut bool,
    p: &ThemePalette,
) -> Response {
    let desired_size = Vec2::new(46.0, 26.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response = response.on_hover_cursor(CursorIcon::PointingHand);

    if ui.is_rect_visible(rect) {
        let anim_id = Id::new(id_salt);
        let how_on = ui.ctx().animate_bool_responsive(anim_id, *on);
        let pressed = response.is_pointer_button_down_on();
        let press_t = ui
            .ctx()
            .animate_bool_with_time(anim_id.with("press"), pressed, 0.12);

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
            Pos2::new(btn_rect.center().x, btn_rect.center().y - 1.0),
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

fn paint_gradient_rect(
    ui: &egui::Ui,
    rect: Rect,
    radius: CornerRadius,
    top: Color32,
    bottom: Color32,
) {
    let mut mesh = egui::epaint::Mesh::default();
    let mut tess = egui::epaint::Tessellator::new(
        ui.ctx().pixels_per_point(),
        egui::epaint::TessellationOptions::default(),
        [0, 0],
        vec![],
    );
    tess.tessellate_rect(
        &egui::epaint::RectShape::filled(rect, radius, Color32::WHITE),
        &mut mesh,
    );
    let h = rect.height().max(1.0);
    for v in &mut mesh.vertices {
        let t = ((v.pos.y - rect.top()) / h).clamp(0.0, 1.0);
        let c = lerp_color(top, bottom, t);
        let cov = v.color.a() as f32 / 255.0;
        v.color = c.gamma_multiply(cov);
    }
    ui.painter().add(egui::Shape::mesh(mesh));
}

/// Custom button with subtle vertical gradient, hover highlight, press scale, and pointing-hand cursor (ported from Ref.html `.btn`).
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

    let enabled = ui.is_enabled();
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
    let response = if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    };

    if ui.is_rect_visible(rect) {
        let hovered = enabled && response.hovered();
        let pressed = enabled && response.is_pointer_button_down_on();
        let press_t = ui
            .ctx()
            .animate_bool_with_time(response.id.with("press"), pressed, 0.08);
        let draw_rect = rect.shrink(1.2 * press_t);

        let (top_col, bottom_col, stroke, text_col) = match kind {
            ButtonKind::Primary => {
                if !enabled {
                    (
                        p.bg_control,
                        p.bg_control,
                        Stroke::new(1.0, p.border),
                        p.text_secondary.gamma_multiply(0.55),
                    )
                } else {
                    let base = if hovered { p.accent_hover } else { p.accent };
                    (
                        lerp_color(base, Color32::WHITE, 0.14),
                        lerp_color(base, Color32::BLACK, 0.12),
                        Stroke::NONE,
                        Color32::WHITE,
                    )
                }
            }
            ButtonKind::Secondary => {
                let base = if hovered { p.bg_hover } else { p.bg_control };
                (
                    lerp_color(base, Color32::WHITE, 0.05),
                    lerp_color(base, Color32::BLACK, 0.08),
                    Stroke::new(1.0, p.border),
                    p.text_primary,
                )
            }
            ButtonKind::Ghost => {
                if hovered {
                    (
                        lerp_color(p.bg_control, Color32::WHITE, 0.04),
                        lerp_color(p.bg_control, Color32::BLACK, 0.06),
                        Stroke::NONE,
                        p.text_primary,
                    )
                } else {
                    (
                        Color32::TRANSPARENT,
                        Color32::TRANSPARENT,
                        Stroke::NONE,
                        p.text_secondary,
                    )
                }
            }
        };

        let radius = CornerRadius::same(9);
        if top_col != Color32::TRANSPARENT || bottom_col != Color32::TRANSPARENT {
            paint_gradient_rect(ui, draw_rect, radius, top_col, bottom_col);
        }
        if stroke != Stroke::NONE {
            ui.painter()
                .rect_stroke(draw_rect, radius, stroke, egui::StrokeKind::Inside);
        }
        ui.painter().text(
            Pos2::new(draw_rect.center().x, draw_rect.center().y - 1.0),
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
        Pos2::new(text_x, draw_rect.center().y - 1.0),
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

fn rotate_vec2(v: Vec2, angle: f32) -> Vec2 {
    let (sin, cos) = angle.sin_cos();
    Vec2::new(v.x * cos - v.y * sin, v.x * sin + v.y * cos)
}

fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Custom dropdown selector with an animated popup menu (ported from Ref.html `.dd`).
///
/// `options` holds `(value, label)` pairs, so the stored value and the displayed
/// text can differ (used for localized option names).
pub fn custom_dropdown(
    ui: &mut egui::Ui,
    id_salt: &str,
    selected: &mut String,
    options: &[(&str, &str)],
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

    // Both animations request repaints while they are running.
    let chevron_t = ui
        .ctx()
        .animate_bool_with_time(Id::new(id_salt).with("chevron"), is_open, 0.24);
    let open_t = ui
        .ctx()
        .animate_bool_with_time(Id::new(id_salt).with("expand"), is_open, 0.18);

    let current_label = options
        .iter()
        .find(|(value, _)| *value == selected.as_str())
        .map(|(_, label)| *label)
        .unwrap_or(selected.as_str());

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

    let label_clip = Rect::from_min_max(
        Pos2::new(rect.left() + 10.0, rect.top()),
        Pos2::new(rect.right() - 26.0, rect.bottom()),
    );
    ui.painter().with_clip_rect(label_clip).text(
        Pos2::new(rect.left() + 12.0, rect.center().y - 1.0),
        egui::Align2::LEFT_CENTER,
        current_label,
        egui::FontId::proportional(12.5),
        p.text_primary,
    );

    // Chevron rotates smoothly instead of swapping between two static glyphs.
    let ch_center = Pos2::new(rect.right() - 16.0, rect.center().y);
    let angle = chevron_t * std::f32::consts::PI;
    let ch_stroke = Stroke::new(1.6, p.text_secondary);
    let tip_l = ch_center + rotate_vec2(Vec2::new(-4.0, -2.0), angle);
    let tip_c = ch_center + rotate_vec2(Vec2::new(0.0, 2.0), angle);
    let tip_r = ch_center + rotate_vec2(Vec2::new(4.0, -2.0), angle);
    ui.painter().line_segment([tip_l, tip_c], ch_stroke);
    ui.painter().line_segment([tip_c, tip_r], ch_stroke);

    if open_t > 0.001 {
        let row_h = 30.0;
        let row_gap = 2.0;
        let pad = 5.0;
        let gap = 6.0;
        let max_menu_h = 210.0;
        let full_h = options.len() as f32 * row_h
            + options.len().saturating_sub(1) as f32 * row_gap
            + pad * 2.0;
        let content_h = full_h.min(max_menu_h);
        let screen = ui.ctx().content_rect();
        let below_y = rect.bottom() + gap;
        let above_y = rect.top() - gap - content_h;
        let open_upwards =
            below_y + content_h > screen.bottom() - 8.0 && above_y >= screen.top() + 8.0;
        let menu_top = if open_upwards { above_y } else { below_y };
        let menu_rect = Rect::from_min_size(
            Pos2::new(rect.left(), menu_top),
            Vec2::new(width, content_h),
        );

        // The menu is revealed by growing the clip rect, which produces the
        // "unfolding" effect instead of the panel simply appearing on top.
        let reveal = content_h * ease_out_cubic(open_t);
        let clip = if open_upwards {
            Rect::from_min_max(
                Pos2::new(menu_rect.left(), menu_rect.bottom() - reveal),
                menu_rect.max,
            )
        } else {
            Rect::from_min_max(menu_rect.min, Pos2::new(menu_rect.right(), menu_rect.top() + reveal))
        };

        egui::Area::new(popup_id.with("area"))
            .order(egui::Order::Foreground)
            .fixed_pos(menu_rect.min)
            .interactable(open_t > 0.5)
            .show(ui.ctx(), |ui| {
                ui.shrink_clip_rect(clip);
                Frame::NONE
                    .fill(p.bg_card)
                    .stroke(Stroke::new(1.0, p.border))
                    .corner_radius(CornerRadius::same(12))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 6],
                        blur: 18,
                        spread: 0,
                        color: Color32::from_black_alpha(70),
                    })
                    .inner_margin(Margin::same(5))
                    .show(ui, |ui| {
                        ui.set_width(width - pad * 2.0);
                        egui::ScrollArea::vertical()
                            .max_height(content_h - pad * 2.0)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = row_gap;
                                for (i, &(value, label)) in options.iter().enumerate() {
                                    let is_sel = selected == value;

                                    // Staggered slide-in: each row starts a bit
                                    // later and drops into place.
                                    let delay = i as f32 * 0.04;
                                    let item_t = ((open_t - delay) / (1.0 - delay).max(0.001))
                                        .clamp(0.0, 1.0);
                                    let dy = (1.0 - ease_out_cubic(item_t)) * -6.0;

                                    let (item_rect, item_resp) = ui.allocate_exact_size(
                                        Vec2::new(ui.available_width(), row_h),
                                        Sense::click(),
                                    );
                                    let item_rect =
                                        item_rect.translate(Vec2::new(0.0, dy));
                                    let item_resp =
                                        item_resp.on_hover_cursor(CursorIcon::PointingHand);

                                    if item_resp.hovered() {
                                        ui.painter().rect_filled(
                                            item_rect,
                                            CornerRadius::same(8),
                                            p.bg_control,
                                        );
                                    }

                                    ui.painter().text(
                                        Pos2::new(item_rect.left() + 10.0, item_rect.center().y - 1.0),
                                        egui::Align2::LEFT_CENTER,
                                        label,
                                        egui::FontId::proportional(12.5),
                                        if is_sel {
                                            p.text_primary
                                        } else {
                                            p.text_secondary
                                        },
                                    );

                                    if is_sel {
                                        let dot_t = ease_out_cubic(open_t);
                                        if dot_t > 0.01 {
                                            ui.painter().circle_filled(
                                                Pos2::new(
                                                    item_rect.right() - 12.0,
                                                    item_rect.center().y,
                                                ),
                                                3.5 * dot_t,
                                                p.accent,
                                            );
                                        }
                                    }

                                    if item_resp.clicked() && open_t > 0.5 {
                                        if selected != value {
                                            *selected = value.to_string();
                                            changed = true;
                                        }
                                        is_open = false;
                                    }
                                }
                            });
                    });
            });

        let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
        let clicked_outside = ui.input(|i| {
            i.pointer.any_click()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|pos| !rect.contains(pos) && !menu_rect.contains(pos))
        });
        if escape || clicked_outside {
            is_open = false;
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
    unit: &str,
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
        let badge_rect = ui.allocate_exact_size(Vec2::new(52.0, 24.0), Sense::hover()).0;
        ui.painter()
            .rect_filled(badge_rect, CornerRadius::same(7), p.bg_control);
        ui.painter().text(
            badge_rect.center(),
            egui::Align2::CENTER_CENTER,
            format!("{}{}", *value, unit),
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
    icon: crate::icons::LucideIcon,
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
        Pos2::new(rect.left() + 21.0, rect.center().y),
        egui::Align2::CENTER_CENTER,
        icon.0,
        crate::icons::font_id(17.0),
        icon_col,
    );
    ui.painter().text(
        Pos2::new(rect.left() + 38.0, rect.center().y - 1.0),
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
