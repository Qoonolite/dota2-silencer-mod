use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

const VPK_SIGNATURE: u32 = 0x55AA_1234;
const VPK_DIR_ARCHIVE_INDEX: u16 = 0x7FFF;

fn read_cstr(data: &[u8], pos: &mut usize) -> Result<String, String> {
    let start = *pos;
    let rel_end = data[start..]
        .iter()
        .position(|&b| b == 0)
        .ok_or_else(|| "VPK v1: незавершённая строка в дереве".to_string())?;
    let end = start + rel_end;
    let s = String::from_utf8_lossy(&data[start..end]).into_owned();
    *pos = end + 1;
    Ok(s)
}

/// Читает VPK v1 и возвращает количество записей в дереве (для отображения состояния мода).
pub fn count_entries(path: &Path) -> Result<usize, String> {
    let data = std::fs::read(path).map_err(|e| format!("Не удалось прочитать {}: {e}", path.display()))?;
    if data.len() < 12 {
        return Err("VPK v1: файл слишком мал".to_string());
    }
    let rd_u32 = |o: usize| u32::from_le_bytes(data[o..o + 4].try_into().unwrap());
    if rd_u32(0) != VPK_SIGNATURE {
        return Err("VPK v1: неверная сигнатура".to_string());
    }
    if rd_u32(4) != 1 {
        return Err("VPK v1: поддерживается только версия 1".to_string());
    }
    let tree_size = rd_u32(8) as usize;
    let tree_end = (12 + tree_size).min(data.len());
    let mut pos = 12usize;
    let mut count = 0usize;
    while pos < tree_end {
        let ext = read_cstr(&data, &mut pos)?;
        if ext.is_empty() {
            break;
        }
        loop {
            let folder = read_cstr(&data, &mut pos)?;
            if folder.is_empty() {
                break;
            }
            loop {
                let name = read_cstr(&data, &mut pos)?;
                if name.is_empty() {
                    break;
                }
                if pos + 18 > tree_end {
                    return Err("VPK v1: неожиданный конец дерева".to_string());
                }
                let preload = u16::from_le_bytes(data[pos + 4..pos + 6].try_into().unwrap()) as usize;
                pos += 18 + preload;
                count += 1;
            }
        }
    }
    Ok(count)
}

struct TreeEntry {
    crc: u32,
    offset: u32,
    length: u32,
}

fn write_cstr(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(s.as_bytes());
    out.push(0);
}

/// Нативная запись VPK v1 (формат, который делает `vpk.exe pak02_dir` из Source 1 SDK):
/// 12-байтовый заголовок, дерево, затем данные внутри этого же файла.
/// Пути сортируются: расширение -> папка -> имя.
pub fn write_vpk_v1(output: &Path, files: &[(String, Vec<u8>)]) -> Result<u64, String> {
    // Группировка: расширение -> папка -> имя -> (индекс файла, crc, длина)
    let mut tree: BTreeMap<String, BTreeMap<String, BTreeMap<String, (usize, u32, u32)>>> = BTreeMap::new();

    for (idx, (path, data)) in files.iter().enumerate() {
        let clean = path.replace('\\', "/");
        let clean = clean.trim_start_matches('/');
        let (folder, file_name) = match clean.rsplit_once('/') {
            Some((f, n)) => (f.to_string(), n.to_string()),
            None => (String::new(), clean.to_string()),
        };
        let (name, ext) = match file_name.rsplit_once('.') {
            Some((n, e)) => (n.to_string(), e.to_string()),
            None => (file_name.clone(), String::new()),
        };
        let crc = crc32fast::hash(data);
        tree.entry(ext)
            .or_default()
            .entry(folder)
            .or_default()
            .insert(name, (idx, crc, data.len() as u32));
    }

    // Первый проход: считаем размер дерева и назначаем смещения данных.
    let mut tree_size: usize = 1; // завершающий пустой ext
    let mut offset: u64 = 0;
    let mut offsets: BTreeMap<(String, String, String), TreeEntry> = BTreeMap::new();
    for (ext, folders) in &tree {
        tree_size += ext.len() + 1;
        for (folder, names) in folders {
            tree_size += folder.len() + 1;
            for (name, (_, crc, len)) in names {
                tree_size += name.len() + 1 + 18;
                offsets.insert(
                    (ext.clone(), folder.clone(), name.clone()),
                    TreeEntry {
                        crc: *crc,
                        offset: offset as u32,
                        length: *len,
                    },
                );
                offset += *len as u64;
            }
            tree_size += 1; // пустое имя = конец папки
        }
        tree_size += 1; // пустая папка = конец расширения
    }

    if tree_size > u32::MAX as usize || offset > u32::MAX as u64 {
        return Err("VPK v1: слишком большой архив".to_string());
    }

    // Сериализация дерева
    let mut tree_bytes: Vec<u8> = Vec::with_capacity(tree_size);
    for (ext, folders) in &tree {
        write_cstr(&mut tree_bytes, ext);
        for (folder, names) in folders {
            write_cstr(&mut tree_bytes, folder);
            for name in names.keys() {
                write_cstr(&mut tree_bytes, name);
                let te = &offsets[&(ext.clone(), folder.clone(), name.clone())];
                tree_bytes.extend_from_slice(&te.crc.to_le_bytes());
                tree_bytes.extend_from_slice(&0u16.to_le_bytes()); // preload
                tree_bytes.extend_from_slice(&VPK_DIR_ARCHIVE_INDEX.to_le_bytes());
                tree_bytes.extend_from_slice(&te.offset.to_le_bytes());
                tree_bytes.extend_from_slice(&te.length.to_le_bytes());
                tree_bytes.extend_from_slice(&0xFFFFu16.to_le_bytes());
            }
            tree_bytes.push(0);
        }
        tree_bytes.push(0);
    }
    tree_bytes.push(0);
    debug_assert_eq!(tree_bytes.len(), tree_size);

    // Запись файла
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Не удалось создать папку {}: {e}", parent.display()))?;
    }
    let file = File::create(output).map_err(|e| format!("Не удалось создать {}: {e}", output.display()))?;
    let mut w = BufWriter::with_capacity(1 << 20, file);
    let io_err = |e: std::io::Error| format!("Ошибка записи {}: {e}", output.display());

    w.write_all(&VPK_SIGNATURE.to_le_bytes()).map_err(io_err)?;
    w.write_all(&1u32.to_le_bytes()).map_err(io_err)?;
    w.write_all(&(tree_size as u32).to_le_bytes()).map_err(io_err)?;
    w.write_all(&tree_bytes).map_err(io_err)?;

    for folders in tree.values() {
        for names in folders.values() {
            for (idx, _, _) in names.values() {
                w.write_all(&files[*idx].1).map_err(io_err)?;
            }
        }
    }
    w.flush().map_err(io_err)?;
    Ok((12 + tree_size) as u64 + offset)
}
