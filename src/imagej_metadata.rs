//! ImageJ TIFF metadata blocks for per-channel display ranges and LUTs.
use crate::{composite::Channel, image_file::FileResult, lut::Lut};

const MAGIC: u32 = 0x494a494a;
const RANGES: u32 = 0x72616e67;
const LUTS: u32 = 0x6c757473;
const ROI: u32 = 0x726f6920;
const OVERLAY: u32 = 0x6f766572;

pub fn encode(
    channels: &[Channel],
    roi: Option<&[u8]>,
    overlay: &[Vec<u8>],
) -> FileResult<Option<(Vec<u32>, Vec<u8>)>> {
    if channels.len() > 256 {
        return Err("复合通道数量无效。".into());
    }
    if channels.iter().any(|c| {
        !c.display[0].is_finite() || !c.display[1].is_finite() || c.display[0] >= c.display[1]
    }) {
        return Err("复合通道显示范围无效。".into());
    }
    if channels.is_empty() && roi.is_none() && overlay.is_empty() {
        return Ok(None);
    }
    let count = u32::try_from(channels.len())?;
    let header = 4
        + if channels.is_empty() { 0 } else { 16 }
        + if roi.is_some() { 8 } else { 0 }
        + if overlay.is_empty() { 0 } else { 8 };
    let mut counts = vec![header];
    if !channels.is_empty() {
        counts.push(count * 16);
        counts.extend(std::iter::repeat_n(768, channels.len()));
    }
    if let Some(roi) = roi {
        counts.push(u32::try_from(roi.len())?);
    }
    if overlay.len() > 10_000 {
        return Err("叠加选区不能超过 10000 个。".into());
    }
    for roi in overlay {
        counts.push(u32::try_from(roi.len())?);
    }
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&MAGIC.to_ne_bytes());
    if !channels.is_empty() {
        for n in [RANGES, 1, LUTS, count] {
            bytes.extend_from_slice(&n.to_ne_bytes());
        }
    }
    if roi.is_some() {
        for n in [ROI, 1] {
            bytes.extend_from_slice(&n.to_ne_bytes());
        }
    }
    if !overlay.is_empty() {
        for n in [OVERLAY, u32::try_from(overlay.len())?] {
            bytes.extend_from_slice(&n.to_ne_bytes());
        }
    }
    for channel in channels {
        for value in channel.display {
            bytes.extend_from_slice(&value.to_ne_bytes());
        }
    }
    for channel in channels {
        for component in 0..3 {
            for index in 0..=255 {
                bytes.push(channel.lut.color(index)[component]);
            }
        }
    }
    if let Some(roi) = roi {
        bytes.extend_from_slice(roi);
    }
    for roi in overlay {
        bytes.extend_from_slice(roi);
    }
    Ok(Some((counts, bytes)))
}

pub fn decode(
    counts: &[u32],
    bytes: &[u8],
    little: bool,
    defaults: &mut [Channel],
) -> FileResult<(bool, Option<Vec<u8>>, Vec<Vec<u8>>)> {
    let read_u32 = |data: &[u8]| {
        if little {
            u32::from_le_bytes(data.try_into().unwrap())
        } else {
            u32::from_be_bytes(data.try_into().unwrap())
        }
    };
    let Some(&header_size) = counts.first() else {
        return Err("ImageJ 元数据长度缺失。".into());
    };
    let header = header_size as usize;
    if !(12..=804).contains(&header)
        || (header - 4) % 8 != 0
        || header > bytes.len()
        || read_u32(&bytes[..4]) != MAGIC
    {
        return Err("ImageJ 元数据头无效。".into());
    }
    let mut count_index = 1usize;
    let mut data_index = header;
    let mut found = false;
    let mut roi = None;
    let mut overlay = Vec::new();
    for entry in bytes[4..header].chunks_exact(8) {
        let kind = read_u32(&entry[..4]);
        let n = read_u32(&entry[4..]) as usize;
        let end = count_index
            .checked_add(n)
            .filter(|&end| end <= counts.len())
            .ok_or("ImageJ 元数据项目数量无效。")?;
        if (kind == RANGES && n != 1)
            || (kind == LUTS && !defaults.is_empty() && n != defaults.len())
            || (kind == ROI && n != 1)
            || (kind == OVERLAY && n > 10_000)
        {
            return Err("ImageJ 通道元数据数量不匹配。".into());
        }
        for (index, &length) in counts[count_index..end].iter().enumerate() {
            let stop = data_index
                .checked_add(length as usize)
                .filter(|&end| end <= bytes.len())
                .ok_or("ImageJ 元数据内容不完整。")?;
            let data = &bytes[data_index..stop];
            if kind == RANGES && !defaults.is_empty() {
                if data.len() != defaults.len() * 16 {
                    return Err("ImageJ 通道显示范围长度无效。".into());
                }
                for (channel, pair) in defaults.iter_mut().zip(data.chunks_exact(16)) {
                    let value = |part: &[u8]| {
                        if little {
                            f64::from_le_bytes(part.try_into().unwrap())
                        } else {
                            f64::from_be_bytes(part.try_into().unwrap())
                        }
                    };
                    let range = [value(&pair[..8]), value(&pair[8..])];
                    if !range[0].is_finite() || !range[1].is_finite() || range[0] > range[1] {
                        return Err("ImageJ 通道显示范围无效。".into());
                    }
                    if range[0] < range[1] {
                        channel.display = range;
                    }
                }
                found = true;
            } else if kind == LUTS && !defaults.is_empty() {
                if data.len() != 768 {
                    return Err("ImageJ 通道查找表长度无效。".into());
                }
                let colors = std::array::from_fn(|i| [data[i], data[256 + i], data[512 + i]]);
                defaults[index].lut = Lut::from_colors(colors);
                found = true;
            } else if kind == ROI {
                if data.len() > 1_048_576 {
                    return Err("TIFF 中的 ROI 超过 1 MiB。".into());
                }
                roi = Some(data.to_vec());
            } else if kind == OVERLAY {
                if data.len() > 1_048_576 {
                    return Err("TIFF 中的叠加选区超过 1 MiB。".into());
                }
                overlay.push(data.to_vec());
            }
            data_index = stop;
        }
        count_index = end;
    }
    if count_index != counts.len() || data_index != bytes.len() {
        return Err("ImageJ 元数据长度不匹配。".into());
    }
    Ok((found, roi, overlay))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_big_endian_ranges_and_luts_and_rejects_truncation() {
        let mut bytes = Vec::new();
        for value in [MAGIC, RANGES, 1, LUTS, 1] {
            bytes.extend_from_slice(&value.to_be_bytes());
        }
        for value in [10.0f64, 100.0] {
            bytes.extend_from_slice(&value.to_be_bytes());
        }
        for component in 0..3 {
            for i in 0..=255u8 {
                bytes.push(if component == 2 { i } else { 0 });
            }
        }
        let counts = [20, 16, 768];
        let default = Channel {
            enabled: true,
            lut: Lut::Gray,
            display: [0.0, 255.0],
        };
        let mut channels = [default];
        assert!(decode(&counts, &bytes, false, &mut channels).unwrap().0);
        assert_eq!(channels[0].display, [10.0, 100.0]);
        assert_eq!(channels[0].lut, Lut::Blue);
        assert!(decode(&counts, &bytes[..bytes.len() - 1], false, &mut [default]).is_err());
        assert!(decode(&[20, 16], &bytes, false, &mut [default]).is_err());
    }
}
