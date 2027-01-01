use super::{arrow_head_points, arrowhead_len, compute_stroke_coverage, Annotation};
use eframe::egui::{Color32, Pos2, Rect, Vec2};
use image::{Rgba, RgbaImage};
use windows::core::w;
use windows::Win32::Graphics::Gdi::*;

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
                max_width,
            } => {
                if !text.is_empty() {
                    rasterize_text_gdi(cropped, *pos + offset, text, *color, *font_size, *max_width);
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
    max_width: f32,
) {
    let wrap_w = max_width.ceil().clamp(32.0, 4096.0) as i32;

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

        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let draw_flags = DT_LEFT | DT_TOP | DT_NOPREFIX | DT_WORDBREAK | DT_EDITCONTROL;

        // Measure the exact wrapped bounding box before allocating the DIB so lines never clip.
        let mut calc_rc = windows::Win32::Foundation::RECT {
            left: 0,
            top: 0,
            right: wrap_w,
            bottom: 0,
        };
        DrawTextW(hdc_mem, &mut wide, &mut calc_rc, draw_flags | DT_CALCRECT);

        let est_w = (calc_rc.right.max(wrap_w) + 8).clamp(32, 4096);
        let est_h = (calc_rc.bottom + 8).clamp(24, 4096);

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
            SelectObject(hdc_mem, old_font);
            let _ = DeleteObject(hfont.into());
            let _ = DeleteDC(hdc_mem);
            let _ = ReleaseDC(None, hdc_screen);
            return;
        };

        let old_bm = SelectObject(hdc_mem, hbm.into());

        // Clear DIB to black (0)
        let byte_len = (est_w * est_h * 4) as usize;
        std::ptr::write_bytes(bits as *mut u8, 0, byte_len);

        SetBkMode(hdc_mem, TRANSPARENT);
        SetTextColor(hdc_mem, windows::Win32::Foundation::COLORREF(0x00FFFFFF));

        let mut rc = windows::Win32::Foundation::RECT {
            left: 0,
            top: 0,
            right: wrap_w,
            bottom: est_h,
        };
        DrawTextW(hdc_mem, &mut wide, &mut rc, draw_flags);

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
