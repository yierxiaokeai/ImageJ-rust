use crate::{
    image_file::{self, FileResult},
    lut::Lut,
};
use std::{io::Write, path::Path};

pub fn decode(data: &[u8]) -> FileResult<Lut> {
    let colors = if data.starts_with(b"ICOL") {
        if data.len() < 32 {
            return Err("NIH LUT 文件头不完整。".into());
        }
        let n = u16::from_be_bytes([data[6], data[7]]) as usize;
        if n == 0 || n > 256 || data.len() < 32 + 3 * n {
            return Err("NIH LUT 颜色数据不完整。".into());
        }
        std::array::from_fn(|i| {
            let position = i as f64 * n as f64 / 256.0;
            let first = position as usize;
            let next = (first + 1).min(n - 1);
            let fraction = position - first as f64;
            std::array::from_fn(|c| {
                ((1.0 - fraction) * f64::from(data[32 + c * n + first])
                    + fraction * f64::from(data[32 + c * n + next])) as u8
            })
        })
    } else if data.len() == 768 || data.len() == 970 {
        std::array::from_fn(|i| [data[i], data[256 + i], data[512 + i]])
    } else {
        let text = std::str::from_utf8(data)?;
        let mut rows = Vec::new();
        for line in text.lines().filter(|line| !line.trim().is_empty()) {
            let parts: Vec<_> = line
                .split(|c: char| c.is_ascii_whitespace() || c == ',')
                .filter(|s| !s.is_empty())
                .collect();
            let numbers: Result<Vec<f32>, _> = parts.iter().map(|s| s.parse()).collect();
            match numbers {
                Ok(values) if values.len() == 3 || values.len() == 4 => {
                    let offset = values.len() - 3;
                    rows.push([
                        values[offset] as i32 as u8,
                        values[offset + 1] as i32 as u8,
                        values[offset + 2] as i32 as u8,
                    ]);
                }
                _ if rows.is_empty() => continue,
                _ => return Err("文本 LUT 应包含 256 行 RGB 数值。".into()),
            }
        }
        if rows.len() < 256 || rows.len() > 257 {
            return Err("文本 LUT 应包含 256 行 RGB 数值。".into());
        }
        std::array::from_fn(|i| rows[i])
    };
    Ok(Lut::from_colors(colors))
}

pub fn load(path: &Path) -> FileResult<Lut> {
    if path.metadata()?.len() > 1_048_576 {
        return Err("LUT 文件超过 1 MiB。".into());
    }
    decode(&std::fs::read(path)?)
}

pub fn save(path: &Path, lut: &Lut) -> FileResult<()> {
    let mut data = [0u8; 768];
    for i in 0..256 {
        let color = lut.color(i as u8);
        for c in 0..3 {
            data[c * 256 + i] = color[c];
        }
    }
    image_file::write_file(path, |file| {
        file.write_all(&data)?;
        Ok(())
    })
}
