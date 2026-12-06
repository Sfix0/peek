use image::{imageops, Rgba, RgbaImage};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, SIZE};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject,
    GetTextExtentPoint32W, SelectObject, SetBkMode, SetTextColor, TextOutW, ANTIALIASED_QUALITY,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH,
    DIB_RGB_COLORS, FF_DONTCARE, FW_NORMAL, FW_SEMIBOLD, HFONT, OUT_DEFAULT_PRECIS, TRANSPARENT,
};

const TOP_MARGIN: u32 = 46;
const LEFT_MARGIN: u32 = 58;
const RIGHT_MARGIN: u32 = 14;
const BOTTOM_MARGIN: u32 = 12;

const BG_COLOR: Rgba<u8> = Rgba([24, 24, 30, 255]);
const BORDER_COLOR: Rgba<u8> = Rgba([75, 82, 98, 255]);
const TEXT_COLOR: Rgba<u8> = Rgba([230, 236, 245, 255]);
const RULER_TEXT_COLOR: Rgba<u8> = Rgba([185, 194, 212, 255]);
const ACCENT_COLOR: Rgba<u8> = Rgba([80, 210, 255, 255]);
const TICK_COLOR: Rgba<u8> = Rgba([120, 130, 150, 255]);

const MAJOR_LINE_COLOR: [u8; 4] = [0, 210, 255, 90];
const MINOR_LINE_COLOR: [u8; 4] = [0, 210, 255, 34];

/// Choose a clean grid step (in pixels) automatically based on image dimensions,
/// aiming for roughly 6–10 divisions along the shorter side.
pub fn auto_grid_step(width: u32, height: u32) -> u32 {
    let min_dim = width.min(height).max(1);
    let ideal = min_dim / 8;
    const CANDIDATES: [u32; 7] = [25, 50, 100, 150, 200, 250, 500];
    *CANDIDATES
        .iter()
        .min_by_key(|&&c| c.abs_diff(ideal))
        .unwrap_or(&100)
}

/// Wrap `screenshot` in a dark ruler canvas showing dimensions, global origin,
/// X/Y coordinate rulers with smooth native fonts, and an alpha-blended pixel grid.
pub fn render_grid_canvas(
    screenshot: &RgbaImage,
    step: u32,
    origin: (i32, i32),
) -> RgbaImage {
    let step = step.max(10);
    let orig_w = screenshot.width();
    let orig_h = screenshot.height();

    let canvas_w = LEFT_MARGIN + orig_w + RIGHT_MARGIN;
    let canvas_h = TOP_MARGIN + orig_h + BOTTOM_MARGIN;

    let mut canvas = RgbaImage::from_pixel(canvas_w, canvas_h, BG_COLOR);

    // Copy screenshot into the canvas interior
    imageops::overlay(&mut canvas, screenshot, LEFT_MARGIN as i64, TOP_MARGIN as i64);

    // Draw 1px border around the screenshot area
    draw_rect_outline(
        &mut canvas,
        LEFT_MARGIN - 1,
        TOP_MARGIN - 1,
        orig_w + 2,
        orig_h + 2,
        BORDER_COLOR,
    );

    // Draw minor grid lines (half-step) if step is large enough
    if step >= 80 {
        let half = step / 2;
        let mut x = half;
        while x < orig_w {
            if x % step != 0 {
                blend_vline(&mut canvas, LEFT_MARGIN + x, TOP_MARGIN, orig_h, MINOR_LINE_COLOR);
            }
            x += half;
        }
        let mut y = half;
        while y < orig_h {
            if y % step != 0 {
                blend_hline(&mut canvas, LEFT_MARGIN, TOP_MARGIN + y, orig_w, MINOR_LINE_COLOR);
            }
            y += half;
        }
    }

    // Draw major grid lines over the screenshot
    let mut x = step;
    while x < orig_w {
        blend_vline(&mut canvas, LEFT_MARGIN + x, TOP_MARGIN, orig_h, MAJOR_LINE_COLOR);
        x += step;
    }
    let mut y = step;
    while y < orig_h {
        blend_hline(&mut canvas, LEFT_MARGIN, TOP_MARGIN + y, orig_w, MAJOR_LINE_COLOR);
        y += step;
    }

    let font_header = GdiFont::new("Segoe UI", 16, true);
    let font_ruler = GdiFont::new("Consolas", 13, false);

    // Header metadata in top-left of the canvas
    let size_text = format!("{orig_w}×{orig_h}");
    let pos_text = format!("@({}, {})", origin.0, origin.1);
    let step_text = format!("grid: {step}px");

    let header_y = 4;
    let mut hx = LEFT_MARGIN;
    hx += font_header.draw_text(&mut canvas, hx, header_y, &size_text, ACCENT_COLOR) + 12;
    hx += font_header.draw_text(&mut canvas, hx, header_y, &pos_text, TEXT_COLOR) + 12;
    let (step_w, _) = font_header.measure(&step_text);
    if hx + step_w < canvas_w {
        font_header.draw_text(&mut canvas, hx, header_y, &step_text, RULER_TEXT_COLOR);
    }

    // X-axis ruler ticks and labels
    let ruler_x_y = 24;
    let mut last_x_end: u32 = 0;
    let mut gx = 0;
    while gx <= orig_w {
        let cx = LEFT_MARGIN + gx;
        if cx < canvas_w {
            for ty in (TOP_MARGIN - 6)..(TOP_MARGIN - 1) {
                canvas.put_pixel(cx, ty, TICK_COLOR);
            }
        }
        let label = gx.to_string();
        let (lw, _) = font_ruler.measure(&label);
        let lx = if gx == 0 {
            LEFT_MARGIN
        } else {
            cx.saturating_sub(lw / 2)
        };
        if lx >= last_x_end && lx + lw <= canvas_w {
            let color = if gx == 0 { ACCENT_COLOR } else { RULER_TEXT_COLOR };
            font_ruler.draw_text(&mut canvas, lx, ruler_x_y, &label, color);
            last_x_end = lx + lw + 6;
        }
        gx += step;
    }

    // Y-axis ruler ticks and labels
    let mut last_y_end: u32 = TOP_MARGIN;
    let mut gy = 0;
    while gy <= orig_h {
        let cy = TOP_MARGIN + gy;
        if cy < canvas_h {
            for tx in (LEFT_MARGIN - 6)..(LEFT_MARGIN - 1) {
                canvas.put_pixel(tx, cy, TICK_COLOR);
            }
        }
        let label = gy.to_string();
        let (lw, lh) = font_ruler.measure(&label);
        let lx = (LEFT_MARGIN - 8).saturating_sub(lw);
        let ly = if gy == 0 {
            TOP_MARGIN
        } else {
            cy.saturating_sub(lh / 2)
        };
        if ly >= last_y_end && ly + lh <= canvas_h {
            let color = if gy == 0 { ACCENT_COLOR } else { RULER_TEXT_COLOR };
            font_ruler.draw_text(&mut canvas, lx, ly, &label, color);
            last_y_end = ly + lh + 4;
        }
        gy += step;
    }

    canvas
}

