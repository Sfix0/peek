//! Static compile-time localization (`Uk` / `En`) with Windows system language detection.

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Uk,
    En,
}

pub fn resolve_lang(setting: &str) -> Lang {
    match setting.trim().to_ascii_lowercase().as_str() {
        "uk" => Lang::Uk,
        "en" => Lang::En,
        _ => {
            if crate::win_util::is_system_ukrainian() {
                Lang::Uk
            } else {
                Lang::En
            }
        }
    }
}

pub fn tr(lang: Lang) -> &'static Strings {
    match lang {
        Lang::Uk => &UK,
        Lang::En => &EN,
    }
}

pub fn tr_setting(setting: &str) -> &'static Strings {
    tr(resolve_lang(setting))
}

pub struct Strings {
    // Errors (main.rs)
    pub err_capture_screen: &'static str,
    pub err_register_hotkey_fmt: &'static str,
    pub err_spawn_overlay_fmt: &'static str,
    pub err_reregister_hotkey_fmt: &'static str,

    // Tray (tray.rs)
    pub tray_capture: &'static str,
    pub tray_settings: &'static str,
    pub tray_exit: &'static str,

    // Dialogs (win_util/dialogs.rs)
    pub dlg_save_title: &'static str,
    pub dlg_folder_title: &'static str,
    pub dlg_all_files: &'static str,

    // Overlay (overlay/)
    pub ov_copied: &'static str,
    pub ov_copy_failed: &'static str,
    pub ov_saved_prefix: &'static str,
    pub ov_save_failed_prefix: &'static str,
    pub ov_occluded_rendered: &'static str,
    pub ov_render_failed: &'static str,
    pub ov_hint: &'static str,
    pub ov_tip_copy: &'static str,
    pub ov_tip_save: &'static str,
    pub ov_tip_rerender: &'static str,
    pub ov_tip_close: &'static str,
    pub ov_render_unavailable: &'static str,

    // Settings window & sidebar
    pub set_window_title: &'static str,
    pub set_nav_general: &'static str,
    pub set_nav_capture: &'static str,
    pub set_nav_hotkeys: &'static str,
    pub set_nav_saving: &'static str,
    pub set_version_prefix: &'static str,
    pub set_reset: &'static str,
    pub set_saved: &'static str,
    pub set_apply: &'static str,
    pub set_cancel: &'static str,

    // General tab
    pub set_general_sub: &'static str,
    pub set_autostart: &'static str,
    pub set_autostart_sub: &'static str,
    pub set_language: &'static str,
    pub set_language_sub: &'static str,
    pub set_lang_auto: &'static str,
    pub set_theme: &'static str,
    pub set_theme_sub: &'static str,
    pub set_theme_dark: &'static str,
    pub set_theme_light: &'static str,
    pub set_theme_system: &'static str,
    pub set_quick_capture: &'static str,
    pub set_quick_capture_sub: &'static str,
    pub set_take_shot: &'static str,

    // Capture tab
    pub set_capture_sub: &'static str,
    pub set_cursor: &'static str,
    pub set_cursor_sub: &'static str,
    pub set_autocopy: &'static str,
    pub set_autocopy_sub: &'static str,

    // Hotkeys tab
    pub set_hotkeys_sub: &'static str,
    pub set_modifiers: &'static str,
    pub set_modifiers_sub: &'static str,
    pub set_main_key: &'static str,
    pub set_main_key_sub: &'static str,
    pub set_current_combo: &'static str,

    // Saving tab
    pub set_saving_sub: &'static str,
    pub set_save_folder: &'static str,
    pub set_save_folder_sub: &'static str,
    pub set_save_folder_hint: &'static str,
    pub set_browse: &'static str,
    pub set_format: &'static str,
    pub set_format_sub: &'static str,
    pub set_jpeg_quality: &'static str,
    pub set_jpeg_quality_sub: &'static str,
    pub set_filename_prefix: &'static str,
    pub set_filename_prefix_sub: &'static str,
}

