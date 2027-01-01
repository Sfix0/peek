use image::RgbaImage;
use std::mem::size_of;
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows::core::BOOL;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[link(name = "user32")]
unsafe extern "system" {
    fn PrintWindow(hwnd: HWND, hdcblt: HDC, nflags: u32) -> BOOL;
}

/// PrintWindow flag: ask DWM for the fully composited window surface instead of WM_PRINT.
const PW_RENDERFULLCONTENT: u32 = 2;

use super::log::debug_log;

/// Capture the whole desktop (all monitors / virtual screen) into an RGBA image.
///
/// Tries DXGI Desktop Duplication first (better support for hardware-accelerated
/// windows, HDR, and borderless/flip-model games), and falls back to GDI `BitBlt`
/// if DXGI is unavailable, access is lost, or returns an all-black frame.
pub fn capture_desktop(include_cursor: bool) -> Option<(RgbaImage, i32, i32, u32, u32)> {
    capture_desktop_with_d3d11(include_cursor, None)
}

/// Same as `capture_desktop`, but optionally reuses an existing `ID3D11Device` /
/// `ID3D11DeviceContext` so DXGI capture skips per-shot device creation.
pub fn capture_desktop_with_d3d11(
    include_cursor: bool,
    shared: Option<(
        &windows::Win32::Graphics::Direct3D11::ID3D11Device,
        &windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext,
    )>,
) -> Option<(RgbaImage, i32, i32, u32, u32)> {
    debug_log(&format!("capture_desktop: start (include_cursor={include_cursor})"));
    match super::dxgi_capture::capture_desktop_dxgi(shared) {
        Some((mut img, vx, vy, vw, vh)) => {
            let t_black = Instant::now();
            let black = is_all_black(&img);
            let black_ms = t_black.elapsed().as_secs_f64() * 1000.0;
            debug_log(&format!(
                "capture_desktop: DXGI returned {vw}x{vh} at ({vx},{vy}), all_black={black} (check={black_ms:.2} ms)"
            ));
            if !black {
                if include_cursor {
                    overlay_cursor_on_rgba(&mut img, vx, vy);
                }
                return Some((img, vx, vy, vw, vh));
            }
            debug_log("capture_desktop: DXGI frame was all black, falling back to GDI BitBlt");
        }
        None => {
            debug_log("capture_desktop: DXGI returned None, falling back to GDI BitBlt");
        }
    }

    let gdi = capture_desktop_gdi(include_cursor);
    match &gdi {
        Some((img, vx, vy, vw, vh)) => {
            debug_log(&format!(
                "capture_desktop: GDI returned {vw}x{vh} at ({vx},{vy}), all_black={}",
                is_all_black(img)
            ));
        }
        None => {
            debug_log("capture_desktop: GDI returned None");
        }
    }
    gdi
}

/// Legacy GDI `BitBlt` fallback for capturing the whole desktop.
fn capture_desktop_gdi(include_cursor: bool) -> Option<(RgbaImage, i32, i32, u32, u32)> {
    unsafe {
        let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let width = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let height = GetSystemMetrics(SM_CYVIRTUALSCREEN);

        if width <= 0 || height <= 0 {
            return None;
        }

        let hdc_screen = GetDC(None);
        if hdc_screen.is_invalid() {
            return None;
        }

        let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
        if hdc_mem.is_invalid() {
            let _ = ReleaseDC(None, hdc_screen);
            return None;
        }

        let hbm = CreateCompatibleBitmap(hdc_screen, width, height);
        if hbm.is_invalid() {
            let _ = DeleteDC(hdc_mem);
            let _ = ReleaseDC(None, hdc_screen);
            return None;
        }

        let old_bm = SelectObject(hdc_mem, hbm.into());
        let _ = BitBlt(hdc_mem, 0, 0, width, height, Some(hdc_screen), x, y, SRCCOPY);

        if include_cursor {
            draw_cursor(hdc_mem, x, y);
        }

        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // negative for top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut raw_pixels = vec![0u8; (width * height * 4) as usize];
        let lines = GetDIBits(
            hdc_mem,
            hbm,
            0,
            height as u32,
            Some(raw_pixels.as_mut_ptr() as *mut _),
            &mut bi,
            DIB_RGB_COLORS,
        );

        SelectObject(hdc_mem, old_bm);
        let _ = DeleteObject(hbm.into());
        let _ = DeleteDC(hdc_mem);
        let _ = ReleaseDC(None, hdc_screen);

        if lines == 0 {
            return None;
        }

        // Convert BGRA (Windows DIB) to RGBA
        for chunk in raw_pixels.chunks_exact_mut(4) {
            let b = chunk[0];
            let r = chunk[2];
            chunk[0] = r;
            chunk[2] = b;
            chunk[3] = 255;
        }

        let img = RgbaImage::from_raw(width as u32, height as u32, raw_pixels)?;
        Some((img, x, y, width as u32, height as u32))
    }
}

