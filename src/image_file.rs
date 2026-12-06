use std::{
    error::Error,
    fs::File,
    io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write},
    path::Path,
};

use image::{
    DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder, ImageFormat, ImageReader,
};
use tiff::{
    ColorType,
    decoder::{Decoder, DecodingResult, Limits, ifd::Value},
    encoder::{Rational, TiffEncoder, colortype},
    tags::{PhotometricInterpretation, ResolutionUnit, SampleFormat, Tag},
};

use crate::{
    lut::Lut,
    model::{Calibration, Frame, Pixels, Stack, StackAxes},
    tiff_read::TiffRead,
};

pub type FileResult<T> = Result<T, Box<dyn Error + Send + Sync>>;
const MAX_STACK_BYTES: usize = 768 * 1024 * 1024;

pub fn open(path: &Path) -> FileResult<Stack> {
    let mut images = open_documents_with_lut(path)?;
    if images.len() != 1 {
        return Err("此 16 位图像需要按通道打开。".into());
    }
    Ok(images.remove(0).0)
}

fn read_standard(mut reader: ImageReader<BufReader<File>>) -> FileResult<Vec<Stack>> {
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_STACK_BYTES as u64);
    reader.limits(limits);
    let image = reader.decode()?;
    let (width, height) = (image.width() as usize, image.height() as usize);
    let split = match &image {
        DynamicImage::ImageLumaA16(_) => Some(2),
        DynamicImage::ImageRgb16(_) => Some(3),
        DynamicImage::ImageRgba16(_) => Some(4),
        _ => None,
    };
    if let Some(count) = split {
        let samples = match image {
            DynamicImage::ImageLumaA16(p) => p.into_raw(),
            DynamicImage::ImageRgb16(p) => p.into_raw(),
            DynamicImage::ImageRgba16(p) => p.into_raw(),
            _ => unreachable!(),
        };
        let mut planes: Vec<Vec<u16>> = (0..count)
            .map(|_| Vec::with_capacity(width * height))
            .collect();
        for pixel in samples.chunks_exact(count) {
            for (plane, &v) in planes.iter_mut().zip(pixel) {
                plane.push(v);
            }
        }
        return planes
            .into_iter()
            .map(|p| {
                Ok(Stack::single(
                    Frame::new(width, height, Pixels::Gray16(p))?,
                    Calibration::default(),
                ))
            })
            .collect();
    }
    let pixels = match image {
        DynamicImage::ImageLuma8(image) => Pixels::Gray8(image.into_raw()),
        DynamicImage::ImageLuma16(image) => Pixels::Gray16(image.into_raw()),
        DynamicImage::ImageRgb8(image) => Pixels::Rgb(image.into_raw()),
        DynamicImage::ImageRgba8(image) => Pixels::Rgba(image.into_raw()),
        DynamicImage::ImageLumaA8(image) => {
            Pixels::Rgba(DynamicImage::ImageLumaA8(image).into_rgba8().into_raw())
        }
        _ => return Err("当前颜色模式需要降低原始位深，暂无法打开。".into()),
    };
    Ok(vec![Stack::single(
        Frame::new(width, height, pixels)?,
        Calibration::default(),
    )])
}

pub fn open_documents(path: &Path) -> FileResult<Vec<Stack>> {
    Ok(open_documents_with_lut(path)?
        .into_iter()
        .map(|(stack, _)| stack)
        .collect())
}

pub struct OpenedImage {
    pub stack: Stack,
    pub lut: Lut,
    pub display: Option<[f64; 2]>,
    pub composite: Option<CompositeDisplay>,
    pub roi: Option<crate::roi_manager::Entry>,
    pub overlay: Vec<crate::roi_manager::Entry>,
    pub roi_warning: Option<String>,
    pub metadata_unpreserved: bool,
    pub format: &'static str,
}

pub struct CompositeDisplay {
    pub enabled: bool,
    pub channels: Vec<crate::composite::Channel>,
}

pub fn open_documents_with_lut(path: &Path) -> FileResult<Vec<(Stack, Lut)>> {
    Ok(open_detailed(path)?
        .into_iter()
        .map(|image| (image.stack, image.lut))
        .collect())
}

pub fn open_detailed(path: &Path) -> FileResult<Vec<OpenedImage>> {
    if crate::gif_read::is_gif(path)? {
        return Ok(vec![crate::gif_read::read(path)?]);
    }
    if crate::dicom::is_dicom(path)? {
        return Ok(vec![crate::dicom::read(path)?]);
    }
    if crate::fits::is_fits(path)? {
        return Ok(vec![OpenedImage {
            stack: crate::fits::read(path)?,
            lut: Lut::Gray,
            display: None,
            composite: None,
            roi: None,
            overlay: Vec::new(),
            roi_warning: None,
            metadata_unpreserved: true,
            format: "FITS",
        }]);
    }
    let reader = ImageReader::open(path)?.with_guessed_format()?;
    let tiff = reader.format() == Some(ImageFormat::Tiff);
    if tiff {
        return read_tiff(File::open(path)?);
    }
    let images = if reader.format() == Some(ImageFormat::Pnm) {
        read_pnm(BufReader::new(File::open(path)?))?
    } else {
        read_standard(reader)?
    };
    Ok(images
        .into_iter()
        .map(|stack| OpenedImage {
            stack,
            lut: Lut::Gray,
            display: None,
            composite: None,
            roi: None,
            overlay: Vec::new(),
            roi_warning: None,
            metadata_unpreserved: tiff,
            format: if tiff { "TIFF" } else { "图像" },
        })
        .collect())
}

/// Export a single grayscale image or a grayscale stack in FITS format.
pub fn export_fits(path: &Path, stack: &Stack) -> FileResult<()> {
    let gzip = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("gz"));
    write_file(path, |file| crate::fits::write(file, stack, gzip))
}

