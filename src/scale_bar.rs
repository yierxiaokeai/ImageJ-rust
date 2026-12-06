//! Geometry and calibration for image scale bars.
use crate::{
    lut::Lut,
    model::{Calibration, Frame, Pixels},
};
use ab_glyph::{Font, FontArc, PxScale, ScaleFont, point};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orientation {
    Horizontal,
    Vertical,
}

impl Orientation {
    pub const ALL: [Self; 2] = [Self::Horizontal, Self::Vertical];
    pub fn label(self) -> &'static str {
        match self {
            Self::Horizontal => "水平",
            Self::Vertical => "垂直",
        }
    }
}

/// Geometry is expressed in source-image pixels, independent of screen zoom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarLength {
    pub pixels: usize,
    /// Physical length represented after rounding to whole source pixels.
    pub represented: f64,
    pub requested: f64,
}

/// Present a physical measurement with twelve significant digits.
pub fn format_length(value: f64) -> String {
    if value == 0.0 {
        return "0".into();
    }
    let exponent = value.abs().log10().floor() as i32;
    if !(-6..12).contains(&exponent) {
        let s = format!("{value:.11e}");
        let (mantissa, exponent) = s.split_once('e').unwrap();
        return format!(
            "{}e{}",
            mantissa.trim_end_matches('0').trim_end_matches('.'),
            exponent
        );
    }
    let decimals = (11 - exponent).max(0) as usize;
    let s = format!("{value:.decimals$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        s
    }
}

