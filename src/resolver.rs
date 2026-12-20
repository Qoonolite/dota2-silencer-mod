//! Резолвер категорий и подкатегорий.
//!
//! Скрипты `chat_wheel*.txt` читаются из VPK и парсятся VDF, `soundevents/*.vsndevts_c` —
//! как бинарный KV3. Внутри основной категории файлы раскладываются по подкатегориям
//! (first-match), поэтому подкатегории не пересекаются между собой.

use crate::categories::{
    categories, guess_new_chat_parent, is_known_chat_category, ChatSelector, FileFilter, Selector, SubDef, SubGroup,
    EVENT_PATTERN, TI_PATTERN,
};
use crate::kv3;
use crate::log::Logger;
use crate::vdf;
use crate::vpk::v2::{compile_fnmatch, VpkReader};
use regex::{Regex, RegexBuilder};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::OnceLock;

/// Путь к скомпилированному звуковому файлу из пути внутри soundevents.
pub fn compiled_file_path(path: &str) -> String {
    let mut normalized = path.replace('\\', "/");
    normalized = normalized.trim_start_matches('/').to_string();
    let last_segment = normalized.rsplit('/').next().unwrap_or("");
    if last_segment.contains('.') {
        if let Some((without_ext, _)) = normalized.rsplit_once('.') {
            normalized = without_ext.to_string();
        }
    }
    format!("{normalized}.vsnd_c").to_lowercase()
}

