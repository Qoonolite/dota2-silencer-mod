//! Поиск установленной Dota 2 — порт `src/core/path_finder.py`.

use crate::log::Logger;
use crate::vdf;
use std::path::{Path, PathBuf};

pub const DOTA_SUBPATH: &str = "steamapps/common/dota 2 beta";
pub const VALIDATION_FILE: &str = "game/dota/pak01_dir.vpk";

pub const DEFAULT_PATHS: [&str; 6] = [
    r"C:\Program Files (x86)\Steam",
    r"C:\Program Files\Steam",
    r"D:\Steam",
    r"D:\SteamLibrary",
    r"E:\Steam",
    r"E:\SteamLibrary",
];

pub fn validate_user_path(path: &Path) -> bool {
    path.join("game").join("dota").join("pak01_dir.vpk").exists()
}

fn validate_dota(dota_path: &Path) -> bool {
    validate_user_path(dota_path)
}

fn validate_steam(steam_path: &Path) -> Option<PathBuf> {
    let dota_path = steam_path.join("steamapps").join("common").join("dota 2 beta");
    if validate_dota(&dota_path) {
        Some(dota_path)
    } else {
        None
    }
}

pub struct PathFinder<'a> {
    log: &'a Logger,
}

impl<'a> PathFinder<'a> {
    pub fn new(log: &'a Logger) -> Self {
        PathFinder { log }
    }

    pub fn find(&self) -> Option<PathBuf> {
        self.log.info("Поиск Dota 2...");
        if let Some(p) = self.from_registry() {
            return Some(p);
        }
        if let Some(p) = self.from_vdf() {
            return Some(p);
        }
        if let Some(p) = self.from_defaults() {
            return Some(p);
        }
        self.log.info("Dota 2 не найдена автоматически");
        None
    }

    fn from_registry(&self) -> Option<PathBuf> {
        for key_path in [r"SOFTWARE\Valve\Steam", r"SOFTWARE\WOW6432Node\Valve\Steam"] {
            if let Some(install) = registry_install_path(key_path) {
                let steam = PathBuf::from(install);
                if let Some(result) = validate_steam(&steam) {
                    self.log.info(format!("Найдена через реестр: {}", result.display()));
                    return Some(result);
                }
            }
        }
        None
    }

    fn from_vdf(&self) -> Option<PathBuf> {
        let mut steam_paths: Vec<PathBuf> = Vec::new();
        if let Some(reg) = registry_steam_install() {
            steam_paths.push(reg);
        }
        for p in DEFAULT_PATHS {
            steam_paths.push(PathBuf::from(p));
        }
        for steam in steam_paths {
            let vdf_path = steam.join("steamapps").join("libraryfolders.vdf");
            if !vdf_path.exists() {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&vdf_path) else {
                continue;
            };
            let Ok(data) = vdf::parse(&text) else {
                self.log.debug(format!("Ошибка парсинга {}", vdf_path.display()));
                continue;
            };
            let Some(folders) = data.get("libraryfolders") else {
                continue;
            };
            for (_folder_id, folder_data) in folders.entries() {
                if !folder_data.is_obj() {
                    continue;
                }
                let has_dota = folder_data
                    .get("apps")
                    .map(|apps| apps.get("570").is_some())
                    .unwrap_or(false);
                if !has_dota {
                    continue;
                }
                let Some(folder_path) = folder_data.get("path").and_then(|v| v.as_str()) else {
                    continue;
                };
                let dota_path = PathBuf::from(folder_path)
                    .join("steamapps")
                    .join("common")
                    .join("dota 2 beta");
                if validate_dota(&dota_path) {
                    self.log.info(format!("Найдена через VDF: {}", dota_path.display()));
                    return Some(dota_path);
                }
            }
        }
        None
    }

    fn from_defaults(&self) -> Option<PathBuf> {
        for steam in DEFAULT_PATHS {
            if let Some(result) = validate_steam(Path::new(steam)) {
                self.log.info(format!("Найдена в дефолтном пути: {}", result.display()));
                return Some(result);
            }
        }
        None
    }
}

#[cfg(windows)]
fn registry_install_path(key_path: &str) -> Option<String> {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let key = hklm.open_subkey(key_path).ok()?;
    key.get_value::<String, _>("InstallPath").ok()
}

#[cfg(not(windows))]
fn registry_install_path(_key_path: &str) -> Option<String> {
    None
}

fn registry_steam_install() -> Option<PathBuf> {
    for key_path in [r"SOFTWARE\Valve\Steam", r"SOFTWARE\WOW6432Node\Valve\Steam"] {
        if let Some(p) = registry_install_path(key_path) {
            return Some(PathBuf::from(p));
        }
    }
    None
}
