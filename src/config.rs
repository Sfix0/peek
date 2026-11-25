use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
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
    /// Whether to include the mouse cursor in captures
    #[serde(default)]
    pub capture_cursor: bool,
    /// Whether to automatically copy to clipboard on double click or selection
    pub auto_copy_on_double_click: bool,
    /// UI theme: "dark", "light", or "system"
    #[serde(default = "default_theme")]
    pub theme: String,
    /// UI language: "system", "uk", or "en"
    #[serde(default = "default_language")]
    pub language: String,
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

fn default_theme() -> String {
    "dark".to_string()
}

fn default_language() -> String {
    "system".to_string()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hotkey_modifiers: vec!["alt".to_string()],
            hotkey_key: "F1".to_string(),
            save_directory: String::new(),
            image_format: "png".to_string(),
            jpeg_quality: 90,
            filename_prefix: "peek".to_string(),
            capture_cursor: false,
            auto_copy_on_double_click: false,
            theme: "dark".to_string(),
            language: "system".to_string(),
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
        let key = self.hotkey_key.to_uppercase();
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
            "PRINTSCREEN" | "PRTSC" | "SNAPSHOT" => VK_SNAPSHOT.0 as u32,
            "INSERT" | "INS" => VK_INSERT.0 as u32,
            "DELETE" | "DEL" => VK_DELETE.0 as u32,
            "HOME" => VK_HOME.0 as u32,
            "END" => VK_END.0 as u32,
            "PAUSE" => VK_PAUSE.0 as u32,
            "SPACE" => VK_SPACE.0 as u32,
            "ESCAPE" | "ESC" => VK_ESCAPE.0 as u32,
            "RETURN" | "ENTER" => VK_RETURN.0 as u32,
            "TAB" => VK_TAB.0 as u32,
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

    pub fn display_hotkey(&self) -> String {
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
