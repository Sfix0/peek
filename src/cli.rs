use crate::config::Config;
use crate::grid::{auto_grid_step, render_grid_canvas};
use crate::win_util::{
    self, capture_desktop, capture_window_with_restore, format_numbered_filename,
    format_timestamp_filename, get_foreground_window_hwnd, get_monitors,
    get_window_details_list, get_window_details_list_including_minimized, is_window_minimized,
    WindowDetails,
};
use arboard::{Clipboard, ImageData};
use image::RgbaImage;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::time::Duration;
use windows::Win32::Foundation::HWND;

#[derive(Debug, Clone)]
enum ShotTarget {
    Screen,
    Monitor(usize),
    Active,
    WindowQuery(String),
    Hwnd(isize),
    Pid(u32),
    Region { x: i32, y: i32, w: u32, h: u32 },
}

#[derive(Debug, Clone, Copy)]
enum GridMode {
    Auto,
    Fixed(u32),
}

#[derive(Debug)]
struct ShotOptions {
    target: Option<ShotTarget>,
    out_path: Option<PathBuf>,
    clipboard: bool,
    format: Option<String>,
    quality: Option<u8>,
    delay_secs: Option<f64>,
    cursor: Option<bool>,
    grid: Option<GridMode>,
    restore: Option<bool>,
    settle_ms: Option<u64>,
    crop_titlebar: Option<bool>,
    json: bool,
}

#[derive(serde::Serialize)]
struct ShotResult {
    path: Option<String>,
    width: u32,
    height: u32,
    canvas_width: u32,
    canvas_height: u32,
    origin: [i32; 2],
    grid_step: Option<u32>,
    format: Option<String>,
    clipboard: bool,
    was_minimized: bool,
    restored: bool,
    titlebar_cropped: bool,
    titlebar_warning: Option<String>,
}

struct CaptureOutcome {
    image: RgbaImage,
    origin: [i32; 2],
    was_minimized: bool,
    restored: bool,
    titlebar_cropped: bool,
    titlebar_warning: Option<String>,
}

/// Entry point for CLI commands. Returns `Some(exit_code)` if handled,
/// or `None` if the application should proceed with GUI/daemon mode.
pub fn try_run(args: &[String]) -> Option<i32> {
    if args.len() <= 1 {
        return None;
    }

    let first = args[1].as_str();
    if first == "--overlay" || first == "-o" || first == "--settings" || first == "-s" {
        return None;
    }

    win_util::attach_parent_console();

    let code = match first {
        "-h" | "--help" | "help" => {
            print_help();
            0
        }
        "-V" | "--version" | "version" => {
            println!("peek {}", env!("CARGO_PKG_VERSION"));
            0
        }
        "windows" => cmd_windows(&args[2..]),
        "monitors" => cmd_monitors(&args[2..]),
        "shot" | "capture" => cmd_shot(&args[2..]),
        other => {
            eprintln!("Unknown command or flag: '{other}'\nRun 'peek --help' for usage.");
            1
        }
    };

    Some(code)
}

