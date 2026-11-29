use super::WindowRender;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke, Vec2};
use image::{Rgba, RgbaImage};
use std::mem::size_of;
use windows::core::w;
use windows::Win32::Graphics::Gdi::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AnnotationTool {
    Arrow,
    Rect,
    Pen,
    Highlighter,
    Text,
    Pixelate,
}

#[derive(Clone, Debug)]
pub enum Annotation {
    Arrow {
        start: Pos2,
        end: Pos2,
        color: Color32,
        size: f32,
    },
    Rect {
        min: Pos2,
        max: Pos2,
        color: Color32,
        size: f32,
    },
    Stroke {
        points: Vec<Pos2>,
        color: Color32,
        width: f32,
    },
    Text {
        pos: Pos2,
        text: String,
        color: Color32,
        font_size: f32,
    },
    Pixelate {
        rect: Rect,
        block_size: u32,
    },
}

pub const PALETTE_COLORS: [Color32; 6] = [
    Color32::from_rgb(239, 68, 68),  // Red
    Color32::from_rgb(250, 204, 21), // Yellow
    Color32::from_rgb(34, 197, 94),  // Green
    Color32::from_rgb(59, 130, 246), // Blue
    Color32::WHITE,                  // White
    Color32::from_rgb(17, 24, 39),   // Black
];

pub const SIZE_PRESETS: [f32; 3] = [2.0, 4.0, 7.0];

pub fn highlighter_width(size: f32) -> f32 {
    size * 5.0
}

pub fn text_font_size(size: f32) -> f32 {
    12.0 + size * 3.0
}

pub fn pixelate_block_size(size: f32) -> u32 {
    (size * 3.0).round().clamp(4.0, 30.0) as u32
}

pub fn arrowhead_len(size: f32) -> f32 {
    10.0 + size * 2.5
}

pub fn highlighter_color(color: Color32) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 95)
}

