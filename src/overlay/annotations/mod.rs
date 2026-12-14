mod preview;
mod rasterize;

pub use preview::{draw_annotations_egui, HighlighterCache};
pub use rasterize::rasterize_annotations;

use eframe::egui::{Color32, Pos2, Vec2};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AnnotationTool {
    Pen,
    Arrow,
    Rect,
    Highlighter,
    Text,
    Pixelate,
}

#[derive(Clone)]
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
        max_width: f32,
    },
    Pixelate {
        rect: eframe::egui::Rect,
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
    (size * 3.0).round().clamp(6.0, 28.0) as u32
}

pub fn arrowhead_len(size: f32) -> f32 {
    10.0 + size * 2.2
}

pub fn highlighter_color(color: Color32) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 95)
}

pub(super) fn arrow_head_points(start: Pos2, end: Pos2, size: f32) -> Option<[Pos2; 3]> {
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

pub(super) fn compute_stroke_coverage(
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

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Rect;
    use image::{Rgba, RgbaImage};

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