pub const UK: Strings = Strings {
    err_capture_screen: "Не вдалося захопити екран.",
    err_register_hotkey_fmt: "Не вдалося зареєструвати гарячу клавішу {hotkey}.\nМожливо, вона зайнята іншим додатком.\n\nВідредагуйте hotkey у налаштуваннях або config.toml.",
    err_spawn_overlay_fmt: "Помилка виклику оверлею: {err}",
    err_reregister_hotkey_fmt: "Не вдалося зареєструвати нову гарячу клавішу {hotkey}.",

    tray_capture: "Зняти знімок",
    tray_settings: "Налаштування...",
    tray_exit: "Вихід",

    dlg_save_title: "Зберегти знімок як...",
    dlg_folder_title: "Оберіть папку для збереження скріншотів",
    dlg_all_files: "Всі файли",

    ov_copied: "Скопійовано в буфер обміну!",
    ov_copy_failed: "Не вдалося скопіювати в буфер обміну.",
    ov_saved_prefix: "Збережено",
    ov_save_failed_prefix: "Помилка збереження",
    ov_occluded_rendered: "Вікно перекрито — показано його прямий рендер.",
    ov_render_failed: "Не вдалося отримати рендер вікна.",
    ov_hint: "Виділіть область  ·  подвійний клік — вікно  ·  Esc — вихід",
    ov_tip_copy: "Копіювати (Ctrl+C)",
    ov_tip_save: "Зберегти (Ctrl+S)",
    ov_tip_rerender: "Оновити рендер вікна",
    ov_tip_close: "Закрити (Esc)",
    ov_render_unavailable: "рендер недоступний",

    set_window_title: "Налаштування Peek",
    set_nav_general: "Загальне",
    set_nav_capture: "Захоплення",
    set_nav_hotkeys: "Гарячі клавіші",
    set_nav_saving: "Збереження",
    set_version_prefix: "Версія",
    set_reset: "Скинути",
    set_saved: "✓ Збережено",
    set_apply: "Застосувати",
    set_cancel: "Скасувати",

    set_general_sub: "Поведінка програми та вигляд",
    set_autostart: "Запускати разом із системою",
    set_autostart_sub: "Автозапуск у фоні при вході в Windows",
    set_language: "Мова",
    set_language_sub: "Мова інтерфейсу програми",
    set_lang_auto: "Авто",
    set_theme: "Тема",
    set_theme_sub: "Оформлення вікна налаштувань",
    set_theme_dark: "Темна",
    set_theme_light: "Світла",
    set_theme_system: "Система",
    set_quick_capture: "Швидкий запуск знімка",
    set_quick_capture_sub: "Відкрити оверлей виділення просто зараз",
    set_take_shot: "Зробити знімок",

    set_capture_sub: "Параметри виділення області та вікон",
    set_cursor: "Захоплювати курсор миші",
    set_cursor_sub: "Показувати вказівник миші на знімку екрана",
    set_autocopy: "Копіювати по подвійному кліку",
    set_autocopy_sub: "Автоматично копіювати вікно в буфер при подвійному кліку",

    set_hotkeys_sub: "Комбінація клавіш для виклику оверлею",
    set_modifiers: "Модифікатори",
    set_modifiers_sub: "Можна залишити порожнім для однієї клавіші (напр. Insert)",
    set_main_key: "Основна клавіша",
    set_main_key_sub: "Застосовується одразу після натискання «Застосувати»",
    set_current_combo: "Поточна комбінація",

    set_saving_sub: "Шлях збереження та формат зображень",
    set_save_folder: "Папка для збереження",
    set_save_folder_sub: "Якщо поле порожнє — відкриватиметься діалог «Зберегти як...»",
    set_save_folder_hint: "Запитувати щоразу («Зберегти як...»)",
    set_browse: "Огляд…",
    set_format: "Формат зображення",
    set_format_sub: "PNG — без втрат, JPG — менший розмір",
    set_jpeg_quality: "Якість JPEG",
    set_jpeg_quality_sub: "Вище значення — краща якість і більший файл",
    set_filename_prefix: "Префікс імені файлу",
    set_filename_prefix_sub: "Наприклад: peek_2026-11-25_17-55-00",
};

