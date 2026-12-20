//! Конфиг — порт `src/utils/config.py`.
//! В exe-режиме (как и Python-версия в frozen): `<папка exe>\DotaSoundSilencer\config.json`.

use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

pub struct Config {
    path: PathBuf,
    data: Map<String, Value>,
}

fn config_path() -> PathBuf {
    // Основной вариант — портативно рядом с exe: <папка exe>\DotaSoundSilencer\config.json.
    // Если папка с exe недоступна для записи (например, Program Files), берём %APPDATA%.
    if let Some(base) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
        let cfg_dir = base.join("DotaSoundSilencer");
        if std::fs::create_dir_all(&cfg_dir).is_ok() {
            let probe = cfg_dir.join(".write_test");
            let writable = std::fs::write(&probe, b"").is_ok();
            let _ = std::fs::remove_file(&probe);
            if writable {
                return cfg_dir.join("config.json");
            }
        }
    }
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let cfg_dir = base.join("DotaSoundSilencer");
    let _ = std::fs::create_dir_all(&cfg_dir);
    cfg_dir.join("config.json")
}

impl Config {
    pub fn load() -> Config {
        let path = config_path();
        let data = if path.exists() {
            std::fs::read_to_string(&path)
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                .and_then(|v| match v {
                    Value::Object(m) => Some(m),
                    _ => None,
                })
                .unwrap_or_default()
        } else {
            Map::new()
        };
        let mut cfg = Config { path, data };
        cfg.migrate();
        cfg
    }

    fn migrate(&mut self) {
        let mut changed = false;
        let legacy: [(&str, &[&str]); 2] = [
            (
                "cat_wheel_sounds",
                &[
                    "cat_dota_plus",
                    "cat_international",
                    "cat_community",
                    "cat_team_fans",
                    "cat_seasonal_events",
                ],
            ),
            ("cat_sprays", &["cat_sprays"]),
        ];
        for (legacy_key, new_keys) in legacy {
            if !self.data.contains_key(legacy_key) {
                continue;
            }
            let legacy_val = truthy(self.data.get(legacy_key).unwrap());
            for key in new_keys {
                if !self.data.contains_key(*key) {
                    self.data.insert((*key).to_string(), Value::Bool(legacy_val));
                    changed = true;
                }
            }
        }
        if !self.data.contains_key("hero_full") {
            self.data.insert("hero_full".to_string(), Value::Bool(false));
            changed = true;
        }
        if changed {
            self.save();
        }
    }

    pub fn save(&self) {
        if let Ok(text) = serde_json::to_string_pretty(&Value::Object(self.data.clone())) {
            let _ = std::fs::write(&self.path, text);
        }
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.data.get(key)
    }

    /// Аналог `bool(config.get(key, default))` из Python.
    pub fn get_bool(&self, key: &str, default: bool) -> bool {
        match self.data.get(key) {
            Some(v) => truthy(v),
            None => default,
        }
    }

    /// Значение-флаг, если ключ присутствует в конфиге.
    pub fn get_bool_opt(&self, key: &str) -> Option<bool> {
        self.data.get(key).map(truthy)
    }

    pub fn get_str(&self, key: &str) -> Option<String> {
        match self.data.get(key) {
            Some(Value::String(s)) => Some(s.clone()),
            _ => None,
        }
    }

    pub fn set(&mut self, key: &str, value: Value) {
        self.data.insert(key.to_string(), value);
        self.save();
    }

    pub fn set_bool(&mut self, key: &str, value: bool) {
        self.set(key, Value::Bool(value));
    }

    pub fn set_str(&mut self, key: &str, value: &str) {
        self.set(key, Value::String(value.to_string()));
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0).unwrap_or(true),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}
