//! Тема оформления: палитра, шрифты, стили egui.

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, Vec2};
use std::sync::Arc;

pub const APP_TITLE: &str = "Dota 2 Sound Silencer";
pub const APP_VERSION: &str = "v2.4";

// ===== Фон =====
pub const BG_TOP: Color32 = Color32::from_rgb(0x0C, 0x0F, 0x16);
pub const BG_BOTTOM: Color32 = Color32::from_rgb(0x10, 0x14, 0x1C);

// ===== Поверхности =====
pub const PANEL_BG: Color32 = Color32::from_rgb(0x14, 0x18, 0x21);
pub const PANEL_BORDER: Color32 = Color32::from_rgb(0x22, 0x28, 0x35);
pub const CARD_BG: Color32 = Color32::from_rgb(0x18, 0x1D, 0x27);
pub const CARD_BG_HOVER: Color32 = Color32::from_rgb(0x1D, 0x24, 0x30);
pub const CARD_BG_ON: Color32 = Color32::from_rgb(0x16, 0x20, 0x33);
pub const CARD_BORDER: Color32 = Color32::from_rgb(0x26, 0x2E, 0x3D);
pub const CARD_BORDER_HOVER: Color32 = Color32::from_rgb(0x39, 0x47, 0x61);
pub const CARD_BORDER_ON: Color32 = Color32::from_rgb(0x47, 0x69, 0xB8);
pub const INPUT_BG: Color32 = Color32::from_rgb(0x0E, 0x12, 0x19);
pub const INPUT_BORDER: Color32 = Color32::from_rgb(0x22, 0x2A, 0x38);
pub const DIVIDER: Color32 = Color32::from_rgb(0x1F, 0x26, 0x33);

// ===== Текст =====
pub const TEXT: Color32 = Color32::from_rgb(0xEC, 0xEF, 0xF5);
pub const TEXT_SOFT: Color32 = Color32::from_rgb(0xC7, 0xCE, 0xDA);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0x8B, 0x95, 0xA6);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x5F, 0x6A, 0x7C);

// ===== Акценты =====
pub const ACCENT: Color32 = Color32::from_rgb(0x6E, 0x9B, 0xFF);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0x88, 0xAE, 0xFF);
pub const ACCENT_PRESSED: Color32 = Color32::from_rgb(0x5A, 0x86, 0xEB);
pub const ACCENT_TEXT: Color32 = Color32::from_rgb(0xA9, 0xC2, 0xFF);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(0x1A, 0x25, 0x3E);
pub const ACCENT_BORDER: Color32 = Color32::from_rgb(0x2C, 0x3D, 0x63);
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x08, 0x10, 0x22);

pub const SUCCESS: Color32 = Color32::from_rgb(0x53, 0xD3, 0x92);
pub const WARNING: Color32 = Color32::from_rgb(0xF4, 0xC4, 0x52);
pub const WARNING_BG: Color32 = Color32::from_rgb(0x2A, 0x24, 0x16);
pub const WARNING_BORDER: Color32 = Color32::from_rgb(0x4E, 0x3F, 0x1D);
pub const DANGER: Color32 = Color32::from_rgb(0xFF, 0x7A, 0x7A);

// ===== Кнопки =====
pub const BTN_BG: Color32 = Color32::from_rgb(0x1A, 0x20, 0x2C);
pub const BTN_BG_HOVER: Color32 = Color32::from_rgb(0x21, 0x29, 0x38);
pub const BTN_BORDER: Color32 = Color32::from_rgb(0x2A, 0x33, 0x44);
pub const BTN_BORDER_HOVER: Color32 = Color32::from_rgb(0x46, 0x56, 0x72);
pub const BTN_TEXT: Color32 = Color32::from_rgb(0xDC, 0xE2, 0xEE);
pub const BTN_DISABLED_BG: Color32 = Color32::from_rgb(0x17, 0x1B, 0x24);
pub const BTN_DISABLED_TEXT: Color32 = Color32::from_rgb(0x4E, 0x58, 0x69);

