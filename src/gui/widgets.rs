//! Кастомные виджеты в едином стиле приложения.

use super::theme::*;
use crate::categories::Category;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use std::sync::Arc;

pub fn with_alpha(c: Color32, alpha: f32) -> Color32 {
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

pub fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Мелкий заголовок секции с разрядкой (tracking).
pub fn tracked_label(ui: &mut egui::Ui, text: &str, size: f32, color: Color32, tracking: f32) {
    let galleys: Vec<Arc<egui::Galley>> = {
        let painter = ui.painter();
        text.chars()
            .map(|ch| painter.layout_no_wrap(ch.to_string(), medium(size), color))
            .collect()
    };
    let total_w: f32 = galleys.iter().map(|g| g.size().x).sum::<f32>() + tracking * galleys.len().saturating_sub(1) as f32;
    let h = galleys.first().map(|g| g.size().y).unwrap_or(size);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(total_w, h), Sense::hover());
    let painter = ui.painter();
    let mut x = rect.left();
    for g in galleys {
        let w = g.size().x;
        painter.galley(Pos2::new(x, rect.top()), g, color);
        x += w + tracking;
    }
}

/// Прижимает содержимое к правому краю текущей строки, не раздувая её ширину.
/// Использовать вместо `ui.with_layout(right_to_left, ...)` внутри `ui.horizontal(...)`.
pub fn right_to_left_row<R>(ui: &mut egui::Ui, height: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let w = ui.available_width().max(0.0);
    ui.allocate_ui_with_layout(Vec2::new(w, height), egui::Layout::right_to_left(egui::Align::Center), add)
        .inner
}

/// Неинтерактивный бейдж-капсула.
pub fn chip(ui: &mut egui::Ui, text: &str, text_color: Color32, bg: Color32, border: Option<Color32>) {
    let color = text_color;
    let galley = {
        let painter = ui.painter();
        painter.layout_no_wrap(text.to_owned(), medium(12.0), color)
    };
    let size = Vec2::new(galley.size().x + 22.0, 26.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect(
        rect,
        CornerRadius::same(13),
        bg,
        border.map(|c| Stroke::new(1.0, c)).unwrap_or(Stroke::NONE),
        StrokeKind::Inside,
    );
    let pos = Pos2::new(rect.center().x - galley.size().x / 2.0, rect.center().y - galley.size().y / 2.0);
    painter.galley(pos, galley, color);
}

/// Основная CTA-кнопка.
pub fn primary_button(ui: &mut egui::Ui, text: &str, width: f32, height: f32, enabled: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), if enabled { Sense::click() } else { Sense::hover() });
    let hovered = enabled && resp.hovered();
    let pressed = enabled && resp.is_pointer_button_down_on();
    let ctx = ui.ctx().clone();
    let t = ctx.animate_bool_with_time(resp.id.with("hov"), hovered, 0.10);
    let (fill, glow, text_color) = if !enabled {
        (BTN_DISABLED_BG, with_alpha(ACCENT, 0.0), BTN_DISABLED_TEXT)
    } else if pressed {
        (ACCENT_PRESSED, with_alpha(ACCENT, 0.20), ON_ACCENT)
    } else {
        (lerp(ACCENT, ACCENT_HOVER, t), with_alpha(ACCENT, 0.06 + 0.16 * t), ON_ACCENT)
    };
    let radius = CornerRadius::same(RADIUS_BUTTON);
    let painter = ui.painter();
    // мягкое свечение
    if glow.a() > 0 {
        painter.rect_filled(rect.expand(3.0), CornerRadius::same(RADIUS_BUTTON + 3), glow);
    }
    painter.rect_filled(rect, radius, fill);
    if enabled {
        painter.rect_stroke(rect.shrink(0.5), radius, Stroke::new(1.0, with_alpha(Color32::WHITE, 0.14)), StrokeKind::Inside);
    }
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, text, medium(15.0), text_color);
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    enabled && resp.clicked()
}

