//! Графический интерфейс Dota 2 Silencer (egui/eframe).

mod dialogs;
mod theme;
mod widgets;

use crate::categories::{categories, Category, HERO_FULL_CONFIG_KEY};
use crate::config::Config;
use crate::folder_picker::pick_folder;
use crate::log::{Level, Logger};
use crate::path_finder::{validate_user_path, PathFinder};
use crate::processor;
use crate::resolver::{self, CategorySummary, SubMeta};
use crate::vpk::v2::VpkReader;
use dialogs::{message_modal, path_modal, DialogAnswer};
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use theme::*;
use widgets::{
    category_card, chip, fmt_thousands, ghost_button, lerp, link_button, primary_button, progress_bar,
    right_to_left_row, secondary_button, tracked_label, with_alpha, CardAction, SubRowInfo, CARD_H,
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
    Plan { generation: u64, summary: Vec<CategorySummary> },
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

#[derive(Clone)]
struct SubUi {
    id: String,
    label: String,
    default: bool,
    auto_new: bool,
    warning: String,
    tooltip: String,
    count: Option<usize>,
    checked: bool,
}

pub struct GuiApp {
    config: Config,
    logger: Arc<Logger>,
    tx: Sender<Event>,
    rx: Receiver<Event>,
    path_text: String,
    cats: Vec<Category>,
    subs: Vec<Vec<SubUi>>,
    expanded: Option<String>,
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
    /// Был ли архив мода до текущего применения.
    had_mod_before_apply: bool,
    icon_texture: Option<egui::TextureHandle>,
    /// Отладочный снимок окна: `SILENCER_SCREENSHOT=<путь.png>`.
    screenshot_path: Option<PathBuf>,
    frames_to_shot: u32,
    plan_generation: u64,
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
        let screenshot_path = std::env::var_os("SILENCER_SCREENSHOT").map(PathBuf::from);
        let frames_to_shot = std::env::var("SILENCER_SCREENSHOT_DELAY")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(16);
        let expanded = std::env::var("SILENCER_EXPANDED").ok();

        let mut app = GuiApp {
            config,
            logger,
            tx,
            rx,
            path_text: String::new(),
            cats: categories(),
            subs: Vec::new(),
            expanded,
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
            plan_generation: 0,
        };
        app.init_path();
        app.init_subs();
        app.refresh_applied();
        app.spawn_plan_counts(&cc.egui_ctx);
        app
    }

    fn vpk_path(&self) -> PathBuf {
        Path::new(&self.path_text).join("game").join("dota").join("pak01_dir.vpk")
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

    /// Строит список подкатегорий (быстрое обнаружение по VPK) и восстанавливает их состояние из конфига.
    fn init_subs(&mut self) {
        let mut discovered: Option<Vec<(String, Vec<SubMeta>)>> = None;
        if !self.path_text.is_empty() {
            if let Ok(reader) = VpkReader::open(&self.vpk_path()) {
                discovered = Some(resolver::discover(&reader));
            }
        }
        let metas = discovered.unwrap_or_else(resolver::static_metas);
        let hero_legacy_full = self.config.get_bool_opt(HERO_FULL_CONFIG_KEY).unwrap_or(false);
        let mut subs_all: Vec<Vec<SubUi>> = Vec::with_capacity(self.cats.len());
        for cat in &self.cats {
            let cat_metas = metas
                .iter()
                .find(|(cid, _)| cid == cat.id)
                .map(|(_, m)| m.clone())
                .unwrap_or_default();
            let keys: Vec<Option<bool>> = cat_metas
                .iter()
                .map(|m| self.config.get_bool_opt(&format!("sub_{}_{}", cat.id, m.id)))
                .collect();
            let any_key = keys.iter().any(|k| k.is_some());
            let cat_legacy = self.config.get_bool_opt(&format!("cat_{}", cat.id));
            let category_active = if any_key {
                keys.iter().any(|k| *k == Some(true))
            } else {
                cat_legacy.unwrap_or(cat.default)
            };
            let mut list: Vec<SubUi> = Vec::with_capacity(cat_metas.len());
            for (mi, m) in cat_metas.iter().enumerate() {
                let checked = if let Some(v) = keys[mi] {
                    v
                } else if any_key {
                    category_active && m.default
                } else if cat.id == "hero_chat" {
                    let active = cat_legacy.unwrap_or(cat.default);
                    active && (m.id == "wheel" || (m.id == "regular" && hero_legacy_full))
                } else {
                    cat_legacy.unwrap_or(cat.default) && m.default
                };
                list.push(SubUi {
                    id: m.id.clone(),
                    label: m.label.clone(),
                    default: m.default,
                    auto_new: m.auto_new,
                    warning: m.warning.clone(),
                    tooltip: m.tooltip.clone(),
                    count: None,
                    checked,
                });
            }
            subs_all.push(list);
        }
        self.subs = subs_all;
    }

    /// Фоновый подсчёт файлов по подкатегориям (не блокирует запуск окна).
    fn spawn_plan_counts(&mut self, ctx: &egui::Context) {
        if self.path_text.is_empty() {
            return;
        }
        self.plan_generation += 1;
        let generation = self.plan_generation;
        let vpk = self.vpk_path();
        let tx = self.tx.clone();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let silent = Logger::without_file();
            if let Ok(reader) = VpkReader::open(&vpk) {
                if let Ok(plan) = resolver::build_plan(&reader, &silent) {
                    let summary = resolver::plan_summary(&plan);
                    let _ = tx.send(Event::Plan { generation, summary });
                    ctx2.request_repaint();
                }
            }
        });
    }

    fn apply_plan_summary(&mut self, generation: u64, summary: Vec<CategorySummary>) {
        if generation != self.plan_generation {
            return;
        }
        for (ci, cat) in self.cats.iter().enumerate() {
            let Some(cs) = summary.iter().find(|c| c.id == cat.id) else {
                continue;
            };
            let existing: Vec<SubUi> = self.subs[ci].clone();
            let any_existing_checked = existing.iter().any(|s| s.checked);
            let mut new_list: Vec<SubUi> = Vec::with_capacity(cs.subs.len());
            for s in &cs.subs {
                let key = format!("sub_{}_{}", cat.id, s.id);
                let checked = if let Some(prev) = existing.iter().find(|x| x.id == s.id) {
                    prev.checked
                } else if let Some(v) = self.config.get_bool_opt(&key) {
                    v
                } else if any_existing_checked {
                    s.default
                } else if existing.is_empty() {
                    cat.default && s.default
                } else {
                    false
                };
                new_list.push(SubUi {
                    id: s.id.clone(),
                    label: s.label.clone(),
                    default: s.default,
                    auto_new: s.auto_new,
                    warning: s.warning.clone(),
                    tooltip: s.tooltip.clone(),
                    count: Some(s.count),
                    checked,
                });
            }
            self.subs[ci] = new_list;
        }
    }

    fn refresh_applied(&mut self) {
        self.applied_entries = if self.path_text.is_empty() {
            None
        } else {
            processor::mod_state(Path::new(&self.path_text))
        };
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

    fn set_sub_checked(&mut self, ci: usize, si: usize, val: bool) {
        let cat_id = self.cats[ci].id;
        if let Some(sub) = self.subs[ci].get_mut(si) {
            sub.checked = val;
            let key = format!("sub_{}_{}", cat_id, sub.id);
            self.config.set_bool(&key, val);
        }
    }

    fn toggle_main_category(&mut self, ci: usize) {
        let any = self.subs[ci].iter().any(|s| s.checked);
        let vals: Vec<bool> = self.subs[ci]
            .iter()
            .map(|s| if any { false } else { s.default })
            .collect();
        for (si, v) in vals.into_iter().enumerate() {
            self.set_sub_checked(ci, si, v);
        }
    }

    fn toggle_expanded(&mut self, ci: usize) {
        let id = self.cats[ci].id;
        if self.expanded.as_deref() == Some(id) {
            self.expanded = None;
        } else {
            self.expanded = Some(id.to_string());
        }
    }

    fn select_all_defaults(&mut self) {
        for ci in 0..self.cats.len() {
            let vals: Vec<bool> = self.subs[ci].iter().map(|s| s.default).collect();
            for (si, v) in vals.into_iter().enumerate() {
                self.set_sub_checked(ci, si, v);
            }
        }
    }

    fn clear_all(&mut self) {
        for ci in 0..self.cats.len() {
            let n = self.subs[ci].len();
            for si in 0..n {
                self.set_sub_checked(ci, si, false);
            }
        }
    }

    fn apply_card_action(&mut self, ci: usize, action: CardAction) {
        if action.toggle_expand {
            self.toggle_expanded(ci);
        }
        if let Some(si) = action.toggled_sub {
            if si < self.subs[ci].len() {
                let new_val = !self.subs[ci][si].checked;
                self.set_sub_checked(ci, si, new_val);
            }
        }
        if action.toggle_main {
            self.toggle_main_category(ci);
        }
    }

    fn handle_events(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                Event::Log(level, msg) => self.logs.push((level, msg)),
                Event::Progress(cur, total) => {
                    self.progress = Some((cur, total));
                    self.set_status(&format!("Упаковка: {cur}/{total}"), StatusState::Busy);
                }
                Event::Plan { generation, summary } => {
                    self.apply_plan_summary(generation, summary);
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
        let selection: Vec<(String, Vec<String>)> = self
            .cats
            .iter()
            .enumerate()
            .filter_map(|(ci, cat)| {
                let ids: Vec<String> = self.subs[ci]
                    .iter()
                    .filter(|s| s.checked)
                    .map(|s| s.id.clone())
                    .collect();
                if ids.is_empty() {
                    None
                } else {
                    Some((cat.id.to_string(), ids))
                }
            })
            .collect();
        if selection.is_empty() {
            self.show_message("Ошибка", "Выберите хотя бы одну категорию для отключения.");
            return;
        }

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
            let ok = processor::process_categories(&dota, &selection, None, &mut on_progress, &logger);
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

    // ==================== Отрисовка ====================

    fn draw_main(&mut self, root_ui: &mut egui::Ui, ctx: &egui::Context) {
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
                                self.draw_categories_panel(ui, busy);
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

    fn card_ui(&self, ui: &mut egui::Ui, ci: usize, width: f32, height: f32, expanded: bool, busy: bool) -> CardAction {
        let cat = &self.cats[ci];
        let src = &self.subs[ci];
        let sub_rows: Vec<SubRowInfo> = src
            .iter()
            .map(|s| SubRowInfo {
                label: &s.label,
                count: s.count,
                checked: s.checked,
                badge_new: s.auto_new && !s.label.starts_with("Новое"),
                warning: &s.warning,
                tooltip: &s.tooltip,
            })
            .collect();
        let checked_any = src.iter().any(|s| s.checked);
        category_card(ui, width, height, cat, checked_any, !busy, expanded, &sub_rows, cat.tooltip)
    }

    fn draw_categories_panel(&mut self, ui: &mut egui::Ui, busy: bool) {
        egui::Frame::new()
            .fill(PANEL_BG)
            .stroke(Stroke::new(1.0, PANEL_BORDER))
            .corner_radius(RADIUS_PANEL)
            .inner_margin(egui::Margin::symmetric(20, 16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = Vec2::new(12.0, 12.0);
                let selected = self.subs.iter().filter(|list| list.iter().any(|s| s.checked)).count();
                ui.horizontal(|ui| {
                    tracked_label(ui, "ЧТО ОТКЛЮЧИТЬ", 11.0, TEXT_MUTED, 0.9);
                    right_to_left_row(ui, 26.0, |ui| {
                        chip(
                            ui,
                            &format!("Выбрано: {selected} из {}", self.cats.len()),
                            ACCENT_TEXT,
                            ACCENT_SOFT,
                            Some(ACCENT_BORDER),
                        );
                        ui.add_space(2.0);
                        if ghost_button(ui, "Снять все", !busy) {
                            self.clear_all();
                        }
                        if ghost_button(ui, "Выбрать все", !busy) {
                            self.select_all_defaults();
                        }
                    });
                });

                let expanded_idx = self
                    .expanded
                    .as_ref()
                    .and_then(|id| self.cats.iter().position(|c| c.id == id.as_str()));
                let gap = 12.0;
                let avail = ui.available_width();
                let cell_w = ((avail - gap) / 2.0).floor().max(200.0);
                let n = self.cats.len();
                let mut i = 0usize;
                while i < n {
                    if Some(i) == expanded_idx {
                        let rows = self.subs[i].len();
                        let h = widgets::expanded_card_height(rows);
                        let action = self.card_ui(ui, i, avail, h, true, busy);
                        self.apply_card_action(i, action);
                        i += 1;
                        continue;
                    }
                    if i + 1 < n && Some(i + 1) != expanded_idx {
                        let mut actions: Vec<(usize, CardAction)> = Vec::new();
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            actions.push((i, self.card_ui(ui, i, cell_w, CARD_H, false, busy)));
                            actions.push((i + 1, self.card_ui(ui, i + 1, cell_w, CARD_H, false, busy)));
                        });
                        for (ci, action) in actions {
                            self.apply_card_action(ci, action);
                        }
                        i += 2;
                    } else {
                        let mut actions: Vec<(usize, CardAction)> = Vec::new();
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            actions.push((i, self.card_ui(ui, i, cell_w, CARD_H, false, busy)));
                        });
                        for (ci, action) in actions {
                            self.apply_card_action(ci, action);
                        }
                        i += 1;
                    }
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
                    self.init_subs();
                    self.refresh_applied();
                    self.spawn_plan_counts(ctx);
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