/// Draw the current mouse cursor onto `hdc_mem` at its virtual-screen position.
unsafe fn draw_cursor(hdc_mem: HDC, virtual_x: i32, virtual_y: i32) {
    unsafe {
        let mut ci = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        if GetCursorInfo(&mut ci).is_err()
            || (ci.flags.0 & CURSOR_SHOWING.0) == 0
            || ci.hCursor.is_invalid()
        {
            return;
        }

        let mut icon_info = ICONINFO::default();
        let (hx, hy) = if GetIconInfo(ci.hCursor.into(), &mut icon_info).is_ok() {
            if !icon_info.hbmMask.is_invalid() {
                let _ = DeleteObject(icon_info.hbmMask.into());
            }
            if !icon_info.hbmColor.is_invalid() {
                let _ = DeleteObject(icon_info.hbmColor.into());
            }
            (icon_info.xHotspot as i32, icon_info.yHotspot as i32)
        } else {
            (0, 0)
        };

        let _ = DrawIconEx(
            hdc_mem,
            ci.ptScreenPos.x - virtual_x - hx,
            ci.ptScreenPos.y - virtual_y - hy,
            ci.hCursor.into(),
            0,
            0,
            0,
            None,
            DI_NORMAL,
        );
    }
}

/// A window capture together with the state changes Peek had to make.
pub struct CapturedWindow {
    pub image: RgbaImage,
    pub rect: [i32; 4],
    /// The window was minimized before the capture.
    pub was_minimized: bool,
    /// Peek temporarily restored the window to capture it.
    pub restored: bool,
}

/// Capture a window, optionally restoring it from the minimized state first.
///
/// Restoring uses `SW_SHOWNOACTIVATE`, so the window becomes drawable without
/// stealing focus. After the capture the window is minimized again and the
/// previous foreground window is re-activated if anything took focus.
pub fn capture_window_with_restore(
    hwnd: HWND,
    allow_restore: bool,
    settle: Duration,
) -> Option<CapturedWindow> {
    unsafe {
        let was_minimized = IsIconic(hwnd).as_bool();

        if !was_minimized {
            return capture_window_direct(hwnd).map(|(image, rect)| CapturedWindow {
                image,
                rect,
                was_minimized: false,
                restored: false,
            });
        }

        if !allow_restore {
            return None;
        }

        let foreground_before = GetForegroundWindow();

        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        if IsIconic(hwnd).as_bool() {
            return None;
        }

        // Give DWM/compositor a moment to produce the restored frame.
        let _ = DwmFlush();
        sleep(Duration::from_millis(50));

        let deadline = Instant::now() + settle;
        let mut captured = None;
        loop {
            let _ = DwmFlush();
            if let Some(res) = capture_window_direct(hwnd) {
                captured = Some(res);
                break;
            }

            let now = Instant::now();
            if now >= deadline {
                break;
            }
            sleep(Duration::from_millis(50).min(deadline.saturating_duration_since(now)));
        }

        let _ = ShowWindow(hwnd, SW_MINIMIZE);

        let foreground_after = GetForegroundWindow();
        if foreground_after != foreground_before && !foreground_before.is_invalid() {
            let _ = SetForegroundWindow(foreground_before);
        }

        captured.map(|(image, rect)| CapturedWindow {
            image,
            rect,
            was_minimized: true,
            restored: true,
        })
    }
}

/// Render the window into a bitmap even if it is covered by other windows.
///
/// Returns the rendered image together with the screen rect it belongs to, so the
/// caller can composite it back into the desktop screenshot.
pub fn capture_window_direct(hwnd: HWND) -> Option<(RgbaImage, [i32; 4])> {
    unsafe {
        let visual_rect = super::window::get_window_visual_rect(hwnd);

        let mut win_rect = RECT::default();
        let _ = GetWindowRect(hwnd, &mut win_rect);

        let v_width = visual_rect.right - visual_rect.left;
        let v_height = visual_rect.bottom - visual_rect.top;

        if v_width <= 0 || v_height <= 0 {
            return None;
        }

        let bounds = [
            visual_rect.left,
            visual_rect.top,
            visual_rect.right,
            visual_rect.bottom,
        ];

        let full_width = (win_rect.right - win_rect.left).max(v_width);
        let full_height = (win_rect.bottom - win_rect.top).max(v_height);

        let offset_x = (visual_rect.left - win_rect.left).max(0) as u32;
        let offset_y = (visual_rect.top - win_rect.top).max(0) as u32;

        let try_capture = |flags: u32| -> Option<RgbaImage> {
            let full_img = capture_window_bitmap(hwnd, full_width, full_height, flags)?;
            if is_blank(&full_img) {
                return None;
            }
            if full_img.width() >= offset_x + v_width as u32
                && full_img.height() >= offset_y + v_height as u32
            {
                let mut cropped = RgbaImage::new(v_width as u32, v_height as u32);
                for y in 0..v_height as u32 {
                    for x in 0..v_width as u32 {
                        cropped.put_pixel(x, y, *full_img.get_pixel(offset_x + x, offset_y + y));
                    }
                }
                Some(cropped)
            } else {
                Some(full_img)
            }
        };

        if let Some(img) = try_capture(PW_RENDERFULLCONTENT) {
            return Some((img, bounds));
        }

        if let Some(img) = try_capture(0) {
            return Some((img, bounds));
        }

        // If PrintWindow failed because the occluded window was throttled by DWM,
        // briefly surface it with SWP_NOACTIVATE so DWM composites it:
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        let res = try_capture(PW_RENDERFULLCONTENT).or_else(|| try_capture(0));
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_NOTOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );

        if let Some(img) = res {
            return Some((img, bounds));
        }

        None
    }
}