/// Второстепенная кнопка (тёмная с рамкой).
pub fn secondary_button(ui: &mut egui::Ui, text: &str, width: f32, height: f32, enabled: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), if enabled { Sense::click() } else { Sense::hover() });
    let hovered = enabled && resp.hovered();
    let pressed = enabled && resp.is_pointer_button_down_on();
    let ctx = ui.ctx().clone();
    let t = ctx.animate_bool_with_time(resp.id.with("hov"), hovered, 0.10);
    let radius = CornerRadius::same(RADIUS_BUTTON);
    let (bg, border, text_color) = if !enabled {
        (BTN_DISABLED_BG, Color32::from_rgb(0x22, 0x28, 0x34), BTN_DISABLED_TEXT)
    } else {
        (
            if pressed { lerp(BTN_BG_HOVER, ACCENT_SOFT, 0.35) } else { lerp(BTN_BG, BTN_BG_HOVER, t) },
            lerp(BTN_BORDER, BTN_BORDER_HOVER, t),
            lerp(BTN_TEXT, TEXT, t),
        )
    };
    let painter = ui.painter();
    painter.rect(rect, radius, bg, Stroke::new(1.0, border), StrokeKind::Inside);
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, text, medium(13.5), text_color);
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    enabled && resp.clicked()
}

/// Призрачная кнопка (без фона, фон только при наведении).
pub fn ghost_button(ui: &mut egui::Ui, text: &str, enabled: bool) -> bool {
    let galley = {
        let painter = ui.painter();
        painter.layout_no_wrap(text.to_owned(), medium(12.5), TEXT_DIM)
    };
    let size = Vec2::new(galley.size().x + 22.0, 28.0);
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let hovered = enabled && resp.hovered();
    let ctx = ui.ctx().clone();
    let t = ctx.animate_bool_with_time(resp.id.with("hov"), hovered, 0.10);
    let painter = ui.painter();
    if t > 0.0 {
        painter.rect_filled(rect, CornerRadius::same(8), with_alpha(Color32::from_rgb(0x26, 0x2F, 0x3F), t));
    }
    let color = if !enabled { BTN_DISABLED_TEXT } else { lerp(TEXT_DIM, TEXT, t) };
    let pos = Pos2::new(rect.center().x - galley.size().x / 2.0, rect.center().y - galley.size().y / 2.0);
    painter.galley(pos, galley, color);
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    enabled && resp.clicked()
}