fn read_pnm(reader: BufReader<File>) -> FileResult<Vec<Stack>> {
    use image::codecs::pnm::{PnmDecoder, PnmSubtype};
    let mut decoder = PnmDecoder::new(reader)?;
    let max = decoder.header().maximal_sample();
    let bitmap = matches!(decoder.subtype(), PnmSubtype::Bitmap(_));
    if decoder.total_bytes() > MAX_STACK_BYTES as u64 {
        return Err("图像解码后超过 768 MiB 的工作区上限。".into());
    }
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_STACK_BYTES as u64);
    decoder.set_limits(limits)?;
    let image = DynamicImage::from_decoder(decoder)?;
    let (width, height) = (image.width() as usize, image.height() as usize);
    // The decoder rounds while ImageJ scales 8-bit PNM samples by integer division.
    let restore8 = |v: u8| {
        let original = (u32::from(v) * max + 127) / 255;
        (original * 255 / max) as u8
    };
    let restore16 = |data: Vec<u16>| -> FileResult<Vec<u16>> {
        // The decoder scales in f32, so build its inverse rather than approximating it.
        let factor = 65535.0_f32 / max as f32;
        let mut inverse = vec![u32::MAX; 65536];
        for value in 0..=max {
            let encoded = ((value as f32 * factor).round() as u16) as usize;
            inverse[encoded] = value;
        }
        let restored: Option<Vec<u16>> = data
            .into_iter()
            .map(|value| {
                let original = inverse[value as usize];
                (original != u32::MAX).then_some(original as u16)
            })
            .collect();
        restored.ok_or_else(|| "PNM 图像包含超出声明范围的像素值。".into())
    };
    if let DynamicImage::ImageRgb16(p) = image {
        let samples = restore16(p.into_raw())?;
        let mut channels = [
            Vec::with_capacity(width * height),
            Vec::with_capacity(width * height),
            Vec::with_capacity(width * height),
        ];
        for pixel in samples.chunks_exact(3) {
            for (channel, &value) in channels.iter_mut().zip(pixel) {
                channel.push(value);
            }
        }
        return channels
            .into_iter()
            .map(|pixels| {
                Ok(Stack::single(
                    Frame::new(width, height, Pixels::Gray16(pixels))?,
                    Calibration::default(),
                ))
            })
            .collect();
    }
    let pixels = match image {
        DynamicImage::ImageLuma8(p) if bitmap => Pixels::Gray8(p.into_raw()),
        DynamicImage::ImageLuma8(p) => {
            Pixels::Gray8(p.into_raw().into_iter().map(restore8).collect())
        }
        DynamicImage::ImageLuma16(p) => Pixels::Gray16(restore16(p.into_raw())?),
        DynamicImage::ImageRgb8(p) => Pixels::Rgb(p.into_raw().into_iter().map(restore8).collect()),
        _ => return Err("暂不支持此 PNM 图像的颜色和位深组合。".into()),
    };
    Ok(vec![Stack::single(
        Frame::new(width, height, pixels)?,
        Calibration::default(),
    )])
}