fn print_help() {
    println!(
        "\
peek {} — Fast screenshot tool for Windows

USAGE:
  peek.exe                      Start background tray daemon
  peek.exe --overlay (-o)       Open screenshot overlay immediately
  peek.exe --settings (-s)      Open settings window
  peek.exe <COMMAND> [OPTIONS]

COMMANDS:
  windows [--json]              List visible windows (HWND, PID, process, title)
  monitors [--json]             List connected monitors and their bounds
  shot [OPTIONS]                Take a headless screenshot (alias: capture)
  help, --help, -h              Show this help message
  version, --version, -V        Show version

SHOT TARGETS (default: --screen):
  --screen                      Capture the entire virtual desktop
  --monitor <INDEX>             Capture a specific monitor by index
  --active                      Capture the currently focused window
  --window <TEXT>               Capture window matching title or process name
  --hwnd <ID>                   Capture window by HWND (hex 0x... or decimal)
  --pid <PID>                   Capture window belonging to process ID
  --region <X,Y,W,H>            Capture a screen rectangle

SHOT OPTIONS:
  --out, -O <PATH>              Save screenshot to a specific file path
  --clip, -c                    Copy screenshot to clipboard
  --format <png|jpg>            Output image format (overrides config)
  --quality <10-100>            JPEG quality (overrides config)
  --delay <SECONDS>             Wait before capturing (e.g. 3 or 1.5)
  --cursor / --no-cursor        Include or exclude the mouse cursor
  --grid [STEP]                 Overlay coordinate ruler canvas & grid (auto step if omitted)
  --restore / --no-restore      Temporarily un-minimize the target window for the capture
  --settle <MS>                 Max wait for a restored window to repaint (default: 250)
  --crop-titlebar / --no-crop-titlebar
                                Crop standard Win32 titlebar (warns if custom/borderless)
  --json                        Output shot metadata as JSON

EXAMPLES:
  peek.exe windows --json
  peek.exe shot --active --clip
  peek.exe shot --window \"Chrome\" --grid --json --out chrome.png
  peek.exe shot --window \"Chrome\" --restore --json --out chrome.png
  peek.exe shot --monitor 0 --delay 2 --out desktop.jpg",
        env!("CARGO_PKG_VERSION")
    );
}

fn cmd_windows(args: &[String]) -> i32 {
    let mut json = false;
    for arg in args {
        match arg.as_str() {
            "--json" => json = true,
            "-h" | "--help" => {
                println!("USAGE: peek.exe windows [--json]");
                return 0;
            }
            other => {
                eprintln!("Unknown option for 'windows': '{other}'");
                return 1;
            }
        }
    }

    let list = get_window_details_list();
    if json {
        match serde_json::to_string_pretty(&list) {
            Ok(s) => println!("{s}"),
            Err(e) => {
                eprintln!("Failed to serialize windows list: {e}");
                return 1;
            }
        }
        return 0;
    }

    println!(
        "{:<12} {:<7} {:<22} {:<8} {}",
        "HWND", "PID", "PROCESS", "OCCLUDED", "TITLE"
    );
    for w in list {
        let occ = if w.is_occluded { "yes" } else { "no" };
        let proc_name = truncate_str(&w.process_name, 21);
        println!(
            "{:<12} {:<7} {:<22} {:<8} {}",
            w.hwnd_hex, w.pid, proc_name, occ, w.title
        );
    }
    0
}

fn cmd_monitors(args: &[String]) -> i32 {
    let mut json = false;
    for arg in args {
        match arg.as_str() {
            "--json" => json = true,
            "-h" | "--help" => {
                println!("USAGE: peek.exe monitors [--json]");
                return 0;
            }
            other => {
                eprintln!("Unknown option for 'monitors': '{other}'");
                return 1;
            }
        }
    }

    let monitors = get_monitors();
    if json {
        match serde_json::to_string_pretty(&monitors) {
            Ok(s) => println!("{s}"),
            Err(e) => {
                eprintln!("Failed to serialize monitors list: {e}");
                return 1;
            }
        }
        return 0;
    }

    println!(
        "{:<6} {:<8} {:<12} {:<24} {}",
        "INDEX", "PRIMARY", "SIZE", "POSITION", "NAME"
    );
    for m in monitors {
        let primary = if m.is_primary { "yes" } else { "no" };
        let size = format!("{}x{}", m.width, m.height);
        let pos = format!("({},{})..({},{})", m.rect[0], m.rect[1], m.rect[2], m.rect[3]);
        println!(
            "{:<6} {:<8} {:<12} {:<24} {}",
            m.index, primary, size, pos, m.name
        );
    }
    0
}

