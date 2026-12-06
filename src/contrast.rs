use crate::model::{Frame, Pixels};

pub fn equalize(frame: &Frame, classic: bool) -> Result<Frame, &'static str> {
    let bins = match frame.pixels() {
        Pixels::Gray8(_) | Pixels::Rgb(_) | Pixels::Rgba(_) => 256,
        Pixels::Gray16(_) => 65536,
        Pixels::Gray32(_) => return Err("32 位浮点图像暂不支持直方图均衡。"),
    };
    let (width, height) = frame.dimensions();
    let mut histogram = vec![0usize; bins];
    for i in 0..width * height {
        histogram[frame.pixels().value(i) as usize] += 1;
    }
    let weight = |n: usize| {
        if n < 2 || classic {
            n as f64
        } else {
            (n as f64).sqrt()
        }
    };
    let last = bins - 1;
    let mut total = weight(histogram[0]);
    for &n in &histogram[1..last] {
        total += 2.0 * weight(n);
    }
    total += weight(histogram[last]);
    let scale = last as f64 / total;
    let mut table = vec![0u16; bins];
    let mut sum = weight(histogram[0]);
    for i in 1..last {
        let delta = weight(histogram[i]);
        sum += delta;
        table[i] = (sum * scale).round() as u16;
        sum += delta;
    }
    table[last] = last as u16;
    let pixels = match frame.pixels() {
        Pixels::Gray8(p) => Pixels::Gray8(p.iter().map(|&v| table[v as usize] as u8).collect()),
        Pixels::Gray16(p) => Pixels::Gray16(p.iter().map(|&v| table[v as usize]).collect()),
        Pixels::Rgb(p) => Pixels::Rgb(p.iter().map(|&v| table[v as usize] as u8).collect()),
        Pixels::Rgba(p) => Pixels::Rgba(
            p.iter()
                .enumerate()
                .map(|(i, &v)| {
                    if i % 4 == 3 {
                        v
                    } else {
                        table[v as usize] as u8
                    }
                })
                .collect(),
        ),
        Pixels::Gray32(_) => unreachable!(),
    };
    Frame::new(width, height, pixels)
}
