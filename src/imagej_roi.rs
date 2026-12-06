//! ImageJ 1.x ROI geometry exchange for the selection types represented by this app.
use crate::{
    image_file::{self, FileResult},
    model::{Bounds, Selection},
    roi_manager::{self, Entry, Style},
};
use std::{
    collections::HashSet,
    fs::File,
    io::{Read, Write},
    path::Path,
};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

fn u16_at(data: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([data[at], data[at + 1]])
}
fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(data[at..at + 4].try_into().unwrap())
}
fn coord(data: &[u8], at: usize) -> i32 {
    let value = u16_at(data, at);
    let signed = value as i16;
    if signed < -5000 {
        i32::from(value)
    } else {
        i32::from(signed)
    }
}
fn put16(data: &mut [u8], at: usize, value: u16) {
    data[at..at + 2].copy_from_slice(&value.to_be_bytes());
}
fn put32(data: &mut [u8], at: usize, value: u32) {
    data[at..at + 4].copy_from_slice(&value.to_be_bytes());
}

pub fn encode(entry: &Entry) -> FileResult<Vec<u8>> {
    entry.style.validate()?;
    if !roi_manager::valid_name(&entry.name) {
        return Err("选区名称无效。".into());
    }
    let position = match entry.slice {
        Some(slice) if slice > 0 && slice <= i32::MAX as usize => slice as u32,
        Some(_) => return Err("选区切片位置超出 ImageJ 范围。".into()),
        None => 0,
    };
    if entry.slice.is_some() && entry.czt.is_some() {
        return Err("选区位置互相冲突。".into());
    }
    if entry
        .czt
        .is_some_and(|v| v == [0, 0, 0] || v.iter().any(|&x| x > i32::MAX as usize))
    {
        return Err("选区 C/Z/T 位置无效。".into());
    }
    let name: Vec<u16> = entry.name.encode_utf16().collect();
    if name.len() > 32767 {
        return Err("选区名称过长。".into());
    }
    let (kind, left, top, right, bottom, line, points) = match &entry.selection {
        Selection::Rectangle(b) | Selection::Ellipse(b) => {
            if b.x.start >= b.x.end || b.y.start >= b.y.end {
                return Err("选区范围为空。".into());
            }
            (
                if matches!(entry.selection, Selection::Rectangle(_)) {
                    1
                } else {
                    2
                },
                b.x.start,
                b.y.start,
                b.x.end,
                b.y.end,
                None,
                None,
            )
        }
        Selection::Polygon { points, bounds } => {
            if points.len() < 3 || points.len() > 65535 {
                return Err("多边形顶点数量须为 3 到 65535。".into());
            }
            (
                0,
                bounds.x.start,
                bounds.y.start,
                bounds.x.end,
                bounds.y.end,
                None,
                Some(points),
            )
        }
        Selection::Line { from, to } => (
            3,
            from[0].min(to[0]),
            from[1].min(to[1]),
            from[0].max(to[0]),
            from[1].max(to[1]),
            Some((*from, *to)),
            None,
        ),
    };
    let [dx, dy] = entry.offset.map(i64::from);
    let actual = [
        left as i64 + dx,
        top as i64 + dy,
        right as i64 + dx,
        bottom as i64 + dy,
    ];
    if actual.into_iter().any(|v| !(-5000..=60000).contains(&v)) {
        return Err("ImageJ ROI 坐标超出当前支持的 -5000 至 60000 像素范围。".into());
    }
    let n = points.map_or(0, Vec::len);
    let header2 = 64 + 4 * n;
    let mut data = vec![0; header2 + 64 + name.len() * 2];
    data[..4].copy_from_slice(b"Iout");
    put16(&mut data, 4, 229);
    data[6] = kind;
    if let Some([r, g, b, a]) = entry.style.stroke {
        put32(&mut data, 40, u32::from_be_bytes([a, r, g, b]));
    }
    if let Some([r, g, b, a]) = entry.style.fill {
        put32(&mut data, 44, u32::from_be_bytes([a, r, g, b]));
    }
    if let Some(width) = entry.style.width {
        put16(&mut data, 34, width as u16);
        put32(&mut data, header2 + 36, width.to_bits());
    }
    if entry.style.scale_width {
        put16(&mut data, 50, 8192);
    }
    put32(&mut data, 56, position);
    for (offset, value) in [
        (8, actual[1]),
        (10, actual[0]),
        (12, actual[3]),
        (14, actual[2]),
    ] {
        put16(&mut data, offset, value as u16);
    }
    if let Some((from, to)) = line {
        for (offset, value) in [
            (18, from[0] as i64 + dx),
            (22, from[1] as i64 + dy),
            (26, to[0] as i64 + dx),
            (30, to[1] as i64 + dy),
        ] {
            put32(&mut data, offset, (value as f32).to_bits());
        }
    }
    if let Some(points) = points {
        put16(&mut data, 16, n as u16);
        for (i, p) in points.iter().enumerate() {
            if p[0] < left || p[0] > right || p[1] < top || p[1] > bottom {
                return Err("多边形顶点超出边界。".into());
            }
            put16(&mut data, 64 + 2 * i, (p[0] - left) as u16);
            put16(&mut data, 64 + 2 * n + 2 * i, (p[1] - top) as u16);
        }
    }
    put32(&mut data, 60, header2 as u32);
    if let Some(czt) = entry.czt {
        for (i, position) in czt.into_iter().enumerate() {
            put32(&mut data, header2 + 4 + i * 4, position as u32);
        }
    }
    put32(&mut data, header2 + 16, (header2 + 64) as u32);
    put32(&mut data, header2 + 20, name.len() as u32);
    for (i, c) in name.into_iter().enumerate() {
        put16(&mut data, header2 + 64 + i * 2, c);
    }
    Ok(data)
}

