//! Кастомные виджеты в едином стиле приложения.

use super::theme::*;
use crate::categories::Category;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use std::sync::Arc;

pub const CARD_H: f32 = 78.0;
const SUB_ROW_H: f32 = 36.0;
const SUB_ROW_GAP: f32 = 6.0;
const HEADER_H: f32 = 74.0;

pub fn with_alpha(c: Color32, alpha: f32) -> Color32 {
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

pub fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

pub fn fmt_thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(' ');
        }
        out.push(ch);
    }
    out
}

pub fn plural_files(n: usize) -> &'static str {
    let n100 = n % 100;
    let n10 = n % 10;
    if (11..=14).contains(&n100) {
        "файлов"
    } else if n10 == 1 {
        "файл"
    } else if (2..=4).contains(&n10) {
        "файла"
    } else {
        "файлов"
    }
}

pub fn format_files_count(n: usize) -> String {
    format!("{} {}", fmt_thousands(n), plural_files(n))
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
            clipped.rect_filled(
                Rect::from_min_max(Pos2::new(x0, rect.top()), Pos2::new(x1, rect.bottom())),
                radius,
                fill_color,
            );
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

// ==================== Карточка категории с подкатегориями ====================

/// Высота раскрытой карточки с `n_subs` подкатегориями (сетка 2 колонки).
pub fn expanded_card_height(n_subs: usize) -> f32 {
    let rows = ((n_subs + 1) / 2).max(1) as f32;
    94.0 + rows * (SUB_ROW_H + SUB_ROW_GAP)
}

pub struct SubRowInfo<'a> {
    pub label: &'a str,
    pub count: Option<usize>,
    pub checked: bool,
    pub badge_new: bool,
    pub warning: &'a str,
    pub tooltip: &'a str,
}

pub struct CardAction {
    pub toggle_main: bool,
    pub toggle_expand: bool,
    pub toggled_sub: Option<usize>,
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

/// Карточка основной категории. Свёрнутая — обычная карточка сетки 2×4;
/// раскрытая — на всю ширину, с подкатегориями внутри (сетка 2 колонки).
#[allow(clippy::too_many_arguments)]
pub fn category_card(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    cat: &Category,
    checked_any: bool,
    enabled: bool,
    expanded: bool,
    subs: &[SubRowInfo<'_>],
    tooltip: &str,
) -> CardAction {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), if enabled { Sense::click() } else { Sense::hover() });
    let ctx = ui.ctx().clone();
    let id = resp.id;
    let hovered = enabled && resp.hovered();
    let t_hover = ctx.animate_bool_with_time(id.with("hover"), hovered, 0.12);
    let t_on = ctx.animate_bool_with_time(id.with("on"), checked_any, 0.16);

    let bg = lerp(lerp(CARD_BG, CARD_BG_HOVER, t_hover * 0.6), CARD_BG_ON, t_on);
    let mut border = lerp(lerp(CARD_BORDER, CARD_BORDER_HOVER, t_hover), CARD_BORDER_ON, t_on);
    if expanded {
        border = CARD_BORDER_ON;
    }
    let radius = CornerRadius::same(RADIUS_CARD);

    let box_rect = Rect::from_min_size(Pos2::new(rect.left() + 16.0, rect.top() + 15.0), Vec2::splat(20.0));
    let text_x = box_rect.right() + 12.0;
    let has_subs = !subs.is_empty();
    let chev_size = 28.0;
    let chev_rect = Rect::from_min_size(
        Pos2::new(rect.right() - 12.0 - chev_size, box_rect.center().y - chev_size / 2.0),
        Vec2::splat(chev_size),
    );
    let max_text_w = ((if has_subs { chev_rect.left() - 6.0 } else { rect.right() - 16.0 }) - text_x).max(80.0);

    let title_color = if !enabled { TEXT_MUTED } else { lerp(TEXT, ACCENT_TEXT, t_hover * 0.5) };
    let desc_color = if enabled { TEXT_DIM } else { TEXT_MUTED };
    let (title_galley, desc_galley) = {
        let painter = ui.painter();
        (
            painter.layout_no_wrap(cat.label.to_string(), medium(14.0), title_color),
            painter.layout(cat.description.to_string(), font(12.0), desc_color, max_text_w),
        )
    };
    let desc_pos = Pos2::new(text_x, box_rect.bottom() + 8.0);

