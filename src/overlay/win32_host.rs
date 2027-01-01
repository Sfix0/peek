use super::d3d11_renderer::D3D11EguiRenderer;
use super::ScreenshotOverlay;
use crate::config::Config;
use crate::win_util;
use arboard::Clipboard;
use eframe::egui::{self, CursorIcon, Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2};
use std::cell::RefCell;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::core::{w, Interface, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11RenderTargetView,
    ID3D11Texture2D, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_TRANSITIONS_FORCEDISABLED};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_IGNORE, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIDevice1, IDXGIFactory2, IDXGISwapChain1, DXGI_SCALING_STRETCH,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_DISCARD,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_DELETE,
    VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_F10, VK_F11, VK_F12, VK_F2, VK_F3, VK_F4, VK_F5,
    VK_F6, VK_F7, VK_F8, VK_F9, VK_HOME, VK_INSERT, VK_LEFT, VK_MENU, VK_NEXT, VK_PRIOR,
    VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::*;

const WM_PEEK_SHOW: u32 = WM_APP + 20;
const WM_PEEK_QUIT: u32 = WM_APP + 21;
const OVERLAY_CLASS_NAME: PCWSTR = w!("PeekD3D11OverlayClass");

thread_local! {
    static INPUT_STATE: RefCell<ThreadInputState> = RefCell::new(ThreadInputState::default());
}

#[derive(Default)]
struct ThreadInputState {
    events: Vec<Event>,
    pending_surrogate: Option<u16>,
    cursor_icon: CursorIcon,
    crosshair_cursor: HCURSOR,
    close_requested: bool,
    mouse_captured: bool,
}

pub struct OverlayHost {
    thread_id: u32,
    join_handle: Option<JoinHandle<()>>,
}

impl OverlayHost {
    /// Start the persistent hidden D3D11 overlay host on its own thread.
    pub fn start() -> Result<Self, String> {
        let (tx, rx) = mpsc::channel::<Result<u32, String>>();
        let handle = std::thread::Builder::new()
            .name("peek-overlay-d3d11".to_string())
            .spawn(move || {
                host_thread_main(tx);
            })
            .map_err(|e| format!("failed to spawn overlay thread: {e}"))?;

        let thread_id = rx
            .recv()
            .map_err(|_| "overlay thread exited before initializing".to_string())??;

        Ok(Self {
            thread_id,
            join_handle: Some(handle),
        })
    }

