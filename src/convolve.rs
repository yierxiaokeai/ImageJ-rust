//! ImageJ-style convolution with a user-supplied odd-sized kernel.
use crate::model::{Frame, Pixels, Selection};

#[derive(Clone, Debug)]
pub struct Kernel {
    pub width: usize,
    pub height: usize,
    pub values: Vec<f32>,
    pub normalize: bool,
}

impl Kernel {
    pub fn parse(text: &str, normalize: bool) -> Result<Self, &'static str> {
        let rows: Vec<_> = text
            .lines()
            .filter(|line| !line.trim().is_empty())
            .collect();
        let height = rows.len();
        if height == 0 || height % 2 == 0 {
            return Err("卷积核的行数必须为正奇数。");
        }
        let mut width = None;
        let mut values = Vec::new();
        for row in rows {
            let mut count = 0;
            for word in row.split_whitespace() {
                let value: f32 = word.parse().map_err(|_| "卷积核包含无效数值。")?;
                if !value.is_finite() {
                    return Err("卷积核数值必须有限。");
                }
                values.push(value);
                count += 1;
            }
            if width.is_some_and(|w| w != count) {
                return Err("卷积核每行的数值个数必须相同。");
            }
            width = Some(count);
        }
        let width = width.unwrap_or(0);
        if width == 0 || width % 2 == 0 {
            return Err("卷积核的列数必须为正奇数。");
        }
        Ok(Self {
            width,
            height,
            values,
            normalize,
        })
    }
}

pub fn apply(
    frame: &Frame,
    selection: Option<&Selection>,
    kernel: &Kernel,
) -> Result<Frame, &'static str> {
    if kernel.width == 0
        || kernel.height == 0
        || kernel.width % 2 == 0
        || kernel.height % 2 == 0
        || kernel.width.checked_mul(kernel.height) != Some(kernel.values.len())
        || kernel.values.iter().any(|v| !v.is_finite())
    {
        return Err("卷积核无效。");
    }
    let (width, height) = frame.dimensions();
    let selected = selection.filter(|s| s.bounds().is_some());
    let bounds = selected
        .and_then(|s| s.bounds().cloned())
        .unwrap_or_else(|| crate::model::Bounds::full(frame));
    if bounds.x.end > width || bounds.y.end > height {
        return Err("选区超出图像范围。");
    }
    let sum: f64 = kernel.values.iter().map(|&v| v as f64).sum();
    let scale = if kernel.normalize && sum != 0.0 {
        1.0 / sum
    } else {
        1.0
    };
    let channels = if frame.pixels().is_color() { 3 } else { 1 };
    let mut output = frame.clone();
    for channel in 0..channels {
        let source: Vec<f32> = match frame.pixels() {
            Pixels::Gray8(p) => p.iter().map(|&v| v as f32).collect(),
            Pixels::Gray16(p) => p.iter().map(|&v| v as f32).collect(),
            Pixels::Gray32(p) => p.clone(),
            Pixels::Rgb(p) => p.chunks_exact(3).map(|v| v[channel] as f32).collect(),
            Pixels::Rgba(p) => p.chunks_exact(4).map(|v| v[channel] as f32).collect(),
        };
        for y in bounds.y.clone() {
            for x in bounds.x.clone() {
                if selected.is_some_and(|s| !s.contains(x, y)) {
                    continue;
                }
                let mut total = 0.0f64;
                for ky in 0..kernel.height {
                    let sy = (y as isize + ky as isize - (kernel.height / 2) as isize)
                        .clamp(0, height as isize - 1) as usize;
                    for kx in 0..kernel.width {
                        let sx = (x as isize + kx as isize - (kernel.width / 2) as isize)
                            .clamp(0, width as isize - 1) as usize;
                        total += (source[sy * width + sx] * kernel.values[ky * kernel.width + kx])
                            as f64;
                    }
                }
                let value = (total * scale) as f32;
                let i = y * width + x;
                match &mut output.pixels {
                    Pixels::Gray8(p) => p[i] = (value + 0.5).clamp(0.0, 255.0) as u8,
                    Pixels::Gray16(p) => p[i] = (value + 0.5).clamp(0.0, 65535.0) as u16,
                    Pixels::Gray32(p) => p[i] = value,
                    Pixels::Rgb(p) => p[i * 3 + channel] = (value + 0.5).clamp(0.0, 255.0) as u8,
                    Pixels::Rgba(p) => p[i * 4 + channel] = (value + 0.5).clamp(0.0, 255.0) as u8,
                }
            }
        }
    }
    Ok(output)
}
