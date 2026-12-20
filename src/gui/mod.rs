//! Графический интерфейс Dota 2 Silencer (egui/eframe).

mod dialogs;
mod theme;
mod widgets;

use crate::categories::{categories, HERO_FULL_CONFIG_KEY};
use crate::config::Config;
use crate::folder_picker::pick_folder;
use crate::log::{Level, Logger};
use crate::path_finder::{validate_user_path, PathFinder};
use crate::processor;
use dialogs::{message_modal, path_modal, DialogAnswer};
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use theme::*;
use widgets::{
    category_card, chip, ghost_button, lerp, link_button, primary_button, progress_bar, right_to_left_row,
    secondary_button, tracked_label, with_alpha,
};

const STEAM_URL: &str = "https://steamcommunity.com/id/Qnlite/";
const DONATE_URL: &str = "https://www.donationalerts.com/r/qoonolite";
const APP_ICON_PNG: &[u8] = include_bytes!("../../assets/app_icon.png");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StatusState {
    Idle,
    Busy,
    Ok,
    Error,
}

impl StatusState {
    fn color(&self) -> Color32 {
        match self {
            StatusState::Idle => TEXT_DIM,
            StatusState::Busy => ACCENT,
            StatusState::Ok => SUCCESS,
            StatusState::Error => DANGER,
        }
    }
}

enum Event {
    Log(Level, String),
    Progress(usize, usize),
    Finished(bool, String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PendingAction {
    Restore,
}

struct MessageDialog {
    title: String,
    text: String,
    yes_no: bool,
    action: Option<PendingAction>,
}

struct PathDialogState {
    input: String,
    error: Option<String>,
}

pub struct GuiApp {
    config: Config,
    logger: Arc<Logger>,
    tx: Sender<Event>,
    rx: Receiver<Event>,
    path_text: String,
    checks: Vec<bool>,
    hero_full: bool,
    busy: bool,
    status_text: String,
    status_state: StatusState,
    /// None — скрыт; Some((0, 0)) — бегущий индикатор; Some((cur, total)) — прогресс.
    progress: Option<(usize, usize)>,
    logs: Vec<(Level, String)>,
    show_log: bool,
    message_dialog: Option<MessageDialog>,
    path_dialog: Option<PathDialogState>,
    /// Состояние мода в папке игры: None — архива мода нет; Some(n) — есть, n записей.
    applied_entries: Option<usize>,
    /// Был ли архив мода до текущего применения (для сообщения о замене набора).
    had_mod_before_apply: bool,
    icon_texture: Option<egui::TextureHandle>,
    /// Отладочный снимок окна: `SILENCER_SCREENSHOT=<путь.png>`.
    screenshot_path: Option<PathBuf>,
    frames_to_shot: u32,
}

impl GuiApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::setup(&cc.egui_ctx);
        let icon_texture = load_icon_texture(&cc.egui_ctx);

        let (tx, rx) = channel::<Event>();
        let logger = Arc::new(Logger::new());
        {
            let tx_log = tx.clone();
            let ctx = cc.egui_ctx.clone();
            logger.set_sink(move |level, msg| {
                let _ = tx_log.send(Event::Log(level, msg.to_string()));
                ctx.request_repaint();
            });
        }

        let config = Config::load();
        let cats = categories();
        let checks: Vec<bool> = cats
            .iter()
            .map(|c| config.get_bool(&format!("cat_{}", c.id), c.default))
            .collect();
        let hero_full = config.get_bool(HERO_FULL_CONFIG_KEY, false);
        let screenshot_path = std::env::var_os("SILENCER_SCREENSHOT").map(PathBuf::from);
        let frames_to_shot = std::env::var("SILENCER_SCREENSHOT_DELAY")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(16);

        let mut app = GuiApp {
            config,
            logger,
            tx,
            rx,
            path_text: String::new(),
            checks,
            hero_full,
            busy: false,
            status_text: "Готов к работе".to_string(),
            status_state: StatusState::Idle,
            progress: None,
            logs: Vec::new(),
            show_log: false,
            message_dialog: None,
            path_dialog: None,
            applied_entries: None,
            had_mod_before_apply: false,
            icon_texture,
            screenshot_path,
            frames_to_shot,
        };
        app.init_path();
        app.refresh_applied();
        app
    }

