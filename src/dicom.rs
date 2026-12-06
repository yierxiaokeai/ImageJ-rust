//! Reader for native (uncompressed) DICOM image datasets.
//! Values are converted to the image's rescaled physical intensity.

use std::{
    fs::File,
    io::{BufReader, Read, Seek, SeekFrom},
    path::Path,
};

use crate::{
    image_file::{FileResult, OpenedImage},
    lut::Lut,
    model::{Calibration, Frame, Pixels, Stack},
};

const MAX_BYTES: usize = 768 * 1024 * 1024;
const UNDEFINED: u32 = u32::MAX;

#[derive(Clone, Copy)]
struct Syntax {
    explicit: bool,
    little: bool,
}
const EXPLICIT_LE: Syntax = Syntax {
    explicit: true,
    little: true,
};

struct Element {
    group: u16,
    element: u16,
    vr: [u8; 2],
    len: u32,
}

fn u16_at(bytes: [u8; 2], little: bool) -> u16 {
    if little {
        u16::from_le_bytes(bytes)
    } else {
        u16::from_be_bytes(bytes)
    }
}
fn u32_at(bytes: [u8; 4], little: bool) -> u32 {
    if little {
        u32::from_le_bytes(bytes)
    } else {
        u32::from_be_bytes(bytes)
    }
}
fn read_element(input: &mut impl Read, syntax: Syntax) -> FileResult<Element> {
    let mut tag = [0; 4];
    input.read_exact(&mut tag)?;
    let group = u16_at([tag[0], tag[1]], syntax.little);
    let element = u16_at([tag[2], tag[3]], syntax.little);
    let mut vr = [0; 2];
    let len = if syntax.explicit && group != 0xfffe {
        input.read_exact(&mut vr)?;
        if !vr.iter().all(u8::is_ascii_uppercase) {
            return Err("DICOM 元素的值表示无效。".into());
        }
        if [
            b"OB", b"OD", b"OF", b"OL", b"OV", b"OW", b"SQ", b"SV", b"UC", b"UN", b"UR", b"UT",
            b"UV",
        ]
        .contains(&&vr)
        {
            let mut rest = [0; 6];
            input.read_exact(&mut rest)?;
            u32_at(rest[2..6].try_into()?, syntax.little)
        } else {
            let mut rest = [0; 2];
            input.read_exact(&mut rest)?;
            u16_at(rest, syntax.little) as u32
        }
    } else {
        let mut rest = [0; 4];
        input.read_exact(&mut rest)?;
        u32_at(rest, syntax.little)
    };
    Ok(Element {
        group,
        element,
        vr,
        len,
    })
}

fn skip(input: &mut (impl Read + Seek), length: u32, file_len: u64) -> FileResult<()> {
    let at = input.stream_position()?;
    let end = at
        .checked_add(u64::from(length))
        .ok_or("DICOM 数据长度无效。")?;
    if end > file_len {
        return Err("DICOM 文件内容不完整。".into());
    }
    input.seek(SeekFrom::Start(end))?;
    Ok(())
}

fn skip_undefined(
    input: &mut (impl Read + Seek),
    syntax: Syntax,
    file_len: u64,
    depth: usize,
) -> FileResult<()> {
    if depth > 64 {
        return Err("DICOM 序列嵌套过深。".into());
    }
    loop {
        let element = read_element(input, syntax)?;
        if element.group == 0xfffe && matches!(element.element, 0xe00d | 0xe0dd) {
            if element.len != 0 {
                return Err("DICOM 序列结束标记长度无效。".into());
            }
            return Ok(());
        }
        if element.len == UNDEFINED {
            skip_undefined(input, syntax, file_len, depth + 1)?;
        } else {
            skip(input, element.len, file_len)?;
        }
    }
}

fn take(input: &mut impl Read, len: u32) -> FileResult<Vec<u8>> {
    if len > 65536 {
        return Err("DICOM 图像属性过长。".into());
    }
    let mut value = vec![0; len as usize];
    input.read_exact(&mut value)?;
    Ok(value)
}
fn text(value: &[u8]) -> FileResult<&str> {
    Ok(std::str::from_utf8(value)?.trim_matches(|c: char| c == '\0' || c.is_ascii_whitespace()))
}
fn decimal(value: &[u8]) -> FileResult<f64> {
    let s = text(value)?.split('\\').next().unwrap_or("");
    let v: f64 = s.parse()?;
    if !v.is_finite() {
        return Err("DICOM 数值属性必须为有限数。".into());
    }
    Ok(v)
}
fn short(value: &[u8], syntax: Syntax) -> FileResult<u16> {
    if value.len() != 2 {
        return Err("DICOM 整数属性长度无效。".into());
    }
    Ok(u16_at(value.try_into()?, syntax.little))
}

