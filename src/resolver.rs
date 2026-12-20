//! Резолвер категорий — порт `src/core/category_resolver.py`.
//! Отличие от Python: вместо извлечения декомпилированных скриптов через vrf_cli
//! скрипты читаются напрямую из VPK, а `soundevents/*.vsndevts_c` парсятся как бинарный KV3.

use crate::categories::{Category, ChatSelector, Selector, StubKind};
use crate::kv3;
use crate::log::Logger;
use crate::vdf;
use crate::vpk::v2::VpkReader;
use regex::Regex;
use std::collections::{HashMap, HashSet};

/// Путь к скомпилированному звуковому файлу из пути внутри soundevents:
/// `sounds/foo/bar.vsnd` -> `sounds/foo/bar.vsnd_c` (нижний регистр).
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

/// Извлекает пути `vsnd_files` из объекта события (строка или массив строк).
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

pub struct ChatCatalog<'a> {
    scripts: HashMap<String, vdf::VdfValue>,
    file_lookup: &'a HashMap<String, String>,
    log: &'a Logger,
    selector_cache: HashMap<ChatSelector, HashSet<String>>,
    event_files: HashMap<String, HashSet<String>>,
    messages_cache: HashMap<String, Vec<(String, vdf::VdfValue)>>,
}

impl<'a> ChatCatalog<'a> {
    fn new(
        scripts: HashMap<String, vdf::VdfValue>,
        file_lookup: &'a HashMap<String, String>,
        log: &'a Logger,
    ) -> Self {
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

    /// Аналог `build_event_index`, но по бинарным KV3 из VPK.
    pub fn build_event_index(
        &mut self,
        selectors: &[ChatSelector],
        reader: &VpkReader,
    ) -> Result<(), String> {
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
            let root = kv3::parse_resource(&raw)
                .map_err(|e| format!("Ошибка разбора soundevents {path}: {e}"))?;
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
                regex::RegexBuilder::new(p)
                    .case_insensitive(true)
                    .build()
                    .map_err(|e| format!("Ошибка include-regex: {e}"))?,
            ),
            None => None,
        };
        let exclude_re = match &selector.exclude_regex {
            Some(p) => Some(
                regex::RegexBuilder::new(p)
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

fn push_or_replace(entries: &mut Vec<(String, vdf::VdfValue)>, key: String, value: vdf::VdfValue) {
    if let Some(existing) = entries.iter_mut().find(|(k, _)| *k == key) {
        existing.1 = value;
    } else {
        entries.push((key, value));
    }
}

pub struct CategoryResolver<'a> {
    reader: &'a VpkReader,
    log: &'a Logger,
    file_lookup: HashMap<String, String>,
}

impl<'a> CategoryResolver<'a> {
    pub fn new(reader: &'a VpkReader, log: &'a Logger) -> Self {
        let file_lookup = reader
            .files()
            .iter()
            .map(|p| (p.to_lowercase(), p.clone()))
            .collect();
        CategoryResolver {
            reader,
            log,
            file_lookup,
        }
    }

    /// Возвращает категории в порядке `selected_ids`; внутри — отсортированные пути -> тип заглушки.
    pub fn resolve(
        &self,
        all_categories: &[Category],
        selected_ids: &[String],
        hero_full: bool,
    ) -> Result<Vec<(String, std::collections::BTreeMap<String, String>)>, String> {
        let find_category = |id: &str| -> Option<&Category> { all_categories.iter().find(|c| c.id == id) };
        let unknown: Vec<&String> = selected_ids.iter().filter(|id| find_category(id).is_none()).collect();
        if !unknown.is_empty() {
            return Err(format!(
                "Неизвестные категории: {}",
                unknown.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
            ));
        }

        let mut required_ids: Vec<String> = Vec::new();
        for id in selected_ids {
            if !required_ids.contains(id) {
                required_ids.push(id.clone());
            }
        }
        let base_len = required_ids.len();
        for i in 0..base_len {
            let cat_id = required_ids[i].clone();
            let category = find_category(&cat_id).unwrap();
            for dep in &category.exclude_categories {
                if !required_ids.iter().any(|r| r == dep) {
                    required_ids.push(dep.to_string());
                }
            }
        }

        let mut chat_selectors: Vec<ChatSelector> = Vec::new();
        for cat_id in &required_ids {
            let category = find_category(cat_id).unwrap();
            for selector in &category.selectors {
                if let Selector::Chat(cs) = selector {
                    chat_selectors.push(cs.clone());
                }
            }
        }
        let mut catalog = if !chat_selectors.is_empty() {
            Some(self.build_catalog(&chat_selectors)?)
        } else {
            None
        };

        let mut resolved: Vec<(String, std::collections::BTreeMap<String, String>)> = Vec::new();
        for cat_id in &required_ids {
            let category = find_category(cat_id).unwrap();
            let files = self.resolve_category(category, catalog.as_mut(), hero_full)?;
            resolved.push((cat_id.clone(), files));
        }

        for cat_id in selected_ids {
            let category = find_category(cat_id).unwrap();
            for excluded_id in &category.exclude_categories {
                let excluded_files: HashSet<String> = resolved
                    .iter()
                    .find(|(id, _)| id == excluded_id)
                    .map(|(_, files)| files.keys().cloned().collect())
                    .unwrap_or_default();
                let Some(entry) = resolved.iter_mut().find(|(id, _)| id == cat_id) else {
                    continue;
                };
                let before = entry.1.len();
                entry.1.retain(|path, _| !excluded_files.contains(path));
                let excluded_count = before - entry.1.len();
                if excluded_count > 0 {
                    let excluded_label = find_category(excluded_id).map(|c| c.label).unwrap_or(*excluded_id);
                    self.log.info(format!(
                        "{}: исключено {} файлов категории '{}'",
                        category.label, excluded_count, excluded_label
                    ));
                }
            }
        }

        let mut result: Vec<(String, std::collections::BTreeMap<String, String>)> = Vec::new();
        for id in selected_ids {
            if let Some(pos) = resolved.iter().position(|(rid, _)| rid == id) {
                if !result.iter().any(|(rid, _)| rid == id) {
                    result.push(resolved[pos].clone());
                }
            }
        }
        self.log_overlaps(&resolved, all_categories);
        Ok(result)
    }

    fn build_catalog<'b>(&'b self, selectors: &[ChatSelector]) -> Result<ChatCatalog<'b>, String> {
        let mut unique_selectors: Vec<ChatSelector> = Vec::new();
        for s in selectors {
            if !unique_selectors.contains(s) {
                unique_selectors.push(s.clone());
            }
        }
        let mut scripts: Vec<String> = Vec::new();
        for selector in &unique_selectors {
            for s in std::iter::once(&selector.script).chain(
                if selector.categories.is_empty() { None } else { Some(&selector.category_script) },
            ) {
                if !scripts.contains(s) {
                    scripts.push(s.clone());
                }
            }
        }

        self.log.info("Извлечение официальных chat_wheel и soundevents из архива...");
        let mut loaded_scripts: HashMap<String, vdf::VdfValue> = HashMap::new();
        for script in &scripts {
            let raw = self.reader.read_file(script).map_err(|_| {
                format!("Официальный скрипт не извлечён: {script}")
            })?;
            let text = String::from_utf8_lossy(&raw).into_owned();
            let parsed = vdf::parse(&text)?;
            let root = match parsed.get("chat_wheel") {
                Some(inner) => inner.clone(),
                None => parsed,
            };
            loaded_scripts.insert(script.clone(), root);
        }

        let mut catalog = ChatCatalog::new(loaded_scripts, &self.file_lookup, self.log);
        catalog.build_event_index(&unique_selectors, self.reader)?;
        for selector in &unique_selectors {
            catalog.resolve(selector)?;
        }
        Ok(catalog)
    }