fn cmd_shot(args: &[String]) -> i32 {
    let opts = match parse_shot_args(args) {
        Ok(Some(o)) => o,
        Ok(None) => return 0, // --help printed
        Err(msg) => {
            eprintln!("Error: {msg}");
            return 1;
        }
    };

    if let Some(secs) = opts.delay_secs {
        if secs > 0.0 {
            std::thread::sleep(Duration::from_secs_f64(secs));
        }
    }

    let config = Config::load();
    let include_cursor = opts.cursor.unwrap_or(config.capture_cursor);
    let restore = opts.restore.unwrap_or(config.restore_minimized);
    let crop_titlebar = opts.crop_titlebar.unwrap_or(config.crop_titlebar);
    let settle = Duration::from_millis(opts.settle_ms.unwrap_or(250));
    let target = opts.target.as_ref().cloned().unwrap_or(ShotTarget::Screen);

    let outcome = match capture_target(&target, include_cursor, restore, crop_titlebar, settle) {
        Ok(res) => res,
        Err(msg) => {
            eprintln!("Capture failed: {msg}");
            return 1;
        }
    };
    let mut image = outcome.image;
    let origin = outcome.origin;
    let was_minimized = outcome.was_minimized;
    let restored = outcome.restored;
    let titlebar_cropped = outcome.titlebar_cropped;
    let titlebar_warning = outcome.titlebar_warning;

    if let Some(warn) = &titlebar_warning {
        if !opts.json {
            eprintln!("Warning: {warn}");
        }
    }

    let orig_w = image.width();
    let orig_h = image.height();

    let resolved_grid_step = opts.grid.map(|mode| match mode {
        GridMode::Auto => auto_grid_step(orig_w, orig_h),
        GridMode::Fixed(step) => step,
    });

    if let Some(step) = resolved_grid_step {
        image = render_grid_canvas(&image, step, (origin[0], origin[1]));
    }

    if opts.clipboard {
        let img_data = ImageData {
            width: image.width() as usize,
            height: image.height() as usize,
            bytes: Cow::Borrowed(image.as_raw()),
        };
        if let Err(e) = Clipboard::new().and_then(|mut cb| cb.set_image(img_data)) {
            eprintln!("Failed to copy to clipboard: {e}");
            return 1;
        }
        if !opts.json {
            println!(
                "Copied to clipboard ({}x{} at {},{})",
                orig_w, orig_h, origin[0], origin[1]
            );
        }
    }

    let mut saved_path: Option<String> = None;
    let mut saved_format: Option<String> = None;

    // Save to file if --out is given, or if --clip was not requested.
    if opts.out_path.is_some() || !opts.clipboard {
        let ext = resolve_format(&opts, &config);
        let out_path = match &opts.out_path {
            Some(p) => p.clone(),
            None => default_output_path(&config, ext),
        };

        if opts.format.is_some() {
            if let Some(path_ext) = out_path.extension().and_then(|e| e.to_str()) {
                let normalized = if path_ext.eq_ignore_ascii_case("jpeg") {
                    "jpg"
                } else {
                    path_ext
                };
                if !normalized.eq_ignore_ascii_case(ext) {
                    eprintln!(
                        "Warning: encoding as {ext} despite '.{path_ext}' extension on '{}'",
                        out_path.display()
                    );
                }
            }
        }

        if let Some(parent) = out_path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }

        let quality = opts.quality.unwrap_or(config.jpeg_quality).clamp(10, 100);
        if let Err(e) = save_image(&image, &out_path, ext, quality) {
            eprintln!("Failed to save '{}': {e}", out_path.display());
            return 1;
        }
        saved_path = Some(out_path.display().to_string());
        saved_format = Some(ext.to_string());
        if !opts.json {
            println!(
                "Saved: {} ({}x{} at {},{})",
                out_path.display(),
                orig_w,
                orig_h,
                origin[0],
                origin[1]
            );
        }
    }

    if opts.json {
        let result = ShotResult {
            path: saved_path,
            width: orig_w,
            height: orig_h,
            canvas_width: image.width(),
            canvas_height: image.height(),
            origin,
            grid_step: resolved_grid_step,
            format: saved_format,
            clipboard: opts.clipboard,
            was_minimized,
            restored,
            titlebar_cropped,
            titlebar_warning,
        };
        match serde_json::to_string_pretty(&result) {
            Ok(s) => println!("{s}"),
            Err(e) => {
                eprintln!("Failed to serialize shot result: {e}");
                return 1;
            }
        }
    }

    0
}