pub fn decode(data: &[u8], fallback_name: &str) -> FileResult<Entry> {
    if data.len() < 64 || &data[..4] != b"Iout" {
        return Err("ImageJ ROI 文件头无效或不完整。".into());
    }
    if u32_at(data, 36) != 0 || u16_at(data, 48) != 0 || u16_at(data, 54) != 0 {
        return Err("此 ImageJ ROI 使用了暂不支持的复合、特殊或圆角形状。".into());
    }
    let kind = data[6];
    let position_offset;
    let selection = match kind {
        0 | 7 | 8 => {
            if u16_at(data, 50) & 129 != 0 {
                return Err("暂不支持亚像素或样条多边形选区。".into());
            }
            let (top, left) = (coord(data, 8), coord(data, 10));
            position_offset = [left.min(0), top.min(0)];
            let (top, left) = (top - position_offset[1], left - position_offset[0]);
            let n = u16_at(data, 16) as usize;
            if n < 3 || 64 + 4 * n > data.len() {
                return Err("多边形顶点数据不完整。".into());
            }
            let mut points = Vec::with_capacity(n);
            for i in 0..n {
                let (x, y) = (coord(data, 64 + 2 * i), coord(data, 64 + 2 * n + 2 * i));
                if x < 0 || y < 0 {
                    return Err("多边形顶点坐标无效。".into());
                }
                points.push([(left + x) as usize, (top + y) as usize]);
            }
            Selection::polygon(points)?
        }
        1 | 2 => {
            if u16_at(data, 50) & 128 != 0 {
                return Err("暂不支持亚像素矩形或椭圆选区。".into());
            }
            let (top, left, bottom, right) = (
                coord(data, 8),
                coord(data, 10),
                coord(data, 12),
                coord(data, 14),
            );
            if bottom <= top || right <= left {
                return Err("ROI 范围为空。".into());
            }
            position_offset = [left.min(0), top.min(0)];
            let bounds = Bounds {
                x: (left - position_offset[0]) as usize..(right - position_offset[0]) as usize,
                y: (top - position_offset[1]) as usize..(bottom - position_offset[1]) as usize,
            };
            if kind == 1 {
                Selection::Rectangle(bounds)
            } else {
                Selection::Ellipse(bounds)
            }
        }
        3 => {
            let mut p = [0i32; 4];
            for (i, offset) in [18, 22, 26, 30].into_iter().enumerate() {
                let x = f32::from_bits(u32_at(data, offset));
                if !x.is_finite() || !(-5000.0..=60000.0).contains(&x) || x.fract() != 0.0 {
                    return Err("暂不支持超出坐标范围或亚像素的直线选区。".into());
                }
                p[i] = x as i32;
            }
            position_offset = [p[0].min(p[2]).min(0), p[1].min(p[3]).min(0)];
            Selection::Line {
                from: [
                    (p[0] - position_offset[0]) as usize,
                    (p[1] - position_offset[1]) as usize,
                ],
                to: [
                    (p[2] - position_offset[0]) as usize,
                    (p[3] - position_offset[1]) as usize,
                ],
            }
        }
        _ => return Err("暂不支持此 ImageJ ROI 选区类型。".into()),
    };
    let h = u32_at(data, 60) as usize;
    let name = if h == 0 {
        fallback_name.to_owned()
    } else {
        if h.checked_add(24).is_none_or(|end| end > data.len()) {
            return Err("ROI 扩展头不完整。".into());
        }
        let offset = u32_at(data, h + 16) as usize;
        let len = u32_at(data, h + 20) as usize;
        if len == 0 {
            fallback_name.to_owned()
        } else {
            let end = len
                .checked_mul(2)
                .and_then(|n| offset.checked_add(n))
                .filter(|&end| end <= data.len())
                .ok_or("ROI 名称超出文件范围。")?;
            let chars: Vec<u16> = data[offset..end]
                .chunks_exact(2)
                .map(|b| u16::from_be_bytes([b[0], b[1]]))
                .collect();
            String::from_utf16(&chars)?
        }
    };
    if !roi_manager::valid_name(&name) {
        return Err("ROI 名称无效，请先在 ImageJ 中重命名。".into());
    }
    let raw_position = u32_at(data, 56);
    let (channel, z, time) = if h == 0 {
        (0, 0, 0)
    } else {
        (
            u32_at(data, h + 4),
            u32_at(data, h + 8),
            u32_at(data, h + 12),
        )
    };
    if [raw_position, channel, z, time]
        .into_iter()
        .any(|v| v > i32::MAX as u32)
    {
        return Err("ROI 位置超出范围。".into());
    }
    let czt = (channel != 0 || z != 0 || time != 0).then_some([
        channel as usize,
        z as usize,
        time as usize,
    ]);
    let color = u32_at(data, 40);
    let stroke = (color != 0).then(|| {
        let [a, r, g, b] = color.to_be_bytes();
        [r, g, b, a]
    });
    let color = u32_at(data, 44);
    let fill = (color != 0).then(|| {
        let [a, r, g, b] = color.to_be_bytes();
        [r, g, b, a]
    });
    let mut width = f32::from(u16_at(data, 34));
    if h != 0 && h.checked_add(40).is_some_and(|end| end <= data.len()) {
        let precise = f32::from_bits(u32_at(data, h + 36));
        if precise > 0.0 {
            width = precise;
        }
    }
    let style = Style {
        stroke,
        fill,
        width: (width > 0.0).then_some(width),
        scale_width: u16_at(data, 50) & 8192 != 0,
    };
    style.validate()?;
    Ok(Entry {
        name,
        selection,
        offset: position_offset,
        slice: (czt.is_none() && raw_position > 0).then_some(raw_position as usize),
        czt,
        style,
    })
}