    /// Trigger showing the overlay immediately.
    pub fn show(&self) {
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_PEEK_SHOW, WPARAM(0), LPARAM(0));
        }
    }

    /// Shut down the persistent overlay thread cleanly.
    pub fn shutdown(&mut self) {
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_PEEK_QUIT, WPARAM(0), LPARAM(0));
        }
        if let Some(h) = self.join_handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for OverlayHost {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Run a single overlay session (used for direct `peek.exe --overlay` invocations).
pub fn run_overlay_once() {
    let Ok(mut state) = D3D11HostState::new() else {
        let config = Config::load();
        let t = crate::i18n::tr_setting(&config.language);
        crate::show_error(t.err_capture_screen);
        return;
    };
    state.run_single_session();
    unsafe {
        if !state.crosshair_cursor.is_invalid() {
            let _ = DestroyCursor(state.crosshair_cursor);
        }
        let _ = DestroyWindow(state.hwnd);
    }
}

struct D3D11HostState {
    hwnd: HWND,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    swap_chain: IDXGISwapChain1,
    rtv: ID3D11RenderTargetView,
    renderer: D3D11EguiRenderer,
    egui_ctx: egui::Context,
    crosshair_cursor: HCURSOR,
    width: u32,
    height: u32,
}

impl D3D11HostState {
    fn new() -> Result<Self, String> {
        let t0 = Instant::now();
        unsafe {
            let hinstance: HINSTANCE = GetModuleHandleW(None)
                .map_err(|e| format!("GetModuleHandleW failed: {e:?}"))?
                .into();

            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(overlay_wnd_proc),
                hInstance: hinstance,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: OVERLAY_CLASS_NAME,
                ..Default::default()
            };
            let _ = RegisterClassExW(&wc);

            let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1) as u32;
            let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1) as u32;

            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                OVERLAY_CLASS_NAME,
                w!("Peek Overlay"),
                WS_POPUP,
                vx,
                vy,
                vw as i32,
                vh as i32,
                None,
                None,
                Some(hinstance),
                None,
            )
            .map_err(|e| format!("CreateWindowExW failed: {e:?}"))?;

            // Disable Windows open/close transition animations for instant show/hide.
            let disable_transitions: i32 = 1;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_TRANSITIONS_FORCEDISABLED,
                &disable_transitions as *const _ as *const _,
                std::mem::size_of::<i32>() as u32,
            );

            let feature_levels = [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0];
            let mut device: Option<ID3D11Device> = None;
            let mut context: Option<ID3D11DeviceContext> = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                Default::default(),
                Default::default(),
                Some(&feature_levels),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .map_err(|e| format!("D3D11CreateDevice failed: {e:?}"))?;
            let device = device.ok_or("D3D11CreateDevice returned None")?;
            let context = context.ok_or("D3D11CreateDevice returned no context")?;

            let dxgi_device: IDXGIDevice = device
                .cast()
                .map_err(|e| format!("cast IDXGIDevice failed: {e:?}"))?;
            // Limit queued frames in the DXGI flip queue to 1 (default is 3)
            // so cursor/selection visuals never lag several frames behind input.
            if let Ok(dxgi_dev1) = dxgi_device.cast::<IDXGIDevice1>() {
                let _ = dxgi_dev1.SetMaximumFrameLatency(1);
            }
            let adapter = dxgi_device
                .GetAdapter()
                .map_err(|e| format!("GetAdapter failed: {e:?}"))?;
            let factory: IDXGIFactory2 = adapter
                .GetParent()
                .map_err(|e| format!("GetParent(IDXGIFactory2) failed: {e:?}"))?;

            let swap_desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: vw,
                Height: vh,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                Stereo: false.into(),
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                Flags: 0,
            };

            let swap_chain = factory
                .CreateSwapChainForHwnd(&device, hwnd, &swap_desc, None, None)
                .map_err(|e| format!("CreateSwapChainForHwnd failed: {e:?}"))?;

            let rtv = create_rtv(&device, &swap_chain)?;
            let renderer = D3D11EguiRenderer::new(device.clone(), context.clone())?;

            let egui_ctx = egui::Context::default();
            egui_ctx.set_pixels_per_point(1.0);
            crate::icons::initialize(&egui_ctx);

            let crosshair_cursor = create_crosshair_cursor();

            win_util::debug_log(&format!(
                "d3d11_host: initialized {vw}x{vh} at ({vx},{vy}) in {:.2} ms",
                t0.elapsed().as_secs_f64() * 1000.0
            ));

            Ok(Self {
                hwnd,
                device,
                context,
                swap_chain,
                rtv,
                renderer,
                egui_ctx,
                crosshair_cursor,
                width: vw,
                height: vh,
            })
        }
    }

    fn run_single_session(&mut self) {
        let t_session = Instant::now();
        let config = Config::load();
        win_util::set_log_enabled(config.debug_log);
        win_util::debug_log("overlay[d3d11]: session start");
        let t = crate::i18n::tr_setting(&config.language);
        let prev_hwnd = win_util::get_foreground_window_hwnd();
        let restore_focus = config.restore_focus;

        let t_cap = Instant::now();
        let (desktop_img, vx, vy, vw, vh) = match win_util::capture_desktop_with_d3d11(
            config.capture_cursor,
            Some((&self.device, &self.context)),
        ) {
            Some(res) => res,
            None => {
                win_util::debug_log("overlay[d3d11]: capture_desktop returned None");
                crate::show_error(t.err_capture_screen);
                return;
            }
        };
        let cap_ms = t_cap.elapsed().as_secs_f64() * 1000.0;

        let windows = win_util::get_visible_windows(None);
        if self.width != vw || self.height != vh {
            // Release RTV before ResizeBuffers
            unsafe {
                self.context.OMSetRenderTargets(None, None);
                let _ = self.swap_chain.ResizeBuffers(
                    0,
                    vw,
                    vh,
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    DXGI_SWAP_CHAIN_FLAG(0),
                );
                if let Ok(new_rtv) = create_rtv(&self.device, &self.swap_chain) {
                    self.rtv = new_rtv;
                    self.width = vw;
                    self.height = vh;
                }
            }
        }
        win_util::set_overlay_bounds(vx, vy, vw, vh);

        // Reset input state
        let crosshair_cursor = self.crosshair_cursor;
        INPUT_STATE.with(|s| {
            let mut st = s.borrow_mut();
            st.events.clear();
            st.pending_surrogate = None;
            st.cursor_icon = CursorIcon::None;
            st.crosshair_cursor = crosshair_cursor;
            st.close_requested = false;
            st.mouse_captured = false;
        });

        // Fresh egui context for clean per-session state (icons::initialize takes ~0.00 ms)
        self.egui_ctx = egui::Context::default();
        self.egui_ctx.set_pixels_per_point(1.0);
        crate::icons::initialize(&self.egui_ctx);
        self.renderer.free_all_textures();

        let mut app = ScreenshotOverlay::new(config, desktop_img, vx, vy, vw, vh, windows);
        app.overlay_hwnd = Some(self.hwnd);

        // Render and present the FIRST frame while the window is still hidden,
        // so SW_SHOW reveals the fresh screenshot instantly with zero flicker.
        let t_first_frame = Instant::now();
        let _ = self.run_frame(&mut app, true);
        let first_frame_ms = t_first_frame.elapsed().as_secs_f64() * 1000.0;

        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                vx,
                vy,
                vw as i32,
                vh as i32,
                SWP_SHOWWINDOW,
            );
            win_util::focus_window(self.hwnd);
        }

        win_util::debug_log(&format!(
            "overlay[d3d11]: shown {vw}x{vh} at ({vx},{vy}) in {:.2} ms (capture={cap_ms:.2} ms, first_frame={first_frame_ms:.2} ms)",
            t_session.elapsed().as_secs_f64() * 1000.0
        ));

        // Seed initial pointer position
        if let Some(pos) = query_cursor_pos(self.hwnd) {
            INPUT_STATE.with(|s| {
                s.borrow_mut().events.push(Event::PointerMoved(pos));
            });
        }

        let mut next_repaint_at = Some(Instant::now());

        loop {
            // Drain all pending Win32 messages
            unsafe {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        app.close_requested = true;
                        break;
                    }
                    if msg.message == WM_PEEK_QUIT {
                        // Re-post quit so outer daemon loop sees it cleanly
                        let _ = PostThreadMessageW(
                            GetCurrentThreadId(),
                            WM_PEEK_QUIT,
                            WPARAM(0),
                            LPARAM(0),
                        );
                        app.close_requested = true;
                        break;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }

            let close_from_wndproc = INPUT_STATE.with(|s| s.borrow().close_requested);
            if app.close_requested || close_from_wndproc {
                break;
            }

            let has_events = INPUT_STATE.with(|s| !s.borrow().events.is_empty());
            let should_paint = has_events
                || next_repaint_at.is_some_and(|at| Instant::now() >= at);

            if should_paint {
                let delay = self.run_frame(&mut app, false);
                if app.close_requested {
                    break;
                }
                next_repaint_at = if delay == Duration::MAX {
                    None
                } else {
                    Some(Instant::now() + delay.min(Duration::from_millis(250)))
                };
            }

            // Sleep until either a Win32 message arrives or the next repaint deadline.
            let wait_ms = match next_repaint_at {
                Some(at) => at
                    .saturating_duration_since(Instant::now())
                    .as_millis()
                    .clamp(1, 50) as u32,
                None => 16,
            };
            unsafe {
                let _ = MsgWaitForMultipleObjects(None, false, wait_ms, QS_ALLINPUT);
            }
        }

        // Hide immediately and release capture/VRAM
        unsafe {
            let _ = ReleaseCapture();
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        self.renderer.free_all_textures();
        drop(app);

        if restore_focus {
            if let Some(h) = prev_hwnd {
                win_util::debug_log(&format!(
                    "overlay[d3d11]: restoring focus to {}",
                    win_util::describe_window_for_log(h)
                ));
                win_util::restore_foreground_window(h);
            }
        }

        win_util::debug_log("overlay[d3d11]: session ended (hidden)");
    }

    fn run_frame(&mut self, app: &mut ScreenshotOverlay, is_first_frame: bool) -> Duration {
        let events = INPUT_STATE.with(|s| std::mem::take(&mut s.borrow_mut().events));
        let modifiers = current_modifiers();
        let screen_rect = Rect::from_min_size(
            Pos2::ZERO,
            Vec2::new(self.width as f32, self.height as f32),
        );

        let raw_input = egui::RawInput {
            screen_rect: Some(screen_rect),
            max_texture_side: Some(16384),
            modifiers,
            events,
            focused: true,
            ..Default::default()
        };

        let ctx = self.egui_ctx.clone();
        let full_output = ctx.run_ui(raw_input, |ui| {
            app.run_ui_in(ui);
        });

        // Handle platform output (cursor icon + clipboard text copy from TextEdit)
        let cursor_icon = full_output.platform_output.cursor_icon;
        let crosshair_cursor = INPUT_STATE.with(|s| {
            let mut st = s.borrow_mut();
            st.cursor_icon = cursor_icon;
            st.crosshair_cursor
        });
        apply_cursor_icon(cursor_icon, crosshair_cursor);

        for cmd in &full_output.platform_output.commands {
            if let egui::OutputCommand::CopyText(text) = cmd {
                if let Ok(mut cb) = Clipboard::new() {
                    let _ = cb.set_text(text.clone());
                }
            }
        }

        if app.close_requested && !is_first_frame {
            return Duration::MAX;
        }

        let primitives = ctx.tessellate(full_output.shapes, full_output.pixels_per_point);
        self.renderer.update_textures(&full_output.textures_delta);
        self.renderer.render(
            &self.rtv,
            self.width,
            self.height,
            full_output.pixels_per_point,
            &primitives,
        );
        unsafe {
            // Use immediate Present(0) while hidden so initial show is instant,
            // and vsync Present(1) while visible so frames pace 1:1 with the display
            // without piling up queued frames in the flip-model swapchain.
            let sync_interval = if is_first_frame { 0 } else { 1 };
            let _ = self
                .swap_chain
                .Present(sync_interval, windows::Win32::Graphics::Dxgi::DXGI_PRESENT(0));
        }

        full_output
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map(|vo| vo.repaint_delay)
            .unwrap_or(Duration::MAX)
    }
}

