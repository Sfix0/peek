use super::{DragHandle, ScreenshotOverlay, WindowRender};
use eframe::egui::{Pos2, Rect};
use image::RgbaImage;

impl ScreenshotOverlay {
    /// Screen virtual coordinate to egui coordinate.
    pub(super) fn virt_to_egui(&self, vx: i32, vy: i32) -> Pos2 {
        Pos2::new((vx - self.virtual_x) as f32, (vy - self.virtual_y) as f32)
    }

    /// Egui coordinate to screen virtual coordinate.
    pub(super) fn egui_to_virt(&self, pos: Pos2) -> (i32, i32) {
        (
            pos.x as i32 + self.virtual_x,
            pos.y as i32 + self.virtual_y,
        )
    }

    pub(super) fn is_fullscreen_selection(&self, sel: Rect) -> bool {
        sel.min.x <= 2.0
            && sel.min.y <= 2.0
            && sel.max.x >= self.virtual_w as f32 - 2.0
            && sel.max.y >= self.virtual_h as f32 - 2.0
    }

    pub(super) fn get_handle_at(&self, pos: Pos2, sel: Rect) -> Option<DragHandle> {
        let handle_radius = 8.0;
        let check_hit = |hp: Pos2| (pos - hp).length() <= handle_radius;

        if check_hit(sel.left_top()) {
            return Some(DragHandle::TopLeft);
        }
        if check_hit(sel.right_top()) {
            return Some(DragHandle::TopRight);
        }
        if check_hit(sel.right_bottom()) {
            return Some(DragHandle::BottomRight);
        }
        if check_hit(sel.left_bottom()) {
            return Some(DragHandle::BottomLeft);
        }
        if check_hit(Pos2::new(sel.center().x, sel.top())) {
            return Some(DragHandle::Top);
        }
        if check_hit(Pos2::new(sel.right(), sel.center().y)) {
            return Some(DragHandle::Right);
        }
        if check_hit(Pos2::new(sel.center().x, sel.bottom())) {
            return Some(DragHandle::Bottom);
        }
        if check_hit(Pos2::new(sel.left(), sel.center().y)) {
            return Some(DragHandle::Left);
        }
        if sel.contains(pos) && !self.is_fullscreen_selection(sel) {
            return Some(DragHandle::Move);
        }
        None
    }

    pub(super) fn crop_selection_image(&self, rect: Rect) -> Option<RgbaImage> {
        let (vx0, vy0) = self.egui_to_virt(rect.min);
        let (vx1, vy1) = self.egui_to_virt(rect.max);

        let left = (vx0 - self.virtual_x).clamp(0, self.virtual_w as i32) as u32;
        let top = (vy0 - self.virtual_y).clamp(0, self.virtual_h as i32) as u32;
        let right = (vx1 - self.virtual_x).clamp(0, self.virtual_w as i32) as u32;
        let bottom = (vy1 - self.virtual_y).clamp(0, self.virtual_h as i32) as u32;

        let w = right.saturating_sub(left);
        let h = bottom.saturating_sub(top);

        if w == 0 || h == 0 {
            return None;
        }

        let mut cropped = RgbaImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let pixel = self.desktop_img.get_pixel(left + x, top + y);
                cropped.put_pixel(x, y, *pixel);
            }
        }

        if let Some(render) = &self.window_render {
            blit_window_render(
                &mut cropped,
                render,
                left as i32,
                top as i32,
                self.virtual_x,
                self.virtual_y,
            );
        }

        if !self.annotations.is_empty() {
            super::annotations::rasterize_annotations(
                &mut cropped,
                &self.annotations,
                left as i32,
                top as i32,
            );
        }

        Some(cropped)
    }
}

/// Mask out the four corners of a captured window image using anti-aliased
/// rounded-rectangle alpha so PNG exports have clean transparent corners.
pub(super) fn mask_rounded_corners(img: &mut RgbaImage, radius: f32) {
    if radius <= 0.5 {
        return;
    }
    let w = img.width();
    let h = img.height();
    let r = radius.min(w as f32 * 0.5).min(h as f32 * 0.5);
    let corner_span = (r.ceil() as u32 + 1).min(w / 2).min(h / 2);

    let corners = [
        (0u32, 0u32, r, r),
        (w - corner_span, 0u32, w as f32 - r, r),
        (0u32, h - corner_span, r, h as f32 - r),
        (w - corner_span, h - corner_span, w as f32 - r, h as f32 - r),
    ];

    for (x0, y0, cx, cy) in corners {
        for dy in 0..corner_span {
            let py = y0 + dy;
            for dx in 0..corner_span {
                let px = x0 + dx;
                // Only pixels in the outer quadrant relative to (cx, cy) are rounded.
                let ox = (px as f32 + 0.5) - cx;
                let oy = (py as f32 + 0.5) - cy;
                let in_outer = (x0 == 0 && ox < 0.0 || x0 > 0 && ox > 0.0)
                    && (y0 == 0 && oy < 0.0 || y0 > 0 && oy > 0.0);
                if !in_outer {
                    continue;
                }
                let dist = (ox * ox + oy * oy).sqrt();
                if dist > r + 0.5 {
                    img.get_pixel_mut(px, py)[3] = 0;
                } else if dist > r - 0.5 {
                    let cov = (r + 0.5 - dist).clamp(0.0, 1.0);
                    let p = img.get_pixel_mut(px, py);
                    p[3] = (p[3] as f32 * cov).round() as u8;
                }
            }
        }
    }
}