fn parse_shot_args(args: &[String]) -> Result<Option<ShotOptions>, String> {
    let mut opts = ShotOptions {
        target: None,
        out_path: None,
        clipboard: false,
        format: None,
        quality: None,
        delay_secs: None,
        cursor: None,
        grid: None,
        restore: None,
        settle_ms: None,
        crop_titlebar: None,
        json: false,
    };

    let mut set_target = |t: ShotTarget| -> Result<(), String> {
        if opts.target.is_some() {
            return Err("Only one capture target may be specified".to_string());
        }
        opts.target = Some(t);
        Ok(())
    };

    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        let next_val = |idx: &mut usize, name: &str| -> Result<String, String> {
            *idx += 1;
            args.get(*idx)
                .cloned()
                .ok_or_else(|| format!("Missing value for {name}"))
        };

        match flag {
            "-h" | "--help" => {
                print_help();
                return Ok(None);
            }
            "--screen" => set_target(ShotTarget::Screen)?,
            "--active" => set_target(ShotTarget::Active)?,
            "--monitor" => {
                let val = next_val(&mut i, "--monitor")?;
                let idx: usize = val
                    .parse()
                    .map_err(|_| format!("Invalid monitor index: '{val}'"))?;
                set_target(ShotTarget::Monitor(idx))?;
            }
            "--window" => {
                let val = next_val(&mut i, "--window")?;
                set_target(ShotTarget::WindowQuery(val))?;
            }
            "--hwnd" => {
                let val = next_val(&mut i, "--hwnd")?;
                let hwnd = parse_hwnd(&val)?;
                set_target(ShotTarget::Hwnd(hwnd))?;
            }
            "--pid" => {
                let val = next_val(&mut i, "--pid")?;
                let pid: u32 = val.parse().map_err(|_| format!("Invalid PID: '{val}'"))?;
                set_target(ShotTarget::Pid(pid))?;
            }
            "--region" => {
                let val = next_val(&mut i, "--region")?;
                let (x, y, w, h) = parse_region(&val)?;
                set_target(ShotTarget::Region { x, y, w, h })?;
            }
            "--out" | "-O" => {
                let val = next_val(&mut i, flag)?;
                opts.out_path = Some(PathBuf::from(val));
            }
            "--clip" | "-c" => opts.clipboard = true,
            "--format" => {
                let val = next_val(&mut i, "--format")?.to_ascii_lowercase();
                if val != "png" && val != "jpg" && val != "jpeg" {
                    return Err(format!("Unsupported format '{val}' (use png or jpg)"));
                }
                opts.format = Some(if val == "jpeg" { "jpg".to_string() } else { val });
            }
            "--quality" => {
                let val = next_val(&mut i, "--quality")?;
                let q: u8 = val
                    .parse()
                    .map_err(|_| format!("Invalid quality value: '{val}'"))?;
                if !(10..=100).contains(&q) {
                    return Err(format!("Quality must be between 10 and 100 (got {q})"));
                }
                opts.quality = Some(q);
            }
            "--delay" => {
                let val = next_val(&mut i, "--delay")?;
                let secs: f64 = val
                    .parse()
                    .map_err(|_| format!("Invalid delay seconds: '{val}'"))?;
                if secs < 0.0 {
                    return Err("Delay cannot be negative".to_string());
                }
                opts.delay_secs = Some(secs);
            }
            "--cursor" => opts.cursor = Some(true),
            "--no-cursor" => opts.cursor = Some(false),
            "--restore" => opts.restore = Some(true),
            "--no-restore" => opts.restore = Some(false),
            "--crop-titlebar" => opts.crop_titlebar = Some(true),
            "--no-crop-titlebar" => opts.crop_titlebar = Some(false),
            "--settle" => {
                let val = next_val(&mut i, "--settle")?;
                let ms: u64 = val
                    .parse()
                    .map_err(|_| format!("Invalid settle milliseconds: '{val}'"))?;
                if ms > 10_000 {
                    return Err("Settle time cannot exceed 10000 ms".to_string());
                }
                opts.settle_ms = Some(ms);
            }
            "--json" => opts.json = true,
            "--grid" => {
                if let Some(next) = args.get(i + 1) {
                    if !next.starts_with('-') {
                        if let Ok(step) = next.parse::<u32>() {
                            if step < 10 {
                                return Err("Grid step must be at least 10 pixels".to_string());
                            }
                            opts.grid = Some(GridMode::Fixed(step));
                            i += 2;
                            continue;
                        }
                    }
                }
                opts.grid = Some(GridMode::Auto);
            }
            other => return Err(format!("Unknown option: '{other}'")),
        }
        i += 1;
    }

    Ok(Some(opts))
}

