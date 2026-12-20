//! Логирование: файл `%APPDATA%\DotaSoundSilencer\logs\app.log` + подписчик (GUI/CLI).
//! Порт `src/utils/logger.py` (GUILogger).

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Warning,
    Error,
    Success,
    Progress,
    Debug,
}

impl Level {
    /// Имя уровня для GUI-сигнала (как в Python: "info", "warning", ...).
    pub fn signal_name(&self) -> &'static str {
        match self {
            Level::Info => "info",
            Level::Warning => "warning",
            Level::Error => "error",
            Level::Success => "success",
            Level::Progress => "progress",
            Level::Debug => "debug",
        }
    }

    /// Имя уровня для файла (как в logging Python: INFO/WARNING/ERROR/DEBUG).
    pub fn file_name(&self) -> &'static str {
        match self {
            Level::Info | Level::Success | Level::Progress => "INFO",
            Level::Warning => "WARNING",
            Level::Error => "ERROR",
            Level::Debug => "DEBUG",
        }
    }

    pub fn emoji_prefix(&self) -> &'static str {
        match self {
            Level::Warning => "⚠ ",
            Level::Error => "✗ ",
            Level::Success => "✓ ",
            _ => "",
        }
    }
}

pub type Sink = Box<dyn Fn(Level, &str) + Send + Sync>;

struct Inner {
    file: Option<File>,
    sink: Option<Sink>,
}

pub struct Logger {
    inner: Mutex<Inner>,
}

pub fn log_file_path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()));
    base.join("DotaSoundSilencer").join("logs").join("app.log")
}

impl Logger {
    /// Создаёт логгер с файлом в `%APPDATA%` (как GUILogger).
    pub fn new() -> Logger {
        let path = log_file_path();
        let file = if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
            OpenOptions::new().create(true).append(true).open(&path).ok()
        } else {
            None
        };
        Logger {
            inner: Mutex::new(Inner { file, sink: None }),
        }
    }

    /// Логгер только с подписчиком, без файла (для тестов).
    pub fn without_file() -> Logger {
        Logger {
            inner: Mutex::new(Inner { file: None, sink: None }),
        }
    }

    pub fn set_sink(&self, sink: impl Fn(Level, &str) + Send + Sync + 'static) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.sink = Some(Box::new(sink));
        }
    }

    pub fn log(&self, level: Level, msg: &str) {
        let ts = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        if let Ok(mut inner) = self.inner.lock() {
            if let Some(f) = inner.file.as_mut() {
                let _ = writeln!(f, "{ts} [{}] {msg}", level.file_name());
            }
            if let Some(sink) = inner.sink.as_ref() {
                sink(level, msg);
            }
        }
    }

    pub fn info(&self, msg: impl AsRef<str>) {
        self.log(Level::Info, msg.as_ref());
    }
    pub fn warning(&self, msg: impl AsRef<str>) {
        self.log(Level::Warning, msg.as_ref());
    }
    pub fn error(&self, msg: impl AsRef<str>) {
        self.log(Level::Error, msg.as_ref());
    }
    pub fn success(&self, msg: impl AsRef<str>) {
        self.log(Level::Success, msg.as_ref());
    }
    pub fn progress(&self, msg: impl AsRef<str>) {
        self.log(Level::Progress, msg.as_ref());
    }
    pub fn debug(&self, msg: impl AsRef<str>) {
        self.log(Level::Debug, msg.as_ref());
    }
}

impl Default for Logger {
    fn default() -> Self {
        Self::new()
    }
}
