use crate::model::{Frame, Pixels};

#[derive(Clone, Copy, Debug)]
pub enum Depth {
    Eight,
    EightRaw,
    Sixteen,
    SixteenRaw,
    Float,
}

impl Depth {
    pub fn label(self) -> &'static str {
        match self {
            Self::Eight => "8 位（按显示范围）",
            Self::EightRaw => "8 位（保留数值）",
            Self::Sixteen => "16 位（浮点按显示范围）",
            Self::SixteenRaw => "16 位（保留数值）",
            Self::Float => "32 位浮点",
        }
    }
}

pub fn frame(source: &Frame, depth: Depth, display: [f64; 2]) -> Result<Frame, &'static str> {
    if source.pixels().is_color() {
        return Err("请先将彩色图像转换为灰度图。");
    }
    let (width, height) = source.dimensions();
    let pixels = match (source.pixels(), depth) {
        (Pixels::Gray8(p), Depth::Eight | Depth::EightRaw) => Pixels::Gray8(p.clone()),
        (Pixels::Gray16(p), Depth::Sixteen | Depth::SixteenRaw) => Pixels::Gray16(p.clone()),
        (Pixels::Gray32(p), Depth::Float) => Pixels::Gray32(p.clone()),
        (Pixels::Gray8(p), Depth::Sixteen | Depth::SixteenRaw) => {
            Pixels::Gray16(p.iter().map(|&x| x as u16).collect())
        }
        (Pixels::Gray8(p), Depth::Float) => Pixels::Gray32(p.iter().map(|&x| x as f32).collect()),
        (Pixels::Gray16(p), Depth::Float) => Pixels::Gray32(p.iter().map(|&x| x as f32).collect()),
        (Pixels::Gray16(p), Depth::Eight) => {
            let min = display[0].trunc();
            let max = display[1].trunc();
            let scale = 256.0 / (max - min + 1.0);
            Pixels::Gray8(
                p.iter()
                    .map(|&x| {
                        (((x as f64 - min).max(0.0) * scale + 0.5) as i32).clamp(0, 255) as u8
                    })
                    .collect(),
            )
        }
        (Pixels::Gray16(p), Depth::EightRaw) => {
            Pixels::Gray8(p.iter().map(|&x| x.min(255) as u8).collect())
        }
        (Pixels::Gray32(p), Depth::EightRaw) => Pixels::Gray8(
            p.iter()
                .map(|&x| (x + 0.5).clamp(0.0, 255.0) as u8)
                .collect(),
        ),
        (Pixels::Gray32(p), Depth::SixteenRaw) => Pixels::Gray16(
            p.iter()
                .map(|&x| (f64::from(x).clamp(0.0, 65535.0) + 0.5) as u16)
                .collect(),
        ),
        (Pixels::Gray32(p), Depth::Eight) => {
            let scale = 255.0 / (display[1] - display[0]);
            Pixels::Gray8(
                p.iter()
                    .map(|&x| {
                        (((x as f64 - display[0]).max(0.0) * scale + 0.5) as i32).clamp(0, 255)
                            as u8
                    })
                    .collect(),
            )
        }
        (Pixels::Gray32(p), Depth::Sixteen) => {
            let span = display[1] - display[0];
            let scale = if span == 0.0 { 1.0 } else { 65535.0 / span };
            Pixels::Gray16(
                p.iter()
                    .map(|&x| (((x as f64 - display[0]) * scale).clamp(0.0, 65535.0) + 0.5) as u16)
                    .collect(),
            )
        }
        _ => unreachable!(),
    };
    Frame::new(width, height, pixels)
}
