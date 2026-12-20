use regex::Regex;
use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::os::windows::fs::FileExt;
use std::path::{Path, PathBuf};

const VPK_SIGNATURE: u32 = 0x55AA_1234;
const VPK_DIR_ARCHIVE_INDEX: u16 = 0x7FFF;

#[derive(Debug, Clone)]
pub struct VpkEntry {
    pub path: String,
    pub archive: u32,
    pub offset: u64,
    pub length: u64,
    pub preload: Vec<u8>,
    pub crc: u32,
}

#[derive(Debug)]
pub struct VpkReader {
    dir_path: PathBuf,
    base_name: String,
    entries: Vec<VpkEntry>,
    file_list: Vec<String>,
    index: HashMap<String, usize>,
}

fn read_cstr(data: &[u8], pos: &mut usize) -> Result<String, String> {
    let start = *pos;
    let rel_end = data[start..]
        .iter()
        .position(|&b| b == 0)
        .ok_or_else(|| "VPK: unterminated string in tree".to_string())?;
    let end = start + rel_end;
    let s = String::from_utf8_lossy(&data[start..end]).into_owned();
    *pos = end + 1;
    Ok(s)
}

fn is_valid_listing_path(path: &str) -> bool {
    // Mirrors the Python regex:
    // ([a-zA-Z0-9_\-\.]+(?:/[a-zA-Z0-9_\-\.]+)+\.[a-zA-Z0-9_\-]+)
    let mut segments = path.split('/');
    let first = segments.next().unwrap_or("");
    if first.is_empty() || segments.clone().next().is_none() {
        return false;
    }
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.');
    if !first.chars().all(allowed) {
        return false;
    }
    let mut last = first;
    for seg in segments {
        if seg.is_empty() || !seg.chars().all(allowed) {
            return false;
        }
        last = seg;
    }
    match last.rsplit_once('.') {
        Some((_, ext)) => !ext.is_empty() && ext.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')),
        None => false,
    }
}

impl VpkReader {
    pub fn open(dir_vpk: &Path) -> Result<VpkReader, String> {
        let data = std::fs::read(dir_vpk).map_err(|e| format!("Не удалось прочитать {}: {e}", dir_vpk.display()))?;
        Self::from_bytes(dir_vpk.to_path_buf(), &data)
    }

