//! Модальные окна: сообщения, подтверждения, выбор пути к игре.

use super::theme::*;
use super::widgets::{lerp, primary_button, secondary_button};
use eframe::egui::{self, Color32, Stroke};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogAnswer {
    Ok,
    Yes,
    No,
}

fn modal_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(MODAL_BG)
        .corner_radius(18)
        .stroke(Stroke::new(1.0, MODAL_BORDER))
        .inner_margin(egui::Margin::symmetric(24, 22))
}

/// Модальное окно с заголовком, текстом и кнопками.
/// `yes_no == false`: одна кнопка OK. `yes_no == true`: Да / Нет.
pub fn message_modal(ctx: &egui::Context, id: &str, title: &str, text: &str, yes_no: bool) -> Option<DialogAnswer> {
    let mut answer: Option<DialogAnswer> = None;
    let modal = egui::Modal::new(egui::Id::unique(id))
        .backdrop_color(Color32::from_black_alpha(165))
        .frame(modal_frame())
        .show(ctx, |ui| {
            ui.set_width(430.0);
            ui.spacing_mut().item_spacing = egui::Vec2::new(8.0, 8.0);
            ui.label(egui::RichText::new(title).font(medium(18.0)).color(TEXT));
            ui.add_space(6.0);
            ui.add(egui::Label::new(egui::RichText::new(text).font(font(13.0)).color(TEXT_SOFT)).wrap());
            ui.add_space(14.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if yes_no {
                    if secondary_button(ui, "Нет", 108.0, 40.0, true) {
                        answer = Some(DialogAnswer::No);
                    }
                    if primary_button(ui, "Да", 108.0, 40.0, true) {
                        answer = Some(DialogAnswer::Yes);
                    }
                } else if primary_button(ui, "OK", 108.0, 40.0, true) {
                    answer = Some(DialogAnswer::Ok);
                }
            });
        });
    if answer.is_some() {
        return answer;
    }
    if modal.should_close() {
        return Some(if yes_no { DialogAnswer::No } else { DialogAnswer::Ok });
    }
    None
}

#[derive(Debug, Default)]
pub struct PathModalOutcome {
    pub ok: bool,
    pub cancel: bool,
    pub browse: bool,
}

/// Модальное окно ручного выбора пути к Dota 2.
pub fn path_modal(ctx: &egui::Context, input: &mut String, error: Option<&str>) -> PathModalOutcome {
    let mut outcome = PathModalOutcome::default();
    let modal = egui::Modal::new(egui::Id::unique("path_modal"))
        .backdrop_color(Color32::from_black_alpha(165))
        .frame(modal_frame())
        .show(ctx, |ui| {
            ui.set_width(500.0);
            ui.spacing_mut().item_spacing = egui::Vec2::new(8.0, 8.0);
            ui.label(egui::RichText::new("Укажите путь к Dota 2").font(medium(18.0)).color(TEXT));
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(
                        "Автоматически найти Dota 2 не удалось.\nУкажите путь к папке «dota 2 beta» вручную.",
                    )
                    .font(font(13.0))
                    .color(TEXT_DIM),
                )
                .wrap(),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let avail = ui.available_width();
                let btn_w = 112.0;
                let field_w = (avail - 10.0 - btn_w).max(180.0);
                let focused = ui.memory(|m| m.has_focus(egui::Id::unique("path_input")));
                let border = lerp(INPUT_BORDER, ACCENT, if focused { 1.0 } else { 0.0 });
                egui::Frame::new()
                    .fill(INPUT_BG)
                    .stroke(Stroke::new(1.0, border))
                    .corner_radius(RADIUS_INPUT)
                    .inner_margin(egui::Margin::symmetric(14, 11))
                    .show(ui, |ui| {
                        ui.set_width(field_w - 28.0);
                        ui.add(
                            egui::TextEdit::singleline(input)
                                .id(egui::Id::unique("path_input"))
                                .frame(egui::Frame::NONE)
                                .margin(egui::Margin::same(0))
                                .desired_width(f32::INFINITY)
                                .font(font(13.0))
                                .text_color(TEXT)
                                .hint_text(egui::RichText::new(r"C:\Steam\steamapps\common\dota 2 beta").color(TEXT_MUTED)),
                        );
                    });
                if secondary_button(ui, "Обзор…", btn_w, 42.0, true) {
                    outcome.browse = true;
                }
            });
            if let Some(err) = error {
                ui.add_space(2.0);
                ui.add(egui::Label::new(egui::RichText::new(err).font(font(12.0)).color(DANGER)).wrap());
            }
            ui.add_space(12.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if primary_button(ui, "OK", 108.0, 40.0, true) {
                    outcome.ok = true;
                }
                if secondary_button(ui, "Отмена", 108.0, 40.0, true) {
                    outcome.cancel = true;
                }
            });
        });
    if outcome.ok || outcome.cancel || outcome.browse {
        return outcome;
    }
    if modal.should_close() {
        outcome.cancel = true;
    }
    outcome
}
