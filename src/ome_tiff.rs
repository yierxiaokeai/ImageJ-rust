//! OME-TIFF plane indexing and spatial calibration for one local image series.
use crate::{
    image_file::FileResult,
    model::{Calibration, StackAxes},
};
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use std::collections::{HashMap, HashSet};

#[derive(Debug)]
struct TiffData {
    ifd: usize,
    first: [usize; 3], // C, Z, T
    count: Option<usize>,
    explicit_ifd: bool,
}

#[derive(Debug)]
pub struct Ome {
    pub width: usize,
    pub height: usize,
    pub axes: StackAxes,
    pub samples_per_pixel: usize,
    pub pixel_type: String,
    pub scale: Option<Calibration>,
    pub calibration_warning: bool,
    order: [u8; 3],
    data: Vec<TiffData>,
}

fn attrs(element: &BytesStart<'_>, reader: &Reader<&[u8]>) -> FileResult<HashMap<String, String>> {
    let mut out = HashMap::new();
    for attr in element.attributes() {
        let attr = attr?;
        let key = std::str::from_utf8(attr.key.as_ref())?.to_owned();
        let value = attr
            .decode_and_unescape_value(reader.decoder())?
            .into_owned();
        if out.insert(key, value).is_some() {
            return Err("OME 元数据包含重复属性。".into());
        }
    }
    Ok(out)
}

fn required_size(attrs: &HashMap<String, String>, key: &str) -> FileResult<usize> {
    let size = attrs
        .get(key)
        .ok_or_else(|| format!("OME 元数据缺少 {key}。"))?
        .parse::<usize>()?;
    if size == 0 {
        return Err(format!("OME {key} 必须大于零。").into());
    }
    Ok(size)
}

fn physical(attrs: &HashMap<String, String>, axis: &str) -> FileResult<Option<f64>> {
    let name = format!("PhysicalSize{axis}");
    let Some(value) = attrs.get(&name) else {
        return Ok(None);
    };
    let value: f64 = value.parse()?;
    let unit_name = format!("{name}Unit");
    let unit = attrs.get(&unit_name).map(String::as_str).unwrap_or("µm");
    let factor = match unit {
        "µm" | "μm" | "um" => 1.0,
        "nm" => 0.001,
        "mm" => 1000.0,
        "cm" => 10_000.0,
        "m" => 1_000_000.0,
        "pm" => 0.000001,
        "Å" => 0.0001,
        _ => return Err(format!("暂不支持 OME 空间单位 {unit}。").into()),
    };
    let result = value * factor;
    if !result.is_finite() || result <= 0.0 {
        return Err(format!("OME {name} 必须为正的有限值。").into());
    }
    Ok(Some(result))
}