    pub fn from_bytes(dir_path: PathBuf, data: &[u8]) -> Result<VpkReader, String> {
        if data.len() < 28 {
            return Err("VPK: файл слишком мал".to_string());
        }
        let rd_u32 = |o: usize| u32::from_le_bytes(data[o..o + 4].try_into().unwrap());
        let sig = rd_u32(0);
        let version = rd_u32(4);
        if sig != VPK_SIGNATURE {
            return Err(format!("VPK: неверная сигнатура {sig:#x}"));
        }
        if version != 2 {
            return Err(format!("VPK: поддерживается только версия 2, получена {version}"));
        }
        let tree_size = rd_u32(8) as usize;
        if 28 + tree_size > data.len() {
            return Err("VPK: размер дерева выходит за границы файла".to_string());
        }
        let tree_end = 28 + tree_size;
        let mut pos = 28usize;
        let mut entries: Vec<VpkEntry> = Vec::new();
        let mut file_list: Vec<String> = Vec::new();
        let mut index: HashMap<String, usize> = HashMap::new();

        while pos < tree_end {
            let ext = read_cstr(data, &mut pos)?;
            if ext.is_empty() {
                break;
            }
            loop {
                let folder = read_cstr(data, &mut pos)?;
                if folder.is_empty() {
                    break;
                }
                loop {
                    let name = read_cstr(data, &mut pos)?;
                    if name.is_empty() {
                        break;
                    }
                    if pos + 18 > tree_end {
                        return Err("VPK: неожиданный конец дерева".to_string());
                    }
                    let crc = rd_u32(pos);
                    let preload_len = u16::from_le_bytes(data[pos + 4..pos + 6].try_into().unwrap());
                    let archive_index = u16::from_le_bytes(data[pos + 6..pos + 8].try_into().unwrap());
                    let mut entry_offset = rd_u32(pos + 8) as u64;
                    let mut entry_length = rd_u32(pos + 12) as u64;
                    let terminator = u16::from_le_bytes(data[pos + 16..pos + 18].try_into().unwrap());
                    if terminator != 0xFFFF {
                        return Err("VPK: неожиданный терминатор записи".to_string());
                    }
                    pos += 18;
                    let mut archive = archive_index as u32;
                    if archive_index == VPK_DIR_ARCHIVE_INDEX {
                        if pos + 16 > tree_end {
                            return Err("VPK: неожиданный конец дерева (extended entry)".to_string());
                        }
                        // Extended entry (Source 2 VPK v2)
                        let _dummy = u16::from_le_bytes(data[pos..pos + 2].try_into().unwrap());
                        archive = rd_u32(pos + 2);
                        entry_offset = rd_u32(pos + 6) as u64;
                        entry_length = rd_u32(pos + 10) as u64;
                        let term2 = u16::from_le_bytes(data[pos + 14..pos + 16].try_into().unwrap());
                        if term2 != 0xFFFF {
                            return Err("VPK: неожиданный терминатор extended записи".to_string());
                        }
                        pos += 16;
                    }
                    let preload = if preload_len > 0 {
                        if pos + preload_len as usize > tree_end {
                            return Err("VPK: preload выходит за границы дерева".to_string());
                        }
                        let p = data[pos..pos + preload_len as usize].to_vec();
                        pos += preload_len as usize;
                        p
                    } else {
                        Vec::new()
                    };
                    let full = format!("{folder}/{name}.{ext}");
                    let full = full.trim_start_matches('/').to_string();
                    let idx = entries.len();
                    if is_valid_listing_path(&full) {
                        file_list.push(full.clone());
                        index.insert(full.to_lowercase(), idx);
                    }
                    entries.push(VpkEntry {
                        path: full,
                        archive,
                        offset: entry_offset,
                        length: entry_length,
                        preload,
                        crc,
                    });
                }
            }
        }

        let stem = dir_path.file_stem().and_then(|s| s.to_str()).unwrap_or("pak01_dir");
        let base_name = stem.strip_suffix("_dir").unwrap_or(stem).to_string();

        Ok(VpkReader {
            dir_path: dir_path.to_path_buf(),
            base_name,
            entries,
            file_list,
            index,
        })
    }

    /// Список путей, отфильтрованный так же, как это делал Python-код после `vrf_cli --vpk_list`.
    pub fn files(&self) -> &[String] {
        &self.file_list
    }

    pub fn entry_count_raw(&self) -> usize {
        self.entries.len()
    }

    fn chunk_path(&self, archive: u32) -> PathBuf {
        let dir = self.dir_path.parent().unwrap_or_else(|| Path::new("."));
        dir.join(format!("{}_{:03}.vpk", self.base_name, archive))
    }

    pub fn entry(&self, path: &str) -> Option<&VpkEntry> {
        self.index.get(&path.to_lowercase()).map(|&i| &self.entries[i])
    }

    pub fn read_file(&self, path: &str) -> Result<Vec<u8>, String> {
        let entry = self
            .entry(path)
            .ok_or_else(|| format!("Файл не найден в VPK: {path}"))?;
        let mut out = Vec::with_capacity(entry.preload.len() + entry.length as usize);
        out.extend_from_slice(&entry.preload);
        if entry.length > 0 {
            let chunk_path = self.chunk_path(entry.archive);
            let file = File::open(&chunk_path).map_err(|e| {
                format!(
                    "Не удалось открыть чанк VPK {} (нужен для {}): {e}",
                    chunk_path.display(),
                    entry.path
                )
            })?;
            let mut buf = vec![0u8; entry.length as usize];
            read_exact_at(&file, &mut buf, entry.offset).map_err(|e| {
                format!(
                    "Ошибка чтения {} из {} по смещению {}: {e}",
                    entry.path,
                    chunk_path.display(),
                    entry.offset
                )
            })?;
            out.extend_from_slice(&buf);
        }
        Ok(out)
    }

