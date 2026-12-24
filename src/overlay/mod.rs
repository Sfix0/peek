mod annotations;
mod selection;
mod toolbar;

use crate::config::Config;
use crate::win_util::{capture_window_direct, WindowInfo};
use annotations::{Annotation, AnnotationTool, HighlighterCache, PALETTE_COLORS};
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
    pub ctrl_c_was_down: bool,
    pub ctrl_s_was_down: bool,
    pub ctrl_a_was_down: bool,
    pub ctrl_z_was_down: bool,
    pub toolbar_rect: Option<Rect>,
    pub tools_toolbar_rect: Option<Rect>,
    pub color_popup_rect: Option<Rect>,

    // Annotations
    pub annotations: Vec<Annotation>,
    pub active_tool: Option<AnnotationTool>,
    pub stroke_color: Color32,
    pub tool_size: f32,
    pub in_progress_annotation: Option<Annotation>,
    pub pending_text: Option<(Pos2, String)>,
    pub pending_text_just_opened: bool,
    pub color_picker_open: bool,
    pub hl_cache: HighlighterCache,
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
            ctrl_c_was_down: crate::win_util::is_ctrl_key_down(b'C'),
            ctrl_s_was_down: crate::win_util::is_ctrl_key_down(b'S'),
            ctrl_a_was_down: crate::win_util::is_ctrl_key_down(b'A'),
            ctrl_z_was_down: crate::win_util::is_ctrl_key_down(b'Z'),
            toolbar_rect: None,
            tools_toolbar_rect: None,
            color_popup_rect: None,
            annotations: Vec::new(),
            active_tool: None,
            stroke_color: PALETTE_COLORS[0],
            tool_size: 4.0,
            in_progress_annotation: None,
            pending_text: None,
            pending_text_just_opened: false,
            color_picker_open: false,
            hl_cache: HighlighterCache::default(),
        }
    }

    fn text_box_bounds(&self, click_pos: Pos2, font_size: f32) -> (Pos2, f32) {
        if let Some(sel) = self.selection {
            let pad = 6.0;
            let min_w = 100.0_f32.min((sel.width() - pad * 2.0).max(32.0));
            let min_h = (font_size * 1.4 + 10.0).min((sel.height() - pad * 2.0).max(20.0));
            let x = click_pos
                .x
                .clamp(sel.left() + pad, (sel.right() - min_w - pad).max(sel.left() + pad));
            let y = click_pos
                .y
                .clamp(sel.top() + pad, (sel.bottom() - min_h - pad).max(sel.top() + pad));
            let max_w = (sel.right() - x - pad - 12.0).clamp(32.0, 260.0);
            (Pos2::new(x, y), max_w)
        } else {
            (click_pos, 240.0)
        }
    }

    pub(super) fn commit_pending_text(&mut self) {
        if let Some((pos, text)) = self.pending_text.take() {
            self.pending_text_just_opened = false;
            let trimmed = text.trim_end();
            if !trimmed.is_empty() {
                let font_size = annotations::text_font_size(self.tool_size);
                let (clamped_pos, max_width) = self.text_box_bounds(pos, font_size);
                self.annotations.push(Annotation::Text {
                    pos: clamped_pos + Vec2::new(6.0, 4.0),
                    text: trimmed.to_string(),
                    color: self.stroke_color,
                    font_size,
                    max_width,
                });
            }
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
            if let Some(mut cropped) = self.crop_selection_image(rect) {
                let ext = if self.config.image_format.eq_ignore_ascii_case("jpg")
                    || self.config.image_format.eq_ignore_ascii_case("jpeg")
                {
                    "jpg"
                } else {
                    "png"
                };

                if ext == "png" {
                    if let Some(win) = &self.snapped_window {
                        let p0 = self.virt_to_egui(win.rect[0], win.rect[1]);
                        let p1 = self.virt_to_egui(win.rect[2], win.rect[3]);
                        if (rect.min.x - p0.x).abs() <= 1.0
                            && (rect.min.y - p0.y).abs() <= 1.0
                            && (rect.max.x - p1.x).abs() <= 1.0
                            && (rect.max.y - p1.y).abs() <= 1.0
                        {
                            let radius = crate::win_util::get_window_corner_radius(win.hwnd);
                            selection::mask_rounded_corners(&mut cropped, radius);
                        }
                    }
                }

                let used_dialog = self.config.save_directory.trim().is_empty();
                let save_dir = if !used_dialog {
                    let dir = PathBuf::from(self.config.save_directory.trim());
                    let _ = std::fs::create_dir_all(&dir);
                    dir
                } else {
                    self.config.get_save_dir()
                };

                let default_filename = if self.config.filename_format.eq_ignore_ascii_case("counter")
                {
                    crate::win_util::format_numbered_filename(
                        &save_dir,
                        &self.config.filename_prefix,
                        ext,
                    )
                } else {
                    crate::win_util::format_timestamp_filename(
                        &self.config.filename_prefix,
                        ext,
                    )
                };

                let t = crate::i18n::tr_setting(&self.config.language);
                let target_path = if !used_dialog {
                    Some(save_dir.join(&default_filename))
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
            if self.pending_text.is_some() {
                self.pending_text = None;
                self.pending_text_just_opened = false;
            } else if self.color_picker_open {
                self.color_picker_open = false;
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                std::process::exit(0);
            }
        }

        let ctrl_c_down = crate::win_util::is_ctrl_key_down(b'C');
        let ctrl_c_just = ctrl_c_down && !self.ctrl_c_was_down;
        self.ctrl_c_was_down = ctrl_c_down;

        let ctrl_s_down = crate::win_util::is_ctrl_key_down(b'S');
        let ctrl_s_just = ctrl_s_down && !self.ctrl_s_was_down;
        self.ctrl_s_was_down = ctrl_s_down;

        let ctrl_a_down = crate::win_util::is_ctrl_key_down(b'A');
        let ctrl_a_just = ctrl_a_down && !self.ctrl_a_was_down;
        self.ctrl_a_was_down = ctrl_a_down;

        let ctrl_z_down = crate::win_util::is_ctrl_key_down(b'Z');
        let ctrl_z_just = ctrl_z_down && !self.ctrl_z_was_down;
        self.ctrl_z_was_down = ctrl_z_down;

        let egui_copy = ctx.input(|i| {
            (i.modifiers.command && i.key_pressed(Key::C))
                || i.events.iter().any(|e| matches!(e, egui::Event::Copy))
        });
        if self.pending_text.is_none() {
            if ctrl_c_just || egui_copy {
                self.copy_selection_to_clipboard(&ctx);
            }
            if ctrl_s_just || ctx.input(|i| i.modifiers.command && i.key_pressed(Key::S)) {
                self.save_selection_to_file(&ctx);
            }
            if ctrl_a_just || ctx.input(|i| i.modifiers.command && i.key_pressed(Key::A)) {
                self.selection = Some(Rect::from_min_max(
                    Pos2::ZERO,
                    Pos2::new(self.virtual_w as f32, self.virtual_h as f32),
                ));
                self.is_dragging_new = false;
                self.active_handle = None;
                self.snapped_window = None;
                self.window_render = None;
            }
            if ctrl_z_just || ctx.input(|i| i.modifiers.command && i.key_pressed(Key::Z)) {
                self.annotations.pop();
            }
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

            annotations::draw_annotations_egui(
                &ctx,
                &painter,
                sel,
                &self.annotations,
                self.in_progress_annotation.as_ref(),
                &mut self.hl_cache,
                &self.desktop_img,
                self.window_render.as_ref(),
                self.virtual_x,
                self.virtual_y,
            );
        } else {
            painter.rect_filled(screen_rect, 0.0, mask_color);
        }

        let pointer_pos = ctx.input(|i| i.pointer.hover_pos());
        let mouse_down = ctx.input(|i| i.pointer.primary_down());
        let mouse_pressed = ctx.input(|i| i.pointer.primary_pressed());
        let mouse_released = ctx.input(|i| i.pointer.primary_released());
        let right_clicked = ctx.input(|i| i.pointer.secondary_clicked());
        let scroll_y = ctx.input(|i| i.smooth_scroll_delta.y);

        if scroll_y.abs() > 0.0 && self.selection.is_some() && self.active_tool.is_some() {
            self.tool_size = (self.tool_size + scroll_y.signum() * 0.5).clamp(1.5, 10.0);
        }

        if right_clicked && self.active_tool.is_some() {
            self.commit_pending_text();
            self.active_tool = None;
            self.in_progress_annotation = None;
            self.color_picker_open = false;
        }

        let pointer_in_toolbar = pointer_pos.is_some_and(|p| {
            self.toolbar_rect.is_some_and(|tb| tb.expand(6.0).contains(p))
                || self.tools_toolbar_rect.is_some_and(|tb| tb.expand(6.0).contains(p))
                || self.color_popup_rect.is_some_and(|tb| tb.expand(6.0).contains(p))
        }) || ctx.egui_wants_pointer_input()
            || ctx.is_pointer_over_egui();

        let mut show_custom_crosshair = false;

        if self.selection.is_none() {
            if pointer_pos.is_some() {
                ctx.set_cursor_icon(CursorIcon::None);
                show_custom_crosshair = true;
            } else {
                ctx.set_cursor_icon(CursorIcon::Crosshair);
            }
            self.draw_hint(&painter, screen_rect);
        } else if let Some(sel) = self.selection {
            if pointer_pos.is_some() && !pointer_in_toolbar {
                if let Some(tool) = self.active_tool {
                    match tool {
                        AnnotationTool::Text => ctx.set_cursor_icon(CursorIcon::Text),
                        _ => {
                            ctx.set_cursor_icon(CursorIcon::None);
                            show_custom_crosshair = true;
                        }
                    }
                } else if let Some(handle) =
                    self.active_handle.or_else(|| pointer_pos.and_then(|pos| self.get_handle_at(pos, sel)))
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
                    ctx.set_cursor_icon(CursorIcon::None);
                    show_custom_crosshair = true;
                }
            }
        }

        if mouse_pressed && !pointer_in_toolbar {
            self.color_picker_open = false;
            if let (Some(tool), Some(sel), Some(pos)) =
                (self.active_tool, self.selection, pointer_pos)
            {
                self.commit_pending_text();
                if sel.contains(pos) {
                    match tool {
                        AnnotationTool::Text => {
                            let font_size = annotations::text_font_size(self.tool_size);
                            let (clamped_pos, _) = self.text_box_bounds(pos, font_size);
                            self.pending_text = Some((clamped_pos, String::new()));
                            self.pending_text_just_opened = true;
                        }
                        AnnotationTool::Pen => {
                            self.in_progress_annotation = Some(Annotation::Stroke {
                                points: vec![pos],
                                color: self.stroke_color,
                                width: self.tool_size,
                            });
                        }
                        AnnotationTool::Highlighter => {
                            self.in_progress_annotation = Some(Annotation::Stroke {
                                points: vec![pos],
                                color: annotations::highlighter_color(self.stroke_color),
                                width: annotations::highlighter_width(self.tool_size),
                            });
                        }
                        AnnotationTool::Arrow => {
                            self.in_progress_annotation = Some(Annotation::Arrow {
                                start: pos,
                                end: pos,
                                color: self.stroke_color,
                                size: self.tool_size,
                            });
                        }
                        AnnotationTool::Rect => {
                            self.in_progress_annotation = Some(Annotation::Rect {
                                min: pos,
                                max: pos,
                                color: self.stroke_color,
                                size: self.tool_size,
                            });
                        }
                        AnnotationTool::Pixelate => {
                            self.drag_start = Some(pos);
                            self.in_progress_annotation = Some(Annotation::Pixelate {
                                rect: Rect::from_two_pos(pos, pos),
                                block_size: annotations::pixelate_block_size(self.tool_size),
                            });
                        }
                    }
                }
            } else if let Some(pos) = pointer_pos {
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
                        self.tools_toolbar_rect = None;
                        self.color_popup_rect = None;
                        self.snapped_window = None;
                        self.window_render = None;
                        self.annotations.clear();
                    }
                } else {
                    self.is_dragging_new = true;
                    self.drag_start = Some(pos);
                    self.toolbar_rect = None;
                    self.tools_toolbar_rect = None;
                    self.color_popup_rect = None;
                    self.snapped_window = None;
                    self.window_render = None;
                    self.annotations.clear();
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

        if mouse_down {
            if let (Some(ann), Some(sel), Some(curr)) = (
                self.in_progress_annotation.as_mut(),
                self.selection,
                pointer_pos,
            ) {
                let clamped = Pos2::new(
                    curr.x.clamp(sel.min.x, sel.max.x),
                    curr.y.clamp(sel.min.y, sel.max.y),
                );
                match ann {
                    Annotation::Arrow { end, .. } => *end = clamped,
                    Annotation::Rect { max, .. } => *max = clamped,
                    Annotation::Stroke { points, .. } => {
                        if points.last().is_none_or(|p| (*p - clamped).length() >= 2.0) {
                            points.push(clamped);
                        }
                    }
                    Annotation::Pixelate { rect, .. } => {
                        let start = rect.min;
                        // Store original drag start in a normalized rect? Keep min/max via drag_start:
                        let origin = self.drag_start.unwrap_or(start);
                        *rect = Rect::from_two_pos(origin, clamped);
                    }
                    Annotation::Text { .. } => {}
                }
            }
        }

        if mouse_released {
            if let Some(ann) = self.in_progress_annotation.take() {
                let keep = match &ann {
                    Annotation::Arrow { start, end, .. } => (*end - *start).length() >= 3.0,
                    Annotation::Rect { min, max, .. } => {
                        (max.x - min.x).abs() >= 3.0 && (max.y - min.y).abs() >= 3.0
                    }
                    Annotation::Pixelate { rect, .. } => {
                        rect.width() >= 4.0 && rect.height() >= 4.0
                    }
                    Annotation::Stroke { points, .. } => !points.is_empty(),
                    Annotation::Text { .. } => false,
                };
                if keep {
                    self.annotations.push(ann);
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
                Stroke::new(2.0, Color32::from_rgb(249, 115, 22)),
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
                painter.rect_filled(h_rect, 2.0, Color32::from_rgb(249, 115, 22));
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
                Color32::from_rgb(251, 146, 60),
            );

            if !self.is_dragging_new && self.active_handle.is_none() {
                self.render_action_toolbar(&ctx, sel, screen_rect);
            } else {
                self.toolbar_rect = None;
                self.tools_toolbar_rect = None;
                self.color_popup_rect = None;
            }
        }

        if let Some((pos, mut text)) = self.pending_text.take() {
            let font_size = annotations::text_font_size(self.tool_size);
            let (clamped_pos, max_width) = self.text_box_bounds(pos, font_size);
            let t = crate::i18n::tr_setting(&self.config.language);
            let mut should_commit = false;
            let mut should_cancel = false;

            egui::Area::new(egui::Id::new("pending_text_input"))
                .fixed_pos(clamped_pos)
                .order(egui::Order::Foreground)
                .show(&ctx, |ui| {
                    let resp = ui.add(
                        egui::TextEdit::multiline(&mut text)
                            .frame(
                                egui::Frame::NONE
                                    .fill(Color32::from_black_alpha(75))
                                    .stroke(Stroke::new(1.2, Color32::from_rgba_unmultiplied(249, 115, 22, 200)))
                                    .corner_radius(4.0)
                                    .inner_margin(egui::Margin::symmetric(6, 4)),
                            )
                            .background_color(Color32::TRANSPARENT)
                            .hint_text(
                                egui::RichText::new(t.ov_text_hint)
                                    .color(Color32::from_white_alpha(220)),
                            )
                            .font(egui::FontId::proportional(font_size))
                            .text_color(self.stroke_color)
                            .desired_rows(1)
                            .desired_width(max_width),
                    );
                    if self.pending_text_just_opened {
                        resp.request_focus();
                        self.pending_text_just_opened = false;
                    }
                    if ui.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.shift) {
                        should_commit = true;
                    } else if ui.input(|i| i.key_pressed(Key::Escape)) {
                        should_cancel = true;
                    }
                });

            if should_cancel {
                // Dropped
            } else if should_commit {
                let trimmed = text.trim_end();
                if !trimmed.is_empty() {
                    self.annotations.push(Annotation::Text {
                        pos: clamped_pos + Vec2::new(6.0, 4.0),
                        text: trimmed.to_string(),
                        color: self.stroke_color,
                        font_size,
                        max_width,
                    });
                }
            } else {
                self.pending_text = Some((clamped_pos, text));
            }
        }

        let mut next_repaint: Option<Duration> = None;

        if let Some((msg, time)) = &self.status_message {
            let elapsed = time.elapsed();
            let timeout = Duration::from_secs(3);
            if elapsed < timeout {
                let center_top = Pos2::new(screen_rect.center().x, 40.0);
                painter.text(
                    center_top,
                    egui::Align2::CENTER_CENTER,
                    msg,
                    egui::FontId::proportional(18.0),
                    Color32::from_rgb(255, 230, 80),
                );
                next_repaint = Some(timeout.saturating_sub(elapsed) + Duration::from_millis(16));
            } else {
                self.status_message = None;
            }
        }

        if show_custom_crosshair {
            if let Some(pos) = pointer_pos {
                draw_crosshair_cursor(&ctx, pos);
            }
        }

        // Only poll for the GetAsyncKeyState Esc fallback if the overlay lacks
        // OS foreground focus; when focused, key events wake the loop directly.
        if !ctx.input(|i| i.focused) {
            let poll = Duration::from_millis(100);
            next_repaint = Some(next_repaint.map_or(poll, |d| d.min(poll)));
        }

        if let Some(delay) = next_repaint {
            ctx.request_repaint_after(delay);
        }
    }
}

fn draw_crosshair_cursor(ctx: &egui::Context, pos: Pos2) {
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::new("crosshair_cursor"),
    ));
    let arm = 10.0;
    let gap = 2.5;
    let half_w = 0.75;
    let outline = 1.0;

    let arms = [
        Rect::from_min_max(Pos2::new(pos.x - arm, pos.y - half_w), Pos2::new(pos.x - gap, pos.y + half_w)),
        Rect::from_min_max(Pos2::new(pos.x + gap, pos.y - half_w), Pos2::new(pos.x + arm, pos.y + half_w)),
        Rect::from_min_max(Pos2::new(pos.x - half_w, pos.y - arm), Pos2::new(pos.x + half_w, pos.y - gap)),
        Rect::from_min_max(Pos2::new(pos.x - half_w, pos.y + gap), Pos2::new(pos.x + half_w, pos.y + arm)),
    ];

    let outer_color = Color32::from_black_alpha(235);
    for rect in arms {
        painter.rect_filled(rect.expand(outline), 0.5, outer_color);
    }
    for rect in arms {
        painter.rect_filled(rect, 0.0, Color32::WHITE);
    }
}
