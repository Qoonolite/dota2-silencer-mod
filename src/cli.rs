//! CLI-режим единого exe: используется для проверок и headless-сборки.

use crate::categories::categories as all_categories;
use crate::kv3;
use crate::log::{Level, Logger};
use crate::processor;
use crate::resolver::{self, SubMeta};
use crate::vpk::v2::VpkReader;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;

pub fn usage() -> &'static str {
    "Dota 2 Silencer — единый исполняемый файл\n\
\n\
Использование:\n\
  DotaSoundSilencer.exe                     запуск GUI\n\
  DotaSoundSilencer.exe cli <команда> ...   CLI-режим\n\
\n\
Команды CLI:\n\
  resolve --vpk <pak01_dir.vpk> [--hero-full] [--all-subs] [--categories a,b] [--select <spec>] [--json <file>]\n\
  verify-kv3 --vpk <pak01_dir.vpk>\n\
  list --vpk <pak01_dir.vpk> [--pattern <шаблон>] [--limit <N>]\n\
  build --vpk <pak01_dir.vpk> --out <pak02_dir.vpk> [--hero-full] [--all-subs] [--categories a,b] [--select <spec>]\n\
  apply --dota <папка Dota 2> [--hero-full] [--all-subs] [--categories a,b] [--select <spec>]\n\
  restore --dota <папка Dota 2>\n\
\n\
  --select <spec>: например \"dota_plus:soundboard_common,hero_chat:regular\"\n\
                   (категория без :sub — берутся подкатегории по умолчанию)\n"
}

pub fn run(args: &[String]) -> i32 {
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        print!("{}", usage());
        return 0;
    }
    let (cmd, rest) = if args[0] == "cli" {
        if args.len() < 2 {
            print!("{}", usage());
            return 0;
        }
        (args[1].as_str(), &args[2..])
    } else {
        (args[0].as_str(), &args[1..])
    };
    let result = match cmd {
        "resolve" => cmd_resolve(rest),
        "verify-kv3" => cmd_verify_kv3(rest),
        "list" => cmd_list(rest),
        "build" => cmd_build(rest),
        "apply" => cmd_apply(rest),
        "restore" => cmd_restore(rest),
        "help" | "--help" | "-h" => {
            print!("{}", usage());
            Ok(0)
        }
        other => {
            eprintln!("Неизвестная команда: {other}\n");
            print!("{}", usage());
            Ok(2)
        }
    };
    match result {
        Ok(code) => code,
        Err(e) => {
            eprintln!("Ошибка: {e}");
            1
        }
    }
}

fn cli_logger() -> Logger {
    let logger = Logger::new();
    logger.set_sink(|level, msg| {
        if level != Level::Debug {
            eprintln!("[{}] {}", level.signal_name(), msg);
        }
    });
    logger
}

struct Args {
    flags: Vec<String>,
    values: BTreeMap<String, String>,
}

fn parse_args(args: &[String], value_keys: &[&str]) -> Result<Args, String> {
    let mut flags = Vec::new();
    let mut values = BTreeMap::new();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if let Some(key) = value_keys.iter().find(|k| **k == a.as_str()) {
            if i + 1 >= args.len() {
                return Err(format!("для {key} не указано значение"));
            }
            values.insert((*key).to_string(), args[i + 1].clone());
            i += 2;
        } else if a.starts_with("--") {
            flags.push(a.clone());
            i += 1;
        } else {
            return Err(format!("лишний аргумент: {a}"));
        }
    }
    Ok(Args { flags, values })
}

impl Args {
    fn has(&self, flag: &str) -> bool {
        self.flags.iter().any(|f| f == flag)
    }
    fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(|s| s.as_str())
    }
    fn require(&self, key: &str) -> Result<&str, String> {
        self.get(key).ok_or_else(|| format!("не указан обязательный параметр {key}"))
    }
}

fn default_sub_ids(metas: &[SubMeta]) -> Vec<String> {
    metas.iter().filter(|m| m.default).map(|m| m.id.clone()).collect()
}

