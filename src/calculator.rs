use crate::{
    lut::Lut,
    model::{Frame, Pixels, Stack},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Add,
    Subtract,
    Multiply,
    Divide,
    Average,
    Difference,
    Minimum,
    Maximum,
    And,
    Or,
    Xor,
    Copy,
    CopyNonzero,
}

impl Operation {
    pub const ALL: [Self; 13] = [
        Self::Add,
        Self::Subtract,
        Self::Multiply,
        Self::Divide,
        Self::Average,
        Self::Difference,
        Self::Minimum,
        Self::Maximum,
        Self::And,
        Self::Or,
        Self::Xor,
        Self::Copy,
        Self::CopyNonzero,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Add => "相加",
            Self::Subtract => "相减",
            Self::Multiply => "相乘",
            Self::Divide => "相除",
            Self::Average => "平均",
            Self::Difference => "绝对差",
            Self::Minimum => "最小值",
            Self::Maximum => "最大值",
            Self::And => "按位与",
            Self::Or => "按位或",
            Self::Xor => "按位异或",
            Self::Copy => "复制图像 2",
            Self::CopyNonzero => "复制图像 2 的非零像素",
        }
    }
}

pub fn calculate(left: &Stack, right: &Stack, operation: Operation) -> Result<Stack, &'static str> {
    calculate_with_lut(left, right, operation, Lut::Gray)
}

pub fn calculate_with_lut(
    left: &Stack,
    right: &Stack,
    operation: Operation,
    right_lut: Lut,
) -> Result<Stack, &'static str> {
    let a = left.frames();
    let b = right.frames();
    if a[0].dimensions() != b[0].dimensions() {
        return Err("两张图像的宽度和高度必须一致。");
    }
    let color = a[0].pixels().is_color();
    if color && !b[0].pixels().is_color() && !matches!(b[0].pixels(), Pixels::Gray8(_)) {
        return Err("彩色图与灰度图计算时，图像 2 须为 8 位灰度图；请先转换位深。");
    }
    if a.len() != b.len() && a.len() != 1 && b.len() != 1 {
        return Err("图像栈切片数必须相同，或其中一个图像只有一张切片。");
    }
    if a.len() > 1 && b.len() > 1 && left.axes() != right.axes() {
        return Err("两个图像栈的 C/Z/T 维度必须一致。");
    }
    let (width, height) = a[0].dimensions();
    let source_lut = if right_lut.is_inverted() {
        Lut::Gray
    } else {
        right_lut
    };
    let mut frames = Vec::with_capacity(a.len().max(b.len()));
    for page in 0..a.len().max(b.len()) {
        let first = &a[if a.len() == 1 { 0 } else { page }];
        let second = &b[if b.len() == 1 { 0 } else { page }];
        if color {
            let alpha = matches!(first.pixels(), Pixels::Rgba(_));
            let mut output = Vec::with_capacity(width * height * if alpha { 4 } else { 3 });
            for i in 0..width * height {
                let x = first.pixels().color(i).unwrap();
                let y = match second.pixels() {
                    Pixels::Gray8(values) => {
                        let [r, g, b] = source_lut.color(values[i]);
                        [r, g, b, 255]
                    }
                    pixels => pixels.color(i).unwrap(),
                };
                let copy = operation == Operation::Copy
                    || operation == Operation::CopyNonzero && y[..3] != [0, 0, 0];
                for channel in 0..3 {
                    let (x, y) = (u16::from(x[channel]), u16::from(y[channel]));
                    let value = match operation {
                        Operation::Add => (x + y).min(255),
                        Operation::Subtract => x.saturating_sub(y),
                        Operation::Multiply => (x * y).min(255),
                        Operation::Divide => {
                            if y == 0 {
                                255
                            } else {
                                x / y
                            }
                        }
                        Operation::Average => (x + y) / 2,
                        Operation::Difference => x.abs_diff(y),
                        Operation::Minimum => x.min(y),
                        Operation::Maximum => x.max(y),
                        Operation::And => x & y,
                        Operation::Or => x | y,
                        Operation::Xor => x ^ y,
                        Operation::Copy | Operation::CopyNonzero => {
                            if copy {
                                y
                            } else {
                                x
                            }
                        }
                    };
                    output.push(value as u8);
                }
                if alpha {
                    output.push(x[3]);
                }
            }
            let pixels = if alpha {
                Pixels::Rgba(output)
            } else {
                Pixels::Rgb(output)
            };
            frames.push(Frame::new(width, height, pixels)?);
            continue;
        }
        let mut output = Vec::with_capacity(width * height);
        for i in 0..width * height {
            let x = first.pixels().value(i) as f32;
            let y = if let Some([r, g, b, _]) = second.pixels().color(i) {
                ((f64::from(r) + f64::from(g) + f64::from(b)) / 3.0) as f32
            } else {
                second.pixels().value(i) as f32
            };
            output.push(match operation {
                Operation::Add => y + x,
                Operation::Subtract => x - y,
                Operation::Multiply => y * x,
                Operation::Divide => x / y,
                Operation::Average => (y + x) / 2.0,
                Operation::Difference => {
                    let v = x - y;
                    if v < 0.0 { -v } else { v }
                }
                Operation::Minimum => {
                    if y < x {
                        y
                    } else {
                        x
                    }
                }
                Operation::Maximum => {
                    if y > x {
                        y
                    } else {
                        x
                    }
                }
                Operation::And => ((y as i32) & (x as i32)) as f32,
                Operation::Or => ((y as i32) | (x as i32)) as f32,
                Operation::Xor => ((y as i32) ^ (x as i32)) as f32,
                Operation::Copy => y,
                Operation::CopyNonzero => {
                    if y == 0.0 {
                        x
                    } else {
                        y
                    }
                }
            });
        }
        frames.push(Frame::new(width, height, Pixels::Gray32(output))?);
    }
    let mut result = Stack::new(frames, left.scale.clone())?;
    result.set_axes(if a.len() == 1 && b.len() > 1 {
        right.axes()
    } else {
        left.axes()
    })?;
    Ok(result)
}
