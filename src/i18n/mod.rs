//! Runtime localization loaded from `Assets/Locales/<code>.lang`.
//!
//! Strings live in plain-text files next to the executable, so a translation can
//! be tweaked (or a whole language added) with any text editor and a restart —
//! no rebuild required. The same files are embedded into the binary at compile
//! time and used as a fallback, so a lone `peek.exe` still renders correctly.
//!
//! Lookup order for a key: `<code>.lang` next to the exe → embedded `<code>.lang`
//! → embedded English → the key name itself.
//!
//! File format (`key = value`):
//!   - lines starting with `#` and blank lines are ignored;
//!   - everything after the first `=` is the value (trimmed at both ends);
//!   - escapes: `\n`, `\t`, `\\`;
//!   - keys are the field names of [`Strings`];
//!   - the special `lang_name` key holds the language's own display name.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

/// Language used when the configured one is missing or when a key is absent.
const FALLBACK_LANG: &str = "en";

/// Config value meaning "follow the Windows UI language".
pub const AUTO_LANG: &str = "system";

/// Locale files compiled into the executable as a last-resort fallback.
const EMBEDDED: &[(&str, &str)] = &[
    ("de", include_str!("../../Assets/Locales/de.lang")),
    ("en", include_str!("../../Assets/Locales/en.lang")),
    ("es", include_str!("../../Assets/Locales/es.lang")),
    ("fr", include_str!("../../Assets/Locales/fr.lang")),
    ("pl", include_str!("../../Assets/Locales/pl.lang")),
    ("pt", include_str!("../../Assets/Locales/pt.lang")),
    ("uk", include_str!("../../Assets/Locales/uk.lang")),
];

macro_rules! define_strings {
    ($($field:ident),* $(,)?) => {
        /// All user-visible strings for one language.
        pub struct Strings {
            $(pub $field: &'static str,)*
        }

        impl Strings {
            fn from_map(map: &HashMap<String, String>) -> Self {
                Self {
                    $(
                        $field: leak(
                            map.get(stringify!($field))
                                .cloned()
                                .unwrap_or_else(|| stringify!($field).to_string()),
                        ),
                    )*
                }
            }
        }
    };
}

define_strings!(
    // Errors (main.rs)
    err_capture_screen,
    err_register_hotkey_fmt,
    err_spawn_overlay_fmt,
    err_reregister_hotkey_fmt,
    already_running_title,
    already_running_msg,
    already_running_capture,
    already_running_settings,
    // Tray (tray.rs)
    tray_capture,
    tray_settings,
    tray_exit,
    // Dialogs (win_util/dialogs.rs)
    dlg_save_title,
    dlg_folder_title,
    dlg_all_files,
    // Overlay (overlay/)
    ov_copied,
    ov_copy_failed,
    ov_saved_prefix,
    ov_save_failed_prefix,
    ov_occluded_rendered,
    ov_render_failed,
    ov_hint,
    ov_tip_copy,
    ov_tip_save,
    ov_tip_rerender,
    ov_tip_close,
    ov_render_unavailable,
    ov_tool_arrow,
    ov_tool_rect,
    ov_tool_pen,
    ov_tool_highlighter,
    ov_tool_text,
    ov_tool_pixelate,
    ov_tip_color,
    ov_tip_size,
    ov_tip_undo,
    ov_text_hint,
    // Settings window & sidebar
    set_window_title,
    set_nav_general,
    set_nav_capture,
    set_nav_window,
    set_nav_hotkeys,
    set_nav_saving,
    set_nav_logs,
    set_nav_guide,
    set_nav_about,
    set_version_prefix,
    set_reset,
    set_saved,
    set_apply,
    set_cancel,
    // General tab
    set_general_sub,
    set_autostart,
    set_autostart_sub,
    set_language,
    set_language_sub,
    set_lang_auto,
    set_theme,
    set_theme_sub,
    set_theme_dark,
    set_theme_light,
    set_theme_system,
    set_quick_capture,
    set_quick_capture_sub,
    set_take_shot,
    set_run_as_admin,
    set_run_as_admin_sub,
    set_debug_log,
    set_debug_log_sub,
    set_log_open,
    set_log_reveal,
    set_log_clear,
    set_logs_sub,
    set_log_refresh,
    set_log_copy,
    set_log_copied,
    set_log_empty,
    // Capture tab
    set_capture_sub,
    set_cursor,
    set_cursor_sub,
    set_autocopy,
    set_autocopy_sub,
    set_restore_focus,
    set_restore_focus_sub,
    // Window tab
    set_window_sub,
    set_win_inset_mode,
    set_win_inset_mode_sub,
    set_win_mode_auto,
    set_win_mode_manual,
    set_win_mode_none,
    set_win_mode_custom,
    set_win_inset_px,
    set_win_inset_px_sub,
    set_win_crop_titlebar,
    set_win_crop_titlebar_sub,
    set_win_corner_mode,
    set_win_corner_mode_sub,
    set_win_corner_radius,
    set_win_corner_radius_sub,
    set_win_corner_fill,
    set_win_corner_fill_sub,
    set_win_fill_transparent,
    set_win_fill_color,
    set_win_fill_jpg_note,
    set_win_apply_on_copy,
    set_win_apply_on_copy_sub,
    set_win_preview_inset,
    set_win_preview_corner,
    // Hotkeys tab
    set_hotkeys_sub,
    set_hotkey_mode,
    set_hotkey_mode_sub,
    set_hotkey_single,
    set_hotkey_combo,
    set_single_key,
    set_single_key_sub,
    set_press_any_key,
    set_click_to_bind,
    set_modifiers,
    set_modifiers_sub,
    set_main_key,
    set_main_key_sub,
    set_current_combo,
    // Saving tab
    set_saving_sub,
    set_save_folder,
    set_save_folder_sub,
    set_save_folder_hint,
    set_browse,
    set_format,
    set_format_sub,
    set_jpeg_quality,
    set_jpeg_quality_sub,
    set_filename_prefix,
    set_filename_prefix_sub,
    set_filename_prefix_num_sub,
    set_filename_mode,
    set_filename_mode_sub,
    set_filename_mode_date,
    set_filename_mode_num,
    // Guide tab
    set_guide_sub,
    set_guide_cli_title,
    set_guide_cli_overlay_v,
    set_guide_cli_settings_v,
    set_guide_cli_list_v,
    set_guide_cli_shot_v,
    set_guide_cli_win_v,
    set_guide_cli_help_v,
    // About tab
    set_about_sub,
    set_about_desc,
    set_about_repo,
    set_about_author,
    set_about_config,
    set_about_open_folder,
    set_about_deps_title,
    set_about_deps_icons,
    set_about_deps_ui,
    set_about_deps_clipboard,
    set_about_deps_image,
    set_about_deps_config,
    set_about_deps_win,
    set_about_tips_title,
    set_about_tip_dblclick_k,
    set_about_tip_dblclick_v,
    set_about_tip_wheel_k,
    set_about_tip_wheel_v,
    set_about_tip_rmb_k,
    set_about_tip_rmb_v,
    set_about_tip_cs_k,
    set_about_tip_cs_v,
    set_about_tip_az_k,
    set_about_tip_az_v,
    set_about_tip_esc_k,
    set_about_tip_esc_v,
);

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

/// Turn the configured value (`system`, `uk`, `en`, …) into a concrete code.
fn resolve_code(setting: &str) -> String {
    let code = setting.trim().to_ascii_lowercase();
    if code.is_empty() || code == AUTO_LANG || code == "auto" {
        if crate::win_util::is_system_ukrainian() {
            "uk".to_string()
        } else {
            FALLBACK_LANG.to_string()
        }
    } else {
        code
    }
}

/// Directory with editable locale files: `<exe dir>/Assets/Locales`.
pub fn locales_dir() -> PathBuf {
    let base = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("Assets").join("Locales")
}

fn is_safe_code(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= 32
        && code
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn embedded_source(code: &str) -> Option<&'static str> {
    EMBEDDED
        .iter()
        .find(|(embedded_code, _)| *embedded_code == code)
        .map(|(_, source)| *source)
}

fn parse_lang(source: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for raw in source.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue; // malformed line: skip instead of failing the whole file
        };
        let key = key.trim();
        if key.is_empty() {
            continue;
        }
        map.insert(key.to_string(), unescape(value.trim()));
    }
    map
}

fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

fn disk_map(code: &str) -> Option<HashMap<String, String>> {
    if !is_safe_code(code) {
        return None;
    }
    let path = locales_dir().join(format!("{code}.lang"));
    let source = std::fs::read_to_string(path).ok()?;
    Some(parse_lang(&source))
}

/// Embedded English → embedded `<code>` → on-disk `<code>.lang`.
fn merged_map(code: &str) -> HashMap<String, String> {
    let mut map = embedded_source(FALLBACK_LANG)
        .map(parse_lang)
        .unwrap_or_default();
    if code != FALLBACK_LANG {
        if let Some(source) = embedded_source(code) {
            map.extend(parse_lang(source));
        }
    }
    if let Some(overrides) = disk_map(code) {
        map.extend(overrides);
    }
    map
}

static CACHE: OnceLock<Mutex<HashMap<String, &'static Strings>>> = OnceLock::new();

/// Strings for the configured language (`"system"`, `"uk"`, `"en"`, …).
pub fn tr_setting(setting: &str) -> &'static Strings {
    let code = resolve_code(setting);
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut cache = cache.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(strings) = cache.get(&code).copied() {
        return strings;
    }
    let strings: &'static Strings = Box::leak(Box::new(Strings::from_map(&merged_map(&code))));
    cache.insert(code, strings);
    strings
}

static LANGUAGES: OnceLock<Vec<(String, String)>> = OnceLock::new();

/// Languages available in the UI as `(code, display name)`.
///
/// Codes come from the embedded locales plus any `*.lang` found in
/// [`locales_dir`]; the display name is that language's own `lang_name` value.
pub fn available_languages() -> &'static [(String, String)] {
    LANGUAGES.get_or_init(|| {
        let mut codes: BTreeSet<String> = EMBEDDED
            .iter()
            .map(|(code, _)| (*code).to_string())
            .collect();

        if let Ok(entries) = std::fs::read_dir(locales_dir()) {
            for entry in entries.flatten() {
                let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                    continue;
                };
                let Some(code) = name.strip_suffix(".lang") else {
                    continue;
                };
                let code = code.trim().to_ascii_lowercase();
                if is_safe_code(&code) {
                    codes.insert(code);
                }
            }
        }

        let mut languages: Vec<(String, String)> = codes
            .into_iter()
            .map(|code| {
                let display = merged_map(&code)
                    .get("lang_name")
                    .map(|name| name.trim().to_string())
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| code.clone());
                (code, display)
            })
            .collect();
        languages.sort_by_key(|(_, display)| display.to_lowercase());
        languages
    })
}
