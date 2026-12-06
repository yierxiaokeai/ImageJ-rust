//! FITS primary-image reader and writer. FITS stores rows from bottom to top.

use std::{
    collections::HashMap,
    fs::File,
    io::{BufReader, BufWriter, Read, Write},
    path::Path,
};

use flate2::{Compression, read::GzDecoder, write::GzEncoder};

use crate::{
    image_file::FileResult,
    model::{Calibration, Frame, Pixels, Stack},
};

const BLOCK: usize = 2880;
const MAX_HEADER: usize = 8 * 1024 * 1024;
const MAX_BYTES: usize = 768 * 1024 * 1024;

fn reader(path: &Path) -> FileResult<Box<dyn Read>> {
    let mut file = File::open(path)?;
    let mut magic = [0; 2];
    let count = file.read(&mut magic)?;
    drop(file);
    let file = BufReader::new(File::open(path)?);
    if count == 2 && magic == [0x1f, 0x8b] {
        Ok(Box::new(GzDecoder::new(file)))
    } else {
        Ok(Box::new(file))
    }
}

pub(crate) fn is_fits(path: &Path) -> FileResult<bool> {
    let mut input = reader(path)?;
    let mut magic = [0; 9];
    let mut n = 0;
    while n < magic.len() {
        match input.read(&mut magic[n..]) {
            Ok(0) => break,
            Ok(count) => n += count,
            Err(error) => return Err(error.into()),
        }
    }
    Ok(n == magic.len() && &magic == b"SIMPLE  =")
}

fn value(card: &str) -> &str {
    let raw = card.get(10..).unwrap_or("").trim();
    if raw.starts_with('\'') {
        // A slash in a quoted FITS string is part of the value.
        let mut quoted = false;
        for (i, c) in raw.char_indices() {
            if c == '\'' {
                quoted = !quoted;
            } else if c == '/' && !quoted {
                return raw[..i].trim();
            }
        }
        raw
    } else {
        raw.split('/').next().unwrap_or("").trim()
    }
}

fn number(fields: &HashMap<String, String>, key: &str, default: f64) -> FileResult<f64> {
    let Some(value) = fields.get(key) else {
        return Ok(default);
    };
    let parsed: f64 = value.replace(['D', 'd'], "E").parse()?;
    if !parsed.is_finite() {
        return Err(format!("FITS 头中的 {key} 必须是有限数值。").into());
    }
    Ok(parsed)
}

fn integer(fields: &HashMap<String, String>, key: &str) -> FileResult<i64> {
    Ok(fields
        .get(key)
        .ok_or_else(|| format!("FITS 头缺少 {key}。"))?
        .parse()?)
}