fn capture_target(
    target: &ShotTarget,
    include_cursor: bool,
    restore: bool,
    crop_titlebar: bool,
    settle: Duration,
) -> Result<CaptureOutcome, String> {
    match target {
        ShotTarget::Screen => {
            let (img, vx, vy, _, _) =
                capture_desktop(include_cursor).ok_or("Failed to capture desktop")?;
            Ok(CaptureOutcome {
                image: img,
                origin: [vx, vy],
                was_minimized: false,
                restored: false,
                titlebar_cropped: false,
                titlebar_warning: None,
            })
        }
        ShotTarget::Monitor(idx) => {
            let monitors = get_monitors();
            let mon = monitors
                .get(*idx)
                .ok_or_else(|| format!("Monitor index {idx} not found (available: {})", monitors.len()))?;
            let (desktop, vx, vy, _, _) =
                capture_desktop(include_cursor).ok_or("Failed to capture desktop")?;
            let img = crop_virtual_rect(
                &desktop,
                vx,
                vy,
                mon.rect[0],
                mon.rect[1],
                mon.width.max(1) as u32,
                mon.height.max(1) as u32,
            )?;
            Ok(CaptureOutcome {
                image: img,
                origin: [mon.rect[0], mon.rect[1]],
                was_minimized: false,
                restored: false,
                titlebar_cropped: false,
                titlebar_warning: None,
            })
        }
        ShotTarget::Region { x, y, w, h } => {
            let (desktop, vx, vy, _, _) =
                capture_desktop(include_cursor).ok_or("Failed to capture desktop")?;
            let img = crop_virtual_rect(&desktop, vx, vy, *x, *y, *w, *h)?;
            Ok(CaptureOutcome {
                image: img,
                origin: [*x, *y],
                was_minimized: false,
                restored: false,
                titlebar_cropped: false,
                titlebar_warning: None,
            })
        }
        ShotTarget::Active => {
            let hwnd = get_foreground_window_hwnd().ok_or("No active foreground window found")?;
            capture_hwnd(hwnd, "Active window", restore, crop_titlebar, settle)
        }
        ShotTarget::Hwnd(id) => {
            let hwnd = HWND(*id as *mut core::ffi::c_void);
            capture_hwnd(
                hwnd,
                &format!("Window HWND 0x{:X}", *id as usize),
                restore,
                crop_titlebar,
                settle,
            )
        }
        ShotTarget::WindowQuery(query) => {
            let q = query.to_ascii_lowercase();
            let windows = get_window_details_list_including_minimized();
            let matched = find_window(&windows, |w| {
                w.title.to_ascii_lowercase().contains(&q)
                    || w.process_name.to_ascii_lowercase().contains(&q)
            })
            .ok_or_else(|| format!("No window matching '{query}'"))?;
            let hwnd = HWND(matched.hwnd as *mut core::ffi::c_void);
            capture_hwnd(
                hwnd,
                &format!("Window '{}'", matched.title),
                restore,
                crop_titlebar,
                settle,
            )
        }
        ShotTarget::Pid(pid) => {
            let windows = get_window_details_list_including_minimized();
            let matched = find_window(&windows, |w| w.pid == *pid)
                .ok_or_else(|| format!("No window for PID {pid}"))?;
            let hwnd = HWND(matched.hwnd as *mut core::ffi::c_void);
            capture_hwnd(
                hwnd,
                &format!("Window '{}' (PID {pid})", matched.title),
                restore,
                crop_titlebar,
                settle,
            )
        }
    }
}

