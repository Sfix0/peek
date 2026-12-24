use eframe::egui::{self, FontData, FontFamily, FontId, RichText};
use eframe::egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};

const LUCIDE_FONT_NAME: &str = "lucide";

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct LucideIcon(pub &'static str);

impl LucideIcon {
    pub fn rich_text(self, size: f32) -> RichText {
        RichText::new(self.0).font(font_id(size))
    }
}

pub fn font_id(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(LUCIDE_FONT_NAME.into()))
}

pub const ICON_PEN: LucideIcon = LucideIcon("\u{e12f}");
pub const ICON_ARROW_DOWN_LEFT: LucideIcon = LucideIcon("\u{e043}");
pub const ICON_SQUARE: LucideIcon = LucideIcon("\u{e167}");
pub const ICON_HIGHLIGHTER: LucideIcon = LucideIcon("\u{e0f4}");
pub const ICON_TYPE: LucideIcon = LucideIcon("\u{e198}");
pub const ICON_GRID_3X3: LucideIcon = LucideIcon("\u{e0e9}");
pub const ICON_UNDO_2: LucideIcon = LucideIcon("\u{e2a1}");
pub const ICON_COPY: LucideIcon = LucideIcon("\u{e09e}");
pub const ICON_SAVE: LucideIcon = LucideIcon("\u{e14d}");
pub const ICON_REFRESH_CW: LucideIcon = LucideIcon("\u{e145}");
pub const ICON_X: LucideIcon = LucideIcon("\u{e1b2}");

pub const ICON_SETTINGS: LucideIcon = LucideIcon("\u{e154}");
pub const ICON_SCISSORS: LucideIcon = LucideIcon("\u{e14e}");
pub const ICON_KEYBOARD: LucideIcon = LucideIcon("\u{e284}");
pub const ICON_FOLDER: LucideIcon = LucideIcon("\u{e0d7}");
pub const ICON_BOOK_OPEN: LucideIcon = LucideIcon("\u{e05f}");
pub const ICON_INFO: LucideIcon = LucideIcon("\u{e0f9}");
pub const ICON_CHECK: LucideIcon = LucideIcon("\u{e06c}");
pub const ICON_FILE_TEXT: LucideIcon = LucideIcon("\u{e0cc}");
pub const ICON_EXTERNAL_LINK: LucideIcon = LucideIcon("\u{e0ba}");
pub const ICON_TRASH_2: LucideIcon = LucideIcon("\u{e18e}");

/// Registers the embedded Lucide icon font with the egui context.
pub fn initialize(ctx: &egui::Context) {
    ctx.add_font(FontInsert::new(
        LUCIDE_FONT_NAME,
        FontData::from_static(include_bytes!("../assets/lucide.ttf")),
        vec![InsertFontFamily {
            family: FontFamily::Name(LUCIDE_FONT_NAME.into()),
            priority: FontPriority::Highest,
        }],
    ));
}
