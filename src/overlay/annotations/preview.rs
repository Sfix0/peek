use super::super::WindowRender;
use super::{arrow_head_points, arrowhead_len, compute_stroke_coverage, Annotation};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Stroke, Vec2};
use image::RgbaImage;

pub struct HighlighterCache {
    committed: Vec<(usize, Rect, egui::TextureHandle)>,
    in_progress: Option<(usize, Rect, egui::TextureHandle)>,
}

impl Default for HighlighterCache {
    fn default() -> Self {
        Self {
            committed: Vec::new(),
            in_progress: None,
        }
    }
}

impl HighlighterCache {
    #[allow(dead_code)]
    pub fn clear(&mut self) {
        self.committed.clear();
        self.in_progress = None;
    }

    pub fn sync_len(&mut self, len: usize) {
        if self.committed.len() > len {
            self.committed.truncate(len);
        }
    }
}

/// Draw all annotations onto the egui overlay painter, clipped to `sel`.
#[allow(clippy::too_many_arguments)]
pub fn draw_annotations_egui(
    ctx: &egui::Context,
    painter: &egui::Painter,
    sel: Rect,
    annotations: &[Annotation],
    in_progress: Option<&Annotation>,
    hl_cache: &mut HighlighterCache,
    desktop_img: &RgbaImage,
    window_render: Option<&WindowRender>,
    virtual_x: i32,
    virtual_y: i32,
) {
    hl_cache.sync_len(annotations.len());
    if in_progress.is_none() {
        hl_cache.in_progress = None;
    }

    let clipped = painter.with_clip_rect(sel);
    for (idx, ann) in annotations.iter().chain(in_progress.into_iter()).enumerate() {
        let is_in_progress = idx >= annotations.len();
        match ann {
            Annotation::Arrow {
                start,
                end,
                color,
                size,
            } => {
                if let Some(tri) = arrow_head_points(*start, *end, *size) {
                    let dir = (*end - *start).normalized();
                    let shaft_end =
                        *end - dir * (arrowhead_len(*size) * 0.65).min((*end - *start).length());
                    clipped.line_segment([*start, shaft_end], Stroke::new(*size, *color));
                    clipped.add(egui::Shape::convex_polygon(
                        tri.to_vec(),
                        *color,
                        Stroke::NONE,
                    ));
                }
            }
            Annotation::Rect {
                min,
                max,
                color,
                size,
            } => {
                let r = Rect::from_two_pos(*min, *max);
                clipped.rect_stroke(r, 0.0, Stroke::new(*size, *color), egui::StrokeKind::Middle);
            }
            Annotation::Stroke {
                points,
                color,
                width,
            } => {
                if color.a() < 255 {
                    draw_translucent_stroke_egui(
                        ctx,
                        &clipped,
                        points,
                        *color,
                        *width,
                        idx,
                        is_in_progress,
                        hl_cache,
                    );
                } else if points.len() == 1 {
                    clipped.circle_filled(points[0], *width * 0.5, *color);
                } else if points.len() >= 2 {
                    clipped.add(egui::Shape::line(
                        points.clone(),
                        Stroke::new(*width, *color),
                    ));
                }
            }
            Annotation::Text {
                pos,
                text,
                color,
                font_size,
                max_width,
            } => {
                if !text.is_empty() {
                    let mut job = egui::text::LayoutJob::simple(
                        text.clone(),
                        FontId::proportional(*font_size),
                        *color,
                        *max_width,
                    );
                    job.wrap.break_anywhere = false;
                    let galley = clipped.layout_job(job);
                    clipped.galley(*pos, galley, *color);
                }
            }
            Annotation::Pixelate { rect, block_size } => {
                draw_pixelate_egui(
                    &clipped,
                    *rect,
                    *block_size,
                    desktop_img,
                    window_render,
                    virtual_x,
                    virtual_y,
                );
            }
        }
    }
}

fn sample_source_pixel(
    x: i32,
    y: i32,
    desktop_img: &RgbaImage,
    window_render: Option<&WindowRender>,
    virtual_x: i32,
    virtual_y: i32,
) -> Option<[u8; 3]> {
    if let Some(render) = window_render {
        let wx = render.rect[0] - virtual_x;
        let wy = render.rect[1] - virtual_y;
        let rx = x - wx;
        let ry = y - wy;
        if rx >= 0
            && ry >= 0
            && (rx as u32) < render.image.width()
            && (ry as u32) < render.image.height()
        {
            let p = render.image.get_pixel(rx as u32, ry as u32);
            return Some([p[0], p[1], p[2]]);
        }
    }
    if x >= 0
        && y >= 0
        && (x as u32) < desktop_img.width()
        && (y as u32) < desktop_img.height()
    {
        let p = desktop_img.get_pixel(x as u32, y as u32);
        return Some([p[0], p[1], p[2]]);
    }
    None
}

