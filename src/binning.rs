use crate::{
    analysis::{self, Filter},
    model::{Frame, Pixels, Stack},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Average,
    Median,
    Minimum,
    Maximum,
    Sum,
}
impl Method {
    pub const ALL: [Self; 5] = [
        Self::Average,
        Self::Median,
        Self::Minimum,
        Self::Maximum,
        Self::Sum,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Average => "平均值",
            Self::Median => "中位数",
            Self::Minimum => "最小值",
            Self::Maximum => "最大值",
            Self::Sum => "总和",
        }
    }
}
#[derive(Clone, Copy)]
pub struct Options {
    pub x: usize,
    pub y: usize,
    pub z: usize,
    pub method: Method,
}

fn reduce(values: &mut [f32], method: Method, cap: f32) -> f32 {
    match method {
        Method::Average | Method::Sum => {
            let mut sum = 0.0f32;
            for &v in values.iter() {
                sum += v;
            }
            if method == Method::Average {
                sum / values.len() as f32
            } else if cap > 0.0 && sum > cap {
                cap
            } else {
                sum
            }
        }
        Method::Minimum => values
            .iter()
            .fold(f32::MAX, |m, &v| if v < m { v } else { m }),
        Method::Maximum => values
            .iter()
            .fold(-f32::MAX, |m, &v| if v > m { v } else { m }),
        Method::Median => {
            // ImageJ removes floor(n/2)+1 positive maxima and uses zero as the replacement.
            let n = values.len();
            let removed = n / 2 + 1;
            let mut positives: Vec<f32> = values.iter().copied().filter(|v| *v > 0.0).collect();
            if positives.len() <= removed {
                0.0
            } else {
                let index = positives.len() - removed - 1;
                *positives.select_nth_unstable_by(index, f32::total_cmp).1
            }
        }
    }
}

fn invert_input(frame: &Frame, display: [f64; 2]) -> Frame {
    if let Pixels::Gray32(src) = frame.pixels() {
        let min = display[0] as f32;
        let max = display[1] as f32;
        Frame::new(
            frame.dimensions().0,
            frame.dimensions().1,
            Pixels::Gray32(src.iter().map(|&v| max - (v - min)).collect()),
        )
        .unwrap()
    } else {
        analysis::filter(frame, Filter::Invert, None)
    }
}