struct GdiFont {
    hfont: HFONT,
}

impl GdiFont {
    fn new(face: &str, height_px: i32, bold: bool) -> Self {
        let face_wide: Vec<u16> = face.encode_utf16().chain(std::iter::once(0)).collect();
        let weight = if bold { FW_SEMIBOLD.0 } else { FW_NORMAL.0 } as i32;
        let hfont = unsafe {
            CreateFontW(
                -height_px,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
                PCWSTR(face_wide.as_ptr()),
            )
        };
        Self { hfont }
    }

    fn measure(&self, text: &str) -> (u32, u32) {
        let wide: Vec<u16> = text.encode_utf16().collect();
        if wide.is_empty() {
            return (0, 0);
        }
        unsafe {
            let hdc = CreateCompatibleDC(None);
            let old = SelectObject(hdc, self.hfont.into());
            let mut size = SIZE::default();
            let _ = GetTextExtentPoint32W(hdc, &wide, &mut size);
            SelectObject(hdc, old);
            let _ = DeleteDC(hdc);
            (size.cx.max(0) as u32, size.cy.max(0) as u32)
        }
    }

    /// Render anti-aliased text onto `canvas` at `(x, y)` and return its pixel width.
    fn draw_text(&self, canvas: &mut RgbaImage, x: u32, y: u32, text: &str, color: Rgba<u8>) -> u32 {
        let wide: Vec<u16> = text.encode_utf16().collect();
        if wide.is_empty() {
            return 0;
        }
        let (w, h) = self.measure(text);
        if w == 0 || h == 0 {
            return 0;
        }

        unsafe {
            let hdc = CreateCompatibleDC(None);
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32), // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            let hbmp = match CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(b) if !bits.is_null() => b,
                _ => {
                    let _ = DeleteDC(hdc);
                    return w;
                }
            };

            let old_bmp = SelectObject(hdc, hbmp.into());
            let old_font = SelectObject(hdc, self.hfont.into());

            // Pre-fill DIB with BG_COLOR (BGRA layout in memory)
            let pixel_count = (w * h) as usize;
            let buf = std::slice::from_raw_parts_mut(bits as *mut u8, pixel_count * 4);
            for px in buf.chunks_exact_mut(4) {
                px[0] = BG_COLOR[2];
                px[1] = BG_COLOR[1];
                px[2] = BG_COLOR[0];
                px[3] = 255;
            }

