mod selection;
mod toolbar;

use crate::config::Config;
use crate::win_util::{capture_window_direct, WindowInfo};
use arboard::{Clipboard, ImageData};
use eframe::egui::{self, Color32, CursorIcon, Key, Pos2, Rect, Stroke, Vec2};
use image::RgbaImage;
use std::borrow::Cow;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::FindWindowW;

/// Direct (occlusion-independent) render of the selected window.
pub struct WindowRender {
    pub hwnd: HWND,
    pub image: RgbaImage,
    /// Screen-space rect the image belongs to.
    pub rect: [i32; 4],
    pub texture: Option<egui::TextureHandle>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DragHandle {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
    Move,
}

pub struct ScreenshotOverlay {
    pub config: Config,
    pub desktop_img: RgbaImage,
    pub virtual_x: i32,
    pub virtual_y: i32,
    pub virtual_w: u32,
    pub virtual_h: u32,
    pub windows: Vec<WindowInfo>,

    // Textures
    pub bg_texture: Option<egui::TextureHandle>,

    // Selection
    pub selection: Option<Rect>,
    pub is_dragging_new: bool,
    pub drag_start: Option<Pos2>,
    pub active_handle: Option<DragHandle>,
    pub handle_drag_pos: Option<Pos2>,

    // Window snapping
    pub snapped_window: Option<WindowInfo>,
    /// Occlusion-independent render of the snapped window (auto-captured).
    pub window_render: Option<WindowRender>,

    // Double click timing
    pub last_click_time: Option<Instant>,
    pub last_click_pos: Option<Pos2>,

    // Feedback message
    pub status_message: Option<(String, Instant)>,

    // Overlay state & toolbar interaction
    pub initialized: bool,
    pub overlay_hwnd: Option<HWND>,
    pub esc_was_down: bool,
    pub toolbar_rect: Option<Rect>,
    pub toolbar_anchor: Option<Pos2>,
}

impl ScreenshotOverlay {
    pub fn new(
        config: Config,
        desktop_img: RgbaImage,
        virtual_x: i32,
        virtual_y: i32,
        virtual_w: u32,
        virtual_h: u32,
        windows: Vec<WindowInfo>,
    ) -> Self {
        Self {
            config,
            desktop_img,
            virtual_x,
            virtual_y,
            virtual_w,
            virtual_h,
            windows,
            bg_texture: None,
            selection: None,
            is_dragging_new: false,
            drag_start: None,
            active_handle: None,
            handle_drag_pos: None,
            snapped_window: None,
            window_render: None,
            last_click_time: None,
            last_click_pos: None,
            status_message: None,
            initialized: false,
            overlay_hwnd: None,
            esc_was_down: crate::win_util::is_escape_key_down(),
            toolbar_rect: None,
            toolbar_anchor: None,
        }
    }

    fn copy_selection_to_clipboard(&mut self, ctx: &egui::Context) {
        if let Some(rect) = self.selection {
            if let Some(cropped) = self.crop_selection_image(rect) {
                let img_data = ImageData {
                    width: cropped.width() as usize,
                    height: cropped.height() as usize,
                    bytes: Cow::Borrowed(cropped.as_raw()),
                };

                let t = crate::i18n::tr_setting(&self.config.language);
                match Clipboard::new().and_then(|mut cb| cb.set_image(img_data)) {
                    Ok(()) => {
                        self.status_message = Some((t.ov_copied.to_string(), Instant::now()));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        std::process::exit(0);
                    }
                    Err(_) => {
                        self.status_message =
                            Some((t.ov_copy_failed.to_string(), Instant::now()));
                    }
                }
            }
        }
    }