    fn resolve_category<'b>(
        &'b self,
        category: &Category,
        catalog: Option<&mut ChatCatalog<'b>>,
        hero_full: bool,
    ) -> Result<std::collections::BTreeMap<String, String>, String> {
        let mut files: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
        let mut catalog = catalog;
        for selector in &category.selectors {
            match selector {
                Selector::Path(ps) => {
                    let mut found = self.reader.find_files_by_pattern(&ps.pattern);
                    let exclude_path_re = match &ps.exclude_regex {
                        Some(p) => Some(
                            regex::RegexBuilder::new(p)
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
                    self.log.info(format!(
                        "Паттерн '{}': найдено {} файлов",
                        ps.pattern,
                        found.len()
                    ));
                    for path in found {
                        files.insert(path, ps.stub.as_str().to_string());
                    }
                }
                Selector::Chat(cs) => {
                    let Some(cat) = catalog.as_deref_mut() else {
                        return Err("Каталог sound events не инициализирован".to_string());
                    };
                    for path in cat.resolve(cs)? {
                        files.insert(path, StubKind::Sound.as_str().to_string());
                    }
                }
            }
        }

        if let Some(safe_pattern) = category.safe_file_pattern {
            if !hero_full {
                let before = files.len();
                let re = crate::vpk::v2::compile_fnmatch(safe_pattern);
                files.retain(|path, _| {
                    let basename = path.rsplit('/').next().unwrap_or(path);
                    re.is_match(&basename.to_lowercase())
                });
                self.log.info(format!(
                    "{}: безопасный режим, {} из {} файлов",
                    category.label,
                    files.len(),
                    before
                ));
            } else {
                self.log.warning(format!(
                    "{}: включён полный режим, обычные реплики также будут заглушены",
                    category.label
                ));
            }
        }
        Ok(files)
    }

    fn log_overlaps(
        &self,
        resolved: &[(String, std::collections::BTreeMap<String, String>)],
        all_categories: &[Category],
    ) {
        let label = |id: &str| {
            all_categories
                .iter()
                .find(|c| c.id == id)
                .map(|c| c.label)
                .unwrap_or("")
        };
        for i in 0..resolved.len() {
            for j in (i + 1)..resolved.len() {
                let (first_id, first_files) = &resolved[i];
                let (second_id, second_files) = &resolved[j];
                let overlap: Vec<&String> = first_files
                    .keys()
                    .filter(|p| second_files.contains_key(*p))
                    .collect();
                if overlap.is_empty() {
                    continue;
                }
                self.log.warning(format!(
                    "Пересечение категорий '{}' и '{}': {} общих файлов",
                    label(first_id),
                    label(second_id),
                    overlap.len()
                ));
                let mut sorted = overlap.clone();
                sorted.sort();
                self.log.debug(format!(
                    "Общие файлы категорий {first_id}/{second_id}: {}",
                    sorted.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
                ));
            }
        }
    }
}

/// Компиляция regex с теми же флагами, что и в Python (IGNORECASE).
pub fn compile_ci(pattern: &str) -> Result<Regex, String> {
    Regex::new(&format!("(?i){pattern}")).map_err(|e| format!("Ошибка regex '{pattern}': {e}"))
}