pub fn save(path: &Path, entry: &Entry) -> FileResult<()> {
    let data = encode(entry)?;
    image_file::write_file(path, |file| {
        file.write_all(&data)?;
        Ok(())
    })
}

pub fn load(path: &Path) -> FileResult<Entry> {
    if path.metadata()?.len() > 1_048_576 {
        return Err("ROI 文件超过 1 MiB。".into());
    }
    let fallback = path.file_stem().and_then(|s| s.to_str()).unwrap_or("选区");
    decode(&std::fs::read(path)?, fallback)
}

/// Save all entries atomically as the standard ImageJ ROI Manager ZIP format.
pub fn save_set(path: &Path, entries: &[Entry]) -> FileResult<()> {
    if entries.is_empty() {
        return Err("选区列表为空。".into());
    }
    if entries.len() > 10000 {
        return Err("选区数量超过 10000。".into());
    }
    image_file::write_file(path, |file| {
        let mut archive = ZipWriter::new(file);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let mut names = HashSet::new();
        for (i, entry) in entries.iter().enumerate() {
            let bytes = encode(entry)?;
            let clean: String = entry
                .name
                .chars()
                .map(|c| {
                    if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                        '_'
                    } else {
                        c
                    }
                })
                .collect();
            let clean = clean.trim_end_matches(['.', ' ']);
            let base = if clean.is_empty() || clean == "." || clean == ".." {
                "选区"
            } else {
                clean
            };
            let mut name = format!("{base}.roi");
            let mut suffix = i + 1;
            while !names.insert(name.clone()) {
                name = format!("{base}-{suffix}.roi");
                suffix += 1;
            }
            archive.start_file(name, options)?;
            archive.write_all(&bytes)?;
        }
        archive.finish()?;
        Ok(())
    })
}

/// Read a complete set before returning, so unsupported members cannot cause a partial import.
pub fn load_set(path: &Path) -> FileResult<Vec<Entry>> {
    let mut archive = ZipArchive::new(File::open(path)?)?;
    if archive.len() > 10000 {
        return Err("ZIP 条目数量超过 10000。".into());
    }
    let mut entries = Vec::new();
    let mut total = 0u64;
    for i in 0..archive.len() {
        let mut file = archive.by_index(i)?;
        if file.is_dir() || !file.name().to_ascii_lowercase().ends_with(".roi") {
            continue;
        }
        if file.size() > 1_048_576 {
            return Err(format!("ROI 条目 {} 超过 1 MiB。", file.name()).into());
        }
        total += file.size();
        if total > 64 * 1024 * 1024 {
            return Err("ROI 选区集解压后超过 64 MiB。".into());
        }
        let filename = file.name().rsplit('/').next().unwrap_or("选区");
        let fallback = filename[..filename.len() - 4].to_owned();
        let mut bytes = Vec::new();
        (&mut file).take(1_048_577).read_to_end(&mut bytes)?;
        if bytes.len() > 1_048_576 {
            return Err("ROI 条目解压后超过 1 MiB。".into());
        }
        entries
            .push(decode(&bytes, &fallback).map_err(|e| format!("ROI 条目 {}：{e}", file.name()))?);
    }
    if entries.is_empty() {
        return Err("ZIP 文件中没有 ROI 选区。".into());
    }
    Ok(entries)
}