/// Текстовая ссылка с подчёркиванием при наведении.
pub fn link_button(ui: &mut egui::Ui, text: &str, color: Color32, hover_color: Color32, size: f32, use_medium: bool) -> bool {
    let make_font = || if use_medium { medium(size) } else { font(size) };
    let galley = {
        let painter = ui.painter();
        painter.layout_no_wrap(text.to_owned(), make_font(), color)
    };
    let size_vec = Vec2::new(galley.size().x + 4.0, galley.size().y + 6.0);
    let (rect, resp) = ui.allocate_exact_size(size_vec, Sense::click());
    let hovered = resp.hovered();
    let ctx = ui.ctx().clone();
    let t = ctx.animate_bool_with_time(resp.id.with("hov"), hovered, 0.10);
    let c = lerp(color, hover_color, t);
    let galley = {
        let painter = ui.painter();
        painter.layout_no_wrap(text.to_owned(), make_font(), c)
    };
    let pos = Pos2::new(rect.left() + 2.0, rect.center().y - galley.size().y / 2.0);
    let w = galley.size().x;
    let h = galley.size().y;
    let painter = ui.painter();
    painter.galley(pos, galley, c);
    if t > 0.01 {
        let y = pos.y + h - 1.0;
        painter.line_segment([Pos2::new(pos.x, y), Pos2::new(pos.x + w, y)], Stroke::new(1.0, with_alpha(c, t)));
    }
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// Полоса прогресса: `total == 0` — бегущий индикатор.
pub fn progress_bar(ui: &mut egui::Ui, width: f32, height: f32, cur: usize, total: usize, fill_color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let radius = CornerRadius::same((height / 2.0).round() as u8);
    let painter = ui.painter();
    painter.rect_filled(rect, radius, PROGRESS_TRACK);
    if total == 0 {
        let t = ui.input(|i| i.time) as f32;
        let seg_w = (width * 0.32).max(18.0);
        let pos = (t / 1.3).fract() * (width + seg_w) - seg_w;
        let x0 = rect.left() + pos.max(0.0);
        let x1 = (rect.left() + pos + seg_w).min(rect.right());
        if x1 > x0 + 1.0 {
            let clipped = painter.with_clip_rect(rect);
            clipped.rect_filled(Rect::from_min_max(Pos2::new(x0, rect.top()), Pos2::new(x1, rect.bottom())), radius, fill_color);
        }
        ui.ctx().request_repaint();
    } else {
        let frac = (cur as f32 / total as f32).clamp(0.0, 1.0);
        if frac > 0.0 {
            let w = (width * frac).max(height).min(width);
            let fill_rect = Rect::from_min_size(rect.min, Vec2::new(w, height));
            painter.rect_filled(fill_rect, radius, fill_color);
        }
    }
}

pub struct CardResult {
    pub toggled: bool,
    pub hero_toggled: bool,
}

fn paint_check(painter: &egui::Painter, rect: Rect, color: Color32) {
    let w = rect.width();
    let h = rect.height();
    let pts = vec![
        Pos2::new(rect.left() + w * 0.25, rect.top() + h * 0.52),
        Pos2::new(rect.left() + w * 0.43, rect.top() + h * 0.70),
        Pos2::new(rect.left() + w * 0.77, rect.top() + h * 0.31),
    ];
    painter.add(egui::Shape::line(pts, Stroke::new(2.0, color)));
}

fn paint_checkbox(
    painter: &egui::Painter,
    rect: Rect,
    checked: bool,
    enabled: bool,
    radius: u8,
    hovered: bool,
    accent: Color32,
    accent_hover: Color32,
    check_color: Color32,
) {
    let r = CornerRadius::same(radius);
    if checked {
        let fill = if enabled { accent } else { Color32::from_rgb(0x33, 0x3B, 0x4A) };
        painter.rect_filled(rect, r, fill);
        let check = if enabled { check_color } else { Color32::from_rgb(0x64, 0x6E, 0x7F) };
        paint_check(painter, rect, check);
    } else {
        let border = if !enabled {
            Color32::from_rgb(0x2C, 0x34, 0x44)
        } else if hovered {
            accent_hover
        } else {
            Color32::from_rgb(0x46, 0x52, 0x68)
        };
        painter.rect_stroke(rect, r, Stroke::new(1.6, border), StrokeKind::Inside);
    }
}

/// Карточка категории: чекбокс, название, описание (+ строка полного режима для hero_chat).
#[allow(clippy::too_many_arguments)]
pub fn category_card(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    cat: &Category,
    checked: bool,
    enabled: bool,
    hero_full: bool,
    hero_enabled: bool,
    tooltip: &str,
) -> CardResult {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), if enabled { Sense::click() } else { Sense::hover() });
    let ctx = ui.ctx().clone();
    let id = resp.id;
    let hovered = enabled && resp.hovered();
    let t_hover = ctx.animate_bool_with_time(id.with("hover"), hovered, 0.12);
    let t_on = ctx.animate_bool_with_time(id.with("on"), checked, 0.16);

    let bg = lerp(lerp(CARD_BG, CARD_BG_HOVER, t_hover), CARD_BG_ON, t_on);
    let border = lerp(lerp(CARD_BORDER, CARD_BORDER_HOVER, t_hover), CARD_BORDER_ON, t_on);
    let radius = CornerRadius::same(RADIUS_CARD);

    let box_size = 20.0;
    let box_rect = Rect::from_min_size(Pos2::new(rect.left() + 16.0, rect.top() + 15.0), Vec2::splat(box_size));
    let text_x = box_rect.right() + 12.0;
    let max_text_w = (rect.right() - 16.0 - text_x).max(80.0);

    let title_color = if !enabled { TEXT_MUTED } else { lerp(TEXT, ACCENT_TEXT, t_hover * 0.5) };
    let desc_color = if enabled { TEXT_DIM } else { TEXT_MUTED };
    let sub_text = "Отключить всё, включая обычные реплики";
    let sub_font = font(12.0);
    let sub_color = if hero_enabled { WARNING } else { TEXT_MUTED };

    let (title_galley, desc_galley, sub_galley) = {
        let painter = ui.painter();
        (
            painter.layout_no_wrap(cat.label.to_string(), medium(14.0), title_color),
            painter.layout(cat.description.to_string(), font(12.0), desc_color, max_text_w),
            painter.layout_no_wrap(sub_text.to_string(), sub_font.clone(), sub_color),
        )
    };

    let desc_pos = Pos2::new(text_x, box_rect.bottom() + 8.0);
    let desc_h = desc_galley.size().y;
    let mut sub_rect: Option<Rect> = None;
    let mut sub_box_rect: Option<Rect> = None;
    let mut sub_warn_center: Option<Pos2> = None;
    let mut sub_text_pos: Option<Pos2> = None;
    if cat.safe_file_pattern.is_some() {
        let divider_y = desc_pos.y + desc_galley.size().y + 10.0;
        let sub_box = Rect::from_min_size(Pos2::new(text_x, divider_y + 11.0), Vec2::splat(18.0));
        let text_pos = Pos2::new(sub_box.right() + 9.0, sub_box.center().y - sub_galley.size().y / 2.0);
        let warn_center = Pos2::new(text_pos.x + sub_galley.size().x + 14.0, sub_box.center().y);
        let hit = Rect::from_min_max(
            Pos2::new(sub_box.left() - 2.0, sub_box.top() - 5.0),
            Pos2::new(warn_center.x + 12.0, sub_box.bottom() + 5.0),
        );
        sub_rect = Some(hit);
        sub_box_rect = Some(sub_box);
        sub_warn_center = Some(warn_center);
        sub_text_pos = Some(text_pos);
    }

    // Взаимодействие с под-чекбоксом (создаётся после карточки — получает клик первым).
    let mut sub_hovered = false;
    let mut hero_toggled = false;
    if let Some(hit) = sub_rect {
        let sub_resp = ui.interact(hit, id.with("hero_full"), if hero_enabled { Sense::click() } else { Sense::hover() });
        sub_hovered = sub_resp.hovered();
        if sub_resp.clicked() && hero_enabled {
            hero_toggled = true;
        }
        let _ = sub_resp.on_hover_text(cat.warning);
    }

    // Отрисовка карточки.
    let t_sub_hover = ctx.animate_bool_with_time(id.with("sub_hover"), sub_hovered && hero_enabled, 0.12);
    let amber_hover = Color32::from_rgb(0xFF, 0xE0, 0x8A);
    {
        let painter = ui.painter();
        painter.rect(rect, radius, bg, Stroke::new(1.0, border), StrokeKind::Inside);
        paint_checkbox(painter, box_rect, checked, enabled, 6, hovered, ACCENT, ACCENT_HOVER, ON_ACCENT);
        painter.galley(
            Pos2::new(text_x, box_rect.center().y - title_galley.size().y / 2.0),
            title_galley,
            title_color,
        );
        painter.galley(desc_pos, desc_galley, desc_color);

        if let (Some(sub_box), Some(warn_center), Some(text_pos)) = (sub_box_rect, sub_warn_center, sub_text_pos) {
            let divider_y = desc_pos.y + desc_h + 10.0;
            painter.line_segment(
                [Pos2::new(text_x, divider_y), Pos2::new(rect.right() - 16.0, divider_y)],
                Stroke::new(1.0, DIVIDER),
            );
            let active_color = lerp(WARNING, amber_hover, t_sub_hover);
            if hero_full {
                let fill = if hero_enabled { active_color } else { Color32::from_rgb(0x33, 0x3B, 0x4A) };
                painter.rect_filled(sub_box, CornerRadius::same(5), fill);
                let check = if hero_enabled { ON_ACCENT } else { Color32::from_rgb(0x64, 0x6E, 0x7F) };
                paint_check(painter, sub_box, check);
            } else {
                let border = if !hero_enabled {
                    Color32::from_rgb(0x2C, 0x34, 0x44)
                } else {
                    lerp(Color32::from_rgb(0x46, 0x52, 0x68), active_color, t_sub_hover)
                };
                painter.rect_stroke(sub_box, CornerRadius::same(5), Stroke::new(1.6, border), StrokeKind::Inside);
            }
            let sub_paint_color = if hero_enabled { active_color } else { TEXT_MUTED };
            let sub_galley_now = painter.layout_no_wrap(sub_text.to_string(), sub_font.clone(), sub_paint_color);
            painter.galley(text_pos, sub_galley_now, sub_paint_color);
            let warn_color = with_alpha(if hero_enabled { active_color } else { TEXT_MUTED }, 0.92);
            painter.text(warn_center, egui::Align2::CENTER_CENTER, "⚠", font(13.5), warn_color);
        }
    }

    let mut toggled = enabled && resp.clicked();
    if toggled {
        if let (Some(hit), Some(pos)) = (sub_rect, ctx.pointer_interact_pos()) {
            if hit.contains(pos) {
                toggled = false;
            }
        }
    }
    if !sub_hovered {
        let _ = resp.on_hover_text(tooltip);
    }
    CardResult { toggled, hero_toggled }
}