    /// Перечитывает фактическое состояние архива мода в папке игры.
    fn refresh_applied(&mut self) {
        self.applied_entries = if self.path_text.is_empty() {
            None
        } else {
            processor::mod_state(Path::new(&self.path_text))
        };
    }

    fn init_path(&mut self) {
        if let Some(saved) = self.config.get_str("dota_path") {
            if validate_user_path(Path::new(&saved)) {
                self.path_text = saved;
                return;
            }
        }
        let finder = PathFinder::new(&self.logger);
        if let Some(found) = finder.find() {
            let s = found.display().to_string();
            self.path_text = s.clone();
            self.config.set_str("dota_path", &s);
        } else {
            self.path_dialog = Some(PathDialogState {
                input: self.path_text.clone(),
                error: None,
            });
        }
    }

    fn set_status(&mut self, text: &str, state: StatusState) {
        self.status_text = text.to_string();
        self.status_state = state;
    }

    fn show_message(&mut self, title: &str, text: &str) {
        self.message_dialog = Some(MessageDialog {
            title: title.to_string(),
            text: text.to_string(),
            yes_no: false,
            action: None,
        });
    }

    fn handle_events(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                Event::Log(level, msg) => self.logs.push((level, msg)),
                Event::Progress(cur, total) => {
                    self.progress = Some((cur, total));
                    self.set_status(&format!("Упаковка: {cur}/{total}"), StatusState::Busy);
                }
                Event::Finished(ok, dota_path) => {
                    self.busy = false;
                    self.refresh_applied();
                    if ok {
                        self.progress = Some((100, 100));
                        self.set_status("Готово — перезапустите Dota 2", StatusState::Ok);
                        let lang_folder = Path::new(&dota_path).join("game").join("dota_russian");
                        let replaced = if self.had_mod_before_apply {
                            "\nПредыдущий набор заменён новым: категории, которые вы сняли, снова работают как обычно.\n"
                        } else {
                            ""
                        };
                        let msg = format!(
                            "Обработка успешно завершена.\n\nСоздан архив: {}\\pak02_dir.vpk\n\nВыбранные категории отключены для русской версии игры.\nНикаких дополнительных параметров запуска не требуется.\n{replaced}\nЧтобы отключить мод целиком, нажмите «Восстановить всё» или удалите pak02_dir.vpk.\n\nНапоминание: мод работает только при русской озвучке Dota 2.",
                            lang_folder.display()
                        );
                        self.show_message("Успех", &msg);
                    } else {
                        self.progress = Some((0, 100));
                        self.set_status("Ошибка — откройте журнал", StatusState::Error);
                        self.show_message("Ошибка", "Обработка завершилась с ошибками. Смотрите журнал.");
                    }
                }
            }
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }

    fn on_start(&mut self, ctx: &egui::Context) {
        if self.path_text.is_empty() || !validate_user_path(Path::new(&self.path_text)) {
            self.show_message("Ошибка", "Укажите корректный путь к Dota 2");
            return;
        }
        let cats = categories();
        let selected: Vec<String> = cats
            .iter()
            .zip(self.checks.iter())
            .filter(|(_, checked)| **checked)
            .map(|(c, _)| c.id.to_string())
            .collect();
        if selected.is_empty() {
            self.show_message("Ошибка", "Выберите хотя бы одну категорию для отключения.");
            return;
        }
        let hero_idx = cats.iter().position(|c| c.id == "hero_chat").unwrap_or(0);
        let hero_full = self.hero_full && self.checks[hero_idx];

        self.logs.clear();
        self.busy = true;
        self.had_mod_before_apply = self.applied_entries.is_some();
        self.progress = Some((0, 0));
        self.set_status("Поиск файлов в архиве...", StatusState::Busy);

        let tx = self.tx.clone();
        let logger = Arc::clone(&self.logger);
        let ctx2 = ctx.clone();
        let dota_path = self.path_text.clone();
        std::thread::spawn(move || {
            let dota = PathBuf::from(&dota_path);
            let mut on_progress = |cur: usize, total: usize| {
                if cur == 1 || cur == total || cur % 16 == 0 {
                    let _ = tx.send(Event::Progress(cur, total));
                    ctx2.request_repaint();
                }
            };
            let ok = processor::process_categories(&dota, &selected, hero_full, None, &mut on_progress, &logger);
            let _ = tx.send(Event::Finished(ok, dota_path));
            ctx2.request_repaint();
        });
    }

    fn on_restore(&mut self) {
        if self.path_text.is_empty() || !validate_user_path(Path::new(&self.path_text)) {
            self.show_message("Ошибка", "Укажите корректный путь к Dota 2");
            return;
        }
        let output_vpk = processor::output_path(Path::new(&self.path_text), processor::LANG_CODE);
        if !output_vpk.exists() {
            self.refresh_applied();
            self.show_message("Восстановление", "Архив мода не найден. Игра уже использует исходные файлы.");
            return;
        }
        self.message_dialog = Some(MessageDialog {
            title: "Восстановить всё".to_string(),
            text: "Удалить созданный pak02_dir.vpk и восстановить исходные звуки и граффити?".to_string(),
            yes_no: true,
            action: Some(PendingAction::Restore),
        });
    }

    fn execute_action(&mut self, action: Option<PendingAction>) {
        if let Some(PendingAction::Restore) = action {
            let dota = PathBuf::from(&self.path_text);
            match processor::restore(&dota, processor::LANG_CODE, &self.logger) {
                Ok(_) => {
                    self.refresh_applied();
                    self.progress = None;
                    self.set_status("Исходные файлы восстановлены", StatusState::Ok);
                    self.show_message("Восстановление", "Мод удалён. Перезапустите Dota 2.");
                }
                Err(e) => {
                    self.logger.error(format!("Не удалось удалить архив: {e}"));
                    self.show_message("Ошибка", &format!("Не удалось удалить архив:\n{e}"));
                }
            }
        }
    }

    fn on_category_toggled(&mut self, cat_id: &str, value: bool) {
        self.config.set_bool(&format!("cat_{cat_id}"), value);
    }

    fn on_hero_full_toggled(&mut self, value: bool) {
        self.config.set_bool(HERO_FULL_CONFIG_KEY, value);
    }

    // ==================== Отрисовка ====================

    fn draw_main(&mut self, root_ui: &mut egui::Ui, ctx: &egui::Context) {
        let cats = categories();
        let busy = self.busy;

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG_BOTTOM))
            .show(root_ui, |ui| {
                paint_background(ui.painter(), ui.max_rect());
                egui::ScrollArea::vertical()
                    .id_salt("main_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        egui::Frame::new()
                            .inner_margin(egui::Margin { left: 24, right: 24, top: 16, bottom: 14 })
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.spacing_mut().item_spacing = Vec2::new(10.0, 12.0);

                                self.draw_header(ui);
                                self.draw_banner(ui);
                                self.draw_path_panel(ui, busy);
                                self.draw_categories_panel(ui, &cats, busy);
                                self.draw_actions(ui, ctx, busy);
                                self.draw_status_strip(ui);
                                if self.show_log {
                                    self.draw_log(ui);
                                }
                                self.draw_footer(ui);
                            });
                    });
            });
    }

    fn draw_header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(56.0, 56.0), Sense::hover());
            let radius = CornerRadius::same(16);
            {
                let painter = ui.painter();
                painter.rect(
                    rect,
                    radius,
                    Color32::from_rgb(0x16, 0x21, 0x37),
                    Stroke::new(1.0, ACCENT_BORDER),
                    StrokeKind::Inside,
                );
                if let Some(tex) = &self.icon_texture {
                    let inner = rect.shrink(5.0);
                    painter.image(
                        tex.id(),
                        inner,
                        Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
            }
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 2.0);
                ui.label(RichText::new("Dota 2 Silencer").font(medium(25.0)).color(TEXT));
                ui.label(
                    RichText::new("Отключает звуки колеса чата, насмешки и граффити в Dota 2")
                        .font(font(13.0))
                        .color(TEXT_DIM),
                );
            });
            right_to_left_row(ui, 28.0, |ui| {
                chip(ui, APP_VERSION, ACCENT_TEXT, ACCENT_SOFT, Some(ACCENT_BORDER));
            });
        });
    }

    fn draw_banner(&self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(WARNING_BG)
            .stroke(Stroke::new(1.0, WARNING_BORDER))
            .corner_radius(12)
            .inner_margin(egui::Margin::symmetric(14, 9))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.label(RichText::new("⚠").font(font(14.0)).color(WARNING));
                    ui.label(RichText::new("Только русская озвучка.").font(medium(12.5)).color(WARNING));
                    ui.label(
                        RichText::new("Мод работает при AudioLanguage = russian в настройках Dota 2.")
                            .font(font(12.5))
                            .color(TEXT_SOFT),
                    );
                });
            });
    }

    fn draw_path_panel(&mut self, ui: &mut egui::Ui, busy: bool) {
        egui::Frame::new()
            .fill(PANEL_BG)
            .stroke(Stroke::new(1.0, PANEL_BORDER))
            .corner_radius(RADIUS_PANEL)
            .inner_margin(egui::Margin::symmetric(20, 14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 9.0);
                ui.horizontal(|ui| {
                    tracked_label(ui, "ПАПКА ИГРЫ", 11.0, TEXT_MUTED, 0.9);
                    right_to_left_row(ui, 18.0, |ui| {
                        // Состояние мода в папке игры (крайний правый элемент).
                        match self.applied_entries {
                            Some(n) => {
                                let text = if n > 0 {
                                    format!("Мод применён · {} файлов", fmt_thousands(n))
                                } else {
                                    "Мод применён".to_string()
                                };
                                ui.label(RichText::new(text).font(medium(11.5)).color(ACCENT_TEXT));
                                let (dot_rect, _) = ui.allocate_exact_size(Vec2::new(8.0, 14.0), Sense::hover());
                                ui.painter().circle_filled(dot_rect.center(), 3.0, ACCENT);
                            }
                            None => {
                                ui.label(RichText::new("Мод не применён").font(font(11.5)).color(TEXT_MUTED));
                            }
                        }
                        ui.add_space(6.0);
                        ui.label(RichText::new("·").font(font(11.5)).color(TEXT_MUTED));
                        ui.add_space(6.0);
                        let valid = validate_user_path(Path::new(&self.path_text));
                        if valid {
                            ui.label(RichText::new("Найдена").font(medium(11.5)).color(SUCCESS));
                            let (dot_rect, _) = ui.allocate_exact_size(Vec2::new(8.0, 14.0), Sense::hover());
                            ui.painter().circle_filled(dot_rect.center(), 3.0, SUCCESS);
                        } else {
                            ui.label(RichText::new("Не найдена").font(medium(11.5)).color(DANGER));
                            let (dot_rect, _) = ui.allocate_exact_size(Vec2::new(8.0, 14.0), Sense::hover());
                            ui.painter().circle_filled(dot_rect.center(), 3.0, DANGER);
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let gap = 10.0;
                    let avail = ui.available_width();
                    let btn_w = 118.0;
                    let h = 44.0;
                    let field_w = (avail - btn_w - gap).max(200.0);
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(field_w, h), Sense::hover());
                    {
                        let painter = ui.painter();
                        painter.rect(
                            rect,
                            CornerRadius::same(RADIUS_INPUT),
                            INPUT_BG,
                            Stroke::new(1.0, INPUT_BORDER),
                            StrokeKind::Inside,
                        );
                        let dot_color = if self.path_text.is_empty() { TEXT_MUTED } else { SUCCESS };
                        painter.circle_filled(Pos2::new(rect.left() + 16.0, rect.center().y), 3.5, dot_color);
                        let (text, color) = if self.path_text.is_empty() {
                            ("Путь не найден — нажмите «Изменить»".to_string(), TEXT_MUTED)
                        } else {
                            (self.path_text.clone(), TEXT_SOFT)
                        };
                        let galley = painter.layout(text, font(13.0), color, (rect.width() - 44.0).max(60.0));
                        painter.galley(
                            Pos2::new(rect.left() + 28.0, rect.center().y - galley.size().y / 2.0),
                            galley,
                            color,
                        );
                    }
                    if secondary_button(ui, "Изменить", btn_w, h, !busy) {
                        self.path_dialog = Some(PathDialogState {
                            input: self.path_text.clone(),
                            error: None,
                        });
                    }
                });
            });
    }

    fn draw_categories_panel(&mut self, ui: &mut egui::Ui, cats: &[crate::categories::Category], busy: bool) {
        egui::Frame::new()
            .fill(PANEL_BG)
            .stroke(Stroke::new(1.0, PANEL_BORDER))
            .corner_radius(RADIUS_PANEL)
            .inner_margin(egui::Margin::symmetric(20, 16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = Vec2::new(12.0, 12.0);
                ui.horizontal(|ui| {
                    tracked_label(ui, "ЧТО ОТКЛЮЧИТЬ", 11.0, TEXT_MUTED, 0.9);
                    right_to_left_row(ui, 26.0, |ui| {
                        let selected = self.checks.iter().filter(|c| **c).count();
                        chip(
                            ui,
                            &format!("Выбрано: {selected} из {}", cats.len()),
                            ACCENT_TEXT,
                            ACCENT_SOFT,
                            Some(ACCENT_BORDER),
                        );
                        ui.add_space(2.0);
                        if ghost_button(ui, "Снять все", !busy) {
                            for (i, c) in cats.iter().enumerate() {
                                if self.checks[i] {
                                    self.checks[i] = false;
                                    self.on_category_toggled(c.id, false);
                                }
                            }
                        }
                        if ghost_button(ui, "Выбрать все", !busy) {
                            for (i, c) in cats.iter().enumerate() {
                                if !self.checks[i] {
                                    self.checks[i] = true;
                                    self.on_category_toggled(c.id, true);
                                }
                            }
                        }
                    });
                });

                let hero_idx = cats.iter().position(|c| c.id == "hero_chat").unwrap_or(0);
                let hero_enabled = self.checks[hero_idx] && !busy;
                let avail = ui.available_width();
                let gap = 12.0;
                let cell_w = ((avail - gap) / 2.0).floor();
                let n = cats.len();
                let mut i = 0usize;
                while i < n {
                    let tall = i == hero_idx || i + 1 == hero_idx;
                    let row_h = if tall { 110.0 } else { 76.0 };
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for col in 0..2 {
                            if i + col >= n {
                                break;
                            }
                            let idx = i + col;
                            let cat = &cats[idx];
                            let tooltip = if cat.warning.is_empty() {
                                cat.tooltip.to_string()
                            } else {
                                format!("{}\n\nВнимание: {}", cat.tooltip, cat.warning)
                            };
                            let res = category_card(
                                ui,
                                cell_w,
                                row_h,
                                cat,
                                self.checks[idx],
                                !busy,
                                self.hero_full,
                                hero_enabled,
                                &tooltip,
                            );
                            if res.toggled {
                                self.checks[idx] = !self.checks[idx];
                                self.on_category_toggled(cat.id, self.checks[idx]);
                            }
                            if res.hero_toggled {
                                self.hero_full = !self.hero_full;
                                self.on_hero_full_toggled(self.hero_full);
                            }
                        }
                    });
                    i += 2;
                }
            });
    }

    fn draw_actions(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, busy: bool) {
        let avail = ui.available_width();
        let gap = 10.0;
        let h = 50.0;
        let primary_w = ((avail - gap) * 0.62).floor();
        let secondary_w = (avail - gap - primary_w).max(150.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            let label = if busy { "ОБРАБОТКА…" } else { "ПРИМЕНИТЬ МОД" };
            if primary_button(ui, label, primary_w, h, !busy) {
                self.on_start(ctx);
            }
            if secondary_button(ui, "Восстановить всё", secondary_w, h, !busy) {
                self.on_restore();
            }
        });
    }

    fn draw_status_strip(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(INPUT_BG)
            .stroke(Stroke::new(1.0, DIVIDER))
            .corner_radius(RADIUS_INPUT)
            .inner_margin(egui::Margin::symmetric(14, 7))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let (dot_rect, _) = ui.allocate_exact_size(Vec2::new(10.0, 20.0), Sense::hover());
                    let c = self.status_state.color();
                    {
                        let painter = ui.painter();
                        painter.circle_filled(dot_rect.center(), 5.0, with_alpha(c, 0.22));
                        painter.circle_filled(dot_rect.center(), 2.6, c);
                    }
                    ui.label(RichText::new(&self.status_text).font(font(12.5)).color(TEXT_SOFT));
                    right_to_left_row(ui, 28.0, |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let log_label = if self.show_log { "Скрыть журнал ▴" } else { "Журнал ▾" };
                        if ghost_button(ui, log_label, true) {
                            self.show_log = !self.show_log;
                        }
                        if let Some((cur, total)) = self.progress {
                            ui.add_space(4.0);
                            let fill = match self.status_state {
                                StatusState::Ok => SUCCESS,
                                StatusState::Error => DANGER,
                                _ => ACCENT,
                            };
                            progress_bar(ui, 170.0, 6.0, cur, total, fill);
                            if total > 0 && self.status_state == StatusState::Busy {
                                ui.label(
                                    RichText::new(format!("{}%", (cur * 100 / total).min(100)))
                                        .font(medium(11.5))
                                        .color(TEXT_DIM),
                                );
                            }
                        }
                    });
                });
            });
    }

    fn draw_log(&self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(LOG_BG)
            .stroke(Stroke::new(1.0, DIVIDER))
            .corner_radius(RADIUS_CARD)
            .inner_margin(egui::Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical()
                    .id_salt("log_scroll")
                    .max_height(150.0)
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        if self.logs.is_empty() {
                            ui.label(RichText::new("Журнал пуст").font(mono(12.0)).color(TEXT_MUTED));
                        }
                        for (level, msg) in &self.logs {
                            let color = log_color(*level);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!("{}{}", level.emoji_prefix(), msg))
                                        .font(mono(12.0))
                                        .color(color),
                                )
                                .wrap(),
                            );
                        }
                    });
            });
    }

    fn draw_footer(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Автор: Qoonolite").font(medium(12.0)).color(TEXT_MUTED));
            right_to_left_row(ui, 22.0, |ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                if link_button(ui, "Поддержать ♥", WARNING, Color32::from_rgb(0xFF, 0xE0, 0x8A), 12.5, true) {
                    open_url(DONATE_URL);
                }
                if link_button(ui, "Профиль Steam", ACCENT_TEXT, ACCENT_HOVER, 12.5, true) {
                    open_url(STEAM_URL);
                }
            });
        });
    }

    // ==================== Диалоги ====================

    fn draw_dialogs(&mut self, ctx: &egui::Context) {
        if let Some(mut dlg) = self.path_dialog.take() {
            let outcome = path_modal(ctx, &mut dlg.input, dlg.error.as_deref());
            if outcome.browse {
                let start_dir = std::env::var_os("USERPROFILE").map(PathBuf::from);
                if let Some(folder) = pick_folder("Выберите папку «dota 2 beta»", start_dir) {
                    dlg.input = folder.display().to_string();
                    dlg.error = None;
                }
                self.path_dialog = Some(dlg);
            } else if outcome.ok {
                let candidate = dlg.input.trim().trim_matches('"').to_string();
                if validate_user_path(Path::new(&candidate)) {
                    self.path_text = candidate.clone();
                    self.config.set_str("dota_path", &candidate);
                    self.refresh_applied();
                    self.path_dialog = None;
                } else {
                    dlg.error = Some(
                        "В выбранной папке не найден файл 'game/dota/pak01_dir.vpk'.\nУбедитесь, что вы выбрали папку 'dota 2 beta'."
                            .to_string(),
                    );
                    self.path_dialog = Some(dlg);
                }
            } else if outcome.cancel {
                self.path_dialog = None;
            } else {
                self.path_dialog = Some(dlg);
            }
        }

        if let Some(dlg) = &self.message_dialog {
            let answer = message_modal(ctx, "message_dialog", &dlg.title, &dlg.text, dlg.yes_no);
            match answer {
                Some(DialogAnswer::Yes) => {
                    if let Some(d) = self.message_dialog.take() {
                        self.execute_action(d.action);
                    }
                }
                Some(_) => {
                    self.message_dialog = None;
                }
                None => {}
            }
        }
    }
}