/// Строит выбор подкатегорий: `(category_id, [sub_id])`.
fn build_selection(args: &Args, metas: &[(String, Vec<SubMeta>)]) -> Result<Vec<(String, Vec<String>)>, String> {
    let all_cats = all_categories();
    let known_ids: Vec<&str> = all_cats.iter().map(|c| c.id).collect();
    let metas_for = |cat_id: &str| -> Vec<SubMeta> {
        metas
            .iter()
            .find(|(c, _)| c == cat_id)
            .map(|(_, m)| m.clone())
            .unwrap_or_default()
    };

    if let Some(spec) = args.get("--select") {
        let mut sel: Vec<(String, Vec<String>)> = Vec::new();
        for part in spec.split(',') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            let (cat_id, subs_part) = match part.split_once(':') {
                Some((c, s)) => (c.trim(), Some(s.trim())),
                None => (part, None),
            };
            if !known_ids.contains(&cat_id) {
                return Err(format!("неизвестная категория: {cat_id}"));
            }
            let cat_metas = metas_for(cat_id);
            let sub_ids: Vec<String> = match subs_part {
                Some(sp) if !sp.is_empty() => {
                    let mut v: Vec<String> = Vec::new();
                    for s in sp.split('+') {
                        let s = s.trim();
                        if s.is_empty() {
                            continue;
                        }
                        if !cat_metas.iter().any(|m| m.id == s) {
                            return Err(format!("неизвестная подкатегория {cat_id}:{s}"));
                        }
                        if !v.iter().any(|x| x == s) {
                            v.push(s.to_string());
                        }
                    }
                    v
                }
                _ => default_sub_ids(&cat_metas),
            };
            sel.push((cat_id.to_string(), sub_ids));
        }
        return Ok(sel);
    }

    let cat_ids: Vec<String> = match args.get("--categories") {
        None => known_ids.iter().map(|s| s.to_string()).collect(),
        Some(list) => {
            let ids: Vec<String> = list
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            for id in &ids {
                if !known_ids.contains(&id.as_str()) {
                    return Err(format!("неизвестная категория: {id}"));
                }
            }
            ids
        }
    };
    let all_subs = args.has("--all-subs");
    let hero_full = args.has("--hero-full");
    let mut sel: Vec<(String, Vec<String>)> = Vec::new();
    for cid in cat_ids {
        let cat_metas = metas_for(&cid);
        let mut subs: Vec<String> = if all_subs {
            cat_metas.iter().map(|m| m.id.clone()).collect()
        } else {
            default_sub_ids(&cat_metas)
        };
        if hero_full && cid == "hero_chat" && !subs.iter().any(|s| s == "regular") {
            subs.push("regular".to_string());
        }
        sel.push((cid, subs));
    }
    Ok(sel)
}

fn cmd_resolve(args: &[String]) -> Result<i32, String> {
    let a = parse_args(args, &["--vpk", "--categories", "--json", "--select"])?;
    let vpk = PathBuf::from(a.require("--vpk")?);
    let log = cli_logger();
    let reader = VpkReader::open(&vpk)?;
    log.info(format!("[OK] Загружено {} файлов из VPK", reader.files().len()));
    let metas = resolver::discover(&reader);
    let selection = build_selection(&a, &metas)?;
    let plan = resolver::build_plan(&reader, &log)?;
    let resolved = resolver::resolve_selection(&plan, &selection, &log)?;

    let mut out = Map::new();
    for (id, files) in &resolved {
        eprintln!("{id}: {}", files.len());
        let mut m = Map::new();
        for (path, stub) in files {
            m.insert(path.clone(), Value::String(stub.clone()));
        }
        out.insert(id.clone(), Value::Object(m));
    }
    let json = serde_json::to_string_pretty(&Value::Object(out)).map_err(|e| e.to_string())?;
    match a.get("--json") {
        Some(p) => std::fs::write(p, json).map_err(|e| format!("не удалось записать {p}: {e}"))?,
        None => println!("{json}"),
    }
    Ok(0)
}