/// Capture a window, returning a clear error when it is minimized and
/// restoring was not explicitly requested.
fn capture_hwnd(
    hwnd: HWND,
    label: &str,
    restore: bool,
    crop_titlebar: bool,
    settle: Duration,
) -> Result<CaptureOutcome, String> {
    if is_window_minimized(hwnd) && !restore {
        return Err(format!(
            "{label} is minimized. Re-run with --restore to capture it \
             (it will be minimized again afterwards)."
        ));
    }

    let captured = capture_window_with_restore(hwnd, restore, settle).ok_or_else(|| {
        format!("Failed to capture {label} (it may be hidden or on another virtual desktop)")
    })?;

    let mut image = captured.image;
    let mut origin = [captured.rect[0], captured.rect[1]];
    let mut titlebar_cropped = false;
    let mut titlebar_warning = None;

    if crop_titlebar {
        let frame_rect = win_util::get_window_frame_rect(hwnd);
        if let Some(title_h) = win_util::get_standard_titlebar_height(hwnd, frame_rect) {
            let crop_top = (frame_rect.top + title_h - captured.rect[1]).max(0) as u32;
            if crop_top > 0 && crop_top + 10 < image.height() {
                let h = image.height() - crop_top;
                let w = image.width();
                image = image::imageops::crop_imm(&image, 0, crop_top, w, h).to_image();
                origin[1] += crop_top as i32;
                titlebar_cropped = true;
            } else {
                titlebar_warning = Some(format!(
                    "{label}: titlebar height ({title_h} px) could not be applied to capture bounds; image was not cropped"
                ));
            }
        } else {
            titlebar_warning = Some(format!(
                "{label}: standard Win32 titlebar not detected (custom or borderless titlebar); titlebar was not cropped"
            ));
        }
    }

    Ok(CaptureOutcome {
        image,
        origin,
        was_minimized: captured.was_minimized,
        restored: captured.restored,
        titlebar_cropped,
        titlebar_warning,
    })
}

fn find_window<'a, F>(windows: &'a [WindowDetails], predicate: F) -> Option<&'a WindowDetails>
where
    F: Fn(&WindowDetails) -> bool,
{
    windows.iter().find(|w| predicate(w))
}

fn crop_virtual_rect(
    desktop: &RgbaImage,
    vx: i32,
    vy: i32,
    rx: i32,
    ry: i32,
    rw: u32,
    rh: u32,
) -> Result<RgbaImage, String> {
    let left = (rx - vx).max(0) as u32;
    let top = (ry - vy).max(0) as u32;
    if left >= desktop.width() || top >= desktop.height() {
        return Err("Requested region is outside desktop bounds".to_string());
    }
    let width = rw.min(desktop.width() - left);
    let height = rh.min(desktop.height() - top);
    if width == 0 || height == 0 {
        return Err("Requested region has zero area".to_string());
    }
    Ok(image::imageops::crop_imm(desktop, left, top, width, height).to_image())
}