/// Copy the rendered window into the cropped screenshot.
fn blit_window_render(
    cropped: &mut RgbaImage,
    render: &WindowRender,
    crop_left: i32,
    crop_top: i32,
    virtual_x: i32,
    virtual_y: i32,
) {
    let win_w = render.image.width() as i32;
    let win_h = render.image.height() as i32;
    if win_w <= 0 || win_h <= 0 {
        return;
    }

    let win_x = render.rect[0] - virtual_x;
    let win_y = render.rect[1] - virtual_y;

    let crop_w = cropped.width() as i32;
    let crop_h = cropped.height() as i32;

    let x0 = (win_x - crop_left).max(0);
    let y0 = (win_y - crop_top).max(0);
    let x1 = (win_x + win_w - crop_left).min(crop_w);
    let y1 = (win_y + win_h - crop_top).min(crop_h);

    for y in y0..y1 {
        for x in x0..x1 {
            let sx = (x + crop_left - win_x) as u32;
            let sy = (y + crop_top - win_y) as u32;
            if sx < render.image.width() && sy < render.image.height() {
                cropped.put_pixel(
                    x as u32,
                    y as u32,
                    *render.image.get_pixel(sx, sy),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::win_util::WindowInfo;
    use image::Rgba;
    use windows::Win32::Foundation::HWND;

    fn overlay_with(desktop: RgbaImage) -> ScreenshotOverlay {
        let (w, h) = desktop.dimensions();
        ScreenshotOverlay::new(Config::default(), desktop, 0, 0, w, h, Vec::new())
    }

    fn fake_window(rect: [i32; 4]) -> WindowInfo {
        WindowInfo {
            hwnd: HWND(std::ptr::null_mut()),
            rect,
            is_occluded: true,
            is_minimized: false,
        }
    }

    fn fake_render(rect: [i32; 4], color: Rgba<u8>) -> WindowRender {
        let w = (rect[2] - rect[0]) as u32;
        let h = (rect[3] - rect[1]) as u32;
        WindowRender {
            hwnd: HWND(std::ptr::null_mut()),
            image: RgbaImage::from_pixel(w, h, color),
            rect,
            texture: None,
        }
    }

    #[test]
    fn occluded_render_lands_in_copied_image() {
        let mut o = overlay_with(RgbaImage::from_pixel(200, 200, Rgba([10, 10, 10, 255])));
        o.snapped_window = Some(fake_window([100, 50, 150, 90]));
        o.window_render = Some(fake_render([100, 50, 150, 90], Rgba([200, 20, 20, 255])));
        o.selection = Some(Rect::from_min_max(
            Pos2::new(100.0, 50.0),
            Pos2::new(150.0, 90.0),
        ));

        let cropped = o.crop_selection_image(o.selection.unwrap()).unwrap();

        assert_eq!(cropped.dimensions(), (50, 40));
        for (x, y) in [(0, 0), (49, 0), (0, 39), (49, 39), (25, 20)] {
            assert_eq!(cropped.get_pixel(x, y), &Rgba([200, 20, 20, 255]));
        }
    }

    #[test]
    fn render_is_clipped_to_a_smaller_selection() {
        let mut o = overlay_with(RgbaImage::from_pixel(200, 200, Rgba([10, 10, 10, 255])));
        o.snapped_window = Some(fake_window([100, 50, 150, 90]));
        o.window_render = Some(fake_render([100, 50, 150, 90], Rgba([200, 20, 20, 255])));
        o.selection = Some(Rect::from_min_max(
            Pos2::new(100.0, 50.0),
            Pos2::new(125.0, 90.0),
        ));

        let cropped = o.crop_selection_image(o.selection.unwrap()).unwrap();

        assert_eq!(cropped.dimensions(), (25, 40));
        assert_eq!(cropped.get_pixel(0, 0), &Rgba([200, 20, 20, 255]));
        assert_eq!(cropped.get_pixel(24, 39), &Rgba([200, 20, 20, 255]));
    }

    #[test]
    fn render_respects_virtual_screen_offset() {
        let mut o = ScreenshotOverlay::new(
            Config::default(),
            RgbaImage::from_pixel(200, 200, Rgba([10, 10, 10, 255])),
            -50,
            -20,
            200,
            200,
            Vec::new(),
        );
        o.snapped_window = Some(fake_window([50, 30, 100, 70]));
        o.window_render = Some(fake_render([50, 30, 100, 70], Rgba([200, 20, 20, 255])));
        o.selection = Some(Rect::from_min_max(
            Pos2::new(100.0, 50.0),
            Pos2::new(150.0, 90.0),
        ));

        let cropped = o.crop_selection_image(o.selection.unwrap()).unwrap();

        assert_eq!(cropped.dimensions(), (50, 40));
        assert_eq!(cropped.get_pixel(0, 0), &Rgba([200, 20, 20, 255]));
        assert_eq!(cropped.get_pixel(49, 39), &Rgba([200, 20, 20, 255]));
    }
}
