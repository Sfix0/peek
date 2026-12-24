use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use windows::core::PCWSTR;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// Rotate `peek.log` -> `peek.old.log` once it exceeds this size (512 KB).
const MAX_LOG_BYTES: u64 = 512 * 1024;

static LOG_ENABLED: AtomicBool = AtomicBool::new(false);
static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();

#[repr(C)]
#[allow(non_snake_case)]
struct SYSTEMTIME {
    wYear: u16,
    wMonth: u16,
    wDayOfWeek: u16,
    wDay: u16,
    wHour: u16,
    wMinute: u16,
    wSecond: u16,
    wMilliseconds: u16,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLocalTime(lpSystemTime: *mut SYSTEMTIME);
}

/// Enable or disable writing diagnostic events to `peek.log`.
pub fn set_enabled(enabled: bool) {
    LOG_ENABLED.store(enabled, Ordering::Relaxed);
}

/// Returns whether diagnostic logging is currently enabled.
pub fn is_enabled() -> bool {
    LOG_ENABLED.load(Ordering::Relaxed)
}

/// Return the path to `peek.log` next to the executable (or `%TEMP%\peek.log`
/// when the executable directory is not writable).
pub fn log_path() -> PathBuf {
    LOG_PATH
        .get_or_init(|| {
            if let Ok(exe) = std::env::current_exe() {
                if let Some(dir) = exe.parent() {
                    let candidate = dir.join("peek.log");
                    if candidate.exists()
                        || OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(&candidate)
                            .is_ok()
                    {
                        // If we created an empty probe file while logging is off, remove it cleanly.
                        if !is_enabled() {
                            if let Ok(meta) = fs::metadata(&candidate) {
                                if meta.len() == 0 {
                                    let _ = fs::remove_file(&candidate);
                                }
                            }
                        }
                        return candidate;
                    }
                }
            }
            std::env::temp_dir().join("peek.log")
        })
        .clone()
}

/// Append a timestamped diagnostic message to `peek.log` if logging is enabled.
///
/// Automatically rotates `peek.log` to `peek.old.log` once it exceeds 512 KB.
pub fn debug_log(msg: &str) {
    if !is_enabled() {
        return;
    }

    let path = log_path();
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() >= MAX_LOG_BYTES {
            let old_path = path.with_file_name("peek.old.log");
            let _ = fs::remove_file(&old_path);
            let _ = fs::rename(&path, &old_path);
        }
    }

    let mut st = SYSTEMTIME {
        wYear: 0,
        wMonth: 0,
        wDayOfWeek: 0,
        wDay: 0,
        wHour: 0,
        wMinute: 0,
        wSecond: 0,
        wMilliseconds: 0,
    };
    unsafe {
        GetLocalTime(&mut st);
    }

    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(
            file,
            "[{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}] {}",
            st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond, st.wMilliseconds, msg
        );
    }
}

/// Open `peek.log` in the user's default text editor (creating an empty file if missing).
pub fn open_log_file() {
    let path = log_path();
    if !path.exists() {
        let _ = fs::write(&path, "");
    }
    let wide_op: Vec<u16> = "open\0".encode_utf16().collect();
    let wide_path: Vec<u16> = path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let _ = ShellExecuteW(
            None,
            PCWSTR(wide_op.as_ptr()),
            PCWSTR(wide_path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

/// Open Windows Explorer with `peek.log` selected (or its parent folder if missing).
pub fn reveal_log_file() {
    let path = log_path();
    if path.exists() {
        let _ = Command::new("explorer.exe")
            .arg(format!("/select,{}", path.display()))
            .spawn();
    } else if let Some(parent) = path.parent() {
        let _ = Command::new("explorer.exe").arg(parent).spawn();
    }
}

/// Remove `peek.log` and `peek.old.log` if present.
pub fn clear_log() {
    let path = log_path();
    let _ = fs::remove_file(&path);
    let _ = fs::remove_file(path.with_file_name("peek.old.log"));
}

/// Read up to the last `max_bytes` of `peek.log` as UTF-8, returning `(text, total_bytes)`.
pub fn read_log_tail(max_bytes: usize) -> (String, u64) {
    let path = log_path();
    let Ok(bytes) = fs::read(&path) else {
        return (String::new(), 0);
    };
    let total = bytes.len() as u64;
    let slice = if bytes.len() > max_bytes {
        let mut start = bytes.len() - max_bytes;
        // Advance to the next newline so the preview starts cleanly on a line boundary.
        if let Some(pos) = bytes[start..].iter().position(|&b| b == b'\n') {
            start += pos + 1;
        }
        &bytes[start..]
    } else {
        &bytes[..]
    };
    (String::from_utf8_lossy(slice).into_owned(), total)
}