    fn save_selection_to_file(&mut self, ctx: &egui::Context) {
        if let Some(rect) = self.selection {
            if let Some(cropped) = self.crop_selection_image(rect) {
                let ext = if self.config.image_format.eq_ignore_ascii_case("jpg")
                    || self.config.image_format.eq_ignore_ascii_case("jpeg")
                {
                    "jpg"
                } else {
                    "png"
                };

                let default_filename = crate::win_util::format_timestamp_filename(
                    &self.config.filename_prefix,
                    ext,
                );

                let t = crate::i18n::tr_setting(&self.config.language);
                let used_dialog = self.config.save_directory.trim().is_empty();
                let target_path = if !used_dialog {
                    let dir = PathBuf::from(self.config.save_directory.trim());
                    let _ = std::fs::create_dir_all(&dir);
                    Some(dir.join(&default_filename))
                } else {
                    // Hide the topmost overlay so the Windows "Save As..." dialog
                    // is visible and interactive in the foreground.
                    if let Some(hwnd) = self.overlay_hwnd {
                        crate::win_util::set_overlay_visible(hwnd, false);
                    }
                    crate::win_util::prompt_save_file(
                        &default_filename,
                        ext,
                        t.dlg_save_title,
                        t.dlg_all_files,
                    )
                };

                if let Some(filepath) = target_path {
                    let saved = if ext == "jpg" {
                        let rgb = image::DynamicImage::ImageRgba8(cropped).to_rgb8();
                        std::fs::File::create(&filepath).ok().is_some_and(|mut f| {
                            let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(
                                &mut f,
                                self.config.jpeg_quality.clamp(10, 100),
                            );
                            rgb.write_with_encoder(enc).is_ok()
                        })
                    } else {
                        cropped.save(&filepath).is_ok()
                    };

                    if saved {
                        self.status_message = Some((
                            format!("{}: {}", t.ov_saved_prefix, filepath.display()),
                            Instant::now(),
                        ));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        std::process::exit(0);
                    } else {
                        if used_dialog {
                            if let Some(hwnd) = self.overlay_hwnd {
                                crate::win_util::set_overlay_visible(hwnd, true);
                            }
                        }
                        self.status_message = Some((
                            format!("{}: {}", t.ov_save_failed_prefix, filepath.display()),
                            Instant::now(),
                        ));
                    }
                } else if used_dialog {
                    if let Some(hwnd) = self.overlay_hwnd {
                        crate::win_util::set_overlay_visible(hwnd, true);
                    }
                    self.is_dragging_new = false;
                    self.active_handle = None;
                    self.handle_drag_pos = None;
                }

                if used_dialog {
                    self.esc_was_down = crate::win_util::is_escape_key_down();
                }
            }
        }
    }

    /// Capture the snapped window directly (works behind other windows) and
    /// cache it as a texture for the preview.
    fn render_snapped_window(&mut self, ctx: &egui::Context) {
        let Some(win) = self.snapped_window.clone() else {
            return;
        };

        match capture_window_direct(win.hwnd) {
            Some((image, rect)) => {
                let color_img = egui::ColorImage::from_rgba_unmultiplied(
                    [image.width() as usize, image.height() as usize],
                    image.as_raw(),
                );
                let texture = ctx.load_texture(
                    "window_render",
                    color_img,
                    egui::TextureOptions::LINEAR,
                );

                self.window_render = Some(WindowRender {
                    hwnd: win.hwnd,
                    image,
                    rect,
                    texture: Some(texture),
                });

                let t = crate::i18n::tr_setting(&self.config.language);
                self.status_message = Some((t.ov_occluded_rendered.to_string(), Instant::now()));
            }
            None => {
                let t = crate::i18n::tr_setting(&self.config.language);
                self.window_render = None;
                self.status_message = Some((t.ov_render_failed.to_string(), Instant::now()));
            }
        }
    }
}

impl eframe::App for ScreenshotOverlay {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ctx.set_pixels_per_point(1.0);

        if !self.initialized {
            unsafe {
                if let Ok(hwnd) = FindWindowW(PCWSTR::null(), windows::core::w!("Peek Overlay")) {
                    if !hwnd.is_invalid() {
                        crate::win_util::lock_overlay_window(
                            hwnd,
                            self.virtual_x,
                            self.virtual_y,
                            self.virtual_w,
                            self.virtual_h,
                        );
                        self.overlay_hwnd = Some(hwnd);
                        self.initialized = true;
                    }
                }
            }
        }