impl eframe::App for GuiApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_events(&ctx);
        self.draw_main(ui, &ctx);
        self.draw_dialogs(&ctx);
        if let Some(path) = self.screenshot_path.clone() {
            if self.frames_to_shot == 0 {
                self.screenshot_path = None;
                let ctx_cb = ctx.clone();
                ctx.request_screenshot(move |img| {
                    let [w, h] = img.resolution();
                    let mut rgba: Vec<u8> = Vec::with_capacity(w * h * 4);
                    for p in img.pixels() {
                        rgba.extend_from_slice(&p.to_array());
                    }
                    let _ = image::save_buffer(&path, &rgba, w as u32, h as u32, image::ExtendedColorType::Rgba8);
                    ctx_cb.send_viewport_cmd(egui::ViewportCommand::Close);
                });
            } else {
                self.frames_to_shot -= 1;
                ctx.request_repaint();
            }
        }
    }
}

// ==================== Запуск ====================

pub fn run() -> eframe::Result {
    let icon = load_icon_data();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(APP_TITLE)
        .with_inner_size([960.0, 868.0])
        .with_min_inner_size([880.0, 720.0]);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(Arc::new(icon));
    }
    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };
    eframe::run_native(APP_TITLE, options, Box::new(|cc| Ok(Box::new(GuiApp::new(cc)))))
}