fn host_thread_main(init_tx: mpsc::Sender<Result<u32, String>>) {
    let tid = unsafe { GetCurrentThreadId() };
    let mut state = match D3D11HostState::new() {
        Ok(s) => s,
        Err(e) => {
            let _ = init_tx.send(Err(e));
            return;
        }
    };

    // Ensure the thread message queue exists before returning tid.
    unsafe {
        let mut msg = MSG::default();
        let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
    }

    let _ = init_tx.send(Ok(tid));

    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_PEEK_QUIT {
                break;
            }
            if msg.message == WM_PEEK_SHOW {
                state.run_single_session();
                crate::OVERLAY_ACTIVE.store(false, Ordering::Release);
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if !state.crosshair_cursor.is_invalid() {
            let _ = DestroyCursor(state.crosshair_cursor);
        }
        let _ = DestroyWindow(state.hwnd);
    }
}

unsafe fn create_rtv(
    device: &ID3D11Device,
    swap_chain: &IDXGISwapChain1,
) -> Result<ID3D11RenderTargetView, String> {
    unsafe {
        let back_buffer: ID3D11Texture2D = swap_chain
            .GetBuffer(0)
            .map_err(|e| format!("GetBuffer(0) failed: {e:?}"))?;
        let mut rtv: Option<ID3D11RenderTargetView> = None;
        device
            .CreateRenderTargetView(&back_buffer, None, Some(&mut rtv))
            .map_err(|e| format!("CreateRenderTargetView failed: {e:?}"))?;
        rtv.ok_or_else(|| "CreateRenderTargetView returned None".to_string())
    }
}

