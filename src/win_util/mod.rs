mod capture;
mod dialogs;
mod window;

pub use capture::{capture_desktop, capture_window_direct, capture_window_with_restore};
pub use dialogs::{prompt_save_file, prompt_select_folder};
pub use window::{
    attach_parent_console, enable_dpi_awareness, format_numbered_filename,
    format_timestamp_filename, get_foreground_window_hwnd, get_monitors,
    get_primary_monitor_logical_size, get_visible_windows, get_window_corner_radius,
    get_window_details_list, get_window_details_list_including_minimized,
    is_autostart_enabled, is_ctrl_key_down, is_escape_key_down, is_system_ukrainian,
    is_window_minimized, is_windows_dark_theme, lock_overlay_window, poll_pressed_key,
    set_autostart, set_overlay_visible, set_thread_windows_titlebar_dark, snapshot_key_states,
    WindowDetails, WindowInfo,
};