pub(crate) fn read(path: &Path) -> FileResult<Stack> {
    let mut input = reader(path)?;
    let mut fields = HashMap::new();
    let mut blocks = 0;
    loop {
        let mut block = [0u8; BLOCK];
        input.read_exact(&mut block)?;
        blocks += 1;
        if blocks * BLOCK > MAX_HEADER {
            return Err("FITS 头超过 8 MiB。".into());
        }
        let mut end = false;
        for bytes in block.chunks_exact(80) {
            if !bytes.is_ascii() {
                return Err("FITS 头包含非 ASCII 字符。".into());
            }
            let card = std::str::from_utf8(bytes)?;
            let key = card[..8].trim();
            if key == "END" {
                end = true;
                break;
            }
            if bytes[8] == b'=' {
                fields
                    .entry(key.to_string())
                    .or_insert_with(|| value(card).to_string());
            }
        }
        if end {
            break;
        }
    }
    if fields.get("SIMPLE").map(String::as_str) != Some("T") {
        return Err("FITS 主数据单元标记无效。".into());
    }
    let bitpix = integer(&fields, "BITPIX")?;
    let bytes_per = match bitpix {
        8 => 1,
        16 => 2,
        32 | -32 => 4,
        -64 => 8,
        _ => return Err(format!("暂不支持 FITS BITPIX={bitpix}。").into()),
    };
    let axes = integer(&fields, "NAXIS")?;
    if !(2..=3).contains(&axes) {
        return Err("FITS 图像需要两个空间维度及可选的第三维切片。".into());
    }
    let size = |key: &str| -> FileResult<usize> {
        let n = integer(&fields, key)?;
        usize::try_from(n)
            .ok()
            .filter(|&n| n > 0)
            .ok_or_else(|| format!("FITS 的 {key} 必须为正整数。").into())
    };
    let (width, height) = (size("NAXIS1")?, size("NAXIS2")?);
    let pages = if axes == 3 { size("NAXIS3")? } else { 1 };
    let samples = width
        .checked_mul(height)
        .and_then(|n| n.checked_mul(pages))
        .ok_or("FITS 图像尺寸过大。")?;
    let raw_bytes = samples
        .checked_mul(bytes_per)
        .ok_or("FITS 图像尺寸过大。")?;
    let scale = number(&fields, "BSCALE", 1.0)?;
    let zero = number(&fields, "BZERO", 0.0)?;
    let blank = fields.get("BLANK").map(|s| s.parse::<i64>()).transpose()?;
    if blank.is_some() && bitpix < 0 {
        return Err("FITS 浮点图像不应使用 BLANK。".into());
    }
    let native8 = bitpix == 8 && scale == 1.0 && zero == 0.0 && blank.is_none();
    let native16 = bitpix == 16 && scale == 1.0 && zero == 32768.0 && blank.is_none();
    let output_bytes = samples
        .checked_mul(if native8 {
            1
        } else if native16 {
            2
        } else {
            4
        })
        .ok_or("FITS 图像尺寸过大。")?;
    if raw_bytes > MAX_BYTES || output_bytes > MAX_BYTES {
        return Err("图像解码后超过 768 MiB 的工作区上限。".into());
    }
    let mut unit = fields
        .get("CUNIT1")
        .map(|s| s.trim_matches('\'').trim().replace("''", "'"))
        .unwrap_or_else(|| {
            if ["CDELT1", "CDELT2", "CDELT3"]
                .iter()
                .any(|key| fields.contains_key(*key))
            {
                "unknown".into()
            } else {
                "px".into()
            }
        });
    if unit.is_empty() {
        unit = "unknown".into();
    }
    for key in ["CUNIT2", "CUNIT3"]
        .into_iter()
        .take(if axes == 3 { 2 } else { 1 })
    {
        if let Some(other) = fields.get(key) {
            let other = other.trim_matches('\'').trim().replace("''", "'");
            if !other.is_empty() && other != unit {
                return Err(
                    "FITS 各坐标轴的单位不同，当前工作区无法准确表示；请保留原文件。".into(),
                );
            }
        }
    }
    let pixel_width = number(&fields, "CDELT1", 1.0)?.abs();
    let pixel_height = number(&fields, "CDELT2", 1.0)?.abs();
    let pixel_depth = number(&fields, "CDELT3", 1.0)?.abs();
    if pixel_width == 0.0 || pixel_height == 0.0 || pixel_depth == 0.0 {
        return Err("FITS 像素间距不能为零。".into());
    }
    let calibration = Calibration {
        pixel_width,
        pixel_height,
        pixel_depth,
        unit,
    };
    let frame_len = width * height;
    let mut frames = Vec::with_capacity(pages);
    let mut row = vec![0u8; width * bytes_per];
    for _ in 0..pages {
        let mut pixels = if native8 {
            Pixels::Gray8(vec![0; frame_len])
        } else if native16 {
            Pixels::Gray16(vec![0; frame_len])
        } else {
            Pixels::Gray32(vec![0.0; frame_len])
        };
        for y in (0..height).rev() {
            input.read_exact(&mut row)?;
            for (x, bytes) in row.chunks_exact(bytes_per).enumerate() {
                let index = y * width + x;
                let raw = match bitpix {
                    8 => bytes[0] as f64,
                    16 => i16::from_be_bytes(bytes.try_into()?) as f64,
                    32 => i32::from_be_bytes(bytes.try_into()?) as f64,
                    -32 => f32::from_be_bytes(bytes.try_into()?) as f64,
                    -64 => f64::from_be_bytes(bytes.try_into()?),
                    _ => unreachable!(),
                };
                match &mut pixels {
                    Pixels::Gray8(v) => v[index] = raw as u8,
                    Pixels::Gray16(v) => v[index] = (raw + 32768.0) as u16,
                    Pixels::Gray32(v) => {
                        v[index] = if blank.is_some_and(|b| raw == b as f64) {
                            f32::NAN
                        } else if scale == 1.0 && zero == 0.0 {
                            raw as f32
                        } else {
                            (raw * scale + zero) as f32
                        }
                    }
                    _ => unreachable!(),
                }
            }
        }
        frames.push(Frame::new(width, height, pixels)?);
    }
    Ok(Stack::new(frames, calibration)?)
}