fn resolve_format<'a>(opts: &'a ShotOptions, config: &'a Config) -> &'static str {
    if let Some(fmt) = &opts.format {
        return if fmt == "jpg" { "jpg" } else { "png" };
    }
    if let Some(path) = &opts.out_path {
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            if ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg") {
                return "jpg";
            }
            if ext.eq_ignore_ascii_case("png") {
                return "png";
            }
        }
    }
    if config.image_format.eq_ignore_ascii_case("jpg")
        || config.image_format.eq_ignore_ascii_case("jpeg")
    {
        "jpg"
    } else {
        "png"
    }
}

fn default_output_path(config: &Config, ext: &str) -> PathBuf {
    let dir = if !config.save_directory.trim().is_empty() {
        PathBuf::from(config.save_directory.trim())
    } else {
        config.get_save_dir()
    };
    let filename = if config.filename_format.eq_ignore_ascii_case("counter") {
        format_numbered_filename(&dir, &config.filename_prefix, ext)
    } else {
        format_timestamp_filename(&config.filename_prefix, ext)
    };
    dir.join(filename)
}

fn save_image(img: &RgbaImage, path: &Path, ext: &str, quality: u8) -> Result<(), String> {
    let mut file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    if ext == "jpg" {
        let rgb = image::DynamicImage::ImageRgba8(img.clone()).to_rgb8();
        let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, quality);
        rgb.write_with_encoder(enc).map_err(|e| e.to_string())
    } else {
        let enc = image::codecs::png::PngEncoder::new(&mut file);
        img.write_with_encoder(enc).map_err(|e| e.to_string())
    }
}

fn parse_hwnd(val: &str) -> Result<isize, String> {
    let s = val.trim();
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        usize::from_str_radix(hex, 16)
            .map(|v| v as isize)
            .map_err(|_| format!("Invalid hex HWND: '{val}'"))
    } else {
        s.parse::<isize>()
            .map_err(|_| format!("Invalid HWND: '{val}'"))
    }
}

fn parse_region(val: &str) -> Result<(i32, i32, u32, u32), String> {
    let parts: Vec<&str> = val.split(',').map(|s| s.trim()).collect();
    if parts.len() != 4 {
        return Err(format!("Region must be X,Y,W,H (got '{val}')"));
    }
    let x: i32 = parts[0].parse().map_err(|_| format!("Invalid X: '{}'", parts[0]))?;
    let y: i32 = parts[1].parse().map_err(|_| format!("Invalid Y: '{}'", parts[1]))?;
    let w: u32 = parts[2].parse().map_err(|_| format!("Invalid W: '{}'", parts[2]))?;
    let h: u32 = parts[3].parse().map_err(|_| format!("Invalid H: '{}'", parts[3]))?;
    if w == 0 || h == 0 {
        return Err("Region width and height must be > 0".to_string());
    }
    Ok((x, y, w, h))
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Option<ShotOptions>, String> {
        let owned: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        parse_shot_args(&owned)
    }

    #[test]
    fn parse_restore_and_settle() {
        let opts = parse(&["--hwnd", "0x1234", "--restore", "--settle", "300"])
            .unwrap()
            .unwrap();
        assert!(matches!(opts.target, Some(ShotTarget::Hwnd(0x1234))));
        assert_eq!(opts.restore, Some(true));
        assert_eq!(opts.settle_ms, Some(300));
    }

    #[test]
    fn parse_no_restore_overrides_config() {
        let opts = parse(&["--window", "Chrome", "--no-restore"])
            .unwrap()
            .unwrap();
        assert_eq!(opts.restore, Some(false));
        assert!(opts.settle_ms.is_none());
    }

    #[test]
    fn reject_excessive_settle() {
        assert!(parse(&["--settle", "10001"]).is_err());
    }

    #[test]
    fn parse_crop_titlebar_flags() {
        let on = parse(&["--active", "--crop-titlebar"]).unwrap().unwrap();
        assert_eq!(on.crop_titlebar, Some(true));

        let off = parse(&["--active", "--no-crop-titlebar"]).unwrap().unwrap();
        assert_eq!(off.crop_titlebar, Some(false));
    }
}
