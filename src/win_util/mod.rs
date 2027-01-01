mod capture;
mod dialogs;
mod dxgi_capture;
mod log;
mod window;

pub use capture::{
    capture_desktop, capture_desktop_with_d3d11, capture_window_direct, capture_window_with_restore,
};
pub use dialogs::{prompt_save_file, prompt_select_folder};
pub use log::{
    clear_log, debug_log, log_path, open_log_file, read_log_tail, reveal_log_file,
    set_enabled as set_log_enabled,
};
pub use window::{
    attach_parent_console, describe_window_for_log, enable_dpi_awareness, focus_window,
    format_numbered_filename, format_timestamp_filename, get_foreground_window_hwnd, get_monitors,
    get_primary_monitor_logical_size, get_standard_titlebar_height, get_visible_windows,
    get_window_corner_radius, get_window_details_list,
    get_window_details_list_including_minimized, get_window_frame_rect,
    get_window_rect_with_inset,
    is_autostart_enabled, is_ctrl_key_down, is_escape_key_down, is_process_elevated,
    is_system_ukrainian, is_window_minimized, is_windows_dark_theme,
    poll_pressed_key, relaunch_as_admin, restore_foreground_window, set_autostart,
    set_overlay_bounds, set_overlay_visible, set_thread_windows_titlebar_dark,
    snapshot_key_states, WindowDetails, WindowInfo,
};