fn read_tiff(file: File) -> FileResult<Vec<OpenedImage>> {
    let mut limits = Limits::default();
    limits.decoding_buffer_size = MAX_STACK_BYTES;
    let mut raw = file.try_clone()?;
    let reader = TiffRead::new(file)?;
    let photos = reader.photometric.clone();
    let little_endian = reader.little_endian;
    let mut decoder = Decoder::new(reader)?.with_limits(limits);
    let mut lut = Lut::Gray;
    let description = decoder
        .get_tag_ascii_string(Tag::ImageDescription)
        .unwrap_or_default();
    let ome = crate::ome_tiff::parse(&description)?;
    let props = description
        .starts_with("ImageJ=")
        .then_some(description.as_str())
        .unwrap_or("");
    let property = |key: &str| {
        props
            .lines()
            .filter_map(|line| line.split_once('='))
            .find_map(|(k, v)| (k == key).then_some(v))
    };
    let meta_counts = decoder
        .find_tag(Tag::Unknown(50838))?
        .map(Value::into_u32_vec)
        .transpose()?;
    let meta_bytes = decoder
        .find_tag(Tag::Unknown(50839))?
        .map(Value::into_u8_vec)
        .transpose()?;
    if meta_counts.is_some() != meta_bytes.is_some() {
        return Err("ImageJ TIFF 元数据标签不完整。".into());
    }
    let declared_count = property("images")
        .and_then(|n| n.parse::<usize>().ok())
        .unwrap_or(0);
    let default_unit = match decoder.get_tag_u64(Tag::ResolutionUnit).ok() {
        Some(2) => "inch",
        Some(3) => "cm",
        _ => "px",
    };
    let explicit_unit = property("unit").filter(|unit| !unit.is_empty());
    let unit = match explicit_unit.unwrap_or(default_unit) {
        "pixel" | "pixels" => "px",
        // Java properties escapes the micro sign in ImageJ's TIFF description.
        "µm" | "μm" | "\\u00B5m" | "\\u00b5m" | "\\u03BCm" | "\\u03bcm" => "um",
        unit => unit,
    };
    let mut scale = if explicit_unit.is_some() || default_unit != "px" {
        let factor = if default_unit == "cm" && unit == "um" {
            10_000.0
        } else {
            1.0
        };
        Calibration {
            pixel_width: factor * tiff_scale(&mut decoder, Tag::XResolution),
            pixel_height: factor * tiff_scale(&mut decoder, Tag::YResolution),
            pixel_depth: 1.0,
            unit: unit.to_owned(),
        }
    } else {
        Calibration::default()
    };
    if let Some(depth) = property("spacing")
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|v| v.is_finite())
    {
        scale.pixel_depth = depth.abs();
    }

    let mut frames = Vec::new();
    let mut extra_channels: Vec<Vec<Frame>> = Vec::new();
    let mut stack_color = None;
    let mut size = 0;
    loop {
        let photo = photos.get(frames.len()).copied().flatten().unwrap_or(1);
        let color_map = decoder.find_tag(Tag::ColorMap)?;
        let page_lut = if let Some(map) = color_map {
            let values = map.into_u16_vec()?;
            if values.len() != 768 {
                return Err("暂只支持含 256 色的 TIFF 查找表。".into());
            }
            let colors = std::array::from_fn(|i| {
                [
                    (values[i] >> 8) as u8,
                    (values[256 + i] >> 8) as u8,
                    (values[512 + i] >> 8) as u8,
                ]
            });
            Some(Lut::from_colors(colors))
        } else if photo == 3 {
            return Err("索引 TIFF 缺少颜色表。".into());
        } else if photo == 0 {
            Some(Lut::GrayInverted)
        } else {
            None
        };
        if let Some(page_lut) = page_lut {
            if !frames.is_empty() && page_lut != lut {
                return Err("暂不支持不同切片使用不同查找表的 TIFF。".into());
            }
            lut = page_lut;
        }
        if decoder
            .get_tag_u64(Tag::Orientation)
            .is_ok_and(|value| value != 1)
        {
            return Err("暂只支持以左上角为原点的 TIFF。".into());
        }
        let (w, h) = decoder.dimensions()?;
        let color = decoder.colortype()?;
        if stack_color.is_some_and(|first| first != color) {
            return Err("TIFF 各切片的颜色类型不一致。".into());
        }
        stack_color = Some(color);
        let sample_bytes = match color {
            ColorType::Gray(8) => 1,
            ColorType::Gray(16) => 2,
            ColorType::Gray(32) | ColorType::RGBA(8) => 4,
            ColorType::RGB(8) => 3,
            ColorType::RGB(16) => 6,
            ColorType::RGBA(16) => 8,
            _ => return Err(format!("暂不支持此 TIFF 像素类型：{color:?}。").into()),
        };
        let frame_bytes = u64::from(w) * u64::from(h);
        if frame_bytes > ((MAX_STACK_BYTES - size) / sample_bytes) as u64 {
            return Err("图像栈解码后超过 768 MiB 的工作区上限。".into());
        }
        let pixels = match (color, decoder.read_image()?) {
            (ColorType::Gray(8), DecodingResult::U8(p)) => Pixels::Gray8(p),
            (ColorType::Gray(16), DecodingResult::U16(p)) => Pixels::Gray16(p),
            (ColorType::Gray(32), DecodingResult::F32(p)) => Pixels::Gray32(p),
            (ColorType::RGB(8), DecodingResult::U8(p)) => Pixels::Rgb(p),
            (ColorType::RGBA(8), DecodingResult::U8(p)) => Pixels::Rgba(p),
            (ColorType::RGB(16) | ColorType::RGBA(16), DecodingResult::U16(p)) => {
                let channels = if color == ColorType::RGB(16) { 3 } else { 4 };
                if extra_channels.is_empty() {
                    extra_channels = (1..channels).map(|_| Vec::new()).collect();
                }
                let mut planes: Vec<Vec<u16>> = (0..channels)
                    .map(|_| Vec::with_capacity(w as usize * h as usize))
                    .collect();
                for pixel in p.chunks_exact(channels) {
                    for (plane, &value) in planes.iter_mut().zip(pixel) {
                        plane.push(value);
                    }
                }
                let mut planes = planes.into_iter();
                let first = planes.next().unwrap();
                for (channel, plane) in extra_channels.iter_mut().zip(planes) {
                    channel.push(Frame::new(w as usize, h as usize, Pixels::Gray16(plane))?);
                }
                Pixels::Gray16(first)
            }
            _ => {
                return Err("暂不支持此 TIFF 像素编码。".into());
            }
        };
        size += frame_bytes as usize * sample_bytes;
        frames.push(Frame::new(w as usize, h as usize, pixels)?);
        if !decoder.more_images() {
            break;
        }
        decoder.next_image()?;
    }
    if declared_count > frames.len() {
        if frames.len() != 1 {
            return Err(format!(
                "图像声明有 {declared_count} 张切片，索引中仅有 {} 页；无法确认剩余切片的位置。",
                frames.len()
            )
            .into());
        }
        read_contiguous_planes(
            &mut raw,
            &mut decoder,
            &mut frames,
            &mut extra_channels,
            declared_count,
            little_endian,
        )?;
    }
    let axis_property = |key| -> FileResult<Option<usize>> {
        property(key)
            .map(|value| {
                let value = value.parse::<usize>()?;
                if value == 0 {
                    return Err("ImageJ 超栈维度必须大于零。".into());
                }
                Ok(value)
            })
            .transpose()
    };
    let (channels, slices, time) = (
        axis_property("channels")?,
        axis_property("slices")?,
        axis_property("frames")?,
    );
    let mut axes = if channels.is_some() || slices.is_some() || time.is_some() {
        Some(StackAxes {
            channels: channels.unwrap_or(1),
            slices: slices.unwrap_or(1),
            frames: time.unwrap_or(1),
        })
    } else {
        None
    };
    if let Some(ome) = &ome {
        let (width, height) = frames[0].dimensions();
        if (width, height) != (ome.width, ome.height) {
            return Err("OME 元数据中的宽高与 TIFF 像素不一致。".into());
        }
        let (samples, pixel_type) = match stack_color {
            Some(ColorType::Gray(8)) => (1, "uint8"),
            Some(ColorType::Gray(16)) => (1, "uint16"),
            Some(ColorType::Gray(32)) => (1, "float"),
            Some(ColorType::RGB(8)) => (3, "uint8"),
            Some(ColorType::RGBA(8)) => (4, "uint8"),
            Some(ColorType::RGB(16)) => (3, "uint16"),
            Some(ColorType::RGBA(16)) => (4, "uint16"),
            _ => return Err("暂不支持此 OME 像素类型。".into()),
        };
        if samples != ome.samples_per_pixel || pixel_type != ome.pixel_type {
            return Err("OME 元数据中的像素类型或通道样本数与 TIFF 不一致。".into());
        }
        let pages = ome.pages(frames.len())?;
        let reorder = |source: Vec<Frame>| -> FileResult<Vec<Frame>> {
            let mut source: Vec<_> = source.into_iter().map(Some).collect();
            pages
                .iter()
                .map(|&i| {
                    source
                        .get_mut(i)
                        .and_then(Option::take)
                        .ok_or_else(|| "OME 图像页重复或缺失。".into())
                })
                .collect()
        };
        frames = reorder(frames)?;
        extra_channels = extra_channels
            .into_iter()
            .map(reorder)
            .collect::<FileResult<_>>()?;
        axes = Some(ome.axes);
        scale = ome.scale.clone().unwrap_or_default();
    }
    let mut first = Stack::new(frames, scale.clone())?;
    if let Some(axes) = axes {
        first.set_axes(axes)?;
    }
    let mut channels = if first.axes().channels > 1 && !first.frame(0).pixels().is_color() {
        let colors = [
            Lut::Red,
            Lut::Green,
            Lut::Blue,
            Lut::Cyan,
            Lut::Magenta,
            Lut::Yellow,
        ];
        (0..first.axes().channels)
            .map(|c| {
                let frame = first.frame(c);
                let mut display = if matches!(frame.pixels(), Pixels::Gray8(_)) {
                    [0.0, 255.0]
                } else {
                    crate::analysis::measure(frame, None).map_or([0.0, 1.0], |s| [s.min, s.max])
                };
                if display[0] == display[1] {
                    display[1] = display[0] + (display[0].abs() * 0.0001).max(1.0);
                }
                crate::composite::Channel {
                    enabled: true,
                    lut: colors[c % colors.len()],
                    display,
                }
            })
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let (has_display, roi_bytes, overlay_bytes) =
        if let (Some(counts), Some(bytes)) = (&meta_counts, &meta_bytes) {
            crate::imagej_metadata::decode(counts, bytes, little_endian, &mut channels)?
        } else {
            (false, None, Vec::new())
        };
    let composite = if !channels.is_empty()
        && (has_display || property("mode") == Some("composite"))
    {
        if let Some(active) = property("imagejrust_active") {
            if active.len() != channels.len() || active.bytes().any(|b| b != b'0' && b != b'1') {
                return Err("复合通道开关元数据无效。".into());
            }
            for (channel, flag) in channels.iter_mut().zip(active.bytes()) {
                channel.enabled = flag == b'1';
            }
        }
        Some(CompositeDisplay {
            enabled: property("mode") == Some("composite"),
            channels,
        })
    } else {
        None
    };
    let (roi, mut roi_warning) = match roi_bytes {
        Some(bytes) => match crate::imagej_roi::decode(&bytes, "TIFF 选区") {
            Ok(roi) => (Some(roi), None),
            Err(error) => (None, Some(format!("TIFF 内嵌选区未导入：{error}"))),
        },
        None => (None, None),
    };
    if ome.as_ref().is_some_and(|ome| ome.calibration_warning) {
        let warning = "OME 空间标定不完整，显示为像素单位；请核对原始元数据。";
        roi_warning = Some(match roi_warning {
            Some(text) => format!("{text} {warning}"),
            None => warning.into(),
        });
    }
    let mut overlay = Vec::new();
    let mut unsupported = 0usize;
    for (i, bytes) in overlay_bytes.into_iter().enumerate() {
        match crate::imagej_roi::decode(&bytes, &format!("叠加选区 {}", i + 1)) {
            Ok(entry) => overlay.push(entry),
            Err(_) => unsupported += 1,
        }
    }
    if unsupported > 0 {
        let text = format!("{unsupported} 个 TIFF 叠加选区未能导入，请保留原文件。");
        roi_warning = Some(match roi_warning {
            Some(warning) => format!("{warning} {text}"),
            None => text,
        });
    }
    let mut result = vec![OpenedImage {
        stack: first,
        lut,
        display: None,
        composite,
        roi,
        overlay,
        roi_warning,
        metadata_unpreserved: true,
        format: if ome.is_some() { "OME-TIFF" } else { "TIFF" },
    }];
    for channel in extra_channels {
        let mut stack = Stack::new(channel, scale.clone())?;
        if let Some(axes) = axes {
            stack.set_axes(axes)?;
        }
        result.push(OpenedImage {
            stack,
            lut: Lut::Gray,
            display: None,
            composite: None,
            roi: None,
            overlay: Vec::new(),
            roi_warning: None,
            metadata_unpreserved: true,
            format: "TIFF",
        });
    }
    Ok(result)
}