pub(crate) fn is_dicom(path: &Path) -> FileResult<bool> {
    let mut file = File::open(path)?;
    let mut first = [0; 132];
    let n = file.read(&mut first)?;
    let extension = path
        .extension()
        .is_some_and(|v| v.eq_ignore_ascii_case("dcm") || v.eq_ignore_ascii_case("dicom"));
    Ok((n >= 132 && &first[128..132] == b"DICM")
        || (n >= 8 && matches!((first[0], first[1], first[3]), (2, 0, 0) | (8, 0, 0)))
        || (extension
            && n >= 8
            && matches!((first[0], first[1], first[3]), (0x10, 0, 0) | (0x28, 0, 0))))
}

pub(crate) fn read(path: &Path) -> FileResult<OpenedImage> {
    let file = File::open(path)?;
    let file_len = file.metadata()?.len();
    let mut input = BufReader::new(file);
    let mut prefix = [0; 132];
    let n = input.read(&mut prefix)?;
    let has_preamble = n >= 132 && &prefix[128..] == b"DICM";
    input.seek(SeekFrom::Start(if has_preamble { 132 } else { 0 }))?;
    let has_meta = if has_preamble {
        true
    } else {
        n >= 2 && prefix[0..2] == [2, 0]
    };
    let mut syntax = if has_meta {
        EXPLICIT_LE
    } else {
        Syntax {
            explicit: n >= 6 && prefix[4..6].iter().all(u8::is_ascii_uppercase),
            little: true,
        }
    };
    let mut meta = has_meta;
    let mut transfer = String::new();
    let (mut width, mut height, mut pages) = (0usize, 0usize, 1usize);
    let (mut samples, mut bits, mut stored, mut high, mut signed, mut planar) =
        (1u16, 0u16, None, None, 0u16, 0u16);
    let (mut photometric, mut slope, mut intercept) = (String::new(), 1.0, 0.0);
    let (mut pixel_width, mut pixel_height, mut pixel_depth) = (1.0f64, 1.0f64, 1.0f64);
    let mut has_spacing = false;
    let (mut center, mut window) = (None, None);
    let (offset, length, float_bits, pixel_vr) = loop {
        if meta {
            let at = input.stream_position()?;
            let mut group = [0; 2];
            input.read_exact(&mut group)?;
            input.seek(SeekFrom::Start(at))?;
            if u16::from_le_bytes(group) != 2 {
                syntax = match transfer.as_str() {
                    "" | "1.2.840.10008.1.2" => Syntax {
                        explicit: false,
                        little: true,
                    },
                    "1.2.840.10008.1.2.1" => EXPLICIT_LE,
                    "1.2.840.10008.1.2.2" => Syntax {
                        explicit: true,
                        little: false,
                    },
                    _ => {
                        return Err(format!("暂不支持压缩或其他 DICOM 传输语法：{transfer}").into());
                    }
                };
                meta = false;
                continue;
            }
        }
        let element = read_element(&mut input, syntax)?;
        let tag = (element.group, element.element);
        if matches!(tag, (0x5200, 0x9229) | (0x5200, 0x9230) | (0x0028, 0x3000)) {
            return Err("DICOM 文件包含逐帧或查找表标定，当前版本无法准确保留。".into());
        }
        if matches!(tag, (0x7fe0, 0x0010) | (0x7fe0, 0x0008) | (0x7fe0, 0x0009)) {
            if element.len == UNDEFINED {
                return Err("暂不支持封装压缩的 DICOM 像素数据。".into());
            }
            break (
                input.stream_position()?,
                element.len,
                if tag.1 == 8 {
                    32
                } else if tag.1 == 9 {
                    64
                } else {
                    0
                },
                element.vr,
            );
        }
        if element.len == UNDEFINED {
            skip_undefined(&mut input, syntax, file_len, 0)?;
            continue;
        }
        if element.vr == *b"SQ" {
            skip(&mut input, element.len, file_len)?;
            continue;
        }
        let known = matches!(
            tag,
            (0x0002, 0x0010)
                | (0x0028, 0x0002)
                | (0x0028, 0x0004)
                | (0x0028, 0x0006)
                | (0x0028, 0x0008)
                | (0x0028, 0x0010)
                | (0x0028, 0x0011)
                | (0x0028, 0x0030)
                | (0x0018, 0x1164)
                | (0x0018, 0x0050)
                | (0x0018, 0x0088)
                | (0x0028, 0x0100)
                | (0x0028, 0x0101)
                | (0x0028, 0x0102)
                | (0x0028, 0x0103)
                | (0x0028, 0x1050)
                | (0x0028, 0x1051)
                | (0x0028, 0x1052)
                | (0x0028, 0x1053)
        );
        if !known {
            skip(&mut input, element.len, file_len)?;
            continue;
        }
        let data = take(&mut input, element.len)?;
        match tag {
            (0x0002, 0x0010) => transfer = text(&data)?.to_string(),
            (0x0028, 0x0002) => samples = short(&data, syntax)?,
            (0x0028, 0x0004) => photometric = text(&data)?.to_string(),
            (0x0028, 0x0006) => planar = short(&data, syntax)?,
            (0x0028, 0x0008) => pages = text(&data)?.parse()?,
            (0x0028, 0x0010) => height = short(&data, syntax)? as usize,
            (0x0028, 0x0011) => width = short(&data, syntax)? as usize,
            (0x0028, 0x0030) | (0x0018, 0x1164) => {
                let values: Vec<_> = text(&data)?.split('\\').collect();
                if values.len() != 2 {
                    return Err("DICOM 像素间距格式无效。".into());
                }
                pixel_height = values[0].parse()?;
                pixel_width = values[1].parse()?;
                has_spacing = true;
            }
            (0x0018, 0x0050) | (0x0018, 0x0088) => pixel_depth = decimal(&data)?.abs(),
            (0x0028, 0x0100) => bits = short(&data, syntax)?,
            (0x0028, 0x0101) => stored = Some(short(&data, syntax)?),
            (0x0028, 0x0102) => high = Some(short(&data, syntax)?),
            (0x0028, 0x0103) => signed = short(&data, syntax)?,
            (0x0028, 0x1050) => center = Some(decimal(&data)?),
            (0x0028, 0x1051) => window = Some(decimal(&data)?),
            (0x0028, 0x1052) => intercept = decimal(&data)?,
            (0x0028, 0x1053) => slope = decimal(&data)?,
            _ => {}
        }
    };
    if width == 0 || height == 0 || pages == 0 {
        return Err("DICOM 图像尺寸或切片数量无效。".into());
    }
    if [pixel_width, pixel_height, pixel_depth]
        .iter()
        .any(|v| !v.is_finite() || *v <= 0.0)
    {
        return Err("DICOM 像素或切片间距无效。".into());
    }
    if !has_spacing && pixel_depth != 1.0 {
        return Err("DICOM 缺少平面像素间距，无法同时表示切片物理间距。".into());
    }
    if slope == 0.0 {
        return Err("DICOM 像素缩放系数不能为零。".into());
    }
    if signed > 1 || !matches!(bits, 8 | 16 | 32 | 64) || (float_bits != 0 && bits != float_bits) {
        return Err("DICOM 像素位深或符号格式暂不支持。".into());
    }
    if float_bits == 0 && bits == 64 {
        return Err("暂不支持 64 位整数 DICOM 像素。".into());
    }
    if bits == 8 && !syntax.little && pixel_vr == *b"OW" {
        return Err("暂不支持 8 位大端字序的 DICOM OW 像素。".into());
    }
    let stored = stored.unwrap_or(bits);
    let high = high.unwrap_or(stored.saturating_sub(1));
    if stored == 0 || stored > bits || high >= bits || high + 1 < stored {
        return Err("DICOM 有效位及最高位配置无效。".into());
    }
    let color = samples == 3
        && photometric == "RGB"
        && bits == 8
        && signed == 0
        && stored == 8
        && high == 7
        && planar <= 1
        && float_bits == 0;
    let gray = samples == 1 && matches!(photometric.as_str(), "MONOCHROME1" | "MONOCHROME2");
    if !color && !gray {
        return Err(format!("暂不支持 DICOM 颜色模式：{photometric}（{samples} 通道）。").into());
    }
    if color && (slope != 1.0 || intercept != 0.0) {
        return Err("暂不支持彩色 DICOM 的灰度标定。".into());
    }
    let count = width
        .checked_mul(height)
        .and_then(|n| n.checked_mul(pages))
        .ok_or("DICOM 图像尺寸过大。")?;
    let frame_samples = width * height;
    let bytes_per = bits as usize / 8;
    let raw_bytes = count
        .checked_mul(samples as usize)
        .and_then(|v| v.checked_mul(bytes_per))
        .ok_or("DICOM 图像尺寸过大。")?;
    let native8 =
        gray && float_bits == 0 && bits == 8 && signed == 0 && slope == 1.0 && intercept == 0.0;
    let native16 =
        gray && float_bits == 0 && bits == 16 && signed == 0 && slope == 1.0 && intercept == 0.0;
    let out_bytes = count
        .checked_mul(if color {
            3
        } else if native8 {
            1
        } else if native16 {
            2
        } else {
            4
        })
        .ok_or("DICOM 图像尺寸过大。")?;
    if raw_bytes > MAX_BYTES || out_bytes > MAX_BYTES {
        return Err("图像解码后超过 768 MiB 的工作区上限。".into());
    }
    if u64::from(length) < raw_bytes as u64
        || offset
            .checked_add(u64::from(length))
            .is_none_or(|end| end > file_len)
    {
        return Err("DICOM 像素数据不完整。".into());
    }
    let mut frames = Vec::with_capacity(pages);
    let shift = high + 1 - stored;
    let mask = if float_bits != 0 {
        0
    } else if stored == 32 {
        u32::MAX
    } else {
        (1u32 << stored) - 1
    };
    for _ in 0..pages {
        let mut raw = vec![0; frame_samples * samples as usize * bytes_per];
        input.read_exact(&mut raw)?;
        let pixels = if color {
            if planar == 0 {
                Pixels::Rgb(raw)
            } else {
                let mut rgb = Vec::with_capacity(frame_samples * 3);
                for i in 0..frame_samples {
                    rgb.extend_from_slice(&[
                        raw[i],
                        raw[i + frame_samples],
                        raw[i + 2 * frame_samples],
                    ]);
                }
                Pixels::Rgb(rgb)
            }
        } else {
            let mut out = if native8 {
                Pixels::Gray8(vec![0; frame_samples])
            } else if native16 {
                Pixels::Gray16(vec![0; frame_samples])
            } else {
                Pixels::Gray32(vec![0.0; frame_samples])
            };
            for (i, bytes) in raw.chunks_exact(bytes_per).enumerate() {
                let value = if float_bits == 32 {
                    f32::from_bits(u32_at(bytes.try_into()?, syntax.little)) as f64
                } else if float_bits == 64 {
                    let b: [u8; 8] = bytes.try_into()?;
                    if syntax.little {
                        f64::from_le_bytes(b)
                    } else {
                        f64::from_be_bytes(b)
                    }
                } else {
                    let bits = match bytes_per {
                        1 => bytes[0] as u32,
                        2 => u16_at(bytes.try_into()?, syntax.little) as u32,
                        4 => u32_at(bytes.try_into()?, syntax.little),
                        _ => unreachable!(),
                    };
                    let v = (bits >> shift) & mask;
                    if signed == 1 && (v & (1u32 << (stored - 1))) != 0 {
                        (i64::from(v) - (1i64 << stored)) as f64
                    } else {
                        v as f64
                    }
                };
                match &mut out {
                    Pixels::Gray8(p) => p[i] = value as u8,
                    Pixels::Gray16(p) => p[i] = value as u16,
                    Pixels::Gray32(p) => {
                        p[i] = if slope == 1.0 && intercept == 0.0 {
                            value as f32
                        } else {
                            (value * slope + intercept) as f32
                        }
                    }
                    _ => unreachable!(),
                }
            }
            out
        };
        frames.push(Frame::new(width, height, pixels)?);
    }
    let calibration = Calibration {
        pixel_width,
        pixel_height,
        pixel_depth,
        unit: if has_spacing { "mm" } else { "px" }.into(),
    };
    let display = match (center, window) {
        (Some(c), Some(w)) if w > 0.0 => Some([c - w / 2.0, c + w / 2.0]),
        _ => None,
    };
    Ok(OpenedImage {
        stack: Stack::new(frames, calibration)?,
        lut: if photometric == "MONOCHROME1" {
            Lut::GrayInverted
        } else {
            Lut::Gray
        },
        display,
        composite: None,
        roi: None,
        overlay: Vec::new(),
        roi_warning: None,
        metadata_unpreserved: true,
        format: "DICOM",
    })
}
