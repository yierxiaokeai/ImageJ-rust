//! ImageJ's 3×3 Sobel edge detector.
use crate::model::{Bounds, Frame, Pixels, Selection};

pub fn find(frame: &Frame, selection: Option<&Selection>) -> Result<Frame, &'static str> {
    apply(frame, selection, false)
}

pub fn sharpen(frame: &Frame, selection: Option<&Selection>) -> Result<Frame, &'static str> {
    apply(frame, selection, true)
}

fn apply(
    frame: &Frame,
    selection: Option<&Selection>,
    sharpen: bool,
) -> Result<Frame, &'static str> {
    let (width, height) = frame.dimensions();
    if width == 1 {
        return Ok(frame.clone());
    }
    let roi = selection.filter(|s| s.bounds().is_some());
    let bounds = roi
        .and_then(|s| s.bounds().cloned())
        .unwrap_or_else(|| Bounds::full(frame));
    if bounds.x.end > width || bounds.y.end > height {
        return Err("选区超出图像范围。");
    }
    let mut output = frame.clone();
    let channels = if frame.pixels().is_color() { 3 } else { 1 };
    let floating = matches!(frame.pixels(), Pixels::Gray32(_));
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
                if roi.is_some_and(|s| !s.contains(x, y)) {
                    continue;
                }
                if sharpen
                    && channels == 3
                    && (x == 0 || y == 0 || x + 1 == width || y + 1 == height)
                {
                    continue;
                }
                let xs = [x.saturating_sub(1), x, (x + 1).min(width - 1)];
                let ys = [y.saturating_sub(1), y, (y + 1).min(height - 1)];
                let mut p = [0.0f32; 9];
                for iy in 0..3 {
                    for ix in 0..3 {
                        p[iy * 3 + ix] = source[ys[iy] * width + xs[ix]];
                    }
                }
                let value = if sharpen && floating {
                    let sum = -p[0] - p[1] - p[2] - p[3] + 12.0 * p[4] - p[5] - p[6] - p[7] - p[8];
                    (sum * 0.25) as f64
                } else if sharpen {
                    let p = p.map(|v| v as i32);
                    let sum = -p[0] - p[1] - p[2] - p[3] + 12 * p[4] - p[5] - p[6] - p[7] - p[8];
                    (if channels == 3 {
                        sum / 4
                    } else {
                        (sum + 2) / 4
                    }) as f64
                } else if floating {
                    let a = p[0] + 2.0 * p[1] + p[2] - p[6] - 2.0 * p[7] - p[8];
                    let b = p[0] + 2.0 * p[3] + p[6] - p[2] - 2.0 * p[5] - p[8];
                    (((a * a + b * b) as f64).sqrt() as f32) as f64
                } else {
                    let p = p.map(f64::from);
                    let a = p[0] + 2.0 * p[1] + p[2] - p[6] - 2.0 * p[7] - p[8];
                    let b = p[0] + 2.0 * p[3] + p[6] - p[2] - 2.0 * p[5] - p[8];
                    (a * a + b * b).sqrt()
                };
                let i = y * width + x;
                match &mut output.pixels {
                    Pixels::Gray8(p) => p[i] = value.clamp(0.0, 255.0) as u8,
                    Pixels::Gray16(p) => p[i] = value.clamp(0.0, 65535.0) as u16,
                    Pixels::Gray32(p) => p[i] = value as f32,
                    Pixels::Rgb(p) => p[i * 3 + channel] = value.clamp(0.0, 255.0) as u8,
                    Pixels::Rgba(p) => p[i * 4 + channel] = value.clamp(0.0, 255.0) as u8,
                }
            }
        }
    }
    Ok(output)
}