    // Шеврон раскрытия.
    let mut expand_clicked = false;
    let mut chev_hovered = false;
    let mut chev_anim = 0.0f32;
    if has_subs {
        let chev_resp = ui.interact(chev_rect, id.with("chev"), if enabled { Sense::click() } else { Sense::hover() });
        chev_hovered = enabled && chev_resp.hovered();
        chev_anim = ctx.animate_bool_with_time(id.with("chev_hov"), chev_hovered, 0.10);
        if chev_resp.clicked() && enabled {
            expand_clicked = true;
        }
        let _ = chev_resp.on_hover_text(if expanded { "Свернуть подкатегории" } else { "Показать подкатегории" });
    }

    // Фон, шапка, разделитель и шеврон.
    {
        let painter = ui.painter();
        painter.rect(rect, radius, bg, Stroke::new(1.0, border), StrokeKind::Inside);
        paint_checkbox(painter, box_rect, checked_any, enabled, 6, hovered, ACCENT, ACCENT_HOVER, ON_ACCENT);
        painter.galley(
            Pos2::new(text_x, box_rect.center().y - title_galley.size().y / 2.0),
            title_galley,
            title_color,
        );
        painter.galley(desc_pos, desc_galley, desc_color);

        if expanded && has_subs {
            let divider_y = rect.top() + HEADER_H;
            painter.line_segment(
                [Pos2::new(rect.left() + 16.0, divider_y), Pos2::new(rect.right() - 16.0, divider_y)],
                Stroke::new(1.0, DIVIDER),
            );
        }

        if has_subs {
            if chev_anim > 0.0 {
                painter.rect_filled(chev_rect, CornerRadius::same(8), with_alpha(Color32::from_rgb(0x26, 0x30, 0x40), chev_anim));
            }
            let chev_color = if !enabled { TEXT_MUTED } else { lerp(TEXT_DIM, TEXT, chev_anim) };
            let c = chev_rect.center();
            let hw = 4.6;
            let hh = 2.7;
            let pts = if expanded {
                vec![Pos2::new(c.x - hw, c.y + hh), Pos2::new(c.x, c.y - hh), Pos2::new(c.x + hw, c.y + hh)]
            } else {
                vec![Pos2::new(c.x - hw, c.y - hh), Pos2::new(c.x, c.y + hh), Pos2::new(c.x + hw, c.y - hh)]
            };
            painter.add(egui::Shape::line(pts, Stroke::new(1.8, chev_color)));
        }
    }