fn draw_pixelate_egui(
    painter: &egui::Painter,
    rect: Rect,
    block_size: u32,
    desktop_img: &RgbaImage,
    window_render: Option<&WindowRender>,
    virtual_x: i32,
    virtual_y: i32,
) {
    let bs = block_size.max(2) as i32;
    let x0 = rect.min.x.floor() as i32;
    let y0 = rect.min.y.floor() as i32;
    let x1 = rect.max.x.ceil() as i32;
    let y1 = rect.max.y.ceil() as i32;

    let mut by = y0;
    while by < y1 {
        let bh = (y1 - by).min(bs);
        let mut bx = x0;
        while bx < x1 {
            let bw = (x1 - bx).min(bs);
            let mut r_sum = 0u32;
            let mut g_sum = 0u32;
            let mut b_sum = 0u32;
            let mut count = 0u32;

            // Sample up to 4 points per block for fast live preview
            let step_x = (bw / 2).max(1);
            let step_y = (bh / 2).max(1);
            let mut sy = by;
            while sy < by + bh {
                let mut sx = bx;
                while sx < bx + bw {
                    if let Some([r, g, b]) = sample_source_pixel(
                        sx,
                        sy,
                        desktop_img,
                        window_render,
                        virtual_x,
                        virtual_y,
                    ) {
                        r_sum += r as u32;
                        g_sum += g as u32;
                        b_sum += b as u32;
                        count += 1;
                    }
                    sx += step_x;
                }
                sy += step_y;
            }

            if count > 0 {
                let color = Color32::from_rgb(
                    (r_sum / count) as u8,
                    (g_sum / count) as u8,
                    (b_sum / count) as u8,
                );
                let cell = Rect::from_min_max(
                    Pos2::new(bx as f32, by as f32),
                    Pos2::new((bx + bw) as f32, (by + bh) as f32),
                );
                painter.rect_filled(cell, 0.0, color);
            }
            bx += bs;
        }
        by += bs;
    }
}

fn build_stroke_texture(
    ctx: &egui::Context,
    name: &str,
    points: &[Pos2],
    color: Color32,
    width: f32,
) -> Option<(Rect, egui::TextureHandle)> {
    let (x0, y0, bw, bh, cov_buf) = compute_stroke_coverage(points, width, None)?;
    let [sr, sg, sb, sa] = color.to_srgba_unmultiplied();
    let mut rgba = Vec::with_capacity(bw * bh * 4);
    for cov in cov_buf {
        let a = (sa as f32 * cov).round().clamp(0.0, 255.0) as u8;
        if a == 0 {
            rgba.extend_from_slice(&[0, 0, 0, 0]);
        } else {
            rgba.extend_from_slice(&[sr, sg, sb, a]);
        }
    }
    let color_img = egui::ColorImage::from_rgba_unmultiplied([bw, bh], &rgba);
    let tex = ctx.load_texture(name, color_img, egui::TextureOptions::LINEAR);
    let rect = Rect::from_min_size(
        Pos2::new(x0 as f32, y0 as f32),
        Vec2::new(bw as f32, bh as f32),
    );
    Some((rect, tex))
}

#[allow(clippy::too_many_arguments)]
fn draw_translucent_stroke_egui(
    ctx: &egui::Context,
    painter: &egui::Painter,
    points: &[Pos2],
    color: Color32,
    width: f32,
    idx: usize,
    is_in_progress: bool,
    cache: &mut HighlighterCache,
) {
    if points.is_empty() {
        return;
    }
    let len = points.len();
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));

    if is_in_progress {
        let needs_rebuild = cache
            .in_progress
            .as_ref()
            .is_none_or(|(cached_len, _, _)| *cached_len != len);
        if needs_rebuild {
            cache.in_progress = build_stroke_texture(ctx, "hl_in_progress", points, color, width)
                .map(|(r, t)| (len, r, t));
        }
        if let Some((_, rect, tex)) = &cache.in_progress {
            painter.image(tex.id(), *rect, uv, Color32::WHITE);
        }
    } else {
        while cache.committed.len() <= idx {
            // Fill slots for non-highlighter or uncached items only up to idx
            if cache.committed.len() == idx {
                if let Some((rect, tex)) =
                    build_stroke_texture(ctx, &format!("hl_{idx}"), points, color, width)
                {
                    cache.committed.push((len, rect, tex));
                }
                break;
            } else {
                // Placeholder slot for non-highlighter annotation at earlier index
                let empty = egui::ColorImage::from_rgba_unmultiplied([1, 1], &[0, 0, 0, 0]);
                let tex = ctx.load_texture(
                    format!("hl_empty_{}", cache.committed.len()),
                    empty,
                    egui::TextureOptions::NEAREST,
                );
                cache.committed.push((0, Rect::NOTHING, tex));
            }
        }
        if let Some((cached_len, rect, tex)) = cache.committed.get_mut(idx) {
            if *cached_len != len {
                if let Some((new_rect, new_tex)) =
                    build_stroke_texture(ctx, &format!("hl_{idx}"), points, color, width)
                {
                    *cached_len = len;
                    *rect = new_rect;
                    *tex = new_tex;
                }
            }
            if *cached_len > 0 {
                painter.image(tex.id(), *rect, uv, Color32::WHITE);
            }
        }
    }
}