fn read_contiguous_planes(
    raw: &mut File,
    decoder: &mut Decoder<TiffRead>,
    frames: &mut Vec<Frame>,
    extra_channels: &mut [Vec<Frame>],
    count: usize,
    little: bool,
) -> FileResult<()> {
    let tag_or = |decoder: &mut Decoder<TiffRead>, tag: Tag, default: u64| -> FileResult<u64> {
        Ok(decoder
            .find_tag(tag)?
            .map(Value::into_u64)
            .transpose()?
            .unwrap_or(default))
    };
    if tag_or(decoder, Tag::Compression, 1)? != 1
        || tag_or(decoder, Tag::Predictor, 1)? != 1
        || tag_or(decoder, Tag::PlanarConfiguration, 1)? != 1
    {
        return Err("无索引的 ImageJ 图像栈需要连续、未压缩的交错像素。".into());
    }
    let offsets = decoder.get_tag_u64_vec(Tag::StripOffsets)?;
    let lengths = decoder.get_tag_u64_vec(Tag::StripByteCounts)?;
    if offsets.is_empty() || offsets.len() != lengths.len() {
        return Err("ImageJ 图像栈的数据条带信息无效。".into());
    }
    let bytes = frames[0]
        .pixels()
        .bytes()
        .checked_mul(extra_channels.len() + 1)
        .ok_or("图像栈尺寸超出范围。")?;
    let total = bytes
        .checked_mul(count)
        .filter(|&n| n <= MAX_STACK_BYTES)
        .ok_or("图像栈解码后超过 768 MiB 的工作区上限。")?;
    let start = offsets[0];
    let mut next = start;
    for (&offset, &length) in offsets.iter().zip(&lengths) {
        if offset != next {
            return Err("ImageJ 图像栈首张切片的条带不连续。".into());
        }
        next = next.checked_add(length).ok_or("图像栈条带偏移超出范围。")?;
    }
    if next - start != bytes as u64 {
        return Err("ImageJ 图像栈首张切片的数据长度与尺寸不符。".into());
    }
    let end = start
        .checked_add(total as u64)
        .ok_or("图像栈数据偏移超出范围。")?;
    if end > raw.metadata()?.len() {
        return Err("ImageJ 图像栈像素数据不完整。".into());
    }
    let (width, height) = frames[0].dimensions();
    raw.seek(SeekFrom::Start(next))?;
    let mut data = vec![0u8; bytes];
    for _ in 1..count {
        raw.read_exact(&mut data)?;
        if !extra_channels.is_empty() {
            let channels = extra_channels.len() + 1;
            let mut planes: Vec<Vec<u16>> = (0..channels)
                .map(|_| Vec::with_capacity(width * height))
                .collect();
            for pixel in data.chunks_exact(channels * 2) {
                for (plane, sample) in planes.iter_mut().zip(pixel.chunks_exact(2)) {
                    let pair = [sample[0], sample[1]];
                    plane.push(if little {
                        u16::from_le_bytes(pair)
                    } else {
                        u16::from_be_bytes(pair)
                    });
                }
            }
            let mut planes = planes.into_iter();
            frames.push(Frame::new(
                width,
                height,
                Pixels::Gray16(planes.next().unwrap()),
            )?);
            for (channel, plane) in extra_channels.iter_mut().zip(planes) {
                channel.push(Frame::new(width, height, Pixels::Gray16(plane))?);
            }
            continue;
        }
        let pixels = match frames[0].pixels() {
            Pixels::Gray8(_) => Pixels::Gray8(data.clone()),
            Pixels::Rgb(_) => Pixels::Rgb(data.clone()),
            Pixels::Rgba(_) => Pixels::Rgba(data.clone()),
            Pixels::Gray16(_) => Pixels::Gray16(
                data.chunks_exact(2)
                    .map(|v| {
                        if little {
                            u16::from_le_bytes([v[0], v[1]])
                        } else {
                            u16::from_be_bytes([v[0], v[1]])
                        }
                    })
                    .collect(),
            ),
            Pixels::Gray32(_) => Pixels::Gray32(
                data.chunks_exact(4)
                    .map(|v| {
                        let b = [v[0], v[1], v[2], v[3]];
                        if little {
                            f32::from_le_bytes(b)
                        } else {
                            f32::from_be_bytes(b)
                        }
                    })
                    .collect(),
            ),
        };
        frames.push(Frame::new(width, height, pixels)?);
    }
    Ok(())
}

