use super::log::debug_log;
use image::RgbaImage;
use std::time::Instant;
use windows::core::Interface;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
    D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_B8G8R8A8_UNORM_SRGB, DXGI_FORMAT_R10G10B10A2_UNORM,
    DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
    DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_ROTATE180, DXGI_MODE_ROTATION_ROTATE270,
    DXGI_MODE_ROTATION_ROTATE90, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIDevice, IDXGIFactory1, IDXGIOutput1, IDXGIOutputDuplication,
    IDXGIResource, DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

/// Capture the entire virtual desktop using the DXGI Desktop Duplication API.
///
/// When `shared` is provided, reuses the caller's `ID3D11Device` /
/// `ID3D11DeviceContext` for any output attached to the same GPU adapter,
/// avoiding the ~125 ms `D3D11CreateDevice` overhead per screenshot.
///
/// Returns `None` if DXGI duplication is unavailable, access is lost (e.g. legacy
/// exclusive fullscreen or UAC prompt), or any attached monitor cannot be read,
/// allowing the caller to fall back to GDI `BitBlt`.
pub fn capture_desktop_dxgi(
    shared: Option<(&ID3D11Device, &ID3D11DeviceContext)>,
) -> Option<(RgbaImage, i32, i32, u32, u32)> {
    unsafe {
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);

        if vw <= 0 || vh <= 0 {
            return None;
        }

        let shared_luid = shared.and_then(|(dev, _)| {
            let dxgi_dev: IDXGIDevice = dev.cast().ok()?;
            let adapter = dxgi_dev.GetAdapter().ok()?;
            let desc = adapter.GetDesc().ok()?;
            Some((desc.AdapterLuid.LowPart, desc.AdapterLuid.HighPart))
        });

        let t_total = Instant::now();
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let t_factory = t_total.elapsed().as_secs_f64() * 1000.0;
        let mut out_pixels = vec![0u8; (vw as usize) * (vh as usize) * 4];
        let mut attached_outputs = 0usize;
        let mut captured_outputs = 0usize;
        debug_log(&format!("dxgi[t]: CreateDXGIFactory1 = {t_factory:.2} ms"));

        let mut adapter_idx = 0u32;
        while let Ok(adapter) = factory.EnumAdapters1(adapter_idx) {
            adapter_idx += 1;

            let adapter_luid = adapter
                .GetDesc1()
                .ok()
                .map(|d| (d.AdapterLuid.LowPart, d.AdapterLuid.HighPart));

            let mut device_opt: Option<ID3D11Device> = None;
            let mut context_opt: Option<ID3D11DeviceContext> = None;

            let mut output_idx = 0u32;
            while let Ok(output) = adapter.EnumOutputs(output_idx) {
                output_idx += 1;

                let desc = match output.GetDesc() {
                    Ok(d) => d,
                    Err(_) => continue,
                };
                if !desc.AttachedToDesktop.as_bool() {
                    continue;
                }
                attached_outputs += 1;

                // Reuse the caller's device when it lives on this adapter;
                // otherwise lazily create one.
                if device_opt.is_none() {
                    if let (Some((s_dev, s_ctx)), Some(s_luid), Some(a_luid)) =
                        (shared, shared_luid, adapter_luid)
                    {
                        if s_luid == a_luid {
                            device_opt = Some(s_dev.clone());
                            context_opt = Some(s_ctx.clone());
                            debug_log("dxgi[t]: reusing shared D3D11Device");
                        }
                    }
                }
                if device_opt.is_none() {
                    let t_dev = Instant::now();
                    let feature_levels = [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0];
                    let mut device: Option<ID3D11Device> = None;
                    let mut context: Option<ID3D11DeviceContext> = None;
                    let hr = D3D11CreateDevice(
                        &adapter,
                        D3D_DRIVER_TYPE_UNKNOWN,
                        Default::default(),
                        Default::default(),
                        Some(&feature_levels),
                        D3D11_SDK_VERSION,
                        Some(&mut device),
                        None,
                        Some(&mut context),
                    );
                    debug_log(&format!(
                        "dxgi[t]: D3D11CreateDevice = {:.2} ms",
                        t_dev.elapsed().as_secs_f64() * 1000.0
                    ));
                    if hr.is_err() {
                        debug_log(&format!("dxgi: D3D11CreateDevice failed: {:?}", hr));
                        return None;
                    }
                    device_opt = device;
                    context_opt = context;
                }

                let device = device_opt.as_ref()?;
                let context = context_opt.as_ref()?;

                let output1: IDXGIOutput1 = match output.cast() {
                    Ok(o) => o,
                    Err(e) => {
                        debug_log(&format!("dxgi: output.cast::<IDXGIOutput1>() failed: {e:?}"));
                        return None;
                    }
                };
                let t_dupl = Instant::now();
                let dupl: IDXGIOutputDuplication = match output1.DuplicateOutput(device) {
                    Ok(d) => d,
                    Err(e) => {
                        debug_log(&format!("dxgi: DuplicateOutput failed: {e:?}"));
                        return None;
                    }
                };
                debug_log(&format!(
                    "dxgi[t]: DuplicateOutput = {:.2} ms",
                    t_dupl.elapsed().as_secs_f64() * 1000.0
                ));

                let ok = capture_single_output(
                    device,
                    context,
                    &dupl,
                    desc.DesktopCoordinates,
                    desc.Rotation,
                    vx,
                    vy,
                    vw,
                    vh,
                    &mut out_pixels,
                );
                if !ok {
                    return None;
                }
                captured_outputs += 1;
            }
        }

        if attached_outputs == 0 || captured_outputs != attached_outputs {
            return None;
        }

        let img = RgbaImage::from_raw(vw as u32, vh as u32, out_pixels)?;
        Some((img, vx, vy, vw as u32, vh as u32))
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn capture_single_output(
    device: &ID3D11Device,
    context: &ID3D11DeviceContext,
    dupl: &IDXGIOutputDuplication,
    coords: windows::Win32::Foundation::RECT,
    rotation: windows::Win32::Graphics::Dxgi::Common::DXGI_MODE_ROTATION,
    vx: i32,
    vy: i32,
    vw: i32,
    vh: i32,
    dst: &mut [u8],
) -> bool {
    unsafe {
        // Right after DuplicateOutput, the first AcquireNextFrame call can return
        // WAIT_TIMEOUT or a metadata-only frame before the compositor hands us pixels.
        let mut frame_info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut resource_opt: Option<IDXGIResource> = None;

        for attempt in 0..8 {
            let timeout_ms = if attempt == 0 { 150 } else { 80 };
            let t_acq = Instant::now();
            match dupl.AcquireNextFrame(timeout_ms, &mut frame_info, &mut resource_opt) {
                Ok(()) => {
                    let acq_ms = t_acq.elapsed().as_secs_f64() * 1000.0;
                    if frame_info.LastPresentTime != 0 && resource_opt.is_some() {
                        debug_log(&format!(
                            "dxgi[t]: AcquireNextFrame attempt {attempt} = {acq_ms:.2} ms (LastPresentTime={})",
                            frame_info.LastPresentTime
                        ));
                        break;
                    }
                    debug_log(&format!(
                        "dxgi[t]: AcquireNextFrame attempt {attempt} = {acq_ms:.2} ms (LastPresentTime={}, resource_some={}, retrying)",
                        frame_info.LastPresentTime,
                        resource_opt.is_some()
                    ));
                    resource_opt = None;
                    let _ = dupl.ReleaseFrame();
                }
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => {
                    debug_log(&format!(
                        "dxgi[t]: AcquireNextFrame attempt {attempt} timed out after {:.2} ms",
                        t_acq.elapsed().as_secs_f64() * 1000.0
                    ));
                    continue;
                }
                Err(e) => {
                    debug_log(&format!("dxgi: AcquireNextFrame failed: {e:?}"));
                    return false;
                }
            }
        }

        let Some(resource) = resource_opt else {
            debug_log("dxgi: AcquireNextFrame exhausted attempts with no resource");
            return false;
        };

        let copied = (|| -> bool {
            let src_tex: ID3D11Texture2D = match resource.cast() {
                Ok(t) => t,
                Err(_) => return false,
            };

            let mut src_desc = D3D11_TEXTURE2D_DESC::default();
            src_tex.GetDesc(&mut src_desc);

            debug_log(&format!(
                "dxgi: output texture {}x{}, format={:?}, rotation={:?}",
                src_desc.Width, src_desc.Height, src_desc.Format, rotation
            ));

            let staging_desc = D3D11_TEXTURE2D_DESC {
                Width: src_desc.Width,
                Height: src_desc.Height,
                MipLevels: 1,
                ArraySize: 1,
                Format: src_desc.Format,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
            };

            let mut staging_opt: Option<ID3D11Texture2D> = None;
            if device
                .CreateTexture2D(&staging_desc, None, Some(&mut staging_opt))
                .is_err()
            {
                return false;
            }
            let Some(staging) = staging_opt else {
                return false;
            };

            let t_copy = Instant::now();
            context.CopyResource(&staging, &src_tex);

            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            if context
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .is_err()
            {
                return false;
            }
            let copy_map_ms = t_copy.elapsed().as_secs_f64() * 1000.0;
            let t_convert = Instant::now();

            let tex_w = src_desc.Width as usize;
            let tex_h = src_desc.Height as usize;
            let row_pitch = mapped.RowPitch as usize;
            let src_base = mapped.pData as *const u8;

            let format = src_desc.Format;
            let bpp = if format == DXGI_FORMAT_R16G16B16A16_FLOAT {
                8usize
            } else if format == DXGI_FORMAT_B8G8R8A8_UNORM
                || format == DXGI_FORMAT_B8G8R8A8_UNORM_SRGB
                || format == DXGI_FORMAT_R8G8B8A8_UNORM
                || format == DXGI_FORMAT_R8G8B8A8_UNORM_SRGB
                || format == DXGI_FORMAT_R10G10B10A2_UNORM
            {
                4usize
            } else {
                debug_log(&format!("dxgi: unsupported format {:?}", format));
                context.Unmap(&staging, 0);
                return false;
            };

            let dst_origin_x = coords.left - vx;
            let dst_origin_y = coords.top - vy;
            let out_w = (coords.right - coords.left).max(0) as usize;
            let out_h = (coords.bottom - coords.top).max(0) as usize;

            for sy in 0..tex_h {
                let row_ptr = src_base.add(sy * row_pitch);
                for sx in 0..tex_w {
                    let (dx, dy) = match rotation {
                        DXGI_MODE_ROTATION_ROTATE90 => (tex_h.saturating_sub(1 + sy), sx),
                        DXGI_MODE_ROTATION_ROTATE180 => {
                            (tex_w.saturating_sub(1 + sx), tex_h.saturating_sub(1 + sy))
                        }
                        DXGI_MODE_ROTATION_ROTATE270 => (sy, tex_w.saturating_sub(1 + sx)),
                        r if r == DXGI_MODE_ROTATION_IDENTITY => (sx, sy),
                        _ => (sx, sy),
                    };

                    if dx >= out_w || dy >= out_h {
                        continue;
                    }

                    let vx_px = dst_origin_x + dx as i32;
                    let vy_px = dst_origin_y + dy as i32;
                    if vx_px < 0 || vy_px < 0 || vx_px >= vw || vy_px >= vh {
                        continue;
                    }

                    let p = row_ptr.add(sx * bpp);
                    let rgba = if format == DXGI_FORMAT_B8G8R8A8_UNORM
                        || format == DXGI_FORMAT_B8G8R8A8_UNORM_SRGB
                    {
                        [*p.add(2), *p.add(1), *p, 255]
                    } else if format == DXGI_FORMAT_R8G8B8A8_UNORM
                        || format == DXGI_FORMAT_R8G8B8A8_UNORM_SRGB
                    {
                        [*p, *p.add(1), *p.add(2), 255]
                    } else if format == DXGI_FORMAT_R10G10B10A2_UNORM {
                        let v = (p as *const u32).read_unaligned();
                        let r = (((v) & 0x3FF) * 255 / 1023) as u8;
                        let g = (((v >> 10) & 0x3FF) * 255 / 1023) as u8;
                        let b = (((v >> 20) & 0x3FF) * 255 / 1023) as u8;
                        [r, g, b, 255]
                    } else {
                        // DXGI_FORMAT_R16G16B16A16_FLOAT (scRGB HDR -> sRGB SDR approximation)
                        let r_h = (p as *const u16).read_unaligned();
                        let g_h = (p.add(2) as *const u16).read_unaligned();
                        let b_h = (p.add(4) as *const u16).read_unaligned();
                        [
                            linear_to_srgb_u8(f16_to_f32(r_h)),
                            linear_to_srgb_u8(f16_to_f32(g_h)),
                            linear_to_srgb_u8(f16_to_f32(b_h)),
                            255,
                        ]
                    };

                    let dst_idx = ((vy_px as usize) * (vw as usize) + (vx_px as usize)) * 4;
                    dst[dst_idx..dst_idx + 4].copy_from_slice(&rgba);
                }
            }

            let convert_ms = t_convert.elapsed().as_secs_f64() * 1000.0;
            context.Unmap(&staging, 0);
            debug_log(&format!(
                "dxgi[t]: CopyResource+Map = {copy_map_ms:.2} ms, CPU_convert = {convert_ms:.2} ms"
            ));
            true
        })();

        let _ = dupl.ReleaseFrame();
        copied
    }
}

/// Convert IEEE 754 half-precision float (`f16`) bits to `f32`.
fn f16_to_f32(bits: u16) -> f32 {
    let sign = ((bits >> 15) & 1) as u32;
    let exp = ((bits >> 10) & 0x1F) as i32;
    let mant = (bits & 0x3FF) as u32;

    let f32_bits = if exp == 0 {
        if mant == 0 {
            sign << 31
        } else {
            let mut m = mant;
            let mut e = -14i32;
            while (m & 0x400) == 0 {
                m <<= 1;
                e -= 1;
            }
            m &= 0x3FF;
            (sign << 31) | (((e + 127) as u32) << 23) | (m << 13)
        }
    } else if exp == 31 {
        (sign << 31) | (0xFF << 23) | (mant << 13)
    } else {
        (sign << 31) | (((exp - 15 + 127) as u32) << 23) | (mant << 13)
    };

    f32::from_bits(f32_bits)
}

fn linear_to_srgb_u8(linear: f32) -> u8 {
    let x = linear.clamp(0.0, 1.0);
    let srgb = if x <= 0.003_130_8 {
        12.92 * x
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    };
    (srgb * 255.0 + 0.5).clamp(0.0, 255.0) as u8
}