/// Return None for ordinary TIFF descriptions. Reject unsupported OME layouts explicitly.
pub fn parse(description: &str) -> FileResult<Option<Ome>> {
    if !description.contains("<OME")
        && !description.contains(":OME")
        && !description.contains("openmicroscopy.org/Schemas/OME")
    {
        return Ok(None);
    }
    let mut reader = Reader::from_str(description);
    reader.config_mut().trim_text(true);
    let mut stack: Vec<Vec<u8>> = Vec::new();
    let mut root = false;
    let mut image_count = 0usize;
    let mut pixels_attrs = None;
    let mut planes = Vec::new();
    let mut samples = Vec::new();
    loop {
        let event = reader.read_event()?;
        match event {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let name = e.local_name().as_ref().to_vec();
                let parent = stack.last().map(Vec::as_slice);
                if stack.is_empty() {
                    if name != b"OME" {
                        return Ok(None);
                    }
                    root = true;
                } else if parent == Some(b"OME") && name == b"BinaryOnly" {
                    return Err("此 OME-TIFF 的元数据位于外部文件，暂无法打开。".into());
                } else if parent == Some(b"OME") && name == b"Image" {
                    image_count += 1;
                    if image_count > 1 {
                        return Err("此 OME-TIFF 含多个图像系列，暂不支持。".into());
                    }
                } else if parent == Some(b"Image") && name == b"Pixels" {
                    if pixels_attrs.is_some() {
                        return Err("OME 图像含多个 Pixels 元素。".into());
                    }
                    pixels_attrs = Some(attrs(e, &reader)?);
                } else if parent == Some(b"Pixels") && name == b"Channel" {
                    let a = attrs(e, &reader)?;
                    let n = a
                        .get("SamplesPerPixel")
                        .map(|s| s.parse::<usize>())
                        .transpose()?
                        .unwrap_or(1);
                    if n == 0 {
                        return Err("OME 每通道样本数无效。".into());
                    }
                    samples.push(n);
                } else if parent == Some(b"Pixels") && name == b"TiffData" {
                    let a = attrs(e, &reader)?;
                    let number = |key: &str| -> FileResult<Option<usize>> {
                        Ok(a.get(key).map(|s| s.parse()).transpose()?)
                    };
                    planes.push(TiffData {
                        ifd: number("IFD")?.unwrap_or(0),
                        first: [
                            number("FirstC")?.unwrap_or(0),
                            number("FirstZ")?.unwrap_or(0),
                            number("FirstT")?.unwrap_or(0),
                        ],
                        count: number("PlaneCount")?,
                        explicit_ifd: a.contains_key("IFD"),
                    });
                } else if parent == Some(b"TiffData") && name == b"UUID" {
                    return Err("此 OME-TIFF 引用外部文件或 UUID 数据，暂无法确认页位置。".into());
                }
                if matches!(event, Event::Start(_)) {
                    stack.push(name);
                }
            }
            Event::End(_) => {
                stack.pop().ok_or("OME XML 标签不匹配。")?;
            }
            Event::DocType(_) => return Err("OME XML 不支持文档类型声明。".into()),
            Event::Eof => break,
            _ => {}
        }
    }
    if !root || image_count != 1 || !stack.is_empty() {
        return Err("OME XML 图像结构不完整。".into());
    }
    let a = pixels_attrs.ok_or("OME 元数据缺少 Pixels 元素。")?;
    let width = required_size(&a, "SizeX")?;
    let height = required_size(&a, "SizeY")?;
    let raw_channels = required_size(&a, "SizeC")?;
    let spp = samples.first().copied().unwrap_or(1);
    if samples.iter().any(|&n| n != spp)
        || raw_channels % spp != 0
        || (!samples.is_empty() && samples.len() != raw_channels / spp)
    {
        return Err("暂不支持 OME 混合样本数或通道定义不一致的图像。".into());
    }
    let axes = StackAxes {
        channels: raw_channels / spp,
        slices: required_size(&a, "SizeZ")?,
        frames: required_size(&a, "SizeT")?,
    };
    let order = a
        .get("DimensionOrder")
        .ok_or("OME 缺少 DimensionOrder。")?
        .as_bytes();
    if order.len() != 5
        || &order[..2] != b"XY"
        || ![b'C', b'Z', b'T']
            .iter()
            .all(|c| order[2..].iter().filter(|x| *x == c).count() == 1)
    {
        return Err("OME DimensionOrder 无效。".into());
    }
    let physical = [physical(&a, "X")?, physical(&a, "Y")?, physical(&a, "Z")?];
    let scale = match physical {
        [Some(x), Some(y), z] if axes.slices == 1 || z.is_some() => Some(Calibration {
            pixel_width: x,
            pixel_height: y,
            pixel_depth: z.unwrap_or(1.0),
            unit: "um".into(),
        }),
        _ => None,
    };
    if planes.is_empty() {
        return Err("OME Pixels 中没有本文件的 TiffData。".into());
    }
    let pixel_type = a.get("Type").ok_or("OME 缺少像素 Type。")?.clone();
    Ok(Some(Ome {
        width,
        height,
        axes,
        samples_per_pixel: spp,
        pixel_type,
        calibration_warning: scale.is_none(),
        scale,
        order: [order[2], order[3], order[4]],
        data: planes,
    }))
}

impl Ome {
    /// Map channel-fastest output pages to IFDs using DimensionOrder and TiffData.
    pub fn pages(&self, ifds: usize) -> FileResult<Vec<usize>> {
        let dims = [self.axes.channels, self.axes.slices, self.axes.frames];
        let count = dims[0]
            .checked_mul(dims[1])
            .and_then(|n| n.checked_mul(dims[2]))
            .ok_or("OME 维度过大。")?;
        if count > ifds {
            return Err("OME 维度需要的图像页多于文件中实际页数。".into());
        }
        let order = self.order.map(|axis| match axis {
            b'C' => 0,
            b'Z' => 1,
            b'T' => 2,
            _ => unreachable!(),
        });
        let mut pages = vec![None; count];
        let mut used = HashSet::new();
        for data in &self.data {
            let first_c = data.first[0];
            if first_c % self.samples_per_pixel != 0 {
                return Err("OME FirstC 与每像素样本数不匹配。".into());
            }
            let first = [
                first_c / self.samples_per_pixel,
                data.first[1],
                data.first[2],
            ];
            if (0..3).any(|i| first[i] >= dims[i]) {
                return Err("OME TiffData 起始位置超出范围。".into());
            }
            let start = first[order[0]]
                + dims[order[0]] * (first[order[1]] + dims[order[1]] * first[order[2]]);
            let n = data
                .count
                .unwrap_or(if data.explicit_ifd { 1 } else { ifds });
            if data.count.is_some()
                && (data.ifd.checked_add(n).is_none_or(|v| v > ifds)
                    || start.checked_add(n).is_none_or(|v| v > count))
            {
                return Err("OME TiffData 页范围无效。".into());
            }
            for i in 0..n.min(ifds.saturating_sub(data.ifd)).min(count - start) {
                let mut linear = start + i;
                let mut xyz = [0; 3];
                for &axis in &order {
                    xyz[axis] = linear % dims[axis];
                    linear /= dims[axis];
                }
                let page = self
                    .axes
                    .page(xyz[0], xyz[1], xyz[2])
                    .ok_or("OME 页位置无效。")?;
                let ifd = data.ifd + i;
                if pages[page].replace(ifd).is_some() || !used.insert(ifd) {
                    return Err("OME TiffData 页位置重复。".into());
                }
            }
        }
        pages
            .into_iter()
            .map(|p| p.ok_or_else(|| "OME 图像页不完整或分布在其他文件中。".into()))
            .collect()
    }
}