fn tiff_scale<R: Read + Seek>(decoder: &mut Decoder<R>, tag: Tag) -> f64 {
    match decoder.find_tag(tag).ok().flatten() {
        Some(Value::Rational(n, d)) if n != 0 && d != 0 => f64::from(d) / f64::from(n),
        _ => 1.0,
    }
}

pub fn write_file(path: &Path, write: impl FnOnce(&mut File) -> FileResult<()>) -> FileResult<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut pending = tempfile::NamedTempFile::new_in(parent)?;
    write(pending.as_file_mut())?;
    pending.as_file().sync_all()?;
    pending.persist(path)?;
    Ok(())
}

pub fn save_tiff(path: &Path, stack: &Stack) -> FileResult<()> {
    save_tiff_with_lut(path, stack, Lut::Gray)
}

struct Palette8;
impl colortype::ColorType for Palette8 {
    type Inner = u8;
    const TIFF_VALUE: PhotometricInterpretation = PhotometricInterpretation::RGBPalette;
    const BITS_PER_SAMPLE: &'static [u16] = &[8];
    const SAMPLE_FORMAT: &'static [SampleFormat] = &[SampleFormat::Uint];
    fn horizontal_predict(row: &[u8], result: &mut Vec<u8>) {
        <colortype::Gray8 as colortype::ColorType>::horizontal_predict(row, result);
    }
}

pub fn save_tiff_with_lut(path: &Path, stack: &Stack, lut: Lut) -> FileResult<()> {
    save_tiff_with_display(path, stack, lut, None)
}

pub fn save_tiff_with_display(
    path: &Path,
    stack: &Stack,
    lut: Lut,
    composite: Option<&CompositeDisplay>,
) -> FileResult<()> {
    save_tiff_with_metadata(path, stack, lut, composite, None)
}

