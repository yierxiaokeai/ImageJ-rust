//! Rotation around the active image or area selection's center.
use crate::{
    lut::Lut,
    model::{Bounds, Frame, Pixels, Selection},
    resize::Interpolation,
};

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub degrees: f64,
    pub interpolation: Interpolation,
}

/// Translate an opaque display color to the corresponding image sample.
pub fn color_to_fill(
    frame: &Frame,
    lut: Lut,
    display: [f64; 2],
    color: [u8; 3],
) -> Result<[f64; 4], &'static str> {
    if frame.pixels().is_color() {
        return Ok([color[0] as f64, color[1] as f64, color[2] as f64, 255.0]);
    }
    if !display[0].is_finite() || !display[1].is_finite() || display[0] >= display[1] {
        return Err("当前显示范围无效，无法换算背景颜色。");
    }
    let index = (0..=255u8)
        .min_by_key(|&v| {
            let rgb = lut.color(v);
            (0..3)
                .map(|i| {
                    let d = rgb[i] as i32 - color[i] as i32;
                    d * d
                })
                .sum::<i32>()
        })
        .unwrap();
    let value = display[0] + f64::from(index) / 255.0 * (display[1] - display[0]);
    Ok([value, 0.0, 0.0, 0.0])
}

/// ImageJ enlarges the rectangular canvas to the rounded bounds of the
/// rotated selection, then centers the source in the enlarged canvas.
pub fn enlarged_dimensions(
    width: usize,
    height: usize,
    degrees: f64,
) -> Result<(usize, usize), &'static str> {
    if width == 0 || height == 0 || !degrees.is_finite() {
        return Err("旋转画布尺寸或角度无效。");
    }
    let center_x = width as f64 / 2.0;
    let center_y = height as f64 / 2.0;
    let theta = -degrees.to_radians();
    let mut xmin = f64::INFINITY;
    let mut xmax = f64::NEG_INFINITY;
    let mut ymin = f64::INFINITY;
    let mut ymax = f64::NEG_INFINITY;
    for (x, y) in [
        (0.0, 0.0),
        (width as f64, 0.0),
        (width as f64, height as f64),
        (0.0, height as f64),
    ] {
        let dx = x - center_x;
        let dy = center_y - y;
        let radius = dx.hypot(dy);
        let a = dy.atan2(dx);
        let px = (center_x + radius * (a + theta).cos()) as f32 as f64;
        let py = (center_y - radius * (a + theta).sin()) as f32 as f64;
        xmin = xmin.min(px);
        xmax = xmax.max(px);
        ymin = ymin.min(py);
        ymax = ymax.max(py);
    }
    let w = (xmax - xmin).round().max(width as f64);
    let h = (ymax - ymin).round().max(height as f64);
    if !w.is_finite() || !h.is_finite() || w > 100000.0 || h > 100000.0 {
        return Err("旋转后的画布尺寸过大。");
    }
    Ok((w as usize, h as usize))
}

pub fn pad_center(source: &Frame, width: usize, height: usize) -> Result<Frame, &'static str> {
    pad_center_with_fill(source, width, height, [0.0; 4])
}