fn query_cursor_pos(hwnd: HWND) -> Option<Pos2> {
    unsafe {
        let mut pt = windows::Win32::Foundation::POINT::default();
        if GetCursorPos(&mut pt).is_ok()
            && windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut pt).as_bool()
        {
            Some(Pos2::new(pt.x as f32, pt.y as f32))
        } else {
            None
        }
    }
}

fn pos_from_lparam(lparam: LPARAM) -> Pos2 {
    let x = (lparam.0 & 0xFFFF) as i16 as f32;
    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
    Pos2::new(x, y)
}

fn current_modifiers() -> Modifiers {
    unsafe {
        let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
        let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
        let alt = (GetKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0;
        Modifiers {
            alt,
            ctrl,
            shift,
            mac_cmd: false,
            command: ctrl,
        }
    }
}

fn map_vk_to_egui_key(vk: u16) -> Option<Key> {
    Some(match vk {
        x if x == VK_ESCAPE.0 => Key::Escape,
        x if x == VK_RETURN.0 => Key::Enter,
        x if x == VK_SPACE.0 => Key::Space,
        x if x == VK_BACK.0 => Key::Backspace,
        x if x == VK_DELETE.0 => Key::Delete,
        x if x == VK_TAB.0 => Key::Tab,
        x if x == VK_HOME.0 => Key::Home,
        x if x == VK_END.0 => Key::End,
        x if x == VK_PRIOR.0 => Key::PageUp,
        x if x == VK_NEXT.0 => Key::PageDown,
        x if x == VK_INSERT.0 => Key::Insert,
        x if x == VK_LEFT.0 => Key::ArrowLeft,
        x if x == VK_RIGHT.0 => Key::ArrowRight,
        x if x == VK_UP.0 => Key::ArrowUp,
        x if x == VK_DOWN.0 => Key::ArrowDown,
        x if x == VK_F1.0 => Key::F1,
        x if x == VK_F2.0 => Key::F2,
        x if x == VK_F3.0 => Key::F3,
        x if x == VK_F4.0 => Key::F4,
        x if x == VK_F5.0 => Key::F5,
        x if x == VK_F6.0 => Key::F6,
        x if x == VK_F7.0 => Key::F7,
        x if x == VK_F8.0 => Key::F8,
        x if x == VK_F9.0 => Key::F9,
        x if x == VK_F10.0 => Key::F10,
        x if x == VK_F11.0 => Key::F11,
        x if x == VK_F12.0 => Key::F12,
        0x41..=0x5A => {
            const LETTERS: [Key; 26] = [
                Key::A, Key::B, Key::C, Key::D, Key::E, Key::F, Key::G, Key::H, Key::I, Key::J,
                Key::K, Key::L, Key::M, Key::N, Key::O, Key::P, Key::Q, Key::R, Key::S, Key::T,
                Key::U, Key::V, Key::W, Key::X, Key::Y, Key::Z,
            ];
            LETTERS[(vk - 0x41) as usize]
        }
        0x30..=0x39 => {
            const NUMS: [Key; 10] = [
                Key::Num0, Key::Num1, Key::Num2, Key::Num3, Key::Num4,
                Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9,
            ];
            NUMS[(vk - 0x30) as usize]
        }
        _ => return None,
    })
}

/// Build a high-contrast hardware Win32 cursor (4 arms with black outline,
/// white inner fill, and an empty center gap to see the exact pixel under it).
/// Using a real `HCURSOR` gives ~0 ms scanout latency regardless of render FPS.
fn create_crosshair_cursor() -> HCURSOR {
    unsafe {
        let size = 25i32;
        let center = size / 2; // 12

        let mut pixels = vec![0u8; (size * size * 4) as usize];
        let set_px = |buf: &mut [u8], x: i32, y: i32, b: u8, g: u8, r: u8, a: u8| {
            if x >= 0 && x < size && y >= 0 && y < size {
                let idx = ((y * size + x) * 4) as usize;
                buf[idx] = b;
                buf[idx + 1] = g;
                buf[idx + 2] = r;
                buf[idx + 3] = a;
            }
        };

        // Arm extents: inner gap 3 px, outer tip 10 px from center.
        let arm_min = 3i32;
        let arm_max = 10i32;

        // 1. Black outer outline (3 px wide arms, extended 1 px at tips)
        for d in (arm_min - 1)..=(arm_max + 1) {
            for t in -1..=1 {
                // Skip exact center-side corners for a crisper look
                if d == arm_min - 1 && t != 0 {
                    continue;
                }
                set_px(&mut pixels, center - d, center + t, 0, 0, 0, 240);
                set_px(&mut pixels, center + d, center + t, 0, 0, 0, 240);
                set_px(&mut pixels, center + t, center - d, 0, 0, 0, 240);
                set_px(&mut pixels, center + t, center + d, 0, 0, 0, 240);
            }
        }

        // 2. White inner fill (1 px wide crisp arms)
        for d in arm_min..=arm_max {
            set_px(&mut pixels, center - d, center, 255, 255, 255, 255);
            set_px(&mut pixels, center + d, center, 255, 255, 255, 255);
            set_px(&mut pixels, center, center - d, 255, 255, 255, 255);
            set_px(&mut pixels, center, center + d, 255, 255, 255, 255);
        }

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size, // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let Ok(hbm_color) = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
            return HCURSOR::default();
        };
        if bits.is_null() {
            let _ = DeleteObject(hbm_color.into());
            return HCURSOR::default();
        }
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u8, pixels.len());

        // Dummy monochrome AND mask (zeros; alpha channel in hbm_color controls transparency).
        let stride = ((size + 15) / 16) * 2;
        let mask_bytes = vec![0u8; (stride * size) as usize];
        let hbm_mask = CreateBitmap(size, size, 1, 1, Some(mask_bytes.as_ptr() as *const _));

        let icon_info = ICONINFO {
            fIcon: false.into(),
            xHotspot: center as u32,
            yHotspot: center as u32,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };

        let hicon = CreateIconIndirect(&icon_info).unwrap_or_default();
        let _ = DeleteObject(hbm_color.into());
        if !hbm_mask.is_invalid() {
            let _ = DeleteObject(hbm_mask.into());
        }

        HCURSOR(hicon.0)
    }
}