pub fn save_tiff_with_metadata(
    path: &Path,
    stack: &Stack,
    lut: Lut,
    composite: Option<&CompositeDisplay>,
    roi: Option<&crate::roi_manager::Entry>,
) -> FileResult<()> {
    save_tiff_with_annotations(path, stack, lut, composite, roi, &[])
}

pub fn save_tiff_with_annotations(
    path: &Path,
    stack: &Stack,
    lut: Lut,
    composite: Option<&CompositeDisplay>,
    roi: Option<&crate::roi_manager::Entry>,
    overlay: &[crate::roi_manager::Entry],
) -> FileResult<()> {
    if composite.is_some_and(|display| {
        display.channels.len() != stack.axes().channels
            || stack.axes().channels < 2
            || stack.frame(0).pixels().is_color()
    }) {
        return Err("复合显示设置与图像通道不匹配。".into());
    }
    let roi_bytes = roi.map(crate::imagej_roi::encode).transpose()?;
    let overlay_bytes = overlay
        .iter()
        .map(crate::imagej_roi::encode)
        .collect::<FileResult<Vec<_>>>()?;
    let channels = composite.map_or(&[][..], |display| display.channels.as_slice());
    let metadata = crate::imagej_metadata::encode(channels, roi_bytes.as_deref(), &overlay_bytes)?;
    let unit = stack.scale.unit.replace(['μ', 'µ'], "u");
    if !unit.is_ascii() || unit.chars().any(char::is_control) {
        return Err(
            "TIFF 标定单位请使用英文字母或常见半角符号，例如 um（µm 会保存为 um）。".into(),
        );
    }
    // An ImageJ images= field tells its reader to assume contiguous pixels and skip IFDs.
    let axes = stack.axes();
    let mut description = format!(
        "ImageJ={}\nunit={}\nspacing={}\nchannels={}\nslices={}\nframes={}\nhyperstack={}\n",
        env!("CARGO_PKG_VERSION"),
        unit,
        stack.scale.pixel_depth,
        axes.channels,
        axes.slices,
        axes.frames,
        axes.is_hyperstack()
    );
    if let Some(composite) = composite {
        description.push_str(if composite.enabled {
            "mode=composite\n"
        } else {
            "mode=color\n"
        });
        description.push_str("imagejrust_active=");
        description.extend(
            composite
                .channels
                .iter()
                .map(|channel| if channel.enabled { '1' } else { '0' }),
        );
        description.push('\n');
    }
    let x_resolution = resolution(stack.scale.pixel_width)?;
    let y_resolution = resolution(stack.scale.pixel_height)?;
    let colormap: Vec<u16> = (0..3)
        .flat_map(|c| (0..=255).map(move |v| u16::from(lut.color(v)[c]) << 8))
        .collect();
    if metadata.is_some() && stack.frames().len() > 1 {
        description.push_str(&format!("images={}\n", stack.frames().len()));
        return write_file(path, |file| {
            let mut writer = BufWriter::new(file);
            write_contiguous_metadata_stack(
                &mut writer,
                stack,
                lut,
                &description,
                x_resolution,
                y_resolution,
                &colormap,
                metadata.as_ref().unwrap(),
            )?;
            writer.flush()?;
            Ok(())
        });
    }
    write_file(path, |file| {
        let mut writer = BufWriter::new(file);
        let mut tiff = TiffEncoder::new(&mut writer)?;
        for (page_index, frame) in stack.frames().iter().enumerate() {
            let (w, h) = frame.dimensions();
            let w = u32::try_from(w)?;
            let h = u32::try_from(h)?;
            macro_rules! write_page {
                ($type:ty, $data:expr, $alpha:expr, $map:expr) => {{
                    let mut page = tiff.new_image::<$type>(w, h)?;
                    let tags = page.encoder();
                    tags.write_tag(Tag::Software, "ImageJ Rust")?;
                    tags.write_tag(Tag::ImageDescription, description.as_str())?;
                    tags.write_tag(Tag::ResolutionUnit, ResolutionUnit::None)?;
                    tags.write_tag(Tag::XResolution, x_resolution.clone())?;
                    tags.write_tag(Tag::YResolution, y_resolution.clone())?;
                    if page_index == 0 {
                        if let Some((counts, bytes)) = &metadata {
                            tags.write_tag(Tag::Unknown(50838), counts.as_slice())?;
                            tags.write_tag(Tag::Unknown(50839), bytes.as_slice())?;
                        }
                    }
                    if $alpha {
                        tags.write_tag(Tag::ExtraSamples, &[2_u16][..])?;
                    }
                    if $map {
                        tags.write_tag(Tag::ColorMap, colormap.as_slice())?;
                    }
                    page.write_data($data)?;
                }};
            }
            match frame.pixels() {
                Pixels::Gray8(p) if lut != Lut::Gray => write_page!(Palette8, p, false, true),
                Pixels::Gray8(p) => write_page!(colortype::Gray8, p, false, false),
                Pixels::Gray16(p) => write_page!(colortype::Gray16, p, false, lut != Lut::Gray),
                Pixels::Gray32(p) => {
                    write_page!(colortype::Gray32Float, p, false, lut != Lut::Gray)
                }
                Pixels::Rgb(p) => write_page!(colortype::RGB8, p, false, false),
                Pixels::Rgba(p) => write_page!(colortype::RGBA8, p, true, false),
            }
        }
        writer.flush()?;
        Ok(())
    })
}