pub fn pad_center_with_fill(
    source: &Frame,
    width: usize,
    height: usize,
    fill: [f64; 4],
) -> Result<Frame, &'static str> {
    if fill.iter().any(|v| !v.is_finite()) {
        return Err("旋转背景值必须为有限数值。");
    }
    let (sw, sh) = source.dimensions();
    if width < sw || height < sh {
        return Err("旋转画布不能小于原图。");
    }
    let count = width.checked_mul(height).ok_or("旋转后的画布尺寸过大。")?;
    let bytes = count
        .checked_mul(source.pixels().bytes() / (sw * sh))
        .ok_or("旋转后的画布尺寸过大。")?;
    if bytes > 768 * 1024 * 1024 {
        return Err("旋转后的图像超过 768 MiB。");
    }
    let ox = (width - sw) / 2;
    let oy = (height - sh) / 2;
    fn copy<T: Copy>(
        input: &[T],
        width: usize,
        height: usize,
        sw: usize,
        sh: usize,
        stride: usize,
        ox: usize,
        oy: usize,
        fill: &[T],
    ) -> Vec<T> {
        let mut out = Vec::with_capacity(width * height * stride);
        for _ in 0..width * height {
            out.extend_from_slice(fill);
        }
        for y in 0..sh {
            let from = y * sw * stride;
            let to = ((y + oy) * width + ox) * stride;
            out[to..to + sw * stride].copy_from_slice(&input[from..from + sw * stride]);
        }
        out
    }
    let f8 = fill.map(|v| v.clamp(0.0, 255.0) as u8);
    let f16 = fill[0].clamp(0.0, 65535.0) as u16;
    let f32 = fill[0] as f32;
    let pixels = match source.pixels() {
        Pixels::Gray8(p) => Pixels::Gray8(copy(p, width, height, sw, sh, 1, ox, oy, &f8[..1])),
        Pixels::Gray16(p) => Pixels::Gray16(copy(p, width, height, sw, sh, 1, ox, oy, &[f16])),
        Pixels::Gray32(p) => Pixels::Gray32(copy(p, width, height, sw, sh, 1, ox, oy, &[f32])),
        Pixels::Rgb(p) => Pixels::Rgb(copy(p, width, height, sw, sh, 3, ox, oy, &f8[..3])),
        Pixels::Rgba(p) => Pixels::Rgba(copy(p, width, height, sw, sh, 4, ox, oy, &f8)),
    };
    Frame::new(width, height, pixels)
}

fn cubic(x: f64) -> f64 {
    let x = x.abs();
    if x < 1.0 {
        x * x * (x * 1.5 - 2.5) + 1.0
    } else if x < 2.0 {
        -0.5 * x * x * x + 2.5 * x * x - 4.0 * x + 2.0
    } else {
        0.0
    }
}

fn mix(a: f64, b: f64, t: f64, nan_aware: bool) -> f64 {
    if nan_aware && a.is_nan() && t >= 0.5 {
        b
    } else if nan_aware && b.is_nan() && t < 0.5 {
        a
    } else {
        a + t * (b - a)
    }
}

fn sample(
    data: &[f32],
    w: usize,
    h: usize,
    x: f64,
    y: f64,
    method: Interpolation,
    nan_aware: bool,
    background: f64,
) -> f64 {
    let bilinear = |x: f64, y: f64| {
        if w == 1 || h == 1 {
            let x = x.clamp(0.0, (w - 1) as f64);
            let y = y.clamp(0.0, (h - 1) as f64);
            let x0 = x.floor() as usize;
            let x1 = (x0 + 1).min(w - 1);
            let y0 = y.floor() as usize;
            let y1 = (y0 + 1).min(h - 1);
            let lo = mix(
                data[y0 * w + x0] as f64,
                data[y0 * w + x1] as f64,
                x - x0 as f64,
                nan_aware,
            );
            let hi = mix(
                data[y1 * w + x0] as f64,
                data[y1 * w + x1] as f64,
                x - x0 as f64,
                nan_aware,
            );
            return mix(lo, hi, y - y0 as f64, nan_aware);
        }
        let x = x.max(0.0).min(w as f64 - 1.001);
        let y = y.max(0.0).min(h as f64 - 1.001);
        let (ix, iy) = (x as usize, y as usize);
        let lo = mix(
            data[iy * w + ix] as f64,
            data[iy * w + ix + 1] as f64,
            x - ix as f64,
            nan_aware,
        );
        let hi = mix(
            data[(iy + 1) * w + ix] as f64,
            data[(iy + 1) * w + ix + 1] as f64,
            x - ix as f64,
            nan_aware,
        );
        mix(lo, hi, y - iy as f64, nan_aware)
    };
    if method == Interpolation::Bicubic {
        let x0 = x.floor() as isize;
        let y0 = y.floor() as isize;
        if x0 <= 0 || x0 >= w as isize - 2 || y0 <= 0 || y0 >= h as isize - 2 {
            return if x >= -1.0 && x < w as f64 && y >= -1.0 && y < h as f64 {
                bilinear(x, y)
            } else {
                background
            };
        }
        let mut result = 0.0;
        for j in 0..4 {
            let yy = y0 - 1 + j;
            let mut row = 0.0;
            for i in 0..4 {
                let xx = x0 - 1 + i;
                row += data[yy as usize * w + xx as usize] as f64 * cubic(x - xx as f64);
            }
            result += row * cubic(y - yy as f64);
        }
        return result;
    }
    if x < -0.01 || x >= w as f64 || y < -0.01 || y >= h as f64 {
        return background;
    }
    if method == Interpolation::Nearest {
        let ix = ((x + 0.5).max(0.0) as usize).min(w - 1);
        let iy = ((y + 0.5).max(0.0) as usize).min(h - 1);
        data[iy * w + ix] as f64
    } else {
        bilinear(x, y)
    }
}