fn card(header: &mut Vec<u8>, key: &str, value: &str) -> FileResult<()> {
    let entry = format!("{key:<8}= {value:>20}");
    if entry.len() > 80 || !entry.is_ascii() {
        return Err(format!("FITS 头字段 {key} 无法表示。").into());
    }
    header.extend_from_slice(entry.as_bytes());
    header.resize(header.len() + 80 - entry.len(), b' ');
    Ok(())
}

pub(crate) fn write(file: &mut File, stack: &Stack, gzip: bool) -> FileResult<()> {
    if gzip {
        let mut output = GzEncoder::new(BufWriter::new(file), Compression::default());
        write_stream(&mut output, stack)?;
        output.finish()?.flush()?;
    } else {
        let mut output = BufWriter::new(file);
        write_stream(&mut output, stack)?;
        output.flush()?;
    }
    Ok(())
}

fn write_stream(output: &mut impl Write, stack: &Stack) -> FileResult<()> {
    let first = stack.frame(0);
    let (width, height) = first.dimensions();
    let (bitpix, bytes_per) = match first.pixels() {
        Pixels::Gray8(_) => (8, 1),
        Pixels::Gray16(_) => (16, 2),
        Pixels::Gray32(_) => (-32, 4),
        _ => return Err("FITS 导出仅支持灰度图像，请先拆分颜色通道。".into()),
    };
    let mut header = Vec::new();
    card(&mut header, "SIMPLE", "T")?;
    card(&mut header, "BITPIX", &bitpix.to_string())?;
    card(
        &mut header,
        "NAXIS",
        if stack.frames().len() > 1 { "3" } else { "2" },
    )?;
    card(&mut header, "NAXIS1", &width.to_string())?;
    card(&mut header, "NAXIS2", &height.to_string())?;
    if stack.frames().len() > 1 {
        card(&mut header, "NAXIS3", &stack.frames().len().to_string())?;
    }
    if bitpix == 16 {
        card(&mut header, "BSCALE", "1")?;
        card(&mut header, "BZERO", "32768")?;
    }
    let cal = &stack.scale;
    card(&mut header, "CDELT1", &cal.pixel_width.to_string())?;
    card(&mut header, "CDELT2", &cal.pixel_height.to_string())?;
    card(&mut header, "CDELT3", &cal.pixel_depth.to_string())?;
    let unit = cal.unit.replace(['µ', 'μ'], "u").replace('\'', "''");
    card(&mut header, "CUNIT1", &format!("'{unit}'"))?;
    header.extend_from_slice(b"END");
    header.resize((header.len() + BLOCK - 1) / BLOCK * BLOCK, b' ');
    output.write_all(&header)?;
    for frame in stack.frames() {
        for y in (0..height).rev() {
            let start = y * width;
            match frame.pixels() {
                Pixels::Gray8(p) => output.write_all(&p[start..start + width])?,
                Pixels::Gray16(p) => {
                    for &value in &p[start..start + width] {
                        output.write_all(&(value ^ 0x8000).to_be_bytes())?;
                    }
                }
                Pixels::Gray32(p) => {
                    for &value in &p[start..start + width] {
                        output.write_all(&value.to_be_bytes())?;
                    }
                }
                _ => unreachable!(),
            }
        }
    }
    let bytes = width
        .checked_mul(height)
        .and_then(|n| n.checked_mul(stack.frames().len()))
        .and_then(|n| n.checked_mul(bytes_per))
        .ok_or("FITS 图像尺寸过大。")?;
    let padding = (BLOCK - bytes % BLOCK) % BLOCK;
    output.write_all(&vec![0; padding])?;
    Ok(())
}
