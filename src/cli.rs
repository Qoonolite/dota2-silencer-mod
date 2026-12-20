//! CLI-режим единого exe: используется для проверок и headless-сборки.

use crate::categories::categories as all_categories;
use crate::kv3;
use crate::log::{Level, Logger};
use crate::processor;
use crate::resolver::CategoryResolver;
use crate::vpk::v2::VpkReader;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub fn usage() -> &'static str {
    "Dota 2 Silencer — единый исполняемый файл (Rust)\n\
\n\
Использование:\n\
  DotaSoundSilencer.exe                     запуск GUI\n\
  DotaSoundSilencer.exe cli <команда> ...   CLI-режим\n\
\n\
Команды CLI:\n\
  resolve --vpk <pak01_dir.vpk> [--hero-full] [--categories a,b] [--json <file>]\n\
  verify-kv3 --vpk <pak01_dir.vpk>\n\
  list --vpk <pak01_dir.vpk> [--pattern <шаблон>] [--limit <N>]\n\
  build --vpk <pak01_dir.vpk> --out <pak02_dir.vpk> [--categories a,b] [--hero-full]\n\
  apply --dota <папка Dota 2> [--categories a,b] [--hero-full]\n\
  restore --dota <папка Dota 2>\n"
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

fn selected_categories(args: &Args) -> Result<Vec<String>, String> {
    let all: Vec<String> = all_categories().iter().map(|c| c.id.to_string()).collect();
    match args.get("--categories") {
        None => Ok(all),
        Some(list) => {
            let ids: Vec<String> = list
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            for id in &ids {
                if !all.contains(id) {
                    return Err(format!("неизвестная категория: {id}"));
                }
            }
            Ok(ids)
        }
    }
}

fn cmd_resolve(args: &[String]) -> Result<i32, String> {
    let a = parse_args(args, &["--vpk", "--categories", "--json"])?;
    let vpk = PathBuf::from(a.require("--vpk")?);
    let hero_full = a.has("--hero-full");
    let ids = selected_categories(&a)?;
    let log = cli_logger();
    let reader = VpkReader::open(&vpk)?;
    log.info(format!("[OK] Загружено {} файлов из VPK", reader.files().len()));
    let resolved = CategoryResolver::new(&reader, &log).resolve(&all_categories(), &ids, hero_full)?;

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

fn cmd_build(args: &[String]) -> Result<i32, String> {
    let a = parse_args(args, &["--vpk", "--out", "--categories"])?;
    let vpk = PathBuf::from(a.require("--vpk")?);
    let out = PathBuf::from(a.require("--out")?);
    let ids = selected_categories(&a)?;
    let hero_full = a.has("--hero-full");
    let log = cli_logger();
    let mut last_reported = 0usize;
    let mut on_progress = |cur: usize, total: usize| {
        if cur == total || cur == 1 || cur >= last_reported + 500 {
            eprintln!("упаковка: {cur}/{total}");
            last_reported = cur;
        }
    };
    let ok = processor::build_pack(&vpk, &out, &ids, hero_full, &mut on_progress, &log);
    Ok(if ok { 0 } else { 1 })
}

fn cmd_apply(args: &[String]) -> Result<i32, String> {
    let a = parse_args(args, &["--dota", "--categories"])?;
    let dota = PathBuf::from(a.require("--dota")?);
    let ids = selected_categories(&a)?;
    let hero_full = a.has("--hero-full");
    let log = cli_logger();
    let mut last_reported = 0usize;
    let mut on_progress = |cur: usize, total: usize| {
        if cur == total || cur == 1 || cur >= last_reported + 500 {
            eprintln!("упаковка: {cur}/{total}");
            last_reported = cur;
        }
    };
    let ok = processor::process_categories(&dota, &ids, hero_full, None, &mut on_progress, &log);
    Ok(if ok { 0 } else { 1 })
}

fn cmd_restore(args: &[String]) -> Result<i32, String> {
    let a = parse_args(args, &["--dota"])?;
    let dota = PathBuf::from(a.require("--dota")?);
    let log = cli_logger();
    let removed = processor::restore(&dota, processor::LANG_CODE, &log)?;
    Ok(if removed { 0 } else { 3 })
}

#[allow(dead_code)]
fn _unused(_: &Path) {}