/// ImageJ rounds physical length to whole pixels; return the represented
/// length too, so the caller can disclose quantization.
pub fn bar_length(
    scale: &Calibration,
    orientation: Orientation,
    requested: f64,
    image_extent: usize,
) -> Result<BarLength, &'static str> {
    let pixel_size = match orientation {
        Orientation::Horizontal => scale.pixel_width,
        Orientation::Vertical => scale.pixel_height,
    };
    if !pixel_size.is_finite() || pixel_size <= 0.0 || scale.unit.trim().is_empty() {
        return Err("请先设置有效的空间标定和单位。");
    }
    if !requested.is_finite() || requested <= 0.0 {
        return Err("比例尺长度须为大于零的有限数值。");
    }
    let pixels = (requested / pixel_size).round();
    if !pixels.is_finite() || pixels < 1.0 {
        return Err("比例尺长度小于半个像素，请选择更长的长度。");
    }
    if pixels > image_extent as f64 {
        return Err("比例尺长度超过图像尺寸。");
    }
    let pixels = pixels as usize;
    let represented = pixels as f64 * pixel_size;
    if !represented.is_finite() {
        return Err("比例尺实际长度超出可表示范围。");
    }
    Ok(BarLength {
        pixels,
        represented,
        requested,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    UpperLeft,
    UpperRight,
    LowerLeft,
    LowerRight,
}

impl Corner {
    pub const ALL: [Self; 4] = [
        Self::UpperLeft,
        Self::UpperRight,
        Self::LowerLeft,
        Self::LowerRight,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::UpperLeft => "左上",
            Self::UpperRight => "右上",
            Self::LowerLeft => "左下",
            Self::LowerRight => "右下",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Options {
    pub length: f64,
    pub orientation: Orientation,
    pub thickness: usize,
    pub font_size: f32,
    pub corner: Corner,
    pub foreground: [u8; 3],
    pub background: Option<[u8; 3]>,
    pub show_label: bool,
}

/// Render a publication copy at source resolution. The output is RGBA and
/// deliberately leaves the source measurement data unchanged.
pub fn render(
    frame: &Frame,
    scale: &Calibration,
    display: [f64; 2],
    lut: Lut,
    options: &Options,
) -> Result<(Frame, BarLength), &'static str> {
    let (width, height) = frame.dimensions();
    let horizontal = options.orientation == Orientation::Horizontal;
    let length = bar_length(
        scale,
        options.orientation,
        options.length,
        if horizontal { width } else { height },
    )?;
    if options.thickness == 0
        || options.thickness > if horizontal { height } else { width }
        || !options.font_size.is_finite()
        || !(4.0..=512.0).contains(&options.font_size)
    {
        return Err("比例尺线宽或字体大小无效。");
    }
    if !display[0].is_finite() || !display[1].is_finite() || display[0] >= display[1] {
        return Err("当前显示范围无效，无法生成比例尺图片。");
    }
    let label = format!(
        "{} {}",
        format_length(length.represented),
        scale.unit.trim()
    );
    let primary = FontArc::try_from_slice(epaint_default_fonts::UBUNTU_LIGHT)
        .map_err(|_| "无法加载比例尺字体。")?;
    let fallback = FontArc::try_from_slice(include_bytes!("../assets/ImageJ-UI-Chinese.otf"))
        .map_err(|_| "无法加载比例尺字体。")?;
    let font = if label
        .chars()
        .all(|c| c.is_whitespace() || primary.glyph_id(c).0 != 0)
    {
        primary
    } else {
        fallback
    };
    let scaled = font.as_scaled(PxScale::from(options.font_size));
    let text_width = if options.show_label {
        let mut previous = None;
        let mut advance = 0.0;
        for c in label.chars() {
            let id = scaled.glyph_id(c);
            if id.0 == 0 && !c.is_whitespace() {
                return Err("当前字体不支持比例尺单位中的字符。");
            }
            if let Some(prev) = previous {
                advance += scaled.kern(prev, id);
            }
            advance += scaled.h_advance(id);
            previous = Some(id);
        }
        advance.ceil() as usize
    } else {
        0
    };
    let text_height = if options.show_label {
        scaled.height().ceil() as usize
    } else {
        0
    };
    let margin = ((width + height) / 100).max(2);
    let gap = if options.show_label {
        (options.font_size / 5.0).ceil() as usize
    } else {
        0
    };
    let padding = if options.background.is_some() {
        (length.pixels / 20).max(2)
    } else {
        0
    };
    let content_length = length.pixels.max(text_width);
    let across = options
        .thickness
        .checked_add(gap)
        .and_then(|v| v.checked_add(text_height))
        .and_then(|v| v.checked_add(2 * padding))
        .ok_or("比例尺尺寸过大。")?;
    let along = content_length
        .checked_add(2 * padding)
        .ok_or("比例尺尺寸过大。")?;
    let (box_width, box_height) = if horizontal {
        (along, across)
    } else {
        (across, along)
    };
    if box_width + 2 * margin > width || box_height + 2 * margin > height {
        return Err("图像太小，无法完整放下比例尺及其文字；请减小长度或字体。");
    }
    let x = match options.corner {
        Corner::UpperLeft | Corner::LowerLeft => margin,
        _ => width - margin - box_width,
    };
    let y = match options.corner {
        Corner::UpperLeft | Corner::UpperRight => margin,
        _ => height - margin - box_height,
    };
    let mut pixels = Vec::with_capacity(width * height * 4);
    for i in 0..width * height {
        let rgba = if let Some(rgba) = frame.pixels().color(i) {
            rgba
        } else {
            let value = frame.pixels().value(i);
            let rgb = if value.is_finite() {
                let index = ((value - display[0]) / (display[1] - display[0]) * 255.0)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                lut.color(index)
            } else {
                [43, 30, 58]
            };
            [rgb[0], rgb[1], rgb[2], 255]
        };
        pixels.extend_from_slice(&rgba);
    }
    let mut blend = |px: usize, py: usize, rgb: [u8; 3], alpha: f32| {
        let index = (py * width + px) * 4;
        let a = alpha.clamp(0.0, 1.0);
        let original_alpha = pixels[index + 3] as f32 / 255.0;
        let out_alpha = a + original_alpha * (1.0 - a);
        if out_alpha > 0.0 {
            for c in 0..3 {
                pixels[index + c] = ((rgb[c] as f32 * a
                    + pixels[index + c] as f32 * original_alpha * (1.0 - a))
                    / out_alpha)
                    .round() as u8;
            }
        }
        pixels[index + 3] = (out_alpha * 255.0).round() as u8;
    };
    if let Some(bg) = options.background {
        for yy in y..y + box_height {
            for xx in x..x + box_width {
                blend(xx, yy, bg, 1.0);
            }
        }
    }
    let (bar_x, bar_y, bar_width, bar_height) = if horizontal {
        (
            x + padding + (content_length - length.pixels) / 2,
            y + padding,
            length.pixels,
            options.thickness,
        )
    } else {
        (
            x + padding,
            y + padding + (content_length - length.pixels) / 2,
            options.thickness,
            length.pixels,
        )
    };
    for yy in bar_y..bar_y + bar_height {
        for xx in bar_x..bar_x + bar_width {
            blend(xx, yy, options.foreground, 1.0);
        }
    }
    if options.show_label {
        let mut caret = 0.0f32;
        let baseline = scaled.ascent();
        let mut previous = None;
        for c in label.chars() {
            let id = scaled.glyph_id(c);
            if let Some(prev) = previous {
                caret += scaled.kern(prev, id);
            }
            let glyph = id.with_scale_and_position(options.font_size, point(caret, baseline));
            if let Some(outline) = font.outline_glyph(glyph) {
                let bounds = outline.px_bounds();
                outline.draw(|gx, gy, coverage| {
                    let local_x = bounds.min.x as i32 + gx as i32;
                    let local_y = bounds.min.y as i32 + gy as i32;
                    let (px, py) = if horizontal {
                        (
                            (x + padding + (content_length - text_width) / 2) as i32 + local_x,
                            (bar_y + options.thickness + gap) as i32 + local_y,
                        )
                    } else {
                        (
                            (bar_x + options.thickness + gap + text_height) as i32 - 1 - local_y,
                            (y + padding + (content_length - text_width) / 2) as i32 + local_x,
                        )
                    };
                    if px >= 0 && py >= 0 && (px as usize) < width && (py as usize) < height {
                        blend(px as usize, py as usize, options.foreground, coverage);
                    }
                });
            }
            caret += scaled.h_advance(id);
            previous = Some(id);
        }
    }
    Ok((Frame::new(width, height, Pixels::Rgba(pixels))?, length))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_length_uses_axis_specific_calibration() {
        let scale = Calibration {
            pixel_width: 0.25,
            pixel_height: 0.5,
            pixel_depth: 1.0,
            unit: "μm".into(),
        };
        let horizontal = bar_length(&scale, Orientation::Horizontal, 20.0, 100).unwrap();
        let vertical = bar_length(&scale, Orientation::Vertical, 20.0, 100).unwrap();
        assert_eq!(horizontal.pixels, 80);
        assert_eq!(vertical.pixels, 40);
        assert_eq!(horizontal.represented, 20.0);
        assert_eq!(
            bar_length(&scale, Orientation::Horizontal, 1.12, 100)
                .unwrap()
                .represented,
            1.0
        );
    }

    #[test]
    fn length_labels_avoid_binary_rounding_artifacts() {
        assert_eq!(format_length(0.1 * 3.0), "0.3");
        assert_eq!(format_length(1000.0), "1000");
        assert_eq!(format_length(1e-9), "1e-9");
        assert_eq!(format_length(1e12), "1e12");
    }

    #[test]
    fn reject_unusable_lengths_and_invalid_calibration() {
        let mut scale = Calibration::default();
        assert!(bar_length(&scale, Orientation::Horizontal, 0.1, 100).is_err());
        assert!(bar_length(&scale, Orientation::Horizontal, 101.0, 100).is_err());
        assert!(bar_length(&scale, Orientation::Horizontal, f64::NAN, 100).is_err());
        scale.pixel_width = 0.0;
        assert!(bar_length(&scale, Orientation::Horizontal, 10.0, 100).is_err());
    }

    #[test]
    fn annotated_copy_keeps_source_and_uses_full_resolution() {
        let source = Frame::new(200, 100, Pixels::Gray16(vec![1000; 20000])).unwrap();
        let scale = Calibration {
            pixel_width: 0.25,
            pixel_height: 0.5,
            pixel_depth: 1.0,
            unit: "μm".into(),
        };
        let options = Options {
            length: 20.0,
            orientation: Orientation::Horizontal,
            thickness: 3,
            font_size: 12.0,
            corner: Corner::LowerRight,
            foreground: [255; 3],
            background: Some([0; 3]),
            show_label: true,
        };
        let (result, length) = render(&source, &scale, [0.0, 2000.0], Lut::Gray, &options).unwrap();
        assert_eq!(length.pixels, 80);
        let Pixels::Rgba(pixels) = result.pixels() else {
            panic!("RGBA expected")
        };
        if let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") {
            image::save_buffer(
                std::path::Path::new(&dir).join("scale-bar-preview.png"),
                pixels,
                200,
                100,
                image::ColorType::Rgba8,
            )
            .unwrap();
        }
        assert_eq!(&pixels[..4], &[128, 128, 128, 255]);
        let whites = pixels
            .chunks_exact(4)
            .filter(|p| p[..3] == [255, 255, 255])
            .count();
        assert!(whites >= 80 * 3);
        assert!(matches!(source.pixels(), Pixels::Gray16(p) if p.iter().all(|&v| v == 1000)));
        let too_large = Options {
            length: 200.0,
            ..options
        };
        assert!(render(&source, &scale, [0.0, 2000.0], Lut::Gray, &too_large).is_err());
    }

    #[test]
    fn vertical_bar_uses_height_calibration_and_rotates_label() {
        let source = Frame::new(200, 100, Pixels::Gray8(vec![128; 20000])).unwrap();
        let scale = Calibration {
            pixel_width: 0.25,
            pixel_height: 0.5,
            pixel_depth: 1.0,
            unit: "µm".into(),
        };
        let options = Options {
            length: 20.0,
            orientation: Orientation::Vertical,
            thickness: 3,
            font_size: 12.0,
            corner: Corner::UpperLeft,
            foreground: [255; 3],
            background: Some([0; 3]),
            show_label: true,
        };
        let (result, length) = render(&source, &scale, [0.0, 255.0], Lut::Gray, &options).unwrap();
        assert_eq!(length.pixels, 40);
        let Pixels::Rgba(pixels) = result.pixels() else {
            panic!("RGBA expected")
        };
        for y in 5..45 {
            for x in 5..8 {
                assert_eq!(
                    &pixels[(y * 200 + x) * 4..(y * 200 + x) * 4 + 3],
                    &[255, 255, 255]
                );
            }
        }
        if let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") {
            image::save_buffer(
                std::path::Path::new(&dir).join("scale-bar-vertical-preview.png"),
                pixels,
                200,
                100,
                image::ColorType::Rgba8,
            )
            .unwrap();
        }
    }
}