fn cmd_verify_kv3(args: &[String]) -> Result<i32, String> {
    let a = parse_args(args, &["--vpk"])?;
    let vpk = PathBuf::from(a.require("--vpk")?);
    let reader = VpkReader::open(&vpk)?;
    let mut paths: Vec<String> = reader
        .files()
        .iter()
        .filter(|p| p.to_lowercase().starts_with("soundevents/") && p.to_lowercase().ends_with(".vsndevts_c"))
        .cloned()
        .collect();
    paths.sort();
    let mut ok = 0usize;
    let mut failed = 0usize;
    let mut total_events = 0usize;
    let mut events_with_files = 0usize;
    for path in &paths {
        let raw = reader.read_file(path)?;
        match kv3::parse_resource(&raw) {
            Ok(v) => {
                ok += 1;
                if let Some(entries) = v.as_object() {
                    total_events += entries.len();
                    for (_, ev) in entries {
                        let has = ev
                            .get("vsnd_files")
                            .map(|f| match f {
                                kv3::Value::String(s) => !s.is_empty(),
                                kv3::Value::Array(a) => !a.is_empty(),
                                _ => false,
                            })
                            .unwrap_or(false);
                        if has {
                            events_with_files += 1;
                        }
                    }
                }
            }
            Err(e) => {
                failed += 1;
                if failed <= 10 {
                    eprintln!("ОШИБКА {path}: {e}");
                }
            }
        }
    }
    eprintln!(
        "soundevents: файлов {}, разобрано {}, ошибок {}, событий {}, с vsnd_files {}",
        paths.len(),
        ok,
        failed,
        total_events,
        events_with_files
    );
    Ok(if failed == 0 { 0 } else { 1 })
}

fn cmd_list(args: &[String]) -> Result<i32, String> {
    let a = parse_args(args, &["--vpk", "--pattern", "--limit"])?;
    let vpk = PathBuf::from(a.require("--vpk")?);
    let reader = VpkReader::open(&vpk)?;
    let files: Vec<String> = match a.get("--pattern") {
        Some(pat) => reader.find_files_by_pattern(pat),
        None => reader.files().to_vec(),
    };
    let limit: usize = a.get("--limit").and_then(|s| s.parse().ok()).unwrap_or(usize::MAX);
    for f in files.iter().take(limit) {
        println!("{f}");
    }
    eprintln!("всего: {}", files.len());
    Ok(0)
}

fn progress_reporter() -> impl FnMut(usize, usize) {
    let mut last_reported = 0usize;
    move |cur: usize, total: usize| {
        if cur == total || cur == 1 || cur >= last_reported + 500 {
            eprintln!("упаковка: {cur}/{total}");
            last_reported = cur;
        }
    }
}

fn cmd_build(args: &[String]) -> Result<i32, String> {
    let a = parse_args(args, &["--vpk", "--out", "--categories", "--select"])?;
    let vpk = PathBuf::from(a.require("--vpk")?);
    let out = PathBuf::from(a.require("--out")?);
    let reader = VpkReader::open(&vpk)?;
    let metas = resolver::discover(&reader);
    drop(reader);
    let selection = build_selection(&a, &metas)?;
    let log = cli_logger();
    let mut on_progress = progress_reporter();
    let ok = processor::build_pack(&vpk, &out, &selection, &mut on_progress, &log);
    Ok(if ok { 0 } else { 1 })
}

fn cmd_apply(args: &[String]) -> Result<i32, String> {
    let a = parse_args(args, &["--dota", "--categories", "--select"])?;
    let dota = PathBuf::from(a.require("--dota")?);
    let vpk = dota.join("game").join("dota").join("pak01_dir.vpk");
    let reader = VpkReader::open(&vpk)?;
    let metas = resolver::discover(&reader);
    drop(reader);
    let selection = build_selection(&a, &metas)?;
    let log = cli_logger();
    let mut on_progress = progress_reporter();
    let ok = processor::process_categories(&dota, &selection, None, &mut on_progress, &log);
    Ok(if ok { 0 } else { 1 })
}

fn cmd_restore(args: &[String]) -> Result<i32, String> {
    let a = parse_args(args, &["--dota"])?;
    let dota = PathBuf::from(a.require("--dota")?);
    let log = cli_logger();
    let removed = processor::restore(&dota, processor::LANG_CODE, &log)?;
    Ok(if removed { 0 } else { 3 })
}