pub fn stack(
    source: &Stack,
    options: Options,
    inverted: bool,
    display: [f64; 2],
) -> Result<Stack, &'static str> {
    if source.axes().is_hyperstack() {
        return Err("超栈分箱尚不支持；请先提取单通道和时间点。");
    }
    let (w, h) = source.frame(0).dimensions();
    let d = source.frames().len();
    if options.x == 0
        || options.y == 0
        || options.z == 0
        || options.x > w
        || options.y > h
        || options.z > d
    {
        return Err("分箱系数必须大于零且不超过对应图像尺寸。");
    }
    let (dw, dh) = (w / options.x, h / options.y);
    let first = source.frame(0).pixels();
    let components = match first {
        Pixels::Rgb(_) => 3,
        Pixels::Rgba(_) => 4,
        _ => 1,
    };
    let cap = match first {
        Pixels::Gray8(_) => 255.0,
        Pixels::Gray16(_) => 65535.0,
        _ => 0.0,
    };
    let mut xy = Vec::with_capacity(d);
    let mut values = Vec::with_capacity(options.x * options.y);
    for original in source.frames() {
        let inverted_frame = if inverted && !original.pixels().is_color() {
            Some(invert_input(original, display))
        } else {
            None
        };
        let frame = inverted_frame.as_ref().unwrap_or(original);
        let mut out = Vec::with_capacity(dw * dh * components);
        for y in 0..dh {
            for x in 0..dw {
                for c in 0..components {
                    values.clear();
                    for yy in 0..options.y {
                        for xx in 0..options.x {
                            let i = (y * options.y + yy) * w + x * options.x + xx;
                            values.push(match frame.pixels() {
                                Pixels::Gray8(p) => p[i] as f32,
                                Pixels::Gray16(p) => p[i] as f32,
                                Pixels::Gray32(p) => p[i],
                                Pixels::Rgb(p) => p[i * 3 + c] as f32,
                                Pixels::Rgba(p) => p[i * 4 + c] as f32,
                            });
                        }
                    }
                    let value = reduce(&mut values, options.method, cap);
                    out.push(match frame.pixels() {
                        Pixels::Gray8(_) | Pixels::Rgb(_) | Pixels::Rgba(_) => {
                            ((value + 0.5) as i32 as u8) as f32
                        }
                        Pixels::Gray16(_) => ((value + 0.5) as i32 as u16) as f32,
                        Pixels::Gray32(_) => value,
                    });
                }
            }
        }
        let pixels = match frame.pixels() {
            Pixels::Gray8(_) => Pixels::Gray8(out.iter().map(|&v| v as u8).collect()),
            Pixels::Gray16(_) => Pixels::Gray16(out.iter().map(|&v| v as u16).collect()),
            Pixels::Gray32(_) => Pixels::Gray32(out),
            Pixels::Rgb(_) => Pixels::Rgb(out.iter().map(|&v| v as u8).collect()),
            Pixels::Rgba(_) => Pixels::Rgba(out.iter().map(|&v| v as u8).collect()),
        };
        let result = Frame::new(dw, dh, pixels)?;
        xy.push(if inverted && !result.pixels().is_color() {
            if matches!(result.pixels(), Pixels::Gray32(_)) {
                invert_input(&result, display)
            } else {
                analysis::filter(&result, Filter::Invert, None)
            }
        } else {
            result
        });
    }
    if options.z > 1 {
        let mut reduced = Vec::with_capacity(d / options.z);
        let z_method = if options.method == Method::Median {
            Method::Average
        } else {
            options.method
        };
        let mut values = vec![0.0f32; options.z];
        for z in 0..d / options.z {
            let mut out = Vec::with_capacity(dw * dh * components);
            for i in 0..dw * dh {
                for c in 0..components {
                    for k in 0..options.z {
                        values[k] = match xy[z * options.z + k].pixels() {
                            Pixels::Gray8(p) => p[i] as f32,
                            Pixels::Gray16(p) => p[i] as f32,
                            Pixels::Gray32(p) => p[i],
                            Pixels::Rgb(p) => p[i * 3 + c] as f32,
                            Pixels::Rgba(p) => p[i * 4 + c] as f32,
                        };
                    }
                    let v = reduce(&mut values, z_method, cap);
                    out.push(match first {
                        Pixels::Rgb(_) | Pixels::Rgba(_) => ((v + 0.5) as i32 as u8) as f32,
                        Pixels::Gray8(_) => (v as f64 + 0.5).clamp(0.0, 255.0) as u8 as f32,
                        Pixels::Gray16(_) => (v as f64 + 0.5).clamp(0.0, 65535.0) as u16 as f32,
                        Pixels::Gray32(_) => v,
                    });
                }
            }
            let p = match first {
                Pixels::Gray8(_) => Pixels::Gray8(out.iter().map(|&v| v as u8).collect()),
                Pixels::Gray16(_) => Pixels::Gray16(out.iter().map(|&v| v as u16).collect()),
                Pixels::Gray32(_) => Pixels::Gray32(out),
                Pixels::Rgb(_) => Pixels::Rgb(out.iter().map(|&v| v as u8).collect()),
                Pixels::Rgba(_) => Pixels::Rgba(out.iter().map(|&v| v as u8).collect()),
            };
            reduced.push(Frame::new(dw, dh, p)?);
        }
        xy = reduced;
    }
    if options.method == Method::Sum && matches!(first, Pixels::Rgb(_) | Pixels::Rgba(_)) {
        let factor = (options.x as f64) * (options.y as f64) * (options.z as f64);
        let (fw, fh) = xy[0].dimensions();
        let mut pixels = xy[0].pixels().clone();
        let (values, stride) = match &mut pixels {
            Pixels::Rgb(v) => (v, 3),
            Pixels::Rgba(v) => (v, 4),
            _ => unreachable!(),
        };
        for pixel in values.chunks_exact_mut(stride) {
            for component in &mut pixel[..3] {
                *component =
                    ((256.0 * f64::from(*component) / (255.0 * factor)) as i32).clamp(0, 255) as u8;
            }
        }
        xy[0] = Frame::new(fw, fh, pixels)?;
    }
    let mut scale = source.scale.clone();
    if scale.pixel_width != 1.0
        || scale.pixel_height != 1.0
        || scale.pixel_depth != 1.0
        || scale.unit != "px"
    {
        scale.pixel_width *= options.x as f64;
        scale.pixel_height *= options.y as f64;
        scale.pixel_depth *= options.z as f64;
    }
    Stack::new(xy, scale)
}