fn write_contiguous_metadata_stack<W: Write + Seek>(
    writer: &mut W,
    stack: &Stack,
    lut: Lut,
    description: &str,
    x_resolution: Rational,
    y_resolution: Rational,
    colormap: &[u16],
    metadata: &(Vec<u32>, Vec<u8>),
) -> FileResult<()> {
    let mut tiff = TiffEncoder::new(writer)?;
    let first = stack.frame(0);
    let (width, height) = first.dimensions();
    let (width, height) = (u32::try_from(width)?, u32::try_from(height)?);
    let (bits, samples, photo, sample_format, alpha) = match first.pixels() {
        Pixels::Gray8(_) => (
            8u16,
            1usize,
            if lut == Lut::Gray { 1u16 } else { 3 },
            1u16,
            false,
        ),
        Pixels::Gray16(_) => (16, 1, 1, 1, false),
        Pixels::Gray32(_) => (32, 1, 1, 3, false),
        Pixels::Rgb(_) => (8, 3, 2, 1, false),
        Pixels::Rgba(_) => (8, 4, 2, 1, true),
    };
    let bytes_per_page = u32::try_from(first.pixels().bytes())?;
    let mut directory = tiff.image_directory()?;
    let mut offsets = Vec::with_capacity(stack.frames().len());
    for frame in stack.frames() {
        let offset = match frame.pixels() {
            Pixels::Gray8(p) | Pixels::Rgb(p) | Pixels::Rgba(p) => {
                directory.write_data(p.as_slice())?
            }
            Pixels::Gray16(p) => directory.write_data(p.as_slice())?,
            Pixels::Gray32(p) => directory.write_data(p.as_slice())?,
        };
        offsets.push(u32::try_from(offset)?);
    }
    fn tags<W: Write + Seek>(
        dir: &mut tiff::encoder::DirectoryEncoder<'_, W, tiff::encoder::TiffKindStandard>,
        width: u32,
        height: u32,
        bits: u16,
        samples: usize,
        photo: u16,
        sample_format: u16,
        alpha: bool,
        offset: u32,
        byte_count: u32,
        description: &str,
        x: Rational,
        y: Rational,
        colormap: &[u16],
        has_colormap: bool,
        metadata: Option<&(Vec<u32>, Vec<u8>)>,
    ) -> FileResult<()> {
        dir.write_tag(Tag::ImageWidth, width)?;
        dir.write_tag(Tag::ImageLength, height)?;
        dir.write_tag(Tag::BitsPerSample, vec![bits; samples].as_slice())?;
        dir.write_tag(Tag::Compression, 1u16)?;
        dir.write_tag(Tag::PhotometricInterpretation, photo)?;
        dir.write_tag(Tag::ImageDescription, description)?;
        dir.write_tag(Tag::StripOffsets, offset)?;
        dir.write_tag(Tag::SamplesPerPixel, samples as u16)?;
        dir.write_tag(Tag::RowsPerStrip, height)?;
        dir.write_tag(Tag::StripByteCounts, byte_count)?;
        dir.write_tag(Tag::XResolution, x)?;
        dir.write_tag(Tag::YResolution, y)?;
        dir.write_tag(Tag::PlanarConfiguration, 1u16)?;
        dir.write_tag(Tag::ResolutionUnit, ResolutionUnit::None)?;
        dir.write_tag(Tag::Software, "ImageJ Rust")?;
        dir.write_tag(Tag::SampleFormat, vec![sample_format; samples].as_slice())?;
        if has_colormap {
            dir.write_tag(Tag::ColorMap, colormap)?;
        }
        if alpha {
            dir.write_tag(Tag::ExtraSamples, &[2u16][..])?;
        }
        if let Some((counts, bytes)) = metadata {
            dir.write_tag(Tag::Unknown(50838), counts.as_slice())?;
            dir.write_tag(Tag::Unknown(50839), bytes.as_slice())?;
        }
        Ok(())
    }
    let has_colormap = samples == 1 && lut != Lut::Gray;
    tags(
        &mut directory,
        width,
        height,
        bits,
        samples,
        photo,
        sample_format,
        alpha,
        offsets[0],
        bytes_per_page,
        description,
        x_resolution.clone(),
        y_resolution.clone(),
        colormap,
        has_colormap,
        Some(metadata),
    )?;
    directory.finish()?;
    for &offset in &offsets[1..] {
        let mut directory = tiff.image_directory()?;
        tags(
            &mut directory,
            width,
            height,
            bits,
            samples,
            photo,
            sample_format,
            alpha,
            offset,
            bytes_per_page,
            description,
            x_resolution.clone(),
            y_resolution.clone(),
            colormap,
            has_colormap,
            None,
        )?;
        directory.finish()?;
    }
    Ok(())
}

