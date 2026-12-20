//! Парсер compiled-ресурсов Source 2 (`.vsndevts_c` и т.п.) с бинарным KV3 (версии 1–5).
//! Формат восстановлен по открытым исходникам ValveResourceFormat (MIT).

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    UInt(u64),
    Float(f64),
    String(String),
    Blob(Vec<u8>),
    Array(Vec<Value>),
    Object(Vec<(String, Value)>),
}

impl Value {
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(a) => Some(a),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&[(String, Value)]> {
        match self {
            Value::Object(o) => Some(o),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
struct Cur<'a> {
    d: &'a [u8],
    p: usize,
}

impl<'a> Cur<'a> {
    fn new(d: &'a [u8]) -> Self {
        Cur { d, p: 0 }
    }
    fn remaining(&self) -> usize {
        self.d.len().saturating_sub(self.p)
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if self.p + n > self.d.len() {
            return Err(format!("KV3: неожиданный конец данных (нужно {n} байт, есть {})", self.remaining()));
        }
        let s = &self.d[self.p..self.p + n];
        self.p += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn i8(&mut self) -> Result<i8, String> {
        Ok(self.u8()? as i8)
    }
    fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn i16(&mut self) -> Result<i16, String> {
        Ok(i16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn i32(&mut self) -> Result<i32, String> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn i64(&mut self) -> Result<i64, String> {
        Ok(i64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn f64(&mut self) -> Result<f64, String> {
        Ok(f64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
}

#[derive(Clone, Copy)]
struct Lanes<'a> {
    b1: Cur<'a>,
    b2: Cur<'a>,
    b4: Cur<'a>,
    b8: Cur<'a>,
}

impl<'a> Lanes<'a> {
    fn empty() -> Self {
        let e: &'a [u8] = &[];
        Lanes {
            b1: Cur::new(e),
            b2: Cur::new(e),
            b4: Cur::new(e),
            b8: Cur::new(e),
        }
    }
}

fn align_up(v: usize, a: usize) -> usize {
    (v + a - 1) & !(a - 1)
}

struct Ctx<'a> {
    version: u8,
    types: Cur<'a>,
    strings: Vec<String>,
    blobs: Vec<Vec<u8>>,
    next_blob: usize,
    obj_lengths: Cur<'a>,
    lanes: [Lanes<'a>; 2],
    main_idx: usize,
    aux_idx: usize,
}

impl<'a> Ctx<'a> {
    fn string(&self, id: i32) -> String {
        if id >= 0 && (id as usize) < self.strings.len() {
            self.strings[id as usize].clone()
        } else {
            String::new()
        }
    }

    fn read_type(&mut self) -> Result<u8, String> {
        let mut databyte = self.types.u8()?;
        if self.version >= 3 {
            if databyte & 0x80 != 0 {
                let _flag = self.types.u8()?;
            }
            if databyte & 0x40 != 0 {
                self.types.u8()?;
            }
            databyte &= 0x3F;
        } else {
            if databyte & 0x80 != 0 {
                self.types.u8()?;
            }
            databyte &= 0x7F;
        }
        Ok(databyte)
    }
}

fn read_strings(buf: &[u8], pos: &mut usize, count: usize) -> Result<Vec<String>, String> {
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        if *pos >= buf.len() {
            return Err("KV3: таблица строк выходит за границы буфера".to_string());
        }
        let rel = buf[*pos..].iter().position(|&b| b == 0);
        let Some(rel) = rel else {
            return Err("KV3: незавершённая строка в таблице строк".to_string());
        };
        let end = *pos + rel;
        out.push(String::from_utf8_lossy(&buf[*pos..end]).into_owned());
        *pos = end + 1;
    }
    Ok(out)
}

fn read_strings_from_cur(c: &mut Cur, count: usize) -> Result<Vec<String>, String> {
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let start = c.p;
        let rel = c.d[start..].iter().position(|&b| b == 0);
        let Some(rel) = rel else {
            return Err("KV3: незавершённая строка в таблице строк".to_string());
        };
        let end = start + rel;
        out.push(String::from_utf8_lossy(&c.d[start..end]).into_owned());
        c.p = end + 1;
    }
    Ok(out)
}

fn decompress(c: &mut Cur, compression: u32, unc_size: usize, comp_size: usize) -> Result<Vec<u8>, String> {
    match compression {
        0 => {
            let raw = c.take(unc_size)?;
            Ok(raw.to_vec())
        }
        1 => {
            let comp = c.take(comp_size)?;
            let mut out = vec![0u8; unc_size];
            let written = lz4_flex::block::decompress_into(comp, &mut out)
                .map_err(|e| format!("KV3: ошибка декомпрессии LZ4: {e}"))?;
            if written != unc_size {
                return Err(format!("KV3: LZ4 распаковал {written} байт вместо {unc_size}"));
            }
            Ok(out)
        }
        2 => {
            let comp = c.take(comp_size)?;
            use std::io::Read;
            let mut decoder = ruzstd::decoding::StreamingDecoder::new(comp)
                .map_err(|e| format!("KV3: ошибка zstd: {e}"))?;
            let mut out = Vec::with_capacity(unc_size);
            decoder
                .read_to_end(&mut out)
                .map_err(|e| format!("KV3: ошибка декомпрессии zstd: {e}"))?;
            if out.len() != unc_size {
                return Err(format!("KV3: zstd распаковал {} байт вместо {unc_size}", out.len()));
            }
            Ok(out)
        }
        other => Err(format!("KV3: метод сжатия {other} не поддерживается")),
    }
}

/// Разбор ресурса Source 2: находит блок DATA и парсит лежащий в нём бинарный KV3.
pub fn parse_resource(data: &[u8]) -> Result<Value, String> {
    if data.len() < 16 {
        return Err("Ресурс: файл слишком мал".to_string());
    }
    let header_version = u16::from_le_bytes(data[4..6].try_into().unwrap());
    if header_version != 12 {
        return Err(format!("Ресурс: неподдерживаемая версия заголовка {header_version}"));
    }
    let block_offset = u32::from_le_bytes(data[8..12].try_into().unwrap()) as usize;
    let block_count = u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize;
    let mut pos = 8 + block_offset;
    for _ in 0..block_count {
        if pos + 12 > data.len() {
            return Err("Ресурс: таблица блоков выходит за границы файла".to_string());
        }
        let btype = &data[pos..pos + 4];
        let p = pos + 4;
        let rel = u32::from_le_bytes(data[p..p + 4].try_into().unwrap()) as usize;
        let size = u32::from_le_bytes(data[p + 4..p + 8].try_into().unwrap()) as usize;
        let off = p + rel;
        if btype == b"DATA" {
            if off + size > data.len() {
                return Err("Ресурс: блок DATA выходит за границы файла".to_string());
            }
            return parse_binary(&data[off..off + size]);
        }
        pos += 12;
    }
    Err("Ресурс: блок DATA не найден".to_string())
}

/// Разбор бинарного KV3 (начиная с magic `KV3\x05` и т.д.).
pub fn parse_binary(data: &[u8]) -> Result<Value, String> {
    let mut c = Cur::new(data);
    let magic = c.u32()?;
    if magic & 0xFFFF_FF00 != 0x4B56_3300 {
        return Err(format!("KV3: неверная сигнатура {magic:#x}"));
    }
    let version = (magic & 0xFF) as u8;
    if !(1..=5).contains(&version) {
        return Err(format!("KV3: неподдерживаемая версия {version}"));
    }
    let _format_guid = c.take(16)?;
    let compression = c.u32()?;

    let (count_bytes1, count_bytes4, count_bytes8, count_types, size_unc_total, size_comp_total, count_blocks);
    if version == 1 {
        count_bytes1 = c.i32()? as usize;
        count_bytes4 = c.i32()? as usize;
        count_bytes8 = c.i32()? as usize;
        count_types = 0;
        size_unc_total = c.i32()?;
        size_comp_total = c.remaining() as i32;
        count_blocks = 0;
    } else {
        let dict_id = c.u16()?;
        if dict_id != 0 {
            return Err(format!("KV3: ненулевой compression dictionary id {dict_id}"));
        }
        let _frame_size = c.u16()?;
        count_bytes1 = c.i32()? as usize;
        count_bytes4 = c.i32()? as usize;
        count_bytes8 = c.i32()? as usize;
        count_types = c.i32()?;
        let _count_objects = c.u16()?;
        let _count_arrays = c.u16()?;
        size_unc_total = c.i32()?;
        size_comp_total = c.i32()?;
        count_blocks = c.i32()? as usize;
        let _size_binary_blobs = c.i32()? as usize;
    }
    let count_bytes2 = if version >= 4 {
        let v = c.i32()? as usize;
        let _size_block_compressed_sizes = c.i32()?;
        v
    } else {
        0
    };
    let (size_unc_b1, size_comp_b1, size_unc_b2, size_comp_b2, cb1_b2, cb2_b2, cb4_b2, cb8_b2, count_objects_b2) =
        if version >= 5 {
            let u1 = c.i32()? as usize;
            let c1 = c.i32()? as usize;
            let u2 = c.i32()? as usize;
            let c2 = c.i32()? as usize;
            let b1 = c.i32()? as usize;
            let b2 = c.i32()? as usize;
            let b4 = c.i32()? as usize;
            let b8 = c.i32()? as usize;
            let _count_nodes = c.i32()?;
            let obj2 = c.i32()? as usize;
            let _count_arrays = c.i32()?;
            let _count_array_elements = c.i32()?;
            (u1, c1, u2, c2, b1, b2, b4, b8, obj2)
        } else {
            (
                size_unc_total.max(0) as usize,
                size_comp_total.max(0) as usize,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            )
        };

    let buf1 = decompress(&mut c, compression, size_unc_b1, size_comp_b1)?;
    let buf2 = if version >= 5 {
        decompress(&mut c, compression, size_unc_b2, size_comp_b2)?
    } else {
        Vec::new()
    };

    let mut lanes: [Lanes; 2] = [Lanes::empty(), Lanes::empty()];
    let strings: Vec<String>;
    let types_slice: &[u8];
    let blob_sizes_slice: Option<&[u8]>;
    let obj_lengths: Cur;
    let main_idx: usize;
    let aux_idx: usize;

    if version >= 5 {
        // --- buffer 1: lanes + строки внутри bytes1 ---
        let mut off = 0usize;
        let mut l1 = Lanes::empty();
        l1.b1 = Cur::new(&buf1[0..count_bytes1]);
        off += count_bytes1;
        if count_bytes2 > 0 {
            off = align_up(off, 2);
            l1.b2 = Cur::new(&buf1[off..off + count_bytes2 * 2]);
            off += count_bytes2 * 2;
        }
        if count_bytes4 > 0 {
            off = align_up(off, 4);
            l1.b4 = Cur::new(&buf1[off..off + count_bytes4 * 4]);
            off += count_bytes4 * 4;
        }
        if count_bytes8 > 0 {
            off = align_up(off, 8);
            l1.b8 = Cur::new(&buf1[off..off + count_bytes8 * 8]);
            off += count_bytes8 * 8;
        }
        if off > buf1.len() {
            return Err("KV3: lanes буфера 1 выходят за границы".to_string());
        }
        let count_strings = l1.b4.i32()? as usize;
        strings = read_strings_from_cur(&mut l1.b1, count_strings)?;

        // --- buffer 2: object lengths + lanes + types ---
        let mut l2 = Lanes::empty();
        if count_objects_b2 * 4 > buf2.len() {
            return Err("KV3: объектные длины буфера 2 выходят за границы".to_string());
        }
        obj_lengths = Cur::new(&buf2[0..count_objects_b2 * 4]);
        let mut off2 = count_objects_b2 * 4;
        if cb1_b2 > 0 {
            if off2 + cb1_b2 > buf2.len() {
                return Err("KV3: lanes буфера 2 выходят за границы".to_string());
            }
            l2.b1 = Cur::new(&buf2[off2..off2 + cb1_b2]);
            off2 += cb1_b2;
        }
        if cb2_b2 > 0 {
            off2 = align_up(off2, 2);
            if off2 + cb2_b2 * 2 > buf2.len() {
                return Err("KV3: lanes2 буфера 2 выходят за границы".to_string());
            }
            l2.b2 = Cur::new(&buf2[off2..off2 + cb2_b2 * 2]);
            off2 += cb2_b2 * 2;
        }
        if cb4_b2 > 0 {
            off2 = align_up(off2, 4);
            if off2 + cb4_b2 * 4 > buf2.len() {
                return Err("KV3: lanes4 буфера 2 выходят за границы".to_string());
            }
            l2.b4 = Cur::new(&buf2[off2..off2 + cb4_b2 * 4]);
            off2 += cb4_b2 * 4;
        }
        if cb8_b2 > 0 {
            off2 = align_up(off2, 8);
            if off2 + cb8_b2 * 8 > buf2.len() {
                return Err("KV3: lanes8 буфера 2 выходят за границы".to_string());
            }
            l2.b8 = Cur::new(&buf2[off2..off2 + cb8_b2 * 8]);
            off2 += cb8_b2 * 8;
        }
        let types_len = count_types.max(0) as usize;
        if off2 + types_len > buf2.len() {
            return Err("KV3: поток типов буфера 2 выходит за границы".to_string());
        }
        types_slice = &buf2[off2..off2 + types_len];
        off2 += types_len;
        if count_blocks == 0 {
            if off2 + 4 > buf2.len() {
                return Err("KV3: нет завершающего маркера буфера 2".to_string());
            }
            let trailer = u32::from_le_bytes(buf2[off2..off2 + 4].try_into().unwrap());
            if trailer != 0xFFEE_DD00 {
                return Err(format!("KV3: неверный завершающий маркер {trailer:#x}"));
            }
            blob_sizes_slice = None;
        } else {
            blob_sizes_slice = Some(&buf2[off2..]);
        }
        lanes[0] = l1;
        lanes[1] = l2;
        main_idx = 1;
        aux_idx = 0;
    } else {
        // --- версии < 5: всё в buffer 1 ---
        let mut off = 0usize;
        let mut l1 = Lanes::empty();
        if count_bytes1 > 0 {
            if count_bytes1 > buf1.len() {
                return Err("KV3: lanes буфера выходят за границы".to_string());
            }
            l1.b1 = Cur::new(&buf1[0..count_bytes1]);
            off += count_bytes1;
        }
        if count_bytes2 > 0 {
            off = align_up(off, 2);
            if off + count_bytes2 * 2 > buf1.len() {
                return Err("KV3: lanes2 выходят за границы".to_string());
            }
            l1.b2 = Cur::new(&buf1[off..off + count_bytes2 * 2]);
            off += count_bytes2 * 2;
        }
        if count_bytes4 > 0 {
            off = align_up(off, 4);
            if off + count_bytes4 * 4 > buf1.len() {
                return Err("KV3: lanes4 выходят за границы".to_string());
            }
            l1.b4 = Cur::new(&buf1[off..off + count_bytes4 * 4]);
            off += count_bytes4 * 4;
        }
        if count_bytes8 > 0 {
            off = align_up(off, 8);
            if off + count_bytes8 * 8 > buf1.len() {
                return Err("KV3: lanes8 выходят за границы".to_string());
            }
            l1.b8 = Cur::new(&buf1[off..off + count_bytes8 * 8]);
            off += count_bytes8 * 8;
        } else if version < 5 {
            off = align_up(off, 8);
        }
        let count_strings = l1.b4.i32()? as usize;
        let strings_start = off;
        let mut spos = off;
        strings = read_strings(&buf1, &mut spos, count_strings)?;
        off = spos;
        let types_len: usize = if version == 1 {
            (size_unc_total - off as i32 - 4).max(0) as usize
        } else {
            (count_types - off as i32 + strings_start as i32).max(0) as usize
        };
        if off + types_len > buf1.len() {
            return Err("KV3: поток типов выходит за границы".to_string());
        }
        types_slice = &buf1[off..off + types_len];
        off += types_len;
        if count_blocks == 0 {
            if off + 4 > buf1.len() {
                return Err("KV3: нет завершающего маркера".to_string());
            }
            let trailer = u32::from_le_bytes(buf1[off..off + 4].try_into().unwrap());
            if trailer != 0xFFEE_DD00 {
                return Err(format!("KV3: неверный завершающий маркер {trailer:#x}"));
            }
            blob_sizes_slice = None;
        } else {
            blob_sizes_slice = Some(&buf1[off..]);
        }
        obj_lengths = Cur::new(&[]);
        lanes[0] = l1;
        main_idx = 0;
        aux_idx = 0;
    }

    // --- бинарные блобы ---
    let mut blobs: Vec<Vec<u8>> = Vec::new();
    if count_blocks > 0 {
        let sizes = blob_sizes_slice.ok_or("KV3: нет таблицы размеров блобов")?;
        if sizes.len() < count_blocks * 4 + 4 {
            return Err("KV3: таблица размеров блобов слишком мала".to_string());
        }
        let mut lengths = Vec::with_capacity(count_blocks);
        for i in 0..count_blocks {
            lengths.push(i32::from_le_bytes(sizes[i * 4..i * 4 + 4].try_into().unwrap()));
        }
        let trailer = u32::from_le_bytes(sizes[count_blocks * 4..count_blocks * 4 + 4].try_into().unwrap());
        if trailer != 0xFFEE_DD00 {
            return Err("KV3: неверный маркер таблицы блобов".to_string());
        }
        if compression != 0 {
            return Err("KV3: сжатые бинарные блобы не поддерживаются".to_string());
        }
        let mut total = 0usize;
        for len in &lengths {
            if *len < 0 {
                return Err("KV3: отрицательная длина блоба".to_string());
            }
            let data = c.take(*len as usize)?.to_vec();
            total += *len as usize;
            blobs.push(data);
        }
        let _ = total;
        let end_trailer = c.u32()?;
        if end_trailer != 0xFFEE_DD00 {
            return Err("KV3: неверный завершающий маркер блобов".to_string());
        }
    }

    let mut ctx = Ctx {
        version,
        types: Cur::new(types_slice),
        strings,
        blobs,
        next_blob: 0,
        obj_lengths,
        lanes,
        main_idx,
        aux_idx,
    };

    let root_type = ctx.read_type()?;
    read_value(&mut ctx, root_type, main_idx)
}

fn select_lanes(ctx: &Ctx, aux: bool) -> usize {
    if aux {
        ctx.aux_idx
    } else {
        ctx.main_idx
    }
}

fn read_value(ctx: &mut Ctx, datatype: u8, lane_idx: usize) -> Result<Value, String> {
    use Value::*;
    let main = ctx.main_idx;
    match datatype {
        1 => Ok(Null),
        2 => Ok(Bool(ctx.lanes[lane_idx].b1.u8()? != 0)),
        3 => Ok(Int(ctx.lanes[lane_idx].b8.i64()?)),
        4 => Ok(UInt(ctx.lanes[lane_idx].b8.u64()?)),
        5 => Ok(Float(ctx.lanes[lane_idx].b8.f64()?)),
        6 => {
            let id = ctx.lanes[main].b4.i32()?;
            Ok(String(ctx.string(id)))
        }
        7 => {
            if ctx.version < 2 {
                let len = ctx.lanes[main].b4.i32()?;
                if len <= 0 {
                    return Ok(Blob(Vec::new()));
                }
                Ok(Blob(ctx.lanes[main].b1.take(len as usize)?.to_vec()))
            } else {
                if ctx.next_blob >= ctx.blobs.len() {
                    return Err("KV3: запрошен несуществующий бинарный блоб".to_string());
                }
                let b = ctx.blobs[ctx.next_blob].clone();
                ctx.next_blob += 1;
                Ok(Blob(b))
            }
        }
        8 => {
            let len = ctx.lanes[main].b4.i32()?;
            if len < 0 {
                return Err("KV3: отрицательная длина массива".to_string());
            }
            let mut arr = Vec::with_capacity(len as usize);
            for _ in 0..len {
                let dt = ctx.read_type()?;
                let v = read_value(ctx, dt, main)?;
                arr.push(v);
            }
            Ok(Array(arr))
        }
        9 => {
            let len = if ctx.version >= 5 {
                ctx.obj_lengths.i32()?
            } else {
                ctx.lanes[main].b4.i32()?
            };
            if len < 0 {
                return Err("KV3: отрицательная длина объекта".to_string());
            }
            let mut obj: Vec<(std::string::String, Value)> = Vec::with_capacity(len as usize);
            for _ in 0..len {
                let dt = ctx.read_type()?;
                let name_id = ctx.lanes[main].b4.i32()?;
                let name = ctx.string(name_id);
                let val = read_value(ctx, dt, main)?;
                if let Some(existing) = obj.iter_mut().find(|(k, _)| *k == name) {
                    existing.1 = val;
                } else {
                    obj.push((name, val));
                }
            }
            Ok(Object(obj))
        }
        10 | 24 | 25 => {
            let len: usize = match datatype {
                10 => {
                    let l = ctx.lanes[main].b4.i32()?;
                    if l < 0 {
                        return Err("KV3: отрицательная длина типизированного массива".to_string());
                    }
                    l as usize
                }
                _ => ctx.lanes[main].b1.u8()? as usize,
            };
            if len == 0 && ctx.version >= 2 {
                return Err("KV3: пустой типизированный массив".to_string());
            }
            let sub_type = ctx.read_type()?;
            let aux = datatype == 25;
            let elem_lane = select_lanes(ctx, aux);
            if let Some(packed) = read_packed_array(ctx, sub_type, len, elem_lane)? {
                return Ok(Array(packed));
            }
            let mut arr = Vec::with_capacity(len);
            for _ in 0..len {
                arr.push(read_value(ctx, sub_type, elem_lane)?);
            }
            Ok(Array(arr))
        }
        11 => Ok(Int(ctx.lanes[lane_idx].b4.i32()? as i64)),
        12 => Ok(UInt(ctx.lanes[lane_idx].b4.u32()? as u64)),
        13 => Ok(Bool(true)),
        14 => Ok(Bool(false)),
        15 => Ok(Int(0)),
        16 => Ok(Int(1)),
        17 => Ok(Float(0.0)),
        18 => Ok(Float(1.0)),
        19 => Ok(Float(ctx.lanes[lane_idx].b4.f32()? as f64)),
        20 => Ok(Int(ctx.lanes[lane_idx].b2.i16()? as i64)),
        21 => Ok(UInt(ctx.lanes[lane_idx].b2.u16()? as u64)),
        22 => Ok(Int(ctx.lanes[lane_idx].b1.i8()? as i64)),
        23 => Ok(UInt(ctx.lanes[lane_idx].b1.u8()? as u64)),
        26 => Ok(UInt(0)),
        27 => Ok(UInt(1)),
        other => Err(format!("KV3: неизвестный тип узла {other}")),
    }
}

/// Типизированные массивы примитивов читаются из lane пачкой. Возвращает None для не-примитивов.
fn read_packed_array(ctx: &mut Ctx, sub_type: u8, len: usize, lane_idx: usize) -> Result<Option<Vec<Value>>, String> {
    let lane = &mut ctx.lanes[lane_idx];
    let mut v = Vec::with_capacity(len);
    match sub_type {
        2 => {
            for _ in 0..len {
                v.push(Value::Bool(lane.b1.u8()? != 0));
            }
        }
        22 => {
            for _ in 0..len {
                v.push(Value::Int(lane.b1.i8()? as i64));
            }
        }
        23 => {
            for _ in 0..len {
                v.push(Value::UInt(lane.b1.u8()? as u64));
            }
        }
        20 => {
            for _ in 0..len {
                v.push(Value::Int(lane.b2.i16()? as i64));
            }
        }
        21 => {
            for _ in 0..len {
                v.push(Value::UInt(lane.b2.u16()? as u64));
            }
        }
        11 => {
            for _ in 0..len {
                v.push(Value::Int(lane.b4.i32()? as i64));
            }
        }
        12 => {
            for _ in 0..len {
                v.push(Value::UInt(lane.b4.u32()? as u64));
            }
        }
        19 => {
            for _ in 0..len {
                v.push(Value::Float(lane.b4.f32()? as f64));
            }
        }
        3 => {
            for _ in 0..len {
                v.push(Value::Int(lane.b8.i64()?));
            }
        }
        4 => {
            for _ in 0..len {
                v.push(Value::UInt(lane.b8.u64()?));
            }
        }
        5 => {
            for _ in 0..len {
                v.push(Value::Float(lane.b8.f64()?));
            }
        }
        _ => return Ok(None),
    }
    Ok(Some(v))
}