pub const EN: Strings = Strings {
    err_capture_screen: "Failed to capture the screen.",
    err_register_hotkey_fmt: "Failed to register hotkey {hotkey}.\nIt may be used by another application.\n\nChange the hotkey in settings or config.toml.",
    err_spawn_overlay_fmt: "Failed to launch overlay: {err}",
    err_reregister_hotkey_fmt: "Failed to register new hotkey {hotkey}.",

    tray_capture: "Take Screenshot",
    tray_settings: "Settings...",
    tray_exit: "Exit",

    dlg_save_title: "Save Screenshot As...",
    dlg_folder_title: "Select screenshot save folder",
    dlg_all_files: "All files",

    ov_copied: "Copied to clipboard!",
    ov_copy_failed: "Failed to copy to clipboard.",
    ov_saved_prefix: "Saved",
    ov_save_failed_prefix: "Save failed",
    ov_occluded_rendered: "Window is occluded — showing direct render.",
    ov_render_failed: "Failed to render the window.",
    ov_hint: "Drag to select area  ·  double-click — window  ·  Esc — exit",
    ov_tip_copy: "Copy (Ctrl+C)",
    ov_tip_save: "Save (Ctrl+S)",
    ov_tip_rerender: "Refresh window render",
    ov_tip_close: "Close (Esc)",
    ov_render_unavailable: "render unavailable",

    set_window_title: "Peek Settings",
    set_nav_general: "General",
    set_nav_capture: "Capture",
    set_nav_hotkeys: "Hotkeys",
    set_nav_saving: "Saving",
    set_version_prefix: "Version",
    set_reset: "Reset",
    set_saved: "✓ Saved",
    set_apply: "Apply",
    set_cancel: "Cancel",

    set_general_sub: "Application behavior and appearance",
    set_autostart: "Launch with Windows",
    set_autostart_sub: "Start automatically in the background on sign-in",
    set_language: "Language",
    set_language_sub: "Interface language",
    set_lang_auto: "Auto",
    set_theme: "Theme",
    set_theme_sub: "Settings window appearance",
    set_theme_dark: "Dark",
    set_theme_light: "Light",
    set_theme_system: "System",
    set_quick_capture: "Quick Capture",
    set_quick_capture_sub: "Open the selection overlay right now",
    set_take_shot: "Take Screenshot",

    set_capture_sub: "Selection and window capture options",
    set_cursor: "Capture mouse cursor",
    set_cursor_sub: "Include the mouse pointer in screenshots",
    set_autocopy: "Copy on double-click",
    set_autocopy_sub: "Automatically copy a window to clipboard on double-click",

    set_hotkeys_sub: "Shortcut key combination to trigger the overlay",
    set_modifiers: "Modifiers",
    set_modifiers_sub: "Leave empty for a single key (e.g. Insert)",
    set_main_key: "Main key",
    set_main_key_sub: "Applies immediately after clicking Apply",
    set_current_combo: "Current shortcut",

    set_saving_sub: "Save destination and image format",
    set_save_folder: "Save folder",
    set_save_folder_sub: "If empty, the \"Save As...\" dialog will open",
    set_save_folder_hint: "Ask every time (\"Save As...\")",
    set_browse: "Browse…",
    set_format: "Image format",
    set_format_sub: "PNG — lossless, JPG — smaller file size",
    set_jpeg_quality: "JPEG quality",
    set_jpeg_quality_sub: "Higher value means better quality and larger file",
    set_filename_prefix: "Filename prefix",
    set_filename_prefix_sub: "Example: peek_2026-11-25_17-55-00",
};
