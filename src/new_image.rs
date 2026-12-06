use crate::model::{Calibration, Frame, Pixels, Stack};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Gray8,
    Gray16,
    Float32,
    Rgb,
}
impl Kind {
    pub const ALL: [Self; 4] = [Self::Gray8, Self::Gray16, Self::Float32, Self::Rgb];
    pub fn label(self) -> &'static str {
        match self {
            Self::Gray8 => "8 位灰度",
            Self::Gray16 => "16 位灰度",
            Self::Float32 => "32 位浮点",
            Self::Rgb => "RGB 彩色",
        }
    }
    fn bytes(self) -> usize {
        match self {
            Self::Gray8 => 1,
            Self::Gray16 => 2,
            Self::Float32 => 4,
            Self::Rgb => 3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill {
    Black,
    White,
    Ramp,
    Noise,
}
impl Fill {
    pub const ALL: [Self; 4] = [Self::Black, Self::White, Self::Ramp, Self::Noise];
    pub fn label(self) -> &'static str {
        match self {
            Self::Black => "黑色",
            Self::White => "白色",
            Self::Ramp => "水平渐变",
            Self::Noise => "高斯噪声",
        }
    }
}

pub struct Options {
    pub title: String,
    pub width: usize,
    pub height: usize,
    pub slices: usize,
    pub kind: Kind,
    pub fill: Fill,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            title: "新图像".into(),
            width: 512,
            height: 512,
            slices: 1,
            kind: Kind::Gray8,
            fill: Fill::Black,
        }
    }
}
impl Options {
    pub fn valid(&self) -> bool {
        !self.title.trim().is_empty()
            && !self.title.chars().any(char::is_control)
            && self.width > 0
            && self.height > 0
            && self.slices > 0
            && self
                .width
                .checked_mul(self.height)
                .and_then(|n| n.checked_mul(self.slices))
                .and_then(|n| n.checked_mul(self.kind.bytes()))
                .is_some_and(|n| n <= 768 * 1024 * 1024)
    }
    pub fn inverted_lut(&self) -> bool {
        self.fill == Fill::White && matches!(self.kind, Kind::Gray16 | Kind::Float32)
    }
}

pub fn create(options: &Options) -> Result<Stack, &'static str> {
    if !options.valid() {
        return Err("请输入有效的名称和尺寸，图像数据不得超过 768 MiB。");
    }
    if options.fill == Fill::Noise {
        return noise_stack(options);
    }
    let (width, height) = (options.width, options.height);
    let level = |x: usize, maximum: f64| match options.fill {
        Fill::Black => 0.0,
        Fill::White if options.inverted_lut() => 0.0,
        Fill::White => maximum - 1.0,
        Fill::Ramp => x as f64 * maximum / width as f64,
        Fill::Noise => unreachable!(),
    };
    let frame = match options.kind {
        Kind::Gray8 => Pixels::Gray8(
            (0..width * height)
                .map(|i| level(i % width, 256.0) as u8)
                .collect(),
        ),
        Kind::Gray16 => Pixels::Gray16(
            (0..width * height)
                .map(|i| ((level(i % width, 65536.0) + 0.5) as u32) as u16)
                .collect(),
        ),
        Kind::Float32 => Pixels::Gray32(
            (0..width * height)
                .map(|i| level(i % width, 1.0) as f32)
                .collect(),
        ),
        Kind::Rgb => {
            let mut output = Vec::with_capacity(width * height * 3);
            for i in 0..width * height {
                let value = level(i % width, 256.0) as u8;
                output.extend_from_slice(&[value; 3]);
            }
            Pixels::Rgb(output)
        }
    };
    let first = Frame::new(width, height, frame)?;
    Stack::new(vec![first; options.slices], Calibration::default())
}

fn noise_stack(options: &Options) -> Result<Stack, &'static str> {
    let mut rng = fastrand::Rng::new();
    let mut spare = None;
    let mut normal = || {
        if let Some(value) = spare.take() {
            return value;
        }
        let radius = (-2.0 * (1.0 - rng.f64()).ln()).sqrt();
        let angle = std::f64::consts::TAU * rng.f64();
        spare = Some(radius * angle.sin());
        radius * angle.cos()
    };
    let count = options.width * options.height;
    let mut frames = Vec::with_capacity(options.slices);
    for _ in 0..options.slices {
        let pixels = match options.kind {
            Kind::Gray8 | Kind::Rgb => {
                let components = if options.kind == Kind::Rgb { 3 } else { 1 };
                let mut pixels = Vec::with_capacity(count * components);
                for _ in 0..count * components {
                    loop {
                        let value = 127.0 + (normal() * 31.0 + 0.5).floor();
                        if (0.0..=255.0).contains(&value) {
                            pixels.push(value as u8);
                            break;
                        }
                    }
                }
                if components == 3 {
                    Pixels::Rgb(pixels)
                } else {
                    Pixels::Gray8(pixels)
                }
            }
            Kind::Gray16 => {
                let mut pixels = Vec::with_capacity(count);
                for _ in 0..count {
                    loop {
                        let value = 32767.0 + (normal() * 7940.0 + 0.5).floor();
                        if (0.0..=65535.0).contains(&value) {
                            pixels.push(value as u16);
                            break;
                        }
                    }
                }
                Pixels::Gray16(pixels)
            }
            Kind::Float32 => Pixels::Gray32((0..count).map(|_| normal() as f32).collect()),
        };
        frames.push(Frame::new(options.width, options.height, pixels)?);
    }
    Stack::new(frames, Calibration::default())
}