fn arrow_head_points(start: Pos2, end: Pos2, size: f32) -> Option<[Pos2; 3]> {
    let dir = end - start;
    let len = dir.length();
    if len < 2.0 {
        return None;
    }
    let unit = dir / len;
    let perp = Vec2::new(-unit.y, unit.x);
    let head_len = arrowhead_len(size).min(len * 0.7);
    let head_half_w = head_len * 0.42;
    let base = end - unit * head_len;
    Some([end, base + perp * head_half_w, base - perp * head_half_w])
}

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
                    let shaft_end = *end - dir * (arrowhead_len(*size) * 0.65).min((*end - *start).length());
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
            } => {
                if !text.is_empty() {
                    clipped.text(
                        *pos,
                        Align2::LEFT_TOP,
                        text,
                        FontId::proportional(*font_size),
                        *color,
                    );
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

/// Rasterize all annotations onto `cropped` (whose top-left corresponds to `(crop_left, crop_top)` in egui coords).
pub fn rasterize_annotations(
    cropped: &mut RgbaImage,
    annotations: &[Annotation],
    crop_left: i32,
    crop_top: i32,
) {
    let offset = Vec2::new(-(crop_left as f32), -(crop_top as f32));
    for ann in annotations {
        match ann {
            Annotation::Pixelate { rect, block_size } => {
                let r = rect.translate(offset);
                rasterize_pixelate(cropped, r, *block_size);
            }
            Annotation::Stroke {
                points,
                color,
                width,
            } => {
                let shifted: Vec<Pos2> = points.iter().map(|p| *p + offset).collect();
                rasterize_stroke(cropped, &shifted, *color, *width);
            }
            Annotation::Rect {
                min,
                max,
                color,
                size,
            } => {
                let r = Rect::from_two_pos(*min + offset, *max + offset);
                let pts = [
                    r.left_top(),
                    r.right_top(),
                    r.right_bottom(),
                    r.left_bottom(),
                    r.left_top(),
                ];
                rasterize_stroke(cropped, &pts, *color, *size);
            }
            Annotation::Arrow {
                start,
                end,
                color,
                size,
            } => {
                let s = *start + offset;
                let e = *end + offset;
                if let Some(tri) = arrow_head_points(s, e, *size) {
                    let dir = (e - s).normalized();
                    let shaft_end = e - dir * (arrowhead_len(*size) * 0.65).min((e - s).length());
                    rasterize_stroke(cropped, &[s, shaft_end], *color, *size);
                    fill_triangle_aa(cropped, tri[0], tri[1], tri[2], *color);
                }
            }
            Annotation::Text {
                pos,
                text,
                color,
                font_size,
            } => {
                if !text.is_empty() {
                    rasterize_text_gdi(cropped, *pos + offset, text, *color, *font_size);
                }
            }
        }
    }
}

fn blend_pixel(img: &mut RgbaImage, x: i32, y: i32, color: Color32, coverage: f32) {
    if x < 0 || y < 0 || (x as u32) >= img.width() || (y as u32) >= img.height() {
        return;
    }
    let [sr, sg, sb, sa] = color.to_srgba_unmultiplied();
    let alpha = (sa as f32 / 255.0) * coverage.clamp(0.0, 1.0);
    if alpha <= 0.001 {
        return;
    }
    let dst = img.get_pixel_mut(x as u32, y as u32);
    let inv = 1.0 - alpha;
    dst[0] = (sr as f32 * alpha + dst[0] as f32 * inv).round() as u8;
    dst[1] = (sg as f32 * alpha + dst[1] as f32 * inv).round() as u8;
    dst[2] = (sb as f32 * alpha + dst[2] as f32 * inv).round() as u8;
    dst[3] = (dst[3] as f32 + (255.0 - dst[3] as f32) * alpha).round() as u8;
}

fn rasterize_pixelate(img: &mut RgbaImage, rect: Rect, block_size: u32) {
    let w = img.width() as i32;
    let h = img.height() as i32;
    let bs = block_size.max(2) as i32;
    let x0 = (rect.min.x.floor() as i32).clamp(0, w);
    let y0 = (rect.min.y.floor() as i32).clamp(0, h);
    let x1 = (rect.max.x.ceil() as i32).clamp(0, w);
    let y1 = (rect.max.y.ceil() as i32).clamp(0, h);

    let mut by = y0;
    while by < y1 {
        let bh = (y1 - by).min(bs);
        let mut bx = x0;
        while bx < x1 {
            let bw = (x1 - bx).min(bs);
            let mut r_sum = 0u64;
            let mut g_sum = 0u64;
            let mut b_sum = 0u64;
            let mut a_sum = 0u64;
            let count = (bw * bh) as u64;
            if count > 0 {
                for py in by..by + bh {
                    for px in bx..bx + bw {
                        let p = img.get_pixel(px as u32, py as u32);
                        r_sum += p[0] as u64;
                        g_sum += p[1] as u64;
                        b_sum += p[2] as u64;
                        a_sum += p[3] as u64;
                    }
                }
                let avg = Rgba([
                    (r_sum / count) as u8,
                    (g_sum / count) as u8,
                    (b_sum / count) as u8,
                    (a_sum / count) as u8,
                ]);
                for py in by..by + bh {
                    for px in bx..bx + bw {
                        img.put_pixel(px as u32, py as u32, avg);
                    }
                }
            }
            bx += bs;
        }
        by += bs;
    }
}

fn dist_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len_sq = ab.length_sq();
    if len_sq < 1e-6 {
        return (p - a).length();
    }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    let proj = a + ab * t;
    (p - proj).length()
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

fn compute_stroke_coverage(
    points: &[Pos2],
    width: f32,
    bounds: Option<(i32, i32)>,
) -> Option<(i32, i32, usize, usize, Vec<f32>)> {
    if points.is_empty() {
        return None;
    }
    let radius = (width * 0.5).max(0.5);
    let pad = radius.ceil() as i32 + 2;

    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for p in points {
        min_x = min_x.min(p.x);
        min_y = min_y.min(p.y);
        max_x = max_x.max(p.x);
        max_y = max_y.max(p.y);
    }

    let (x0, y0, x1, y1) = if let Some((max_w, max_h)) = bounds {
        (
            (min_x.floor() as i32 - pad).clamp(0, max_w),
            (min_y.floor() as i32 - pad).clamp(0, max_h),
            (max_x.ceil() as i32 + pad).clamp(0, max_w),
            (max_y.ceil() as i32 + pad).clamp(0, max_h),
        )
    } else {
        (
            min_x.floor() as i32 - pad,
            min_y.floor() as i32 - pad,
            max_x.ceil() as i32 + pad,
            max_y.ceil() as i32 + pad,
        )
    };

    let bw = (x1 - x0).max(0) as usize;
    let bh = (y1 - y0).max(0) as usize;
    if bw == 0 || bh == 0 {
        return None;
    }

    let mut cov_buf = vec![0.0f32; bw * bh];

    let mut stamp_segment = |a: Pos2, b: Pos2| {
        let sx0 = (a.x.min(b.x).floor() as i32 - pad).clamp(x0, x1);
        let sy0 = (a.y.min(b.y).floor() as i32 - pad).clamp(y0, y1);
        let sx1 = (a.x.max(b.x).ceil() as i32 + pad).clamp(x0, x1);
        let sy1 = (a.y.max(b.y).ceil() as i32 + pad).clamp(y0, y1);

        for py in sy0..sy1 {
            for px in sx0..sx1 {
                let d = dist_to_segment(Pos2::new(px as f32 + 0.5, py as f32 + 0.5), a, b);
                let cov = (radius + 0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let idx = (py - y0) as usize * bw + (px - x0) as usize;
                    if cov > cov_buf[idx] {
                        cov_buf[idx] = cov;
                    }
                }
            }
        }
    };

    if points.len() == 1 {
        stamp_segment(points[0], points[0]);
    } else {
        for win in points.windows(2) {
            stamp_segment(win[0], win[1]);
        }
    }

    Some((x0, y0, bw, bh, cov_buf))
}

/// Rasterize a polyline using a per-stroke max-coverage mask so translucent
/// strokes (highlighter) never double-darken at segment joints.
fn rasterize_stroke(img: &mut RgbaImage, points: &[Pos2], color: Color32, width: f32) {
    let Some((x0, y0, bw, bh, cov_buf)) =
        compute_stroke_coverage(points, width, Some((img.width() as i32, img.height() as i32)))
    else {
        return;
    };

    for row in 0..bh {
        for col in 0..bw {
            let cov = cov_buf[row * bw + col];
            if cov > 0.0 {
                blend_pixel(img, x0 + col as i32, y0 + row as i32, color, cov);
            }
        }
    }
}

fn edge_fn(a: Pos2, b: Pos2, c: Pos2) -> f32 {
    (c.x - a.x) * (b.y - a.y) - (c.y - a.y) * (b.x - a.x)
}

fn fill_triangle_aa(img: &mut RgbaImage, p0: Pos2, p1: Pos2, p2: Pos2, color: Color32) {
    let w = img.width() as i32;
    let h = img.height() as i32;
    let x0 = (p0.x.min(p1.x).min(p2.x).floor() as i32 - 1).clamp(0, w);
    let y0 = (p0.y.min(p1.y).min(p2.y).floor() as i32 - 1).clamp(0, h);
    let x1 = (p0.x.max(p1.x).max(p2.x).ceil() as i32 + 1).clamp(0, w);
    let y1 = (p0.y.max(p1.y).max(p2.y).ceil() as i32 + 1).clamp(0, h);

    // Ensure consistent winding
    let area = edge_fn(p0, p1, p2);
    if area.abs() < 1e-4 {
        return;
    }
    let (a, b, c) = if area > 0.0 {
        (p0, p1, p2)
    } else {
        (p0, p2, p1)
    };

    let l0 = (b - a).length().max(1.0);
    let l1 = (c - b).length().max(1.0);
    let l2 = (a - c).length().max(1.0);

    for py in y0..y1 {
        for px in x0..x1 {
            let p = Pos2::new(px as f32 + 0.5, py as f32 + 0.5);
            let d0 = edge_fn(a, b, p) / l0;
            let d1 = edge_fn(b, c, p) / l1;
            let d2 = edge_fn(c, a, p) / l2;
            let min_d = d0.min(d1).min(d2);
            let cov = (min_d + 0.5).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_pixel(img, px, py, color, cov);
            }
        }
    }
}

fn rasterize_text_gdi(
    img: &mut RgbaImage,
    pos: Pos2,
    text: &str,
    color: Color32,
    font_size: f32,
) {
    let lines: Vec<&str> = text.split('\n').collect();
    let max_chars = lines.iter().map(|l| l.chars().count()).max().unwrap_or(1);
    let est_w = ((max_chars as f32 * font_size * 0.8) as i32 + 32).clamp(32, 4096);
    let est_h = ((lines.len() as f32 * font_size * 1.4) as i32 + 16).clamp(24, 2048);

    unsafe {
        let hdc_screen = GetDC(None);
        if hdc_screen.is_invalid() {
            return;
        }
        let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
        if hdc_mem.is_invalid() {
            let _ = ReleaseDC(None, hdc_screen);
            return;
        }

        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: est_w,
                biHeight: -est_h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let Ok(hbm) = CreateDIBSection(Some(hdc_mem), &bi, DIB_RGB_COLORS, &mut bits, None, 0)
        else {
            let _ = DeleteDC(hdc_mem);
            let _ = ReleaseDC(None, hdc_screen);
            return;
        };

        let old_bm = SelectObject(hdc_mem, hbm.into());

        // Clear DIB to black (0)
        let byte_len = (est_w * est_h * 4) as usize;
        std::ptr::write_bytes(bits as *mut u8, 0, byte_len);

        let hfont = CreateFontW(
            -(font_size.round() as i32),
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            DEFAULT_PITCH.0 as u32,
            w!("Segoe UI"),
        );
        let old_font = SelectObject(hdc_mem, hfont.into());

        SetBkMode(hdc_mem, TRANSPARENT);
        SetTextColor(hdc_mem, windows::Win32::Foundation::COLORREF(0x00FFFFFF));

        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let mut rc = windows::Win32::Foundation::RECT {
            left: 0,
            top: 0,
            right: est_w,
            bottom: est_h,
        };
        DrawTextW(
            hdc_mem,
            &mut wide,
            &mut rc,
            DT_LEFT | DT_TOP | DT_NOPREFIX,
        );

        let _ = GdiFlush();

        let slice = std::slice::from_raw_parts(bits as *const u8, byte_len);
        let ox = pos.x.round() as i32;
        let oy = pos.y.round() as i32;

        for dy in 0..est_h {
            for dx in 0..est_w {
                let idx = ((dy * est_w + dx) * 4) as usize;
                // White text on black background: use max channel as coverage
                let lum = slice[idx].max(slice[idx + 1]).max(slice[idx + 2]);
                if lum > 0 {
                    blend_pixel(img, ox + dx, oy + dy, color, lum as f32 / 255.0);
                }
            }
        }

        SelectObject(hdc_mem, old_font);
        let _ = DeleteObject(hfont.into());
        SelectObject(hdc_mem, old_bm);
        let _ = DeleteObject(hbm.into());
        let _ = DeleteDC(hdc_mem);
        let _ = ReleaseDC(None, hdc_screen);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlighter_does_not_double_darken_overlapping_segments() {
        let mut img = RgbaImage::from_pixel(40, 40, Rgba([255, 255, 255, 255]));
        let color = highlighter_color(Color32::from_rgb(255, 0, 0));
        let ann = Annotation::Stroke {
            points: vec![
                Pos2::new(10.0, 20.0),
                Pos2::new(20.0, 20.0),
                Pos2::new(15.0, 20.0),
                Pos2::new(30.0, 20.0),
            ],
            color,
            width: 8.0,
        };
        rasterize_annotations(&mut img, &[ann], 0, 0);

        let p_mid = img.get_pixel(15, 20);
        let p_end = img.get_pixel(25, 20);
        assert_eq!(p_mid, p_end);
        assert!(p_mid[0] == 255 && p_mid[1] < 200);
    }

    #[test]
    fn pixelate_averages_block_pixels() {
        let mut img = RgbaImage::from_pixel(20, 20, Rgba([0, 0, 0, 255]));
        for y in 0..10 {
            for x in 0..10 {
                let v = if (x + y) % 2 == 0 { 200 } else { 100 };
                img.put_pixel(x, y, Rgba([v, v, v, 255]));
            }
        }
        let ann = Annotation::Pixelate {
            rect: Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(10.0, 10.0)),
            block_size: 10,
        };
        rasterize_annotations(&mut img, &[ann], 0, 0);
        assert_eq!(img.get_pixel(0, 0), &Rgba([150, 150, 150, 255]));
        assert_eq!(img.get_pixel(9, 9), &Rgba([150, 150, 150, 255]));
    }
}
