use crate::model::{Frame, Pixels, Selection};

#[derive(Clone, Copy)]
pub enum Operation {
    Add,
    Subtract,
    Multiply,
    Divide,
    Set,
    Square,
    SquareRoot,
    Absolute,
    Log,
    Exp,
    Gamma,
}

impl Operation {
    pub fn label(self) -> &'static str {
        match self {
            Self::Add => "加",
            Self::Subtract => "减",
            Self::Multiply => "乘",
            Self::Divide => "除",
            Self::Set => "设为",
            Self::Square => "平方",
            Self::SquareRoot => "平方根",
            Self::Absolute => "绝对值",
            Self::Log => "对数",
            Self::Exp => "指数",
            Self::Gamma => "伽马",
        }
    }
}

pub fn apply(
    frame: &Frame,
    selection: Option<&Selection>,
    operation: Operation,
    value: f64,
) -> Result<Frame, &'static str> {
    let range = match frame.pixels() {
        Pixels::Gray16(p) => [
            f64::from(*p.iter().min().unwrap()),
            f64::from(*p.iter().max().unwrap()),
        ],
        _ => [0.0, 255.0],
    };
    apply_with_display(frame, selection, operation, value, range)
}

pub fn apply_with_display(
    frame: &Frame,
    selection: Option<&Selection>,
    operation: Operation,
    value: f64,
    display: [f64; 2],
) -> Result<Frame, &'static str> {
    if !value.is_finite() || matches!(operation, Operation::Divide) && value == 0.0 {
        return Err("请输入有限数值，除数不能为零。");
    }
    let (width, height) = frame.dimensions();
    let roi = selection.filter(|s| s.bounds().is_some());
    let mut output = frame.clone();
    let transform = |input: f64, range: [f64; 2], width: f64, is_byte: bool| -> f64 {
        match operation {
            Operation::Add => input + value.trunc(),
            Operation::Subtract => input - value.trunc(),
            Operation::Multiply => input * value,
            Operation::Divide => input * (1.0 / value),
            Operation::Set => value.trunc(),
            Operation::Square => input * input,
            Operation::SquareRoot => input.sqrt(),
            Operation::Absolute => input.abs(),
            Operation::Log => {
                if input <= 0.0 {
                    0.0
                } else {
                    input.ln() * (range[1] / range[1].ln())
                }
            }
            Operation::Exp => (input * (range[1].ln() / range[1])).exp(),
            Operation::Gamma => {
                if width <= 0.0 || (!is_byte && input == range[0]) {
                    input
                } else {
                    (value * ((input - range[0]) / width).ln()).exp() * width + range[0]
                }
            }
        }
    };
    for y in 0..height {
        for x in 0..width {
            if roi.is_some_and(|s| !s.contains(x, y)) {
                continue;
            }
            let i = y * width + x;
            match &mut output.pixels {
                Pixels::Gray8(p) => {
                    p[i] = (transform(p[i].into(), [0.0, 255.0], 255.0, true) + 0.5)
                        .floor()
                        .clamp(0.0, 255.0) as u8
                }
                Pixels::Gray16(p) => {
                    p[i] = (transform(
                        p[i].into(),
                        [display[0].trunc(), display[1].trunc()],
                        display[1] - display[0],
                        false,
                    ) + 0.5)
                        .floor()
                        .clamp(0.0, 65535.0) as u16
                }
                Pixels::Gray32(p) => {
                    let constant = match operation {
                        Operation::Divide => (1.0 / value) as f32,
                        Operation::Subtract => (-value) as f32,
                        _ => value as f32,
                    };
                    p[i] = match operation {
                        Operation::Add | Operation::Subtract => p[i] + constant,
                        Operation::Multiply | Operation::Divide => p[i] * constant,
                        Operation::Set => constant,
                        Operation::Square => p[i] * p[i],
                        Operation::SquareRoot => {
                            if p[i] <= 0.0 {
                                0.0
                            } else {
                                (p[i] as f64).sqrt() as f32
                            }
                        }
                        Operation::Absolute => p[i].abs(),
                        Operation::Log => (p[i] as f64).ln() as f32,
                        Operation::Exp => (p[i] as f64).exp() as f32,
                        Operation::Gamma => {
                            if p[i] <= 0.0 {
                                0.0
                            } else {
                                ((constant as f64) * (p[i] as f64).ln()).exp() as f32
                            }
                        }
                    };
                }
                Pixels::Rgb(p) | Pixels::Rgba(p) => {
                    let stride = if matches!(frame.pixels(), Pixels::Rgb(_)) {
                        3
                    } else {
                        4
                    };
                    for channel in 0..3 {
                        let j = i * stride + channel;
                        p[j] = (transform(p[j].into(), [0.0, 255.0], 255.0, true) + 0.5)
                            .floor()
                            .clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }
    }
    Ok(output)
}
