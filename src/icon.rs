//! Procedural rasterizer for `peek_icon.svg` (256x256 coordinate space).
//! Used for both the Windows system tray icon (`HICON`) and the settings window icon.

use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, SetDIBits,
};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};

/// Blend `src` over `dst` using standard alpha compositing.
#[inline]
fn blend(dst: [u8; 4], src: [u8; 4], cov: f32) -> [u8; 4] {
    let a = (src[3] as f32 / 255.0) * cov.clamp(0.0, 1.0);
    if a <= 0.0 {
        return dst;
    }
    let inv = 1.0 - a;
    [
        (src[0] as f32 * a + dst[0] as f32 * inv).round() as u8,
        (src[1] as f32 * a + dst[1] as f32 * inv).round() as u8,
        (src[2] as f32 * a + dst[2] as f32 * inv).round() as u8,
        ((a + (dst[3] as f32 / 255.0) * inv) * 255.0).round() as u8,
    ]
}

#[inline]
fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t.clamp(0.0, 1.0)).round() as u8
}

#[inline]
fn sd_rounded_rect(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - hx + r;
    let qy = (py - cy).abs() - hy + r;
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let inside = qx.max(qy).min(0.0);
    outside + inside - r
}

#[inline]
fn sd_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let denom = bax * bax + bay * bay;
    let h = if denom > 0.0 {
        ((pax * bax + pay * bay) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dx = pax - bax * h;
    let dy = pay - bay * h;
    (dx * dx + dy * dy).sqrt()
}

#[inline]
fn sd_triangle(
    px: f32,
    py: f32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
) -> f32 {
    let d0 = sd_segment(px, py, x0, y0, x1, y1);
    let d1 = sd_segment(px, py, x1, y1, x2, y2);
    let d2 = sd_segment(px, py, x2, y2, x0, y0);
    let d = d0.min(d1).min(d2);

    let s0 = (x1 - x0) * (py - y0) - (y1 - y0) * (px - x0);
    let s1 = (x2 - x1) * (py - y1) - (y2 - y1) * (px - x1);
    let s2 = (x0 - x2) * (py - y2) - (y0 - y2) * (px - x2);
    let inside = (s0 >= 0.0 && s1 >= 0.0 && s2 >= 0.0) || (s0 <= 0.0 && s1 <= 0.0 && s2 <= 0.0);
    if inside {
        -d
    } else {
        d
    }
}

/// Generate `size x size` RGBA8 pixels matching `peek_icon.svg`.
pub fn generate_icon_rgba(size: u32) -> Vec<u8> {
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    let scale = 256.0 / size as f32;
    let aa = scale * 0.9;

    for y in 0..size {
        for x in 0..size {
            let px = (x as f32 + 0.5) * scale;
            let py = (y as f32 + 0.5) * scale;
            let t = ((px + py) / 512.0).clamp(0.0, 1.0);

            let mut col = [0u8; 4];

            // 1. Rounded slate background (#1E293B -> #0F172A)
            let bg_dist = sd_rounded_rect(px, py, 128.0, 128.0, 112.0, 112.0, 52.0);
            let bg_cov = (0.5 - bg_dist / aa).clamp(0.0, 1.0);
            if bg_cov > 0.0 {
                let bg = [
                    lerp_u8(0x1E, 0x0F, t),
                    lerp_u8(0x29, 0x17, t),
                    lerp_u8(0x3B, 0x2A, t),
                    255,
                ];
                col = blend(col, bg, bg_cov);
            }

            // 2. White L-shaped crop bracket: (76,48) -> (76,180) -> (208,180)
            let w_v = sd_segment(px, py, 76.0, 48.0, 76.0, 180.0);
            let w_h = sd_segment(px, py, 76.0, 180.0, 208.0, 180.0);
            let w_dist = w_v.min(w_h) - 8.5;
            let w_cov = (0.5 - w_dist / aa).clamp(0.0, 1.0);
            if w_cov > 0.0 {
                col = blend(col, [0xF8, 0xFA, 0xFC, 255], w_cov);
            }

            // 3. Orange L-shaped crop bracket: (48,76) -> (180,76) -> (180,208)
            let o_h = sd_segment(px, py, 48.0, 76.0, 180.0, 76.0);
            let o_v = sd_segment(px, py, 180.0, 76.0, 180.0, 208.0);
            let o_dist = o_h.min(o_v) - 8.5;
            let o_cov = (0.5 - o_dist / aa).clamp(0.0, 1.0);
            if o_cov > 0.0 {
                let orange = [
                    lerp_u8(0xFB, 0xEA, t),
                    lerp_u8(0x92, 0x58, t),
                    lerp_u8(0x3C, 0x0C, t),
                    255,
                ];
                col = blend(col, orange, o_cov);
            }

            // 4. Sun circle at (145, 106), r = 10
            let sun_dist = ((px - 145.0).powi(2) + (py - 106.0).powi(2)).sqrt() - 10.0;
            let sun_cov = (0.5 - sun_dist / aa).clamp(0.0, 1.0);
            if sun_cov > 0.0 {
                let orange = [
                    lerp_u8(0xFB, 0xEA, t),
                    lerp_u8(0x92, 0x58, t),
                    lerp_u8(0x3C, 0x0C, t),
                    255,
                ];
                col = blend(col, orange, sun_cov);
            }

            // 5. Back mountain peak (#94A3B8)
            let m2_dist = sd_triangle(px, py, 118.0, 156.0, 141.0, 122.0, 164.0, 156.0);
            let m2_cov = (0.5 - m2_dist / aa).clamp(0.0, 1.0);
            if m2_cov > 0.0 {
                col = blend(col, [0x94, 0xA3, 0xB8, 255], m2_cov);
            }

            // 6. Front mountain peak (#F8FAFC)
            let m1_dist = sd_triangle(px, py, 92.0, 156.0, 119.5, 112.0, 147.0, 156.0);
            let m1_cov = (0.5 - m1_dist / aa).clamp(0.0, 1.0);
            if m1_cov > 0.0 {
                col = blend(col, [0xF8, 0xFA, 0xFC, 255], m1_cov);
            }

            let idx = ((y * size + x) * 4) as usize;
            pixels[idx..idx + 4].copy_from_slice(&col);
        }
    }

    pixels
}

/// Create a Windows `HICON` from the Peek icon at the given size (e.g. 32).
pub fn create_hicon(size: u32) -> Option<HICON> {
    let rgba = generate_icon_rgba(size);
    let mut bgra = vec![0u8; rgba.len()];
    for (src, dst) in rgba.chunks_exact(4).zip(bgra.chunks_exact_mut(4)) {
        dst[0] = src[2];
        dst[1] = src[1];
        dst[2] = src[0];
        dst[3] = src[3];
    }

    unsafe {
        let hdc = CreateCompatibleDC(None);
        if hdc.is_invalid() {
            return None;
        }

        let hbm_color = CreateBitmap(size as i32, size as i32, 1, 32, None);
        if hbm_color.is_invalid() {
            let _ = DeleteDC(hdc);
            return None;
        }

        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size as i32,
                biHeight: -(size as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let _ = SetDIBits(
            Some(hdc),
            hbm_color,
            0,
            size,
            bgra.as_ptr() as *const _,
            &bi,
            DIB_RGB_COLORS,
        );

        let hbm_mask = CreateBitmap(size as i32, size as i32, 1, 1, None);
        if hbm_mask.is_invalid() {
            let _ = DeleteObject(hbm_color.into());
            let _ = DeleteDC(hdc);
            return None;
        }

        let icon_info = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };

        let hicon = CreateIconIndirect(&icon_info).ok();

        let _ = DeleteObject(hbm_color.into());
        let _ = DeleteObject(hbm_mask.into());
        let _ = DeleteDC(hdc);

        hicon
    }
}