fn load_icon_data() -> Option<egui::IconData> {
    let img = image::load_from_memory_with_format(APP_ICON_PNG, image::ImageFormat::Png).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some(egui::IconData {
        rgba: rgba.into_raw(),
        width: w,
        height: h,
    })
}

fn load_icon_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory_with_format(APP_ICON_PNG, image::ImageFormat::Png).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let color_image = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
    Some(ctx.load_texture("app_icon", color_image, egui::TextureOptions::LINEAR))
}

// ==================== Вспомогательное ====================

fn paint_background(painter: &egui::Painter, rect: Rect) {
    let bands = 48;
    for i in 0..bands {
        let t = (i as f32 + 0.5) / bands as f32;
        let c = lerp(BG_TOP, BG_BOTTOM, t);
        let y0 = rect.top() + rect.height() * (i as f32 / bands as f32);
        let y1 = rect.top() + rect.height() * ((i as f32 + 1.0) / bands as f32);
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(rect.left(), y0), Pos2::new(rect.right(), y1)),
            0.0,
            c,
        );
    }
}

fn fmt_thousands(n: usize) -> String {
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

fn log_color(level: Level) -> Color32 {
    match level {
        Level::Info | Level::Debug => LOG_INFO,
        Level::Warning => WARNING,
        Level::Error => DANGER,
        Level::Success => SUCCESS,
        Level::Progress => ACCENT_TEXT,
    }
}

fn open_url(url: &str) {
    let _ = std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn();
}
