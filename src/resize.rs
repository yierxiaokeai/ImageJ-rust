use crate::model::{Bounds, Frame, Pixels, Selection, Stack};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interpolation {
    Nearest,
    Bilinear,
    Bicubic,
}
impl Interpolation {
    pub const ALL: [Self; 3] = [Self::Nearest, Self::Bilinear, Self::Bicubic];
    pub fn label(self) -> &'static str {
        match self {
            Self::Nearest => "最近邻",
            Self::Bilinear => "双线性",
            Self::Bicubic => "双三次",
        }
    }
    fn kernel_size(self) -> usize {
        match self {
            Self::Nearest => 1,
            Self::Bilinear => 2,
            Self::Bicubic => 4,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Options {
    pub width: usize,
    pub height: usize,
    pub interpolation: Interpolation,
    pub average: bool,
}

pub fn stack(
    source: &Stack,
    roi: Option<&Selection>,
    options: Options,
) -> Result<Stack, &'static str> {
    let (source_width, source_height) = source.frame(0).dimensions();
    let bounds = roi
        .and_then(Selection::bounds)
        .cloned()
        .unwrap_or_else(|| Bounds::full(source.frame(0)));
    if bounds.x.end > source_width
        || bounds.y.end > source_height
        || bounds.width() == 0
        || bounds.height() == 0
    {
        return Err("选区超出图像范围。");
    }
    let bytes_per_pixel = source.frame(0).pixels().bytes() / (source_width * source_height);
    let size = options
        .width
        .checked_mul(options.height)
        .and_then(|n| n.checked_mul(bytes_per_pixel))
        .and_then(|n| n.checked_mul(source.frames().len()))
        .ok_or("图像尺寸过大。")?;
    if options.width == 0
        || options.height == 0
        || options.width > 100000
        || options.height > 100000
        || size > 768 * 1024 * 1024
    {
        return Err("图像尺寸无效或输出超过 768 MiB。");
    }
    let method = if source.frames().len() > 1 && (source_width == 1 || source_height == 1) {
        Interpolation::Nearest
    } else {
        options.interpolation
    };
    let frames = source
        .frames()
        .iter()
        .map(|frame| {
            frame_resize(
                frame,
                &bounds,
                options.width,
                options.height,
                method,
                options.average,
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut scale = source.scale.clone();
    if scale.pixel_width != 1.0
        || scale.pixel_height != 1.0
        || scale.pixel_depth != 1.0
        || scale.unit != "px"
    {
        scale.pixel_width *= bounds.width() as f64 / options.width as f64;
        scale.pixel_height *= bounds.height() as f64 / options.height as f64;
    }
    let mut result = Stack::new(frames, scale)?;
    result.set_axes(source.axes())?;
    Ok(result)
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

fn blend(a: f64, b: f64, t: f64, nan_aware: bool) -> f64 {
    if nan_aware && a.is_nan() && t >= 0.5 {
        b
    } else if nan_aware && b.is_nan() && t < 0.5 {
        a
    } else {
        a + t * (b - a)
    }
}

fn bilinear(data: &[f32], w: usize, h: usize, x: f64, y: f64, nan_aware: bool) -> f64 {
    let x = x.max(0.0).min(w as f64 - 1.001);
    let y = y.max(0.0).min(h as f64 - 1.001);
    let (ix, iy) = (x as usize, y as usize);
    let (fx, fy) = (x - ix as f64, y - iy as f64);
    let lower = blend(
        f64::from(data[iy * w + ix]),
        f64::from(data[iy * w + ix + 1]),
        fx,
        nan_aware,
    );
    let upper = blend(
        f64::from(data[(iy + 1) * w + ix]),
        f64::from(data[(iy + 1) * w + ix + 1]),
        fx,
        nan_aware,
    );
    blend(lower, upper, fy, nan_aware)
}

fn interpolate(
    data: &[f32],
    w: usize,
    h: usize,
    dw: usize,
    dh: usize,
    method: Interpolation,
    nan_aware: bool,
) -> Vec<f64> {
    if w == dw && h == dh {
        return data.iter().map(|&v| f64::from(v)).collect();
    }
    if (w == 1 || h == 1) && method != Interpolation::Nearest {
        let vertical = w == 1;
        let (length, target) = if vertical { (h, dh) } else { (w, dw) };
        let scale = (length - 1) as f64 / (target - 1) as f64;
        let mut line = Vec::with_capacity(target);
        for i in 0..target {
            let coord = i as f64 * scale;
            let first = (coord as usize).min(length - 1);
            let next = (first + 1).min(length - 1);
            let t = coord - first as f64;
            line.push(
                ((1.0 - t) * f64::from(data[first]) + t * f64::from(data[next])) as f32 as f64,
            );
        }
        return (0..dh)
            .flat_map(|y| {
                (0..dw).map({
                    let line = &line;
                    move |x| line[if vertical { y } else { x }]
                })
            })
            .collect();
    }
    let (sx, sy) = (dw as f64 / w as f64, dh as f64 / h as f64);
    let (cx, cy) = (
        dw as f64 / 2.0
            + if method != Interpolation::Nearest && dw != w {
                sx / 4.0
            } else {
                0.0
            },
        dh as f64 / 2.0
            + if method != Interpolation::Nearest && dh != h {
                sy / 4.0
            } else {
                0.0
            },
    );
    let mut out = Vec::with_capacity(dw * dh);
    for y in 0..dh {
        for x in 0..dw {
            let px = (x as f64 - cx) / sx + w as f64 / 2.0;
            let py = (y as f64 - cy) / sy + h as f64 / 2.0;
            let value = match method {
                Interpolation::Nearest => {
                    data[(py as usize).min(h - 1) * w + (px as usize).min(w - 1)] as f64
                }
                _ if w == 1 || h == 1 => {
                    // ImageJ's Scale command disables interpolation for a one-pixel source dimension.
                    data[(py as usize).min(h - 1) * w + (px as usize).min(w - 1)] as f64
                }
                Interpolation::Bilinear => bilinear(data, w, h, px, py, nan_aware),
                Interpolation::Bicubic => {
                    let (x0, y0) = (px.floor() as isize, py.floor() as isize);
                    if x0 <= 0 || x0 >= w as isize - 2 || y0 <= 0 || y0 >= h as isize - 2 {
                        if px >= -1.0 && px < w as f64 && py >= -1.0 && py < h as f64 {
                            bilinear(data, w, h, px, py, nan_aware)
                        } else {
                            0.0
                        }
                    } else {
                        let mut q = 0.0;
                        for j in 0..4 {
                            let yy = y0 - 1 + j;
                            let mut p = 0.0;
                            for i in 0..4 {
                                let xx = x0 - 1 + i;
                                p += f64::from(data[yy as usize * w + xx as usize])
                                    * cubic(px - xx as f64);
                            }
                            q += p * cubic(py - yy as f64);
                        }
                        q
                    }
                }
            };
            out.push(value);
        }
    }
    out
}

fn downsize(
    data: &[f32],
    w: usize,
    h: usize,
    target: usize,
    horizontal: bool,
    method: Interpolation,
) -> Vec<f32> {
    let src_size = if horizontal { w } else { h };
    let scale = src_size as f64 / target as f64;
    let kernel = method.kernel_size();
    let src_index = |d: f64| -0.5 + (d + 0.5) * scale;
    let start = (1e-8 + src_index(-0.5 * kernel as f64)).ceil().max(0.0) as usize;
    let end = ((1e-8 + src_index(target as f64 - 1.0 + 0.5 * kernel as f64)).floor() as usize)
        .min(src_size - 1);
    let mut table = vec![vec![(usize::MAX, 0.0f32); kernel]; end - start + 1];
    for dst in 0..target {
        let lo = (1e-8 + src_index(dst as f64 - 0.5 * kernel as f64)).ceil() as isize;
        let hi = (-1e-8 + src_index(dst as f64 + 0.5 * kernel as f64)).floor() as isize;
        let mut sum = 0.0f64;
        for src in lo..=hi {
            let s = src.clamp(0, src_size as isize - 1) as usize;
            let dst_index = (src as f64 + 0.5) / scale - 0.5;
            let distance = dst as f64 - dst_index;
            let weight = match method {
                Interpolation::Nearest => 1.0f32,
                Interpolation::Bilinear => 1.0 - (distance.abs() as f32),
                Interpolation::Bicubic => cubic(distance) as f32,
            };
            sum += f64::from(weight);
            let row = &mut table[s - start];
            let slot = row
                .iter_mut()
                .find(|entry| entry.0 == usize::MAX || entry.0 == dst)
                .expect("downsize kernel capacity");
            slot.0 = dst;
            slot.1 += weight;
        }
        let low = lo.clamp(start as isize, end as isize) as usize;
        let high = hi.clamp(start as isize, end as isize) as usize;
        for s in low..=high {
            for entry in &mut table[s - start] {
                if entry.0 == dst {
                    entry.1 = (f64::from(entry.1) / sum) as f32;
                }
            }
        }
    }
    let (dw, dh) = if horizontal { (target, h) } else { (w, target) };
    let mut out = vec![0.0f32; dw * dh];
    for line in 0..if horizontal { h } else { w } {
        for src in start..=end {
            let value = if horizontal {
                data[line * w + src]
            } else {
                data[src * w + line]
            };
            for &(dst, weight) in &table[src - start] {
                let dst = if dst == usize::MAX { 0 } else { dst };
                let index = if horizontal {
                    line * dw + dst
                } else {
                    dst * dw + line
                };
                out[index] += value * weight;
            }
        }
    }
    out
}

fn frame_resize(
    frame: &Frame,
    bounds: &Bounds,
    dw: usize,
    dh: usize,
    method: Interpolation,
    average: bool,
) -> Result<Frame, &'static str> {
    let (source_w, _) = frame.dimensions();
    let (w, h) = (bounds.width(), bounds.height());
    let (components, stride) = match frame.pixels() {
        Pixels::Rgb(_) => (3, 3),
        Pixels::Rgba(_) => (4, 4),
        _ => (1, 1),
    };
    let mut result = vec![0.0f64; dw * dh * components];
    let output_from_float = matches!(frame.pixels(), Pixels::Gray32(_))
        || average && (dw < w || dh < h)
        || (w == 1 || h == 1) && method != Interpolation::Nearest;
    for channel in 0..components {
        let mut data = Vec::with_capacity(w * h);
        for y in bounds.y.clone() {
            for x in bounds.x.clone() {
                let i = y * source_w + x;
                data.push(match frame.pixels() {
                    Pixels::Gray8(p) => p[i] as f32,
                    Pixels::Gray16(p) => p[i] as f32,
                    Pixels::Gray32(p) => p[i],
                    Pixels::Rgb(p) | Pixels::Rgba(p) => p[i * stride + channel] as f32,
                });
            }
        }
        let (mut sw, mut sh) = (w, h);
        let mut converted_float = matches!(frame.pixels(), Pixels::Gray32(_));
        if average && (dw < w || dh < h) {
            converted_float = true;
            if dw < sw {
                data = downsize(&data, sw, sh, dw, true, method);
                sw = dw;
            }
            if dh < sh {
                data = downsize(&data, sw, sh, dh, false, method);
                sh = dh;
            }
        }
        let output = interpolate(&data, sw, sh, dw, dh, method, converted_float);
        for (i, v) in output.into_iter().enumerate() {
            result[i * components + channel] = v;
        }
    }
    let pixels = match frame.pixels() {
        Pixels::Gray8(_) => Pixels::Gray8(
            result
                .into_iter()
                .map(|v| {
                    if output_from_float {
                        ((v as f32) + 0.5).clamp(0.0, 255.0) as u8
                    } else {
                        (v + 0.5).clamp(0.0, 255.0) as u8
                    }
                })
                .collect(),
        ),
        Pixels::Gray16(_) => Pixels::Gray16(
            result
                .into_iter()
                .map(|v| {
                    if output_from_float {
                        ((v as f32) + 0.5).clamp(0.0, 65535.0) as u16
                    } else {
                        (v + 0.5).clamp(0.0, 65535.0) as u16
                    }
                })
                .collect(),
        ),
        Pixels::Gray32(_) => Pixels::Gray32(result.into_iter().map(|v| v as f32).collect()),
        Pixels::Rgb(_) => Pixels::Rgb(
            result
                .into_iter()
                .map(|v| {
                    if output_from_float {
                        ((v as f32) + 0.5).clamp(0.0, 255.0) as u8
                    } else {
                        (v + 0.5).clamp(0.0, 255.0) as u8
                    }
                })
                .collect(),
        ),
        Pixels::Rgba(_) => Pixels::Rgba(
            result
                .into_iter()
                .map(|v| {
                    if output_from_float {
                        ((v as f32) + 0.5).clamp(0.0, 255.0) as u8
                    } else {
                        (v + 0.5).clamp(0.0, 255.0) as u8
                    }
                })
                .collect(),
        ),
    };
    Frame::new(dw, dh, pixels)
}