// ===== Журнал / прогресс =====
pub const LOG_BG: Color32 = Color32::from_rgb(0x0A, 0x0D, 0x13);
pub const LOG_INFO: Color32 = Color32::from_rgb(0xC2, 0xC9, 0xD6);
pub const PROGRESS_TRACK: Color32 = Color32::from_rgb(0x23, 0x2A, 0x38);

// ===== Модальные окна =====
pub const MODAL_BG: Color32 = Color32::from_rgb(0x15, 0x1A, 0x23);
pub const MODAL_BORDER: Color32 = Color32::from_rgb(0x2A, 0x33, 0x45);

// ===== Геометрия =====
pub const RADIUS_PANEL: u8 = 16;
pub const RADIUS_CARD: u8 = 12;
pub const RADIUS_INPUT: u8 = 10;
pub const RADIUS_BUTTON: u8 = 11;

const ROBOTO_REGULAR: &[u8] = include_bytes!("../../assets/fonts/Roboto-Regular.ttf");
const ROBOTO_MEDIUM: &[u8] = include_bytes!("../../assets/fonts/Roboto-Medium.ttf");
const DEJAVU_SANS: &[u8] = include_bytes!("../../assets/fonts/DejaVuSans.ttf");

pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn setup(ctx: &egui::Context) {
    setup_fonts(ctx);
    setup_style(ctx);
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts
        .font_data
        .insert("roboto".to_owned(), Arc::new(egui::FontData::from_static(ROBOTO_REGULAR)));
    fonts
        .font_data
        .insert("roboto-medium".to_owned(), Arc::new(egui::FontData::from_static(ROBOTO_MEDIUM)));
    fonts
        .font_data
        .insert("dejavu".to_owned(), Arc::new(egui::FontData::from_static(DEJAVU_SANS)));
    let consolas_ok = if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\consola.ttf") {
        fonts
            .font_data
            .insert("consolas".to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
        true
    } else {
        false
    };

    {
        let prop = fonts.families.entry(FontFamily::Proportional).or_default();
        prop.insert(0, "roboto".to_owned());
        prop.insert(1, "dejavu".to_owned());
    }
    let prop_fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut med_family = vec!["roboto-medium".to_owned()];
    med_family.extend(prop_fallback.iter().filter(|f| *f != "roboto-medium").cloned());
    fonts.families.insert(FontFamily::Name("medium".into()), med_family);

    {
        let mono = fonts.families.entry(FontFamily::Monospace).or_default();
        if consolas_ok {
            mono.insert(0, "consolas".to_owned());
        }
        mono.push("roboto".to_owned());
        mono.push("dejavu".to_owned());
    }
    ctx.set_fonts(fonts);
}

fn setup_style(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.all_styles_mut(|style| {
        style.visuals = egui::Visuals::dark();
        style.visuals.panel_fill = BG_BOTTOM;
        style.visuals.window_fill = MODAL_BG;
        style.visuals.extreme_bg_color = LOG_BG;
        style.visuals.override_text_color = Some(TEXT);
        style.visuals.window_stroke = Stroke::new(1.0, MODAL_BORDER);
        style.visuals.selection.bg_fill = ACCENT;
        style.visuals.selection.stroke = Stroke::new(1.0, ON_ACCENT);
        style.visuals.hyperlink_color = ACCENT_TEXT;
        // В приложении текст — не поле ввода: убираем синее выделение при кликах/перетаскивании.
        style.interaction.selectable_labels = false;
        style.spacing.item_spacing = Vec2::new(8.0, 8.0);
        style.spacing.button_padding = Vec2::new(12.0, 6.0);
        style.spacing.scroll.bar_width = 8.0;
        style.spacing.scroll.floating = true;
        style.text_styles.insert(egui::TextStyle::Body, font(13.0));
        style.text_styles.insert(egui::TextStyle::Button, medium(13.0));
        style.text_styles.insert(egui::TextStyle::Monospace, mono(12.0));
        // Скругления всплывающих подсказок
        let _ = CornerRadius::same(10);
    });
}