/// Ask a window to paint itself into an off-screen bitmap (`PrintWindow`).
fn capture_window_bitmap(hwnd: HWND, width: i32, height: i32, flags: u32) -> Option<RgbaImage> {
    unsafe {
        let hdc_screen = GetDC(None);
        if hdc_screen.is_invalid() {
            return None;
        }

        let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
        if hdc_mem.is_invalid() {
            let _ = ReleaseDC(None, hdc_screen);
            return None;
        }

        let hbm = CreateCompatibleBitmap(hdc_screen, width, height);
        if hbm.is_invalid() {
            let _ = DeleteDC(hdc_mem);
            let _ = ReleaseDC(None, hdc_screen);
            return None;
        }

        let old_bm = SelectObject(hdc_mem, hbm.into());
        let success = PrintWindow(hwnd, hdc_mem, flags);

        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut raw_pixels = vec![0u8; (width * height * 4) as usize];
        let lines = GetDIBits(
            hdc_mem,
            hbm,
            0,
            height as u32,
            Some(raw_pixels.as_mut_ptr() as *mut _),
            &mut bi,
            DIB_RGB_COLORS,
        );

        SelectObject(hdc_mem, old_bm);
        let _ = DeleteObject(hbm.into());
        let _ = DeleteDC(hdc_mem);
        let _ = ReleaseDC(None, hdc_screen);

        if !success.as_bool() || lines == 0 {
            return None;
        }

        for chunk in raw_pixels.chunks_exact_mut(4) {
            let b = chunk[0];
            let r = chunk[2];
            chunk[0] = r;
            chunk[2] = b;
            chunk[3] = 255;
        }

        RgbaImage::from_raw(width as u32, height as u32, raw_pixels)
    }
}

/// Draw the current mouse cursor onto an already-captured RGBA image using GDI.
fn overlay_cursor_on_rgba(img: &mut RgbaImage, virtual_x: i32, virtual_y: i32) {
    let width = img.width() as i32;
    let height = img.height() as i32;
    if width <= 0 || height <= 0 {
        return;
    }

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
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits_ptr: *mut core::ffi::c_void = std::ptr::null_mut();
        let Ok(hbm) = CreateDIBSection(
            Some(hdc_mem),
            &bi,
            DIB_RGB_COLORS,
            &mut bits_ptr,
            None,
            0,
        ) else {
            let _ = DeleteDC(hdc_mem);
            let _ = ReleaseDC(None, hdc_screen);
            return;
        };

        if bits_ptr.is_null() {
            let _ = DeleteObject(hbm.into());
            let _ = DeleteDC(hdc_mem);
            let _ = ReleaseDC(None, hdc_screen);
            return;
        }

        let pixel_bytes = (width as usize) * (height as usize) * 4;
        let dib_slice = std::slice::from_raw_parts_mut(bits_ptr as *mut u8, pixel_bytes);
        let src_slice = img.as_raw();
        for (dst, src) in dib_slice.chunks_exact_mut(4).zip(src_slice.chunks_exact(4)) {
            dst[0] = src[2]; // B
            dst[1] = src[1]; // G
            dst[2] = src[0]; // R
            dst[3] = 255;
        }

        let old_bm = SelectObject(hdc_mem, hbm.into());
        draw_cursor(hdc_mem, virtual_x, virtual_y);
        SelectObject(hdc_mem, old_bm);

        let dst_slice = img.as_mut();
        for (dst, src) in dst_slice.chunks_exact_mut(4).zip(dib_slice.chunks_exact(4)) {
            dst[0] = src[2]; // R
            dst[1] = src[1]; // G
            dst[2] = src[0]; // B
            dst[3] = 255;
        }

        let _ = DeleteObject(hbm.into());
        let _ = DeleteDC(hdc_mem);
        let _ = ReleaseDC(None, hdc_screen);
    }
}

/// Returns true when every pixel in the image is pure black `(0, 0, 0)`.
fn is_all_black(img: &RgbaImage) -> bool {
    !img.pixels().any(|p| p[0] != 0 || p[1] != 0 || p[2] != 0)
}

/// A completely uniform bitmap means `PrintWindow` painted nothing useful
/// (black / white / transparent), which happens for some GPU-accelerated windows.
fn is_blank(img: &RgbaImage) -> bool {
    let mut pixels = img.pixels();
    let Some(first) = pixels.next() else {
        return true;
    };
    let (r, g, b) = (first[0], first[1], first[2]);
    !pixels.any(|p| p[0] != r || p[1] != g || p[2] != b)
}