fn event_audio_paths(event: &kv3::Value) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(v) = event.get("vsnd_files") {
        match v {
            kv3::Value::String(s) => out.push(s.clone()),
            kv3::Value::Array(items) => {
                for item in items {
                    if let kv3::Value::String(s) = item {
                        out.push(s.clone());
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn merge_into(dst: &mut BTreeMap<String, String>, src: BTreeMap<String, String>) {
    for (k, v) in src {
        dst.entry(k).or_insert(v);
    }
}

fn push_or_replace(entries: &mut Vec<(String, vdf::VdfValue)>, key: String, value: vdf::VdfValue) {
    if let Some(existing) = entries.iter_mut().find(|(k, _)| *k == key) {
        existing.1 = value;
    } else {
        entries.push((key, value));
    }
}

// ==================== ChatCatalog ====================

pub struct ChatCatalog<'a> {
    scripts: HashMap<String, vdf::VdfValue>,
    file_lookup: &'a HashMap<String, String>,
    log: &'a Logger,
    selector_cache: HashMap<ChatSelector, HashSet<String>>,
    event_files: HashMap<String, HashSet<String>>,
    messages_cache: HashMap<String, Vec<(String, vdf::VdfValue)>>,
}

impl<'a> ChatCatalog<'a> {
    fn new(scripts: HashMap<String, vdf::VdfValue>, file_lookup: &'a HashMap<String, String>, log: &'a Logger) -> Self {
        ChatCatalog {
            scripts,
            file_lookup,
            log,
            selector_cache: HashMap::new(),
            event_files: HashMap::new(),
            messages_cache: HashMap::new(),
        }
    }

    fn load_script(&mut self, script: &str) -> Result<&vdf::VdfValue, String> {
        if !self.scripts.contains_key(script) {
            return Err(format!("Официальный скрипт не извлечён: {script}"));
        }
        Ok(self.scripts.get(script).unwrap())
    }

    fn messages(&mut self, script: &str) -> Result<Vec<(String, vdf::VdfValue)>, String> {
        if let Some(cached) = self.messages_cache.get(script) {
            return Ok(cached.clone());
        }
        let root = self.load_script(script)?.clone();
        let mut messages: Vec<(String, vdf::VdfValue)> = Vec::new();
        if let Some(m) = root.get("messages") {
            for (k, v) in m.entries() {
                push_or_replace(&mut messages, k.clone(), v.clone());
            }
        }
        if let Some(heroes) = root.get("hero_messages") {
            for (_, group) in heroes.entries() {
                if group.is_obj() {
                    for (k, v) in group.entries() {
                        push_or_replace(&mut messages, k.clone(), v.clone());
                    }
                }
            }
        }
        self.messages_cache.insert(script.to_string(), messages.clone());
        Ok(messages)
    }

    pub fn build_event_index(&mut self, selectors: &[ChatSelector], reader: &VpkReader) -> Result<(), String> {
        let mut target_events: HashSet<String> = HashSet::new();
        for selector in selectors {
            let messages = self.messages(&selector.script)?;
            for (_, message) in &messages {
                if !message.is_obj() {
                    continue;
                }
                if let Some(sound) = message.get("sound").and_then(|s| s.as_str()) {
                    if !sound.is_empty() {
                        target_events.insert(sound.to_string());
                    }
                }
            }
        }

        let mut soundevent_paths: Vec<String> = reader
            .files()
            .iter()
            .filter(|p| {
                let lower = p.to_lowercase();
                lower.starts_with("soundevents/") && lower.ends_with(".vsndevts_c")
            })
            .cloned()
            .collect();
        soundevent_paths.sort();
        if soundevent_paths.is_empty() {
            return Err("Не удалось декомпилировать soundevents из pak01_dir.vpk".to_string());
        }

        let mut event_files: HashMap<String, HashSet<String>> = HashMap::new();
        for path in &soundevent_paths {
            let raw = reader.read_file(path)?;
            let root = kv3::parse_resource(&raw).map_err(|e| format!("Ошибка разбора soundevents {path}: {e}"))?;
            let Some(entries) = root.as_object() else {
                continue;
            };
            for (event_name, event_value) in entries {
                if !target_events.contains(event_name) {
                    continue;
                }
                for sound_path in event_audio_paths(event_value) {
                    let compiled = compiled_file_path(&sound_path);
                    if let Some(actual_path) = self.file_lookup.get(&compiled) {
                        event_files
                            .entry(event_name.clone())
                            .or_default()
                            .insert(actual_path.clone());
                    }
                }
            }
        }

        self.event_files = event_files;
        self.log.info(format!(
            "Sound events: разрешено {} событий из {} запрошенных",
            self.event_files.len(),
            target_events.len()
        ));
        Ok(())
    }

    pub fn resolve(&mut self, selector: &ChatSelector) -> Result<HashSet<String>, String> {
        if let Some(cached) = self.selector_cache.get(selector) {
            return Ok(cached.clone());
        }
        if self.event_files.is_empty() {
            return Err("Индекс sound events ещё не построен".to_string());
        }

        let messages = self.messages(&selector.script)?;
        let mut selected_ids: HashSet<String> = HashSet::new();
        if !selector.categories.is_empty() {
            let categories_root = self.load_script(&selector.category_script)?.clone();
            if let Some(categories) = categories_root.get("categories") {
                for category_id in &selector.categories {
                    if let Some(cat) = categories.get(category_id) {
                        if let Some(msgs) = cat.get("messages") {
                            for (k, _) in msgs.entries() {
                                selected_ids.insert(k.clone());
                            }
                        }
                    }
                }
            }
        }

        let include_re = match &selector.include_regex {
            Some(p) => Some(
                RegexBuilder::new(p)
                    .case_insensitive(true)
                    .build()
                    .map_err(|e| format!("Ошибка include-regex: {e}"))?,
            ),
            None => None,
        };
        let exclude_re = match &selector.exclude_regex {
            Some(p) => Some(
                RegexBuilder::new(p)
                    .case_insensitive(true)
                    .build()
                    .map_err(|e| format!("Ошибка exclude-regex: {e}"))?,
            ),
            None => None,
        };

        let mut resolved: HashSet<String> = HashSet::new();
        let mut missing_events: HashSet<String> = HashSet::new();
        let mut selected_messages = 0usize;
        let empty_set: HashSet<String> = HashSet::new();

        for (message_id, message) in &messages {
            if !message.is_obj() {
                continue;
            }
            let Some(event_name) = message.get("sound").and_then(|s| s.as_str()) else {
                continue;
            };
            if event_name.is_empty() {
                continue;
            }
            let event_files = self.event_files.get(event_name).unwrap_or(&empty_set);
            let mut sorted_files: Vec<&String> = event_files.iter().collect();
            sorted_files.sort();
            let mut search_parts: Vec<&str> = vec![message_id.as_str(), event_name];
            search_parts.extend(sorted_files.iter().map(|s| s.as_str()));
            let search_text = search_parts.join("\n");

            if !selector.categories.is_empty() || include_re.is_some() {
                let included = selected_ids.contains(message_id)
                    || include_re.as_ref().map(|re| re.is_match(&search_text)).unwrap_or(false);
                if !included {
                    continue;
                }
            }
            if let Some(re) = &exclude_re {
                if re.is_match(&search_text) {
                    continue;
                }
            }
            selected_messages += 1;
            if !event_files.is_empty() {
                resolved.extend(event_files.iter().cloned());
            } else {
                missing_events.insert(event_name.to_string());
            }
        }

        if !missing_events.is_empty() {
            self.log.warning(format!(
                "{}: не найдено {} sound events; соответствующие файлы пропущены",
                selector.script,
                missing_events.len()
            ));
            let mut missing: Vec<&String> = missing_events.iter().collect();
            missing.sort();
            self.log.debug(format!(
                "Отсутствующие sound events: {}",
                missing.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
            ));
        }
        self.log.info(format!(
            "{}: выбрано {} сообщений, найдено {} уникальных файлов",
            selector.script,
            selected_messages,
            resolved.len()
        ));
        self.selector_cache.insert(selector.clone(), resolved.clone());
        Ok(resolved)
    }
}

// ==================== Метаданные и план ====================

#[derive(Debug, Clone)]
pub struct SubMeta {
    pub id: String,
    pub label: String,
    pub default: bool,
    pub auto_new: bool,
    pub warning: String,
    pub tooltip: String,
}

impl SubMeta {
    fn from_def(def: &SubDef) -> Self {
        SubMeta {
            id: def.id.to_string(),
            label: def.label.to_string(),
            default: def.default,
            auto_new: false,
            warning: def.warning.to_string(),
            tooltip: def.tooltip.to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ResolvedSub {
    pub meta: SubMeta,
    pub files: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct ResolvedCategory {
    pub id: String,
    pub label: String,
    pub subs: Vec<ResolvedSub>,
}

impl ResolvedCategory {
    pub fn full_files(&self) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for sub in &self.subs {
            out.extend(sub.files.keys().cloned());
        }
        out
    }
}

#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub categories: Vec<ResolvedCategory>,
}

impl Plan {
    pub fn category(&self, id: &str) -> Option<&ResolvedCategory> {
        self.categories.iter().find(|c| c.id == id)
    }
}

#[derive(Debug, Clone)]
pub struct SubSummary {
    pub id: String,
    pub label: String,
    pub default: bool,
    pub auto_new: bool,
    pub warning: String,
    pub tooltip: String,
    pub count: usize,
}

#[derive(Debug, Clone)]
pub struct CategorySummary {
    pub id: String,
    pub subs: Vec<SubSummary>,
}

pub fn plan_summary(plan: &Plan) -> Vec<CategorySummary> {
    plan.categories
        .iter()
        .map(|c| CategorySummary {
            id: c.id.clone(),
            subs: c
                .subs
                .iter()
                .map(|s| SubSummary {
                    id: s.meta.id.clone(),
                    label: s.meta.label.clone(),
                    default: s.meta.default,
                    auto_new: s.meta.auto_new,
                    warning: s.meta.warning.clone(),
                    tooltip: s.meta.tooltip.clone(),
                    count: s.files.len(),
                })
                .collect(),
        })
        .collect()
}

fn new_chat_meta(id: &str) -> SubMeta {
    SubMeta {
        id: format!("new_chat_{id}"),
        label: format!("Новое: {id}"),
        default: false,
        auto_new: true,
        warning: String::new(),
        tooltip: "Новая категория колеса чата из обновления игры. По умолчанию выключена.".to_string(),
    }
}

fn soundboard_new_meta() -> SubMeta {
    SubMeta {
        id: "soundboard_new".to_string(),
        label: "Прочие звуки саундборда".to_string(),
        default: true,
        auto_new: true,
        warning: String::new(),
        tooltip: "Новые звуки саундборда из обновления игры, не подошедшие под известные категории.".to_string(),
    }
}

fn dirs_under(files: &[String], prefix: &str) -> BTreeSet<String> {
    let pfx = format!("{}/", prefix.to_lowercase());
    let mut out = BTreeSet::new();
    for p in files {
        let lower = p.to_lowercase();
        if let Some(rest) = lower.strip_prefix(&pfx) {
            if let Some(idx) = rest.find('/') {
                out.insert(rest[..idx].to_string());
            }
        }
    }
    out
}

fn auto_dir_sort_key(dir: &str) -> (u8, u32, String) {
    if let Some(num) = dir.strip_prefix("season_").and_then(|s| s.parse::<u32>().ok()) {
        return (0, num, String::new());
    }
    if let Some(num) = dir.strip_prefix("ti_").and_then(|s| s.parse::<u32>().ok()) {
        return (1, num, String::new());
    }
    (2, 0, dir.to_string())
}

fn auto_dir_label(dir: &str) -> String {
    if let Some(num) = dir.strip_prefix("season_").and_then(|s| s.parse::<u32>().ok()) {
        return format!("Сезон {num}");
    }
    if let Some(num) = dir.strip_prefix("ti_").and_then(|s| s.parse::<u32>().ok()) {
        return format!("TI {num}");
    }
    dir.to_string()
}

fn load_chat_categories(reader: &VpkReader) -> Option<vdf::VdfValue> {
    let raw = reader.read_file("scripts/chat_wheel_categories.txt").ok()?;
    let text = String::from_utf8_lossy(&raw).into_owned();
    let parsed = vdf::parse(&text).ok()?;
    let root = match parsed.get("chat_wheel") {
        Some(inner) => inner.clone(),
        None => parsed,
    };
    root.get("categories").cloned()
}

fn unknown_chat_ids(reader: &VpkReader) -> Vec<String> {
    let Some(cats) = load_chat_categories(reader) else {
        return Vec::new();
    };
    let mut out: Vec<String> = cats
        .entries()
        .iter()
        .map(|(k, _)| k.clone())
        .filter(|k| !is_known_chat_category(k))
        .collect();
    out.sort();
    out
}

fn soundboard_unknown_dirs(reader: &VpkReader) -> Vec<String> {
    let re = RegexBuilder::new(&format!("{TI_PATTERN}|{EVENT_PATTERN}"))
        .case_insensitive(true)
        .build()
        .expect("regex");
    dirs_under(reader.files(), "sounds/misc/soundboard")
        .into_iter()
        .filter(|d| !re.is_match(d))
        .collect()
}

/// Быстрое обнаружение подкатегорий (без разбора soundevents) — для отрисовки UI.
/// Возвращает список `(category_id, [SubMeta])` в порядке `categories()`.
pub fn discover(reader: &VpkReader) -> Vec<(String, Vec<SubMeta>)> {
    let cats = categories();
    let unknown = unknown_chat_ids(reader);
    let sb_unknown = soundboard_unknown_dirs(reader);
    let mut out = Vec::new();
    for cat in &cats {
        let mut metas: Vec<SubMeta> = Vec::new();
        for group in &cat.subs {
            match group {
                SubGroup::Explicit(def) => metas.push(SubMeta::from_def(def)),
                SubGroup::AutoDirs(def) => {
                    let mut dirs: Vec<String> = dirs_under(reader.files(), def.prefix).into_iter().collect();
                    dirs.sort_by_key(|d| auto_dir_sort_key(d));
                    for d in dirs {
                        metas.push(SubMeta {
                            id: d.clone(),
                            label: auto_dir_label(&d),
                            default: def.default,
                            auto_new: false,
                            warning: String::new(),
                            tooltip: String::new(),
                        });
                    }
                }
            }
        }
        for id in &unknown {
            if guess_new_chat_parent(id) == cat.id {
                metas.push(new_chat_meta(id));
            }
        }
        if cat.id == "dota_plus" && !sb_unknown.is_empty() {
            metas.push(soundboard_new_meta());
        }
        out.push((cat.id.to_string(), metas));
    }
    out
}

/// Статический набор подкатегорий (на случай, если VPK недоступен для обнаружения).
pub fn static_metas() -> Vec<(String, Vec<SubMeta>)> {
    categories()
        .iter()
        .map(|cat| {
            let metas = cat
                .subs
                .iter()
                .filter_map(|g| match g {
                    SubGroup::Explicit(def) => Some(SubMeta::from_def(def)),
                    SubGroup::AutoDirs(_) => None,
                })
                .collect();
            (cat.id.to_string(), metas)
        })
        .collect()
}

fn is_wheel_file(path: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| compile_fnmatch("*_wheel_*"));
    let base = path.rsplit('/').next().unwrap_or(path);
    re.is_match(&base.to_lowercase())
}

fn apply_filter(files: BTreeMap<String, String>, filter: FileFilter) -> Result<BTreeMap<String, String>, String> {
    match filter {
        FileFilter::None => Ok(files),
        FileFilter::WheelOnly => Ok(files.into_iter().filter(|(p, _)| is_wheel_file(p)).collect()),
        FileFilter::RegularOnly => Ok(files.into_iter().filter(|(p, _)| !is_wheel_file(p)).collect()),
        FileFilter::Regex(rx) => {
            let re = Regex::new(rx).map_err(|e| format!("Ошибка regex подкатегории: {e}"))?;
            Ok(files.into_iter().filter(|(p, _)| re.is_match(p)).collect())
        }
    }
}

fn resolve_selector(
    reader: &VpkReader,
    catalog: &mut ChatCatalog,
    selector: &Selector,
    log: &Logger,
) -> Result<BTreeMap<String, String>, String> {
    match selector {
        Selector::Path(ps) => {
            let mut found = reader.find_files_by_pattern(&ps.pattern);
            let exclude_path_re = match &ps.exclude_regex {
                Some(p) => Some(
                    RegexBuilder::new(p)
                        .case_insensitive(true)
                        .build()
                        .map_err(|e| format!("Ошибка exclude-regex: {e}"))?,
                ),
                None => None,
            };
            found.retain(|path| {
                !ps.exclude_prefixes.iter().any(|prefix| path.starts_with(prefix.as_str()))
                    && !exclude_path_re.as_ref().map(|re| re.is_match(path)).unwrap_or(false)
            });
            log.info(format!("Паттерн '{}': найдено {} файлов", ps.pattern, found.len()));
            Ok(found.into_iter().map(|p| (p, ps.stub.as_str().to_string())).collect())
        }
        Selector::Chat(cs) => {
            let set = catalog.resolve(cs)?;
            Ok(set.into_iter().map(|p| (p, "sound".to_string())).collect())
        }
    }
}

/// Полный план: все категории, все обнаруженные подкатегории и их файлы (с учётом исключений).
pub fn build_plan(reader: &VpkReader, log: &Logger) -> Result<Plan, String> {
    let cats = categories();
    let file_lookup: HashMap<String, String> = reader.files().iter().map(|p| (p.to_lowercase(), p.clone())).collect();
    let unknown = unknown_chat_ids(reader);

    // Все ChatSelector'ы, которые понадобятся для плана.
    let mut chat_selectors: Vec<ChatSelector> = Vec::new();
    let add_cs = |sel: &ChatSelector, list: &mut Vec<ChatSelector>| {
        if !list.contains(sel) {
            list.push(sel.clone());
        }
    };
    for cat in &cats {
        for sel in &cat.base_selectors {
            if let Selector::Chat(cs) = sel {
                add_cs(cs, &mut chat_selectors);
            }
        }
        for group in &cat.subs {
            if let SubGroup::Explicit(def) = group {
                for sel in &def.selectors {
                    if let Selector::Chat(cs) = sel {
                        add_cs(cs, &mut chat_selectors);
                    }
                }
            }
        }
    }
    for id in &unknown {
        add_cs(&ChatSelector::new().categories(&[id.as_str()]), &mut chat_selectors);
    }

    log.info("Извлечение официальных chat_wheel и soundevents из архива...");
    let mut scripts: Vec<String> = Vec::new();
    for cs in &chat_selectors {
        let list = std::iter::once(&cs.script).chain(if cs.categories.is_empty() {
            None
        } else {
            Some(&cs.category_script)
        });
        for s in list {
            if !scripts.contains(s) {
                scripts.push(s.clone());
            }
        }
    }
    let mut loaded: HashMap<String, vdf::VdfValue> = HashMap::new();
    for script in &scripts {
        let raw = reader
            .read_file(script)
            .map_err(|_| format!("Официальный скрипт не извлечён: {script}"))?;
        let text = String::from_utf8_lossy(&raw).into_owned();
        let parsed = vdf::parse(&text)?;
        let root = match parsed.get("chat_wheel") {
            Some(inner) => inner.clone(),
            None => parsed,
        };
        loaded.insert(script.clone(), root);
    }
    let mut catalog = ChatCatalog::new(loaded, &file_lookup, log);
    catalog.build_event_index(&chat_selectors, reader)?;

    let mut categories_out: Vec<ResolvedCategory> = Vec::new();
    for cat in &cats {
        let mut raw_subs: Vec<(SubMeta, BTreeMap<String, String>)> = Vec::new();
        let base_pool: Option<BTreeMap<String, String>> = if !cat.base_selectors.is_empty() {
            let mut pool = BTreeMap::new();
            for sel in &cat.base_selectors {
                let files = resolve_selector(reader, &mut catalog, sel, log)?;
                merge_into(&mut pool, files);
            }
            Some(pool)
        } else {
            None
        };

        for group in &cat.subs {
            match group {
                SubGroup::Explicit(def) => {
                    let raw = if let Some(pool) = &base_pool {
                        apply_filter(pool.clone(), def.filter)?
                    } else {
                        let mut files = BTreeMap::new();
                        for sel in &def.selectors {
                            let f = resolve_selector(reader, &mut catalog, sel, log)?;
                            merge_into(&mut files, f);
                        }
                        apply_filter(files, def.filter)?
                    };
                    raw_subs.push((SubMeta::from_def(def), raw));
                }
                SubGroup::AutoDirs(def) => {
                    let mut dirs: Vec<String> = dirs_under(reader.files(), def.prefix).into_iter().collect();
                    dirs.sort_by_key(|d| auto_dir_sort_key(d));
                    let exclude_re = match def.exclude_regex {
                        Some(rx) => Some(
                            RegexBuilder::new(rx)
                                .case_insensitive(true)
                                .build()
                                .map_err(|e| format!("Ошибка regex авто-подкатегории: {e}"))?,
                        ),
                        None => None,
                    };
                    let mut total_raw = 0usize;
                    for d in dirs {
                        let pattern = format!("{}/{}/**/*.vsnd_c", def.prefix, d);
                        let mut files = reader.find_files_by_pattern(&pattern);
                        if let Some(re) = &exclude_re {
                            files.retain(|p| !re.is_match(p));
                        }
                        total_raw += files.len();
                        let map: BTreeMap<String, String> = files.into_iter().map(|p| (p, "sound".to_string())).collect();
                        raw_subs.push((
                            SubMeta {
                                id: d.clone(),
                                label: auto_dir_label(&d),
                                default: def.default,
                                auto_new: false,
                                warning: String::new(),
                                tooltip: String::new(),
                            },
                            map,
                        ));
                    }
                    log.info(format!("Паттерн '{}/**/*.vsnd_c': найдено {} файлов", def.prefix, total_raw));
                }
            }
        }

        // Новые категории колеса чата из обновления игры.
        for id in &unknown {
            if guess_new_chat_parent(id) != cat.id {
                continue;
            }
            let cs = ChatSelector::new().categories(&[id.as_str()]);
            let files = catalog.resolve(&cs)?;
            if files.is_empty() {
                continue;
            }
            let map: BTreeMap<String, String> = files.into_iter().map(|p| (p, "sound".to_string())).collect();
            raw_subs.push((new_chat_meta(id), map));
        }

        // Раскладываем файлы по подкатегориям: первый совпавший забирает файл.
        let mut claimed: BTreeSet<String> = BTreeSet::new();
        let mut subs_out: Vec<ResolvedSub> = Vec::new();
        for (meta, raw) in raw_subs {
            let mut files = BTreeMap::new();
            for (p, stub) in raw {
                if claimed.insert(p.clone()) {
                    files.insert(p, stub);
                }
            }
            subs_out.push(ResolvedSub { meta, files });
        }
        if let Some(pool) = &base_pool {
            let leftover: Vec<String> = pool.keys().filter(|p| !claimed.contains(*p)).cloned().collect();
            if !leftover.is_empty() {
                if let Some(last) = subs_out.last_mut() {
                    for p in leftover {
                        let stub = pool.get(&p).cloned().unwrap_or_else(|| "sound".to_string());
                        last.files.insert(p, stub);
                    }
                }
            }
        }
        categories_out.push(ResolvedCategory {
            id: cat.id.to_string(),
            label: cat.label.to_string(),
            subs: subs_out,
        });
    }

    // Авто-бакет: новые звуки саундборда в подпапках, не попавшие ни в одну известную подкатегорию.
    {
        let mut claimed_any: BTreeSet<String> = BTreeSet::new();
        for c in &categories_out {
            for s in &c.subs {
                claimed_any.extend(s.files.keys().cloned());
            }
        }
        let prefix = "sounds/misc/soundboard/";
        let mut new_files: BTreeMap<String, String> = BTreeMap::new();
        for p in reader.files() {
            let lower = p.to_lowercase();
            if !(lower.starts_with(prefix) && lower.ends_with(".vsnd_c")) {
                continue;
            }
            let rest = &p[prefix.len()..];
            if !rest.contains('/') {
                continue;
            }
            if !claimed_any.contains(p) {
                new_files.insert(p.clone(), "sound".to_string());
            }
        }
        if !new_files.is_empty() {
            if let Some(dp) = categories_out.iter_mut().find(|c| c.id == "dota_plus") {
                let n = new_files.len();
                dp.subs.push(ResolvedSub {
                    meta: soundboard_new_meta(),
                    files: new_files,
                });
                log.warning(format!(
                    "Обнаружены новые звуки саундборда: {n} файлов — добавлены в подкатегорию «Прочие звуки саундборда» (Dota Plus и саундборд)."
                ));
            }
        }
    }

    // Исключения категорий (например, team_fans минус файлы international).
    for cat in &cats {
        if cat.exclude_categories.is_empty() {
            continue;
        }
        for dep_id in &cat.exclude_categories {
            let dep_files: BTreeSet<String> = categories_out
                .iter()
                .find(|c| c.id == *dep_id)
                .map(|c| c.full_files())
                .unwrap_or_default();
            if dep_files.is_empty() {
                continue;
            }
            let dep_label = cats.iter().find(|c| c.id == *dep_id).map(|c| c.label).unwrap_or(dep_id);
            let mut removed = 0usize;
            if let Some(cat_out) = categories_out.iter_mut().find(|c| c.id == cat.id) {
                for sub_out in cat_out.subs.iter_mut() {
                    let before = sub_out.files.len();
                    sub_out.files.retain(|p, _| !dep_files.contains(p));
                    removed += before - sub_out.files.len();
                }
            }
            if removed > 0 {
                log.info(format!("{}: исключено {} файлов категории '{}'", cat.label, removed, dep_label));
            }
        }
    }

    Ok(Plan { categories: categories_out })
}

/// Собирает итоговый набор файлов по выбранным подкатегориям и логирует пересечения.
pub fn resolve_selection(
    plan: &Plan,
    selected: &[(String, Vec<String>)],
    log: &Logger,
) -> Result<Vec<(String, BTreeMap<String, String>)>, String> {
    let unknown: Vec<&str> = selected
        .iter()
        .map(|(c, _)| c.as_str())
        .filter(|c| plan.category(c).is_none())
        .collect();
    if !unknown.is_empty() {
        return Err(format!("Неизвестные категории: {}", unknown.join(", ")));
    }

    let mut result: Vec<(String, BTreeMap<String, String>)> = Vec::new();
    for (cat_id, sub_ids) in selected {
        let Some(cat) = plan.category(cat_id) else {
            continue;
        };
        let mut files: BTreeMap<String, String> = BTreeMap::new();
        for sub_id in sub_ids {
            if let Some(sub) = cat.subs.iter().find(|s| &s.meta.id == sub_id) {
                for (p, stub) in &sub.files {
                    files.entry(p.clone()).or_insert_with(|| stub.clone());
                }
            }
        }
        result.push((cat_id.clone(), files));
    }

    // Пересечения между выбранными категориями.
    for i in 0..result.len() {
        for j in (i + 1)..result.len() {
            let (first_id, first_files) = &result[i];
            let (second_id, second_files) = &result[j];
            let overlap: Vec<&String> = first_files.keys().filter(|p| second_files.contains_key(*p)).collect();
            if overlap.is_empty() {
                continue;
            }
            let first_label = plan.category(first_id).map(|c| c.label.as_str()).unwrap_or(first_id);
            let second_label = plan.category(second_id).map(|c| c.label.as_str()).unwrap_or(second_id);
            log.warning(format!(
                "Пересечение категорий '{}' и '{}': {} общих файлов",
                first_label,
                second_label,
                overlap.len()
            ));
            let mut sorted = overlap.clone();
            sorted.sort();
            log.debug(format!(
                "Общие файлы категорий {first_id}/{second_id}: {}",
                sorted.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
            ));
        }
    }

    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_dir_labels_and_order() {
        assert_eq!(auto_dir_label("season_13"), "Сезон 13");
        assert_eq!(auto_dir_label("ti_2022"), "TI 2022");
        assert_eq!(auto_dir_label("custom_dir"), "custom_dir");
        let mut dirs = vec!["ti_2022".to_string(), "season_10".to_string(), "season_2".to_string(), "ti_2021".to_string()];
        dirs.sort_by_key(|d| auto_dir_sort_key(d));
        assert_eq!(dirs, vec!["season_2", "season_10", "ti_2021", "ti_2022"]);
    }

    #[test]
    fn compiled_paths() {
        assert_eq!(compiled_file_path("sounds/ambient/horn_dire.vsnd"), "sounds/ambient/horn_dire.vsnd_c");
        assert_eq!(compiled_file_path("/Sounds/Misc/SprayPaint.vsnd"), "sounds/misc/spraypaint.vsnd_c");
    }
}