            SetBkMode(hdc, TRANSPARENT);
            let cref = (color[0] as u32) | ((color[1] as u32) << 8) | ((color[2] as u32) << 16);
            SetTextColor(hdc, COLORREF(cref));
            let _ = TextOutW(hdc, 0, 0, &wide);

            // Copy rendered pixels onto canvas
            for row in 0..h {
                let cy = y + row;
                if cy >= canvas.height() {
                    break;
                }
                for col in 0..w {
                    let cx = x + col;
                    if cx >= canvas.width() {
                        break;
                    }
                    let idx = ((row * w + col) * 4) as usize;
                    let b = buf[idx];
                    let g = buf[idx + 1];
                    let r = buf[idx + 2];
                    if r != BG_COLOR[0] || g != BG_COLOR[1] || b != BG_COLOR[2] {
                        canvas.put_pixel(cx, cy, Rgba([r, g, b, 255]));
                    }
                }
            }

            SelectObject(hdc, old_font);
            SelectObject(hdc, old_bmp);
            let _ = DeleteObject(hbmp.into());
            let _ = DeleteDC(hdc);
        }

        w
    }
}

impl Drop for GdiFont {
    fn drop(&mut self) {
        if !self.hfont.is_invalid() {
            unsafe {
                let _ = DeleteObject(self.hfont.into());
            }
        }
    }
}

fn draw_rect_outline(img: &mut RgbaImage, x: u32, y: u32, w: u32, h: u32, color: Rgba<u8>) {
    let max_x = (x + w).min(img.width());
    let max_y = (y + h).min(img.height());
    for px in x..max_x {
        if y < img.height() {
            img.put_pixel(px, y, color);
        }
        if max_y > 0 && max_y - 1 < img.height() {
            img.put_pixel(px, max_y - 1, color);
        }
    }
    for py in y..max_y {
        if x < img.width() {
            img.put_pixel(x, py, color);
        }
        if max_x > 0 && max_x - 1 < img.width() {
            img.put_pixel(max_x - 1, py, color);
        }
    }
}

fn blend_pixel(dst: &mut Rgba<u8>, src: [u8; 4]) {
    let a = src[3] as u32;
    let inv = 255 - a;
    dst[0] = ((src[0] as u32 * a + dst[0] as u32 * inv) / 255) as u8;
    dst[1] = ((src[1] as u32 * a + dst[1] as u32 * inv) / 255) as u8;
    dst[2] = ((src[2] as u32 * a + dst[2] as u32 * inv) / 255) as u8;
    dst[3] = 255;
}

fn blend_vline(img: &mut RgbaImage, x: u32, y_start: u32, len: u32, color: [u8; 4]) {
    if x >= img.width() {
        return;
    }
    let y_end = (y_start + len).min(img.height());
    for y in y_start..y_end {
        blend_pixel(img.get_pixel_mut(x, y), color);
    }
}

fn blend_hline(img: &mut RgbaImage, x_start: u32, y: u32, len: u32, color: [u8; 4]) {
    if y >= img.height() {
        return;
    }
    let x_end = (x_start + len).min(img.width());
    for x in x_start..x_end {
        blend_pixel(img.get_pixel_mut(x, y), color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_step_scales_with_dimensions() {
        assert_eq!(auto_grid_step(320, 240), 25);
        assert_eq!(auto_grid_step(800, 480), 50);
        assert_eq!(auto_grid_step(1280, 800), 100);
        assert_eq!(auto_grid_step(1920, 1080), 150);
        assert_eq!(auto_grid_step(3840, 2160), 250);
    }

    #[test]
    fn grid_canvas_dimensions_and_origin() {
        let src = RgbaImage::from_pixel(320, 240, Rgba([255, 255, 255, 255]));
        let out = render_grid_canvas(&src, 100, (100, 50));
        assert_eq!(out.width(), LEFT_MARGIN + 320 + RIGHT_MARGIN);
        assert_eq!(out.height(), TOP_MARGIN + 240 + BOTTOM_MARGIN);
        assert_eq!(*out.get_pixel(0, 0), BG_COLOR);
        assert_eq!(
            *out.get_pixel(LEFT_MARGIN + 10, TOP_MARGIN + 10),
            Rgba([255, 255, 255, 255])
        );
        assert_ne!(
            *out.get_pixel(LEFT_MARGIN + 100, TOP_MARGIN + 10),
            Rgba([255, 255, 255, 255])
        );
    }

    #[test]
    fn grid_canvas_handles_tiny_image() {
        let src = RgbaImage::from_pixel(10, 10, Rgba([0, 0, 0, 255]));
        let out = render_grid_canvas(&src, 100, (-1920, 0));
        assert_eq!(out.width(), LEFT_MARGIN + 10 + RIGHT_MARGIN);
        assert_eq!(out.height(), TOP_MARGIN + 10 + BOTTOM_MARGIN);
    }
}
