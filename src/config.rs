use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Hotkey mode: "single" or "combo"
    #[serde(default = "default_hotkey_mode")]
    pub hotkey_mode: String,
    /// Modifiers: "ctrl", "alt", "shift", "win"
    pub hotkey_modifiers: Vec<String>,
    /// Key: "F1", "F2", ..., "F12", "S", "A", "Space", "PrintScreen", etc.
    pub hotkey_key: String,
    /// Default save folder (if empty, defaults to prompting "Save As...")
    pub save_directory: String,
    /// Image format: "png" or "jpg"
    #[serde(default = "default_format")]
    pub image_format: String,
    /// JPEG compression quality (10..=100)
    #[serde(default = "default_jpeg_quality")]
    pub jpeg_quality: u8,
    /// Filename prefix for saved screenshots
    #[serde(default = "default_filename_prefix")]
    pub filename_prefix: String,
    /// Filename suffix mode: "timestamp" (`prefix_YYYY-MM-DD_HH-MM-SS`) or "counter" (`prefix_1`, `prefix_2`, ...)
    #[serde(default = "default_filename_format")]
    pub filename_format: String,
    /// Whether to include the mouse cursor in captures
    #[serde(default)]
    pub capture_cursor: bool,
    /// Restore focus to the previously active window when closing the overlay
    #[serde(default = "default_true")]
    pub restore_focus: bool,
    /// Temporarily restore minimized windows when the CLI targets them
    #[serde(default)]
    pub restore_minimized: bool,
    /// Whether to automatically copy to clipboard on double click or selection
    pub auto_copy_on_double_click: bool,
    /// Relaunch the Peek daemon as Administrator (needed for elevated games)
    #[serde(default)]
    pub run_as_admin: bool,
    /// Write diagnostic events to `peek.log` (rotated at 512 KB)
    #[serde(default)]
    pub debug_log: bool,
    /// UI theme: "dark", "light", or "system"
    #[serde(default = "default_theme")]
    pub theme: String,
    /// UI language: "system" or a locale code (e.g. "uk", "en")
    #[serde(default = "default_language")]
    pub language: String,
    /// Window inset mode: "auto" (DPI-based 1-2 px) or "manual"
    #[serde(default = "default_window_inset_mode")]
    pub window_inset_mode: String,
    /// Manual window inset in physical pixels (0..=20)
    #[serde(default = "default_window_inset_px")]
    pub window_inset_px: u8,
    /// Window corner radius mode: "auto" (Win11 DWM), "none", or "custom"
    #[serde(default = "default_window_corner_mode")]
    pub window_corner_mode: String,
    /// Custom window corner radius in physical pixels (0..=32)
    #[serde(default = "default_window_corner_radius")]
    pub window_corner_radius: u8,
    /// Corner fill mode: "transparent" or "auto_color"
    #[serde(default = "default_window_corner_fill")]
    pub window_corner_fill: String,
    /// Apply rounded corners and fill when copying to clipboard
    #[serde(default = "default_true")]
    pub apply_corners_on_copy: bool,
    /// Crop standard Win32 titlebars when snapping windows (ignored for custom titlebars)
    #[serde(default)]
    pub crop_titlebar: bool,
}

fn default_true() -> bool {
    true
}

fn default_hotkey_mode() -> String {
    "combo".to_string()
}

fn default_format() -> String {
    "png".to_string()
}

fn default_jpeg_quality() -> u8 {
    90
}

fn default_filename_prefix() -> String {
    "peek".to_string()
}

fn default_filename_format() -> String {
    "timestamp".to_string()
}

fn default_theme() -> String {
    "dark".to_string()
}

fn default_language() -> String {
    "system".to_string()
}

fn default_window_inset_mode() -> String {
    "auto".to_string()
}

fn default_window_inset_px() -> u8 {
    2
}

fn default_window_corner_mode() -> String {
    "auto".to_string()
}

fn default_window_corner_radius() -> u8 {
    8
}