        if self.bg_texture.is_none() {
            let color_img = egui::ColorImage::from_rgba_unmultiplied(
                [self.virtual_w as usize, self.virtual_h as usize],
                self.desktop_img.as_raw(),
            );
            self.bg_texture = Some(ctx.load_texture(
                "desktop_screenshot",
                color_img,
                egui::TextureOptions::LINEAR,
            ));
        }

        // Global key shortcuts (with edge-triggered GetAsyncKeyState fallback for Esc
        // in case Windows denied foreground focus to the overlay on launch)
        let esc_down = crate::win_util::is_escape_key_down();
        let esc_just_pressed = esc_down && !self.esc_was_down;
        self.esc_was_down = esc_down;

        if esc_just_pressed || ctx.input(|i| i.key_pressed(Key::Escape)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            std::process::exit(0);
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::C)) {
            self.copy_selection_to_clipboard(&ctx);
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::S)) {
            self.save_selection_to_file(&ctx);
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::A)) {
            self.selection = Some(Rect::from_min_max(
                Pos2::ZERO,
                Pos2::new(self.virtual_w as f32, self.virtual_h as f32),
            ));
            self.is_dragging_new = false;
            self.active_handle = None;
            self.snapped_window = None;
            self.window_render = None;
            self.toolbar_anchor = ctx.input(|i| i.pointer.hover_pos());
        }

        let painter = ctx.layer_painter(egui::LayerId::background());
        let screen_rect = ui.max_rect();

        if let Some(tex) = &self.bg_texture {
            painter.image(
                tex.id(),
                screen_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }

        let mask_color = Color32::from_black_alpha(140);
        if let Some(sel) = self.selection {
            let top_rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(screen_rect.max.x, sel.min.y));
            let bottom_rect = Rect::from_min_max(
                Pos2::new(0.0, sel.max.y),
                Pos2::new(screen_rect.max.x, screen_rect.max.y),
            );
            let left_rect = Rect::from_min_max(
                Pos2::new(0.0, sel.min.y),
                Pos2::new(sel.min.x, sel.max.y),
            );
            let right_rect = Rect::from_min_max(
                Pos2::new(sel.max.x, sel.min.y),
                Pos2::new(screen_rect.max.x, sel.max.y),
            );

            painter.rect_filled(top_rect, 0.0, mask_color);
            painter.rect_filled(bottom_rect, 0.0, mask_color);
            painter.rect_filled(left_rect, 0.0, mask_color);
            painter.rect_filled(right_rect, 0.0, mask_color);

            if let Some(render) = &self.window_render {
                if let Some(tex) = &render.texture {
                    let p0 = self.virt_to_egui(render.rect[0], render.rect[1]);
                    let p1 = self.virt_to_egui(render.rect[2], render.rect[3]);
                    let win_rect = Rect::from_min_max(p0, p1);
                    let visible = sel.intersect(win_rect);

                    if visible.is_positive() {
                        painter.with_clip_rect(visible).image(
                            tex.id(),
                            win_rect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }
                }
            }
        } else {
            painter.rect_filled(screen_rect, 0.0, mask_color);
        }

        let pointer_pos = ctx.input(|i| i.pointer.hover_pos());
        let mouse_down = ctx.input(|i| i.pointer.primary_down());
        let mouse_pressed = ctx.input(|i| i.pointer.primary_pressed());
        let mouse_released = ctx.input(|i| i.pointer.primary_released());

        let pointer_in_toolbar = pointer_pos.is_some_and(|p| {
            self.toolbar_rect
                .is_some_and(|tb| tb.expand(6.0).contains(p))
        }) || ctx.egui_wants_pointer_input()
            || ctx.is_pointer_over_egui();

        if self.selection.is_none() {
            ctx.set_cursor_icon(CursorIcon::Crosshair);
            self.draw_hint(&painter, screen_rect);
        } else if let Some(sel) = self.selection {
            if let Some(pos) = pointer_pos {
                if !pointer_in_toolbar {
                    if let Some(handle) =
                        self.active_handle.or_else(|| self.get_handle_at(pos, sel))
                    {
                        match handle {
                            DragHandle::TopLeft | DragHandle::BottomRight => {
                                ctx.set_cursor_icon(CursorIcon::ResizeNorthWest)
                            }
                            DragHandle::TopRight | DragHandle::BottomLeft => {
                                ctx.set_cursor_icon(CursorIcon::ResizeNorthEast)
                            }
                            DragHandle::Top | DragHandle::Bottom => {
                                ctx.set_cursor_icon(CursorIcon::ResizeVertical)
                            }
                            DragHandle::Left | DragHandle::Right => {
                                ctx.set_cursor_icon(CursorIcon::ResizeHorizontal)
                            }
                            DragHandle::Move => ctx.set_cursor_icon(CursorIcon::Move),
                        }
                    } else {
                        ctx.set_cursor_icon(CursorIcon::Crosshair);
                    }
                }
            }
        }

        if mouse_pressed && !pointer_in_toolbar {
            if let Some(pos) = pointer_pos {
                let now = Instant::now();
                let is_double_click = if let (Some(last_t), Some(last_p)) =
                    (self.last_click_time, self.last_click_pos)
                {
                    now.duration_since(last_t) < Duration::from_millis(350)
                        && (pos - last_p).length() < 10.0
                } else {
                    false
                };

                self.last_click_time = Some(now);
                self.last_click_pos = Some(pos);

                if is_double_click {
                    let (vx, vy) = self.egui_to_virt(pos);
                    let hit = self
                        .windows
                        .iter()
                        .find(|w| w.contains_point(vx, vy))
                        .cloned();

                    if let Some(win) = hit {
                        let p0 = self.virt_to_egui(win.rect[0], win.rect[1]);
                        let p1 = self.virt_to_egui(win.rect[2], win.rect[3]);
                        self.selection = Some(Rect::from_min_max(p0, p1));
                        self.snapped_window = Some(win.clone());
                        self.is_dragging_new = false;
                        self.active_handle = None;
                        self.window_render = None;
                        self.toolbar_anchor = Some(pos);

                        if win.is_occluded {
                            self.render_snapped_window(&ctx);
                        }

                        if self.config.auto_copy_on_double_click {
                            self.copy_selection_to_clipboard(&ctx);
                            return;
                        }
                    }
                } else if let Some(sel) = self.selection {
                    if let Some(handle) = self.get_handle_at(pos, sel) {
                        self.active_handle = Some(handle);
                        self.handle_drag_pos = Some(pos);
                    } else {
                        self.is_dragging_new = true;
                        self.drag_start = Some(pos);
                        self.selection = None;
                        self.toolbar_rect = None;
                        self.toolbar_anchor = None;
                        self.snapped_window = None;
                        self.window_render = None;
                    }
                } else {
                    self.is_dragging_new = true;
                    self.drag_start = Some(pos);
                    self.toolbar_rect = None;
                    self.toolbar_anchor = None;
                    self.snapped_window = None;
                    self.window_render = None;
                }
            }
        }

        if self.is_dragging_new && mouse_down {
            if let (Some(start), Some(curr)) = (self.drag_start, pointer_pos) {
                let min_x = start.x.min(curr.x);
                let min_y = start.y.min(curr.y);
                let max_x = start.x.max(curr.x);
                let max_y = start.y.max(curr.y);
                if (max_x - min_x) > 5.0 && (max_y - min_y) > 5.0 {
                    self.selection = Some(Rect::from_min_max(
                        Pos2::new(min_x, min_y),
                        Pos2::new(max_x, max_y),
                    ));
                }
            }
        }

        if let (Some(mut sel), Some(handle), Some(curr), Some(prev)) = (
            self.selection,
            self.active_handle,
            pointer_pos,
            self.handle_drag_pos,
        ) {
            if mouse_down {
                let delta = curr - prev;
                match handle {
                    DragHandle::TopLeft => {
                        sel.min.x = curr.x.min(sel.max.x - 10.0);
                        sel.min.y = curr.y.min(sel.max.y - 10.0);
                    }
                    DragHandle::Top => {
                        sel.min.y = curr.y.min(sel.max.y - 10.0);
                    }
                    DragHandle::TopRight => {
                        sel.max.x = curr.x.max(sel.min.x + 10.0);
                        sel.min.y = curr.y.min(sel.max.y - 10.0);
                    }
                    DragHandle::Right => {
                        sel.max.x = curr.x.max(sel.min.x + 10.0);
                    }
                    DragHandle::BottomRight => {
                        sel.max.x = curr.x.max(sel.min.x + 10.0);
                        sel.max.y = curr.y.max(sel.min.y + 10.0);
                    }
                    DragHandle::Bottom => {
                        sel.max.y = curr.y.max(sel.min.y + 10.0);
                    }
                    DragHandle::BottomLeft => {
                        sel.min.x = curr.x.min(sel.max.x - 10.0);
                        sel.max.y = curr.y.max(sel.min.y + 10.0);
                    }
                    DragHandle::Left => {
                        sel.min.x = curr.x.min(sel.max.x - 10.0);
                    }
                    DragHandle::Move => {
                        sel = sel.translate(delta);
                    }
                }
                self.selection = Some(sel);
                self.handle_drag_pos = Some(curr);
            }
        }

        if mouse_released {
            if self.selection.is_some() && (self.is_dragging_new || self.active_handle.is_some()) {
                if let Some(pos) = pointer_pos {
                    self.toolbar_anchor = Some(pos);
                }
            }
            self.is_dragging_new = false;
            self.active_handle = None;
            self.handle_drag_pos = None;
        }

        if let Some(sel) = self.selection {
            painter.rect_stroke(
                sel,
                0.0,
                Stroke::new(2.0, Color32::from_rgb(0, 180, 255)),
                egui::StrokeKind::Outside,
            );

            let handle_size = 8.0;
            let handles = [
                sel.left_top(),
                Pos2::new(sel.center().x, sel.top()),
                sel.right_top(),
                Pos2::new(sel.right(), sel.center().y),
                sel.right_bottom(),
                Pos2::new(sel.center().x, sel.bottom()),
                sel.left_bottom(),
                Pos2::new(sel.left(), sel.center().y),
            ];

            for h_pos in &handles {
                let h_rect = Rect::from_center_size(*h_pos, Vec2::splat(handle_size));
                painter.rect_filled(h_rect, 2.0, Color32::from_rgb(0, 180, 255));
                painter.rect_stroke(
                    h_rect,
                    2.0,
                    Stroke::new(1.0, Color32::WHITE),
                    egui::StrokeKind::Outside,
                );
            }

            let size_text = format!("{:.0} × {:.0} px", sel.width(), sel.height());
            painter.text(
                Pos2::new(sel.min.x, (sel.min.y - 20.0).max(5.0)),
                egui::Align2::LEFT_TOP,
                size_text,
                egui::FontId::proportional(13.0),
                Color32::from_rgb(0, 210, 255),
            );

            if !self.is_dragging_new && self.active_handle.is_none() {
                self.render_action_toolbar(&ctx, sel, screen_rect);
            } else {
                self.toolbar_rect = None;
            }
        }

        if let Some((msg, time)) = &self.status_message {
            if time.elapsed() < Duration::from_secs(3) {
                let center_top = Pos2::new(screen_rect.center().x, 40.0);
                painter.text(
                    center_top,
                    egui::Align2::CENTER_CENTER,
                    msg,
                    egui::FontId::proportional(18.0),
                    Color32::from_rgb(255, 230, 80),
                );
            }
        }

        ctx.request_repaint();
    }
}