pub fn frame(
    source: &Frame,
    selection: Option<&Selection>,
    options: Options,
) -> Result<Frame, &'static str> {
    frame_with_fill(source, selection, options, [0.0; 4])
}

pub fn frame_with_fill(
    source: &Frame,
    selection: Option<&Selection>,
    options: Options,
    fill: [f64; 4],
) -> Result<Frame, &'static str> {
    if !options.degrees.is_finite() {
        return Err("旋转角度必须为有限数值。");
    }
    let (w, h) = source.dimensions();
    let roi = selection.filter(|s| s.bounds().is_some());
    let bounds = roi
        .and_then(|s| s.bounds().cloned())
        .unwrap_or_else(|| Bounds::full(source));
    if bounds.width() == 0 || bounds.height() == 0 || bounds.x.end > w || bounds.y.end > h {
        return Err("选区超出图像范围。");
    }
    if options.degrees % 360.0 == 0.0 && source.pixels().is_color() {
        return Ok(source.clone());
    }
    let center_x = bounds.x.start as f64 + (bounds.width() - 1) as f64 / 2.0;
    let center_y = bounds.y.start as f64 + (bounds.height() - 1) as f64 / 2.0;
    let theta = -options.degrees.to_radians();
    let (sin, cos) = theta.sin_cos();
    let tmp1 = center_y * sin - center_x * cos;
    let tmp2 = -center_x * sin - center_y * cos;
    let channels = match source.pixels() {
        Pixels::Rgb(_) => 3,
        Pixels::Rgba(_) => 4,
        _ => 1,
    };
    let nan_aware = matches!(source.pixels(), Pixels::Gray32(_));
    if fill.iter().any(|v| !v.is_finite()) {
        return Err("旋转背景值必须为有限数值。");
    }
    let mut out = source.clone();
    for channel in 0..channels {
        let data: Vec<f32> = match source.pixels() {
            Pixels::Gray8(p) => p.iter().map(|&v| v as f32).collect(),
            Pixels::Gray16(p) => p.iter().map(|&v| v as f32).collect(),
            Pixels::Gray32(p) => p.clone(),
            Pixels::Rgb(p) => p.chunks_exact(3).map(|p| p[channel] as f32).collect(),
            Pixels::Rgba(p) => p.chunks_exact(4).map(|p| p[channel] as f32).collect(),
        };
        for y in bounds.y.clone() {
            for x in bounds.x.clone() {
                if roi.is_some_and(|s| !s.contains(x, y)) {
                    continue;
                }
                let sx = x as f64 * cos + (tmp1 - y as f64 * sin + center_x);
                let sy = x as f64 * sin + (tmp2 + y as f64 * cos + center_y);
                let background = match source.pixels() {
                    Pixels::Gray8(_) => (fill[0].clamp(0.0, 255.0) as u8) as f64,
                    Pixels::Gray16(_) => (fill[0].clamp(0.0, 65535.0) as u16) as f64,
                    Pixels::Gray32(_) => (fill[0] as f32) as f64,
                    Pixels::Rgb(_) | Pixels::Rgba(_) => {
                        (fill[channel].clamp(0.0, 255.0) as u8) as f64
                    }
                };
                let v = sample(
                    &data,
                    w,
                    h,
                    sx,
                    sy,
                    options.interpolation,
                    nan_aware,
                    background,
                );
                let i = y * w + x;
                match &mut out.pixels {
                    Pixels::Gray8(p) => p[i] = (v + 0.5).clamp(0.0, 255.0) as u8,
                    Pixels::Gray16(p) => p[i] = (v + 0.5).clamp(0.0, 65535.0) as u16,
                    Pixels::Gray32(p) => p[i] = v as f32,
                    Pixels::Rgb(p) => p[i * 3 + channel] = (v + 0.5).clamp(0.0, 255.0) as u8,
                    Pixels::Rgba(p) => p[i * 4 + channel] = (v + 0.5).clamp(0.0, 255.0) as u8,
                }
            }
        }
    }
    Ok(out)
}