pub fn save_rgb16_tiff(path: &Path, channels: [Option<&Stack>; 4]) -> FileResult<()> {
    let reference = channels
        .iter()
        .flatten()
        .next()
        .copied()
        .ok_or("请至少选择一个 16 位灰度通道。")?;
    let (width, height) = reference.frame(0).dimensions();
    let pages = reference.frames().len();
    for stack in channels.iter().flatten() {
        if !matches!(stack.frame(0).pixels(), Pixels::Gray16(_)) {
            return Err("彩色 TIFF 需要 16 位灰度通道。".into());
        }
        if stack.frame(0).dimensions() != (width, height) || stack.frames().len() != pages {
            return Err("通道的尺寸和切片数量必须一致。".into());
        }
        if stack.scale != reference.scale {
            return Err("通道的空间标定必须一致。".into());
        }
    }
    let components = if channels[3].is_some() { 4 } else { 3 };
    let samples = width
        .checked_mul(height)
        .and_then(|n| n.checked_mul(components))
        .filter(|&n| n <= MAX_STACK_BYTES / 2)
        .ok_or("合成切片超过 768 MiB 的工作区上限。")?;
    let unit = reference.scale.unit.replace(['μ', 'µ'], "u");
    if !unit.is_ascii() || unit.chars().any(char::is_control) {
        return Err("TIFF 标定单位请使用英文字母或常见半角符号，例如 um。".into());
    }
    let description = format!(
        "ImageJ={}\nunit={}\nspacing={}\n",
        env!("CARGO_PKG_VERSION"),
        unit,
        reference.scale.pixel_depth
    );
    let x_resolution = resolution(reference.scale.pixel_width)?;
    let y_resolution = resolution(reference.scale.pixel_height)?;
    let (w, h) = (u32::try_from(width)?, u32::try_from(height)?);
    write_file(path, |file| {
        let mut writer = BufWriter::new(file);
        let mut tiff = TiffEncoder::new(&mut writer)?;
        for page in 0..pages {
            let planes: Vec<Option<&[u16]>> = channels[..components]
                .iter()
                .map(|channel| {
                    channel.map(|stack| {
                        let Pixels::Gray16(values) = stack.frame(page).pixels() else {
                            unreachable!()
                        };
                        values.as_slice()
                    })
                })
                .collect();
            let mut pixels = Vec::with_capacity(samples);
            for i in 0..width * height {
                for plane in &planes {
                    pixels.push(plane.map_or(0, |data| data[i]));
                }
            }
            macro_rules! write_color_page {
                ($kind:ty,$alpha:expr) => {{
                    let mut image = tiff.new_image::<$kind>(w, h)?;
                    let tags = image.encoder();
                    tags.write_tag(Tag::Software, "ImageJ Rust")?;
                    tags.write_tag(Tag::ImageDescription, description.as_str())?;
                    tags.write_tag(Tag::ResolutionUnit, ResolutionUnit::None)?;
                    tags.write_tag(Tag::XResolution, x_resolution.clone())?;
                    tags.write_tag(Tag::YResolution, y_resolution.clone())?;
                    if $alpha {
                        tags.write_tag(Tag::ExtraSamples, &[2u16][..])?;
                    }
                    image.write_data(&pixels)?;
                }};
            }
            if components == 4 {
                write_color_page!(colortype::RGBA16, true);
            } else {
                write_color_page!(colortype::RGB16, false);
            }
        }
        writer.flush()?;
        Ok(())
    })
}

pub fn save_rgb16_png(path: &Path, channels: [Option<(&Stack, usize)>; 4]) -> FileResult<()> {
    let (reference, page) = channels
        .iter()
        .flatten()
        .next()
        .copied()
        .ok_or("请至少选择一个 16 位灰度通道。")?;
    if page >= reference.frames().len() {
        return Err("通道切片编号无效。".into());
    }
    let (width, height) = reference.frame(page).dimensions();
    for (stack, page) in channels.iter().flatten() {
        if *page >= stack.frames().len() {
            return Err("通道切片编号无效。".into());
        }
        if !matches!(stack.frame(*page).pixels(), Pixels::Gray16(_)) {
            return Err("彩色 PNG 需要 16 位灰度通道。".into());
        }
        if stack.frame(*page).dimensions() != (width, height) {
            return Err("通道图像的尺寸必须一致。".into());
        }
        if stack.scale != reference.scale {
            return Err("通道图像的空间标定必须一致。".into());
        }
    }
    let components = if channels[3].is_some() { 4 } else { 3 };
    let count = width
        .checked_mul(height)
        .and_then(|n| n.checked_mul(components))
        .filter(|&n| n <= MAX_STACK_BYTES / 2)
        .ok_or("合成图像超过 768 MiB 的工作区上限。")?;
    let planes: Vec<Option<&[u16]>> = channels[..components]
        .iter()
        .map(|channel| {
            channel.map(|(stack, page)| {
                let Pixels::Gray16(p) = stack.frame(page).pixels() else {
                    unreachable!()
                };
                p.as_slice()
            })
        })
        .collect();
    let mut pixels = Vec::with_capacity(count);
    for i in 0..width * height {
        for plane in &planes {
            pixels.push(plane.map_or(0, |p| p[i]));
        }
    }
    let kind = if components == 4 {
        ExtendedColorType::Rgba16
    } else {
        ExtendedColorType::Rgb16
    };
    write_file(path, |file| {
        image::codecs::png::PngEncoder::new(file).write_image(
            bytemuck::cast_slice(&pixels),
            u32::try_from(width)?,
            u32::try_from(height)?,
            kind,
        )?;
        Ok(())
    })
}

fn resolution(scale: f64) -> FileResult<Rational> {
    let reciprocal = 1.0 / scale;
    if !reciprocal.is_finite() || !(1.0 / u32::MAX as f64..=u32::MAX as f64).contains(&reciprocal) {
        return Err("空间标定数值超出 TIFF 分辨率标签可表达的范围。".into());
    }
    let d = (u32::MAX as f64 / reciprocal).min(1_000_000_000.0).floor() as u32;
    Ok(Rational {
        n: (reciprocal * f64::from(d)).round() as u32,
        d,
    })
}

pub fn export_png(path: &Path, frame: &Frame) -> FileResult<()> {
    let (data, format) = match frame.pixels() {
        Pixels::Gray8(p) => (p.as_slice(), ExtendedColorType::L8),
        Pixels::Gray16(p) => (bytemuck::cast_slice(p), ExtendedColorType::L16),
        Pixels::Rgb(p) => (p.as_slice(), ExtendedColorType::Rgb8),
        Pixels::Rgba(p) => (p.as_slice(), ExtendedColorType::Rgba8),
        Pixels::Gray32(_) => {
            return Err("PNG 无法保留 32 位浮点像素值，请另存为 TIFF。".into());
        }
    };
    let (w, h) = frame.dimensions();
    write_file(path, |mut file| {
        image::codecs::png::PngEncoder::new(&mut file).write_image(
            data,
            u32::try_from(w)?,
            u32::try_from(h)?,
            format,
        )?;
        Ok(())
    })
}