fn apply_cursor_icon(icon: CursorIcon, crosshair_cursor: HCURSOR) {
    unsafe {
        if icon == CursorIcon::None || icon == CursorIcon::Crosshair {
            if !crosshair_cursor.is_invalid() {
                SetCursor(Some(crosshair_cursor));
                return;
            }
            SetCursor(None);
            return;
        }
        let cursor_id = match icon {
            CursorIcon::Text => IDC_IBEAM,
            CursorIcon::PointingHand => IDC_HAND,
            CursorIcon::ResizeHorizontal | CursorIcon::ResizeWest | CursorIcon::ResizeEast => {
                IDC_SIZEWE
            }
            CursorIcon::ResizeVertical | CursorIcon::ResizeNorth | CursorIcon::ResizeSouth => {
                IDC_SIZENS
            }
            CursorIcon::ResizeNwSe | CursorIcon::ResizeNorthWest | CursorIcon::ResizeSouthEast => {
                IDC_SIZENWSE
            }
            CursorIcon::ResizeNeSw | CursorIcon::ResizeNorthEast | CursorIcon::ResizeSouthWest => {
                IDC_SIZENESW
            }
            CursorIcon::Move | CursorIcon::Grab | CursorIcon::Grabbing => IDC_SIZEALL,
            _ => IDC_ARROW,
        };
        if let Ok(hcur) = LoadCursorW(None, cursor_id) {
            SetCursor(Some(hcur));
        }
    }
}

unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_CLOSE => {
                INPUT_STATE.with(|s| s.borrow_mut().close_requested = true);
                return LRESULT(0);
            }
            WM_SETCURSOR => {
                // Only manage the cursor inside the client area (HTCLIENT == 1).
                if (lparam.0 & 0xFFFF) as u32 == HTCLIENT {
                    let (icon, crosshair) = INPUT_STATE.with(|s| {
                        let st = s.borrow();
                        (st.cursor_icon, st.crosshair_cursor)
                    });
                    apply_cursor_icon(icon, crosshair);
                    return LRESULT(1);
                }
            }
            WM_MOUSEMOVE => {
                let pos = pos_from_lparam(lparam);
                INPUT_STATE.with(|s| {
                    let mut st = s.borrow_mut();
                    // Coalesce high-rate mouse moves when not dragging/drawing so
                    // hover/snapping always processes the latest physical position.
                    if !st.mouse_captured {
                        if let Some(Event::PointerMoved(last)) = st.events.last_mut() {
                            *last = pos;
                            return;
                        }
                    }
                    st.events.push(Event::PointerMoved(pos));
                });
                return LRESULT(0);
            }
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP | WM_MBUTTONDOWN
            | WM_MBUTTONUP => {
                let pos = pos_from_lparam(lparam);
                let (button, pressed) = match msg {
                    WM_LBUTTONDOWN => (PointerButton::Primary, true),
                    WM_LBUTTONUP => (PointerButton::Primary, false),
                    WM_RBUTTONDOWN => (PointerButton::Secondary, true),
                    WM_RBUTTONUP => (PointerButton::Secondary, false),
                    WM_MBUTTONDOWN => (PointerButton::Middle, true),
                    _ => (PointerButton::Middle, false),
                };
                if msg == WM_LBUTTONDOWN {
                    SetCapture(hwnd);
                    INPUT_STATE.with(|s| s.borrow_mut().mouse_captured = true);
                } else if msg == WM_LBUTTONUP {
                    let had = INPUT_STATE.with(|s| {
                        let mut st = s.borrow_mut();
                        let h = st.mouse_captured;
                        st.mouse_captured = false;
                        h
                    });
                    if had {
                        let _ = ReleaseCapture();
                    }
                }
                let modifiers = current_modifiers();
                INPUT_STATE.with(|s| {
                    s.borrow_mut().events.push(Event::PointerButton {
                        pos,
                        button,
                        pressed,
                        modifiers,
                    });
                });
                return LRESULT(0);
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) as i16) as f32 / 120.0;
                let modifiers = current_modifiers();
                INPUT_STATE.with(|s| {
                    s.borrow_mut().events.push(Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: Vec2::new(0.0, delta * 40.0),
                        phase: egui::TouchPhase::Move,
                        modifiers,
                    });
                });
                return LRESULT(0);
            }
            WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP => {
                let pressed = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
                let repeat = pressed && ((lparam.0 as u32) & 0x4000_0000) != 0;
                let vk = wparam.0 as u16;
                let modifiers = current_modifiers();

                if pressed && modifiers.ctrl {
                    if vk == b'C' as u16 {
                        INPUT_STATE.with(|s| s.borrow_mut().events.push(Event::Copy));
                    } else if vk == b'X' as u16 {
                        INPUT_STATE.with(|s| s.borrow_mut().events.push(Event::Cut));
                    } else if vk == b'V' as u16 {
                        if let Ok(text) = Clipboard::new().and_then(|mut cb| cb.get_text()) {
                            INPUT_STATE.with(|s| s.borrow_mut().events.push(Event::Paste(text)));
                        }
                    }
                }

                if let Some(key) = map_vk_to_egui_key(vk) {
                    INPUT_STATE.with(|s| {
                        s.borrow_mut().events.push(Event::Key {
                            key,
                            physical_key: Some(key),
                            pressed,
                            repeat,
                            modifiers,
                        });
                    });
                }

                // Keep Alt+F4 working as close; suppress beep on other SYSKEYDOWN.
                if msg == WM_SYSKEYDOWN && vk != VK_CAPITAL.0 && !(vk == VK_F4.0 && modifiers.alt) {
                    return LRESULT(0);
                }
            }
            WM_CHAR => {
                let unit = wparam.0 as u16;
                INPUT_STATE.with(|s| {
                    let mut st = s.borrow_mut();
                    if (0xD800..=0xDBFF).contains(&unit) {
                        st.pending_surrogate = Some(unit);
                    } else if (0xDC00..=0xDFFF).contains(&unit) {
                        if let Some(high) = st.pending_surrogate.take() {
                            if let Some(Ok(ch)) = char::decode_utf16([high, unit]).next() {
                                st.events.push(Event::Text(ch.to_string()));
                            }
                        }
                    } else {
                        st.pending_surrogate = None;
                        if unit >= 0x20 && unit != 0x7F {
                            if let Some(ch) = char::from_u32(unit as u32) {
                                st.events.push(Event::Text(ch.to_string()));
                            }
                        }
                    }
                });
                return LRESULT(0);
            }
            WM_SETFOCUS => {
                INPUT_STATE.with(|s| s.borrow_mut().events.push(Event::WindowFocused(true)));
                return LRESULT(0);
            }
            WM_KILLFOCUS => {
                INPUT_STATE.with(|s| s.borrow_mut().events.push(Event::WindowFocused(false)));
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}
