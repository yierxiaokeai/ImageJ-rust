//! ImageJ 1.x Euclidean distance map for 8-bit binary images.
use crate::model::{Frame, Pixels};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    Byte,
    Short,
    Float,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Map,
    Ultimate,
    Voronoi,
}
impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Map => "欧氏距离图",
            Self::Ultimate => "最终腐蚀点",
            Self::Voronoi => "Voronoi 分区",
        }
    }
}
impl Depth {
    pub const ALL: [Self; 3] = [Self::Byte, Self::Short, Self::Float];
    pub fn label(self) -> &'static str {
        match self {
            Self::Byte => "8 位",
            Self::Short => "16 位",
            Self::Float => "32 位浮点",
        }
    }
}

/// Distances are in image pixels; optionally treat the outer edge as background.
pub fn map(
    frame: &Frame,
    background: u8,
    edge_background: bool,
    depth: Depth,
) -> Result<Frame, &'static str> {
    let Pixels::Gray8(source) = frame.pixels() else {
        return Err("距离图需要 8 位二值图像。");
    };
    if !matches!(background, 0 | 255) || source.iter().any(|&p| p != 0 && p != 255) {
        return Err("距离图需要仅包含 0 和 255 的二值图像。");
    }
    let (width, height) = frame.dimensions();
    if width > 65535 || height > 65535 {
        return Err("距离图的宽和高不能超过 65535 像素。");
    }
    let mut squared: Vec<f32> = source
        .iter()
        .map(|&v| if v == background { 0.0 } else { f32::MAX })
        .collect();
    let mut points = [vec![None; width], vec![None; width]];
    for reverse_y in [false, true] {
        points[0].fill(None);
        points[1].fill(None);
        for yi in 0..height {
            let y = if reverse_y { height - 1 - yi } else { yi };
            let yd = if reverse_y { height - y } else { y + 1 };
            for reverse_x in [false, true] {
                let buf = &mut points[usize::from(reverse_x)];
                let mut previous = None;
                let mut diagonal = None;
                for xi in 0..width {
                    let x = if reverse_x { width - 1 - xi } else { xi };
                    let next_diagonal = buf[x];
                    let i = y * width + x;
                    if source[i] == background {
                        buf[x] = Some((x, y));
                    } else {
                        let horizontal = if reverse_x { width - x } else { x + 1 };
                        let mut best = if edge_background {
                            let edge = horizontal.min(yd) as i64;
                            (edge * edge).min(i32::MAX as i64)
                        } else {
                            i32::MAX as i64
                        };
                        let original = buf[x];
                        let mut nearest = original;
                        for candidate in [original, diagonal, previous].into_iter().flatten() {
                            let dx = x as i64 - candidate.0 as i64;
                            let dy = y as i64 - candidate.1 as i64;
                            let d = dx * dx + dy * dy;
                            if d < best {
                                best = d;
                                nearest = Some(candidate);
                            }
                        }
                        buf[x] = nearest;
                        squared[i] = squared[i].min(best as f32);
                    }
                    previous = buf[x];
                    diagonal = next_diagonal;
                }
            }
        }
    }
    let distance: Vec<f32> = squared
        .into_iter()
        .map(|v| (v as f64).sqrt() as f32)
        .collect();
    make_frame(width, height, distance, depth)
}

/// Ultimate eroded points retain the distance value at each accepted EDM maximum.
pub fn ultimate(frame: &Frame, background: u8, depth: Depth) -> Result<Frame, &'static str> {
    let edm = map(frame, background, false, Depth::Float)?;
    let (width, height) = edm.dimensions();
    let Pixels::Gray32(values) = edm.pixels() else {
        unreachable!()
    };
    let maxima = crate::maxima::edm_maxima(values, width, height, 0.5);
    let result = values
        .iter()
        .zip(maxima.types)
        .map(|(&v, t)| {
            if t & crate::maxima::MAX_POINT != 0 {
                v
            } else {
                0.0
            }
        })
        .collect();
    make_frame(width, height, result, depth)
}

/// Split touching foreground objects using ImageJ's EDM watershed.
pub fn watershed(frame: &Frame, background: u8) -> Result<Frame, &'static str> {
    let edm = map(frame, background, false, Depth::Float)?;
    let (w, h) = edm.dimensions();
    let Pixels::Gray32(values) = edm.pixels() else {
        unreachable!()
    };
    let mut pixels = crate::maxima::segment_edm(values, w, h);
    if background == 255 {
        for p in &mut pixels {
            *p = 255 - *p;
        }
    }
    Frame::new(w, h, Pixels::Gray8(pixels))
}

/// Voronoi dividing lines between binary foreground objects, with pixel values
/// equal to their distance from the nearest object.
pub fn voronoi(frame: &Frame, background: u8, depth: Depth) -> Result<Frame, &'static str> {
    if !matches!(background, 0 | 255) {
        return Err("背景像素值必须为 0 或 255。");
    }
    let edm = map(frame, 255 - background, false, Depth::Float)?;
    let (w, h) = edm.dimensions();
    let Pixels::Gray32(values) = edm.pixels() else {
        unreachable!()
    };
    let negative: Vec<f32> = values.iter().map(|&v| -v).collect();
    let mask = crate::maxima::segment_minima(&negative, w, h);
    let result = values
        .iter()
        .zip(mask)
        .map(|(&v, m)| if m == 255 { 0.0 } else { v })
        .collect();
    make_frame(w, h, result, depth)
}

fn make_frame(
    width: usize,
    height: usize,
    distance: Vec<f32>,
    depth: Depth,
) -> Result<Frame, &'static str> {
    let pixels = match depth {
        Depth::Byte => Pixels::Gray8(
            distance
                .into_iter()
                .map(|v| (v + 0.5).clamp(0.0, 255.0) as u8)
                .collect(),
        ),
        Depth::Short => Pixels::Gray16(
            distance
                .into_iter()
                .map(|v| (v + 0.5).clamp(0.0, 65535.0) as u16)
                .collect(),
        ),
        Depth::Float => Pixels::Gray32(distance),
    };
    Frame::new(width, height, pixels)
}
