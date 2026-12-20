//! Сборка pak02_dir.vpk — порт `src/core/processor.py`.

use crate::categories::{category_by_id, categories as all_categories};
use crate::log::Logger;
use crate::resolver::CategoryResolver;
use crate::vpk::v1::write_vpk_v1;
use crate::vpk::v2::VpkReader;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const SILENCE_STUB: &[u8] = include_bytes!("../assets/silence_stub.vsnd_c");
pub const TRANSPARENT_STUB: &[u8] = include_bytes!("../assets/transparent_stub.vtex_c");

pub const LANG_CODE: &str = "russian";

pub fn stub_bytes(stub_name: &str) -> Option<&'static [u8]> {
    match stub_name {
        "sound" => Some(SILENCE_STUB),
        "texture" => Some(TRANSPARENT_STUB),
        _ => None,
    }
}

/// `game/dota_<lang>/pak02_dir.vpk`
pub fn output_path(dota_path: &Path, lang_code: &str) -> PathBuf {
    dota_path.join("game").join(format!("dota_{lang_code}")).join("pak02_dir.vpk")
}

/// Состояние мода в папке игры: `None` — архива мода нет; `Some(n)` — архив есть,
/// `n` записей в нём (0, если дерево не удалось разобрать).
pub fn mod_state(dota_path: &Path) -> Option<usize> {
    let output_vpk = output_path(dota_path, LANG_CODE);
    if !output_vpk.exists() {
        return None;
    }
    Some(crate::vpk::v1::count_entries(&output_vpk).unwrap_or(0))
}

pub fn restore(dota_path: &Path, lang_code: &str, log: &Logger) -> Result<bool, String> {
    let output_vpk = output_path(dota_path, lang_code);
    if !output_vpk.exists() {
        log.info(format!("Архив мода не найден: {}", output_vpk.display()));
        return Ok(false);
    }
    std::fs::remove_file(&output_vpk)
        .map_err(|e| format!("Не удалось удалить архив {}: {e}", output_vpk.display()))?;
    log.success(format!("Архив мода удалён: {}", output_vpk.display()));
    Ok(true)
}

/// Основная сборка по уже известному пути к `pak01_dir.vpk` и пути результата.
pub fn build_pack(
    vpk_path: &Path,
    output_vpk: &Path,
    selected_ids: &[String],
    hero_full: bool,
    on_progress: &mut dyn FnMut(usize, usize),
    log: &Logger,
) -> bool {
    match build_pack_inner(vpk_path, output_vpk, selected_ids, hero_full, on_progress, log) {
        Ok(ok) => ok,
        Err(err) => {
            log.error(format!("Критическая ошибка: {err}"));
            false
        }
    }
}

fn build_pack_inner(
    vpk_path: &Path,
    output_vpk: &Path,
    selected_ids: &[String],
    hero_full: bool,
    on_progress: &mut dyn FnMut(usize, usize),
    log: &Logger,
) -> Result<bool, String> {
    log.info("Начало поиска файлов в архиве...");
    if !vpk_path.exists() {
        log.error(format!("VPK не найден: {}", vpk_path.display()));
        return Ok(false);
    }
    if selected_ids.is_empty() {
        log.warning("Не выбрано ни одной категории.");
        return Ok(false);
    }

    let reader = VpkReader::open(vpk_path)?;
    let resolver = CategoryResolver::new(&reader, log);
    let resolved = resolver.resolve(&all_categories(), selected_ids, hero_full)?;

    let mut files_to_replace: BTreeMap<String, String> = BTreeMap::new();
    for cat_id in selected_ids {
        let category_files = resolved
            .iter()
            .find(|(id, _)| id == cat_id)
            .map(|(_, files)| files)
            .cloned()
            .unwrap_or_default();
        let label = category_by_id(&all_categories(), cat_id).map(|c| c.label).unwrap_or(cat_id.as_str());
        log.info(format!("{label}: {} файлов", category_files.len()));
        for (file_path, stub_name) in category_files {
            files_to_replace.entry(file_path).or_insert(stub_name);
        }
    }

    if files_to_replace.is_empty() {
        log.warning("Файлы для замены не найдены.");
        return Ok(false);
    }

    log.info(format!(
        "Всего уникальных файлов к замене: {}",
        files_to_replace.len()
    ));
    if let Some(parent) = output_vpk.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Не удалось создать папку {}: {e}", parent.display()))?;
        log.info(format!("Используем папку: {}", parent.display()));
    }

    if output_vpk.exists() {
        std::fs::remove_file(output_vpk)
            .map_err(|e| format!("Не удалось удалить старый архив {}: {e}", output_vpk.display()))?;
        let name = output_vpk.file_name().and_then(|s| s.to_str()).unwrap_or("pak02_dir.vpk");
        log.info(format!("Старый архив удалён: {name}"));
    }

    let total = files_to_replace.len();
    let mut pack_files: Vec<(String, Vec<u8>)> = Vec::with_capacity(total);
    for (index, (file_path, stub_name)) in files_to_replace.iter().enumerate() {
        let number = index + 1;
        on_progress(number, total);
        if number % 100 == 0 || number == 1 {
            log.progress(format!("Добавление {number}/{total}: {file_path}"));
        }
        let data = stub_bytes(stub_name)
            .ok_or_else(|| format!("Неизвестный тип заглушки: {stub_name}"))?;
        pack_files.push((file_path.clone(), data.to_vec()));
    }

    write_vpk_v1(output_vpk, &pack_files)?;

    if !output_vpk.exists() {
        log.error(format!(
            "Архив НЕ создан по пути: {}",
            std::path::absolute(output_vpk).unwrap_or_else(|_| output_vpk.to_path_buf()).display()
        ));
        return Ok(false);
    }

    let size_mb = output_vpk.metadata().map(|m| m.len()).unwrap_or(0) as f64 / (1024.0 * 1024.0);
    log.success(format!(
        "Архив создан: {}",
        std::path::absolute(output_vpk).unwrap_or_else(|_| output_vpk.to_path_buf()).display()
    ));
    log.info(format!("Размер архива: {size_mb:.2} МБ"));
    log.info("Перезапустите Dota 2 (русская версия) для применения изменений.");
    Ok(true)
}

/// Аналог `SoundProcessor.process_categories`.
pub fn process_categories(
    dota_path: &Path,
    categories: &[String],
    hero_full: bool,
    output_override: Option<&Path>,
    on_progress: &mut dyn FnMut(usize, usize),
    log: &Logger,
) -> bool {
    log.info(format!("Загружена заглушка 'sound' ({} байт)", SILENCE_STUB.len()));
    log.info(format!("Загружена заглушка 'texture' ({} байт)", TRANSPARENT_STUB.len()));
    let vpk_path = dota_path.join("game").join("dota").join("pak01_dir.vpk");
    let output_vpk = output_override
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| output_path(dota_path, LANG_CODE));
    build_pack(&vpk_path, &output_vpk, categories, hero_full, on_progress, log)
}
