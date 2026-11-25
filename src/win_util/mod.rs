mod capture;
mod dialogs;
mod window;

pub use capture::{capture_desktop, capture_window_direct};
pub use dialogs::{prompt_save_file, prompt_select_folder};
pub use window::{
    enable_dpi_awareness, format_timestamp_filename, get_visible_windows, is_autostart_enabled,
    is_escape_key_down, is_system_ukrainian, is_windows_dark_theme, lock_overlay_window,
    set_autostart, set_overlay_visible, WindowInfo,
};