fn default_window_corner_fill() -> String {
    "transparent".to_string()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hotkey_mode: "combo".to_string(),
            hotkey_modifiers: vec!["alt".to_string()],
            hotkey_key: "F1".to_string(),
            save_directory: String::new(),
            image_format: "png".to_string(),
            jpeg_quality: 90,
            filename_prefix: "peek".to_string(),
            filename_format: "timestamp".to_string(),
            capture_cursor: false,
            restore_focus: true,
            restore_minimized: false,
            auto_copy_on_double_click: false,
            run_as_admin: false,
            debug_log: false,
            theme: "dark".to_string(),
            language: "system".to_string(),
            window_inset_mode: "auto".to_string(),
            window_inset_px: 2,
            window_corner_mode: "auto".to_string(),
            window_corner_radius: 8,
            window_corner_fill: "transparent".to_string(),
            apply_corners_on_copy: true,
            crop_titlebar: false,
        }
    }
}

impl Config {
    pub fn config_path() -> PathBuf {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(parent) = exe.parent() {
                return parent.join("config.toml");
            }
        }
        PathBuf::from("config.toml")
    }

    pub fn load() -> Self {
        Self::load_or_create(Self::config_path())
    }

    pub fn save(&self) -> Result<(), std::io::Error> {
        let p = Self::config_path();
        let serialized = toml::to_string_pretty(self).map_err(|e| {
            std::io::Error::new(std::io::ErrorKind::Other, e.to_string())
        })?;
        fs::write(p, serialized)?;
        Ok(())
    }

    pub fn load_or_create<P: AsRef<Path>>(path: P) -> Self {
        let path = path.as_ref();
        if path.exists() {
            if let Ok(content) = fs::read_to_string(path) {
                if let Ok(cfg) = toml::from_str::<Config>(&content) {
                    return cfg;
                }
            }
        }

        let default_cfg = Config::default();
        if let Ok(serialized) = toml::to_string_pretty(&default_cfg) {
            let _ = fs::write(path, serialized);
        }
        default_cfg
    }

    /// Convert config modifiers to Windows HOT_KEY_MODIFIERS
    pub fn get_win_modifiers(&self) -> HOT_KEY_MODIFIERS {
        if self.hotkey_mode.eq_ignore_ascii_case("single") {
            return HOT_KEY_MODIFIERS(0);
        }
        let mut mods = HOT_KEY_MODIFIERS(0);
        for m in &self.hotkey_modifiers {
            match m.to_lowercase().as_str() {
                "alt" => mods |= MOD_ALT,
                "ctrl" | "control" => mods |= MOD_CONTROL,
                "shift" => mods |= MOD_SHIFT,
                "win" | "super" => mods |= MOD_WIN,
                _ => {}
            }
        }
        mods
    }

    /// Convert config key string to Windows Virtual Key code
    pub fn get_win_vk(&self) -> u32 {
        let key = self.hotkey_key.trim().to_uppercase();
        match key.as_str() {
            "F1" => VK_F1.0 as u32,
            "F2" => VK_F2.0 as u32,
            "F3" => VK_F3.0 as u32,
            "F4" => VK_F4.0 as u32,
            "F5" => VK_F5.0 as u32,
            "F6" => VK_F6.0 as u32,
            "F7" => VK_F7.0 as u32,
            "F8" => VK_F8.0 as u32,
            "F9" => VK_F9.0 as u32,
            "F10" => VK_F10.0 as u32,
            "F11" => VK_F11.0 as u32,
            "F12" => VK_F12.0 as u32,
            "F13" => VK_F13.0 as u32,
            "F14" => VK_F14.0 as u32,
            "F15" => VK_F15.0 as u32,
            "F16" => VK_F16.0 as u32,
            "F17" => VK_F17.0 as u32,
            "F18" => VK_F18.0 as u32,
            "F19" => VK_F19.0 as u32,
            "F20" => VK_F20.0 as u32,
            "F21" => VK_F21.0 as u32,
            "F22" => VK_F22.0 as u32,
            "F23" => VK_F23.0 as u32,
            "F24" => VK_F24.0 as u32,
            "PRINTSCREEN" | "PRTSC" | "SNAPSHOT" => VK_SNAPSHOT.0 as u32,
            "INSERT" | "INS" => VK_INSERT.0 as u32,
            "DELETE" | "DEL" => VK_DELETE.0 as u32,
            "HOME" => VK_HOME.0 as u32,
            "END" => VK_END.0 as u32,
            "PAGEUP" | "PGUP" => VK_PRIOR.0 as u32,
            "PAGEDOWN" | "PGDN" => VK_NEXT.0 as u32,
            "PAUSE" => VK_PAUSE.0 as u32,
            "SPACE" => VK_SPACE.0 as u32,
            "ESCAPE" | "ESC" => VK_ESCAPE.0 as u32,
            "RETURN" | "ENTER" => VK_RETURN.0 as u32,
            "TAB" => VK_TAB.0 as u32,
            "BACKSPACE" | "BACK" => VK_BACK.0 as u32,
            "CAPSLOCK" => VK_CAPITAL.0 as u32,
            "SCROLLLOCK" => VK_SCROLL.0 as u32,
            "NUMLOCK" => VK_NUMLOCK.0 as u32,
            "LEFT" => VK_LEFT.0 as u32,
            "RIGHT" => VK_RIGHT.0 as u32,
            "UP" => VK_UP.0 as u32,
            "DOWN" => VK_DOWN.0 as u32,
            "NUMPAD0" => VK_NUMPAD0.0 as u32,
            "NUMPAD1" => VK_NUMPAD1.0 as u32,
            "NUMPAD2" => VK_NUMPAD2.0 as u32,
            "NUMPAD3" => VK_NUMPAD3.0 as u32,
            "NUMPAD4" => VK_NUMPAD4.0 as u32,
            "NUMPAD5" => VK_NUMPAD5.0 as u32,
            "NUMPAD6" => VK_NUMPAD6.0 as u32,
            "NUMPAD7" => VK_NUMPAD7.0 as u32,
            "NUMPAD8" => VK_NUMPAD8.0 as u32,
            "NUMPAD9" => VK_NUMPAD9.0 as u32,
            "NUMPAD*" | "MULTIPLY" => VK_MULTIPLY.0 as u32,
            "NUMPAD+" | "ADD" => VK_ADD.0 as u32,
            "NUMPAD-" | "SUBTRACT" => VK_SUBTRACT.0 as u32,
            "NUMPAD." | "DECIMAL" => VK_DECIMAL.0 as u32,
            "NUMPAD/" | "DIVIDE" => VK_DIVIDE.0 as u32,
            ";" => VK_OEM_1.0 as u32,
            "=" => VK_OEM_PLUS.0 as u32,
            "," => VK_OEM_COMMA.0 as u32,
            "-" => VK_OEM_MINUS.0 as u32,
            "." => VK_OEM_PERIOD.0 as u32,
            "/" => VK_OEM_2.0 as u32,
            "`" | "~" => VK_OEM_3.0 as u32,
            "[" => VK_OEM_4.0 as u32,
            "\\" => VK_OEM_5.0 as u32,
            "]" => VK_OEM_6.0 as u32,
            "'" => VK_OEM_7.0 as u32,
            s if s.starts_with("VK_0X") => {
                u32::from_str_radix(&s[5..], 16).unwrap_or(VK_F1.0 as u32)
            }
            s if s.len() == 1 => {
                let ch = s.chars().next().unwrap();
                if ch.is_ascii_alphanumeric() {
                    ch.to_ascii_uppercase() as u32
                } else {
                    VK_F1.0 as u32
                }
            }
            _ => VK_F1.0 as u32,
        }
    }

    /// Convert a Windows Virtual Key code into a canonical config key name.
    pub fn vk_to_key_name(vk: u32) -> String {
        match vk as u16 {
            x if x == VK_F1.0 => "F1".into(),
            x if x == VK_F2.0 => "F2".into(),
            x if x == VK_F3.0 => "F3".into(),
            x if x == VK_F4.0 => "F4".into(),
            x if x == VK_F5.0 => "F5".into(),
            x if x == VK_F6.0 => "F6".into(),
            x if x == VK_F7.0 => "F7".into(),
            x if x == VK_F8.0 => "F8".into(),
            x if x == VK_F9.0 => "F9".into(),
            x if x == VK_F10.0 => "F10".into(),
            x if x == VK_F11.0 => "F11".into(),
            x if x == VK_F12.0 => "F12".into(),
            x if x == VK_F13.0 => "F13".into(),
            x if x == VK_F14.0 => "F14".into(),
            x if x == VK_F15.0 => "F15".into(),
            x if x == VK_F16.0 => "F16".into(),
            x if x == VK_F17.0 => "F17".into(),
            x if x == VK_F18.0 => "F18".into(),
            x if x == VK_F19.0 => "F19".into(),
            x if x == VK_F20.0 => "F20".into(),
            x if x == VK_F21.0 => "F21".into(),
            x if x == VK_F22.0 => "F22".into(),
            x if x == VK_F23.0 => "F23".into(),
            x if x == VK_F24.0 => "F24".into(),
            x if x == VK_SNAPSHOT.0 => "PrintScreen".into(),
            x if x == VK_INSERT.0 => "Insert".into(),
            x if x == VK_DELETE.0 => "Delete".into(),
            x if x == VK_HOME.0 => "Home".into(),
            x if x == VK_END.0 => "End".into(),
            x if x == VK_PRIOR.0 => "PageUp".into(),
            x if x == VK_NEXT.0 => "PageDown".into(),
            x if x == VK_PAUSE.0 => "Pause".into(),
            x if x == VK_SPACE.0 => "Space".into(),
            x if x == VK_RETURN.0 => "Enter".into(),
            x if x == VK_TAB.0 => "Tab".into(),
            x if x == VK_BACK.0 => "Backspace".into(),
            x if x == VK_CAPITAL.0 => "CapsLock".into(),
            x if x == VK_SCROLL.0 => "ScrollLock".into(),
            x if x == VK_NUMLOCK.0 => "NumLock".into(),
            x if x == VK_LEFT.0 => "Left".into(),
            x if x == VK_RIGHT.0 => "Right".into(),
            x if x == VK_UP.0 => "Up".into(),
            x if x == VK_DOWN.0 => "Down".into(),
            x if x == VK_NUMPAD0.0 => "Numpad0".into(),
            x if x == VK_NUMPAD1.0 => "Numpad1".into(),
            x if x == VK_NUMPAD2.0 => "Numpad2".into(),
            x if x == VK_NUMPAD3.0 => "Numpad3".into(),
            x if x == VK_NUMPAD4.0 => "Numpad4".into(),
            x if x == VK_NUMPAD5.0 => "Numpad5".into(),
            x if x == VK_NUMPAD6.0 => "Numpad6".into(),
            x if x == VK_NUMPAD7.0 => "Numpad7".into(),
            x if x == VK_NUMPAD8.0 => "Numpad8".into(),
            x if x == VK_NUMPAD9.0 => "Numpad9".into(),
            x if x == VK_MULTIPLY.0 => "Numpad*".into(),
            x if x == VK_ADD.0 => "Numpad+".into(),
            x if x == VK_SUBTRACT.0 => "Numpad-".into(),
            x if x == VK_DECIMAL.0 => "Numpad.".into(),
            x if x == VK_DIVIDE.0 => "Numpad/".into(),
            x if x == VK_OEM_1.0 => ";".into(),
            x if x == VK_OEM_PLUS.0 => "=".into(),
            x if x == VK_OEM_COMMA.0 => ",".into(),
            x if x == VK_OEM_MINUS.0 => "-".into(),
            x if x == VK_OEM_PERIOD.0 => ".".into(),
            x if x == VK_OEM_2.0 => "/".into(),
            x if x == VK_OEM_3.0 => "`".into(),
            x if x == VK_OEM_4.0 => "[".into(),
            x if x == VK_OEM_5.0 => "\\".into(),
            x if x == VK_OEM_6.0 => "]".into(),
            x if x == VK_OEM_7.0 => "'".into(),
            0x30..=0x39 | 0x41..=0x5A => ((vk as u8) as char).to_string(),
            _ => format!("VK_0x{:02X}", vk),
        }
    }

    pub fn display_hotkey(&self) -> String {
        if self.hotkey_mode.eq_ignore_ascii_case("single") {
            return self.hotkey_key.to_uppercase();
        }
        let mut parts = Vec::new();
        for m in &self.hotkey_modifiers {
            parts.push(m.to_uppercase());
        }
        parts.push(self.hotkey_key.to_uppercase());
        parts.join(" + ")
    }

    #[allow(dead_code)]
    pub fn get_save_dir(&self) -> PathBuf {
        if !self.save_directory.is_empty() {
            let p = PathBuf::from(&self.save_directory);
            if p.exists() {
                return p;
            }
        }
        // Fallback to user Pictures/Screenshots or Desktop
        if let Ok(profile) = std::env::var("USERPROFILE") {
            let pictures = PathBuf::from(profile).join("Pictures").join("Screenshots");
            if let Ok(()) = fs::create_dir_all(&pictures) {
                return pictures;
            }
        }
        PathBuf::from(".")
    }
}