    // Подкатегории (только в раскрытой карточке).
    let mut toggled_sub: Option<usize> = None;
    let mut sub_hovered_any = false;
    if expanded && has_subs {
        let gap = 12.0;
        let cols = 2usize;
        let col_w = ((rect.width() - 32.0 - gap) / cols as f32).floor().max(120.0);
        let grid_top = rect.top() + 86.0;
        for (i, sub) in subs.iter().enumerate() {
            let row = i / cols;
            let col = i % cols;
            let row_rect = Rect::from_min_size(
                Pos2::new(rect.left() + 16.0 + col as f32 * (col_w + gap), grid_top + row as f32 * (SUB_ROW_H + SUB_ROW_GAP)),
                Vec2::new(col_w, SUB_ROW_H),
            );
            let sub_resp = ui.interact(row_rect, id.with(("sub", i)), if enabled { Sense::click() } else { Sense::hover() });
            let row_hovered = enabled && sub_resp.hovered();
            if row_hovered {
                sub_hovered_any = true;
            }
            let t_row = ctx.animate_bool_with_time(id.with(("sub_hov", i)), row_hovered, 0.10);
            let is_warn = !sub.warning.is_empty();
            let accent = if is_warn { WARNING } else { ACCENT };
            let accent_hover = if is_warn { Color32::from_rgb(0xFF, 0xE0, 0x8A) } else { ACCENT_HOVER };

            {
                let painter = ui.painter();
                if t_row > 0.0 {
                    painter.rect_filled(row_rect, CornerRadius::same(8), with_alpha(Color32::from_rgb(0x20, 0x28, 0x38), t_row));
                }
                let sub_box = Rect::from_min_size(Pos2::new(row_rect.left() + 8.0, row_rect.center().y - 9.0), Vec2::splat(18.0));
                paint_checkbox(painter, sub_box, sub.checked, enabled, 5, row_hovered, accent, accent_hover, ON_ACCENT);
                let label_x = sub_box.right() + 9.0;

                // Правая группа: счётчик, бейдж «новое», предупреждение (справа налево).
                let count_galley = sub
                    .count
                    .map(|n| painter.layout_no_wrap(format_files_count(n), font(11.5), TEXT_MUTED));
                let badge_galley = if sub.badge_new {
                    Some(painter.layout_no_wrap("новое".to_string(), medium(10.0), ACCENT_TEXT))
                } else {
                    None
                };
                let warn_color = if enabled { WARNING } else { TEXT_MUTED };
                let warn_galley = if is_warn {
                    Some(painter.layout_no_wrap("⚠".to_string(), font(13.0), warn_color))
                } else {
                    None
                };

                let mut right = row_rect.right() - 10.0;
                let mut count_pos = None;
                if let Some(g) = &count_galley {
                    count_pos = Some(Pos2::new(right - g.size().x, row_rect.center().y - g.size().y / 2.0));
                    right -= g.size().x + 8.0;
                }
                let mut badge_draw = None;
                if let Some(g) = &badge_galley {
                    let bw = g.size().x + 14.0;
                    let bh = 18.0;
                    let br = Rect::from_min_size(Pos2::new(right - bw, row_rect.center().y - bh / 2.0), Vec2::new(bw, bh));
                    badge_draw = Some((br, g.clone()));
                    right = br.left() - 8.0;
                }
                let mut warn_pos = None;
                if let Some(g) = &warn_galley {
                    warn_pos = Some(Pos2::new(right - g.size().x, row_rect.center().y - g.size().y / 2.0));
                    right -= g.size().x + 8.0;
                }

                let label_max_w = (right - label_x).max(60.0);
                let label_color = if !enabled { TEXT_MUTED } else { lerp(TEXT_SOFT, TEXT, t_row) };
                let label_galley = painter.layout(sub.label.to_string(), medium(13.0), label_color, label_max_w);
                painter.galley(
                    Pos2::new(label_x, row_rect.center().y - label_galley.size().y / 2.0),
                    label_galley,
                    label_color,
                );
                if let (Some(g), Some(p)) = (count_galley, count_pos) {
                    painter.galley(p, g, TEXT_MUTED);
                }
                if let Some((br, g)) = badge_draw {
                    painter.rect(
                        br,
                        CornerRadius::same(9),
                        ACCENT_SOFT,
                        Stroke::new(1.0, ACCENT_BORDER),
                        StrokeKind::Inside,
                    );
                    let pos = Pos2::new(br.center().x - g.size().x / 2.0, br.center().y - g.size().y / 2.0);
                    painter.galley(pos, g, ACCENT_TEXT);
                }
                if let (Some(g), Some(p)) = (warn_galley, warn_pos) {
                    painter.galley(p, g, warn_color);
                }
            }

            if sub_resp.clicked() && enabled {
                toggled_sub = Some(i);
                sub_hovered_any = true;
            }
            let mut tip = sub.tooltip.to_string();
            if !sub.warning.is_empty() {
                if !tip.is_empty() {
                    tip.push_str("\n\n");
                }
                tip.push_str("Внимание: ");
                tip.push_str(sub.warning);
            }
            if !tip.is_empty() {
                let _ = sub_resp.on_hover_text(tip);
            }
            if row_hovered {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }
    }

    // Клик по шапке карточки переключает основную категорию; шеврон и подкатегории — отдельно.
    let mut toggle_main = false;
    if enabled && resp.clicked() && !expand_clicked && !chev_hovered && !sub_hovered_any {
        if let Some(pos) = ctx.pointer_interact_pos() {
            let in_chev = has_subs && chev_rect.contains(pos);
            let in_subs = expanded && has_subs && pos.y > rect.top() + HEADER_H;
            if !in_chev && !in_subs {
                toggle_main = true;
            }
        }
    }
    if !chev_hovered && !sub_hovered_any && !tooltip.is_empty() {
        let _ = resp.on_hover_text(tooltip);
    }

    CardAction {
        toggle_main,
        toggle_expand: expand_clicked && has_subs,
        toggled_sub,
    }
}