    /// Полная аналогия `VPKReader.find_files_by_pattern` из Python-версии (fnmatch-семантика).
    pub fn find_files_by_pattern(&self, pattern: &str) -> Vec<String> {
        let mut matches = Vec::new();
        if let Some((prefix_raw, suffix_raw)) = pattern.split_once("**") {
            let prefix = prefix_raw.trim_end_matches('/');
            let suffix = suffix_raw.trim_start_matches('/');
            let re = compile_fnmatch(suffix);
            let prefix_with_slash = format!("{prefix}/");
            for fp in &self.file_list {
                if !prefix.is_empty() && !fp.starts_with(&prefix_with_slash) {
                    continue;
                }
                let remainder = if prefix.is_empty() { fp.as_str() } else { &fp[prefix.len() + 1..] };
                if re.is_match(&remainder.to_lowercase()) {
                    matches.push(fp.clone());
                }
            }
        } else {
            let re = compile_fnmatch(pattern);
            for fp in &self.file_list {
                if re.is_match(&fp.to_lowercase()) {
                    matches.push(fp.clone());
                }
            }
        }
        matches
    }
}

fn read_exact_at(file: &File, mut buf: &mut [u8], mut offset: u64) -> io::Result<()> {
    while !buf.is_empty() {
        let n = file.seek_read(buf, offset)?;
        if n == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "неожиданный конец файла"));
        }
        offset += n as u64;
        buf = &mut buf[n..];
    }
    Ok(())
}

/// Перевод шаблона fnmatch (`*`, `?`, `[...]`) в регулярное выражение.
/// Входные строки перед матчингом приводятся к нижнему регистру (как os.path.normcase в Windows).
pub fn compile_fnmatch(pattern: &str) -> Regex {
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = String::from("(?s)\\A");
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '*' => out.push_str(".*"),
            '?' => out.push('.'),
            '[' => {
                let mut j = i + 1;
                if j < chars.len() && chars[j] == '!' {
                    j += 1;
                }
                if j < chars.len() && chars[j] == ']' {
                    j += 1;
                }
                while j < chars.len() && chars[j] != ']' {
                    j += 1;
                }
                if j >= chars.len() {
                    // незакрытая скобка — литерал
                    out.push_str("\\[");
                } else {
                    let mut class = String::from("[");
                    let mut k = i + 1;
                    if k < j && chars[k] == '!' {
                        class.push('^');
                        k += 1;
                    }
                    for &cc in &chars[k..j] {
                        if cc == '\\' || cc == '[' || cc == ']' || cc == '^' || cc == '&' || cc == '~' {
                            class.push('\\');
                        }
                        class.push(cc);
                    }
                    class.push(']');
                    out.push_str(&class);
                    i = j;
                }
            }
            _ => out.push_str(&regex::escape(&c.to_string())),
        }
        i += 1;
    }
    out.push_str("\\z");
    Regex::new(&out).expect("invalid fnmatch regex")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnmatch_basic() {
        let re = compile_fnmatch("sounds/misc/soundboard/ti*.vsnd_c");
        assert!(re.is_match("sounds/misc/soundboard/ti9_crowd_groan.vsnd_c"));
        assert!(re.is_match("sounds/misc/soundboard/ti/sub/x.vsnd_c")); // '*' матчит '/'
        assert!(!re.is_match("sounds/misc/soundboard/foo.vsnd_c"));
    }

    #[test]
    fn valid_paths() {
        assert!(is_valid_listing_path("scripts/chat_wheel.txt"));
        assert!(!is_valid_listing_path(" /cache.fow"));
        assert!(!is_valid_listing_path("noext"));
    }
}
