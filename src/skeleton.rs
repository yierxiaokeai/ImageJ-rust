use crate::model::{Frame, Pixels};

// Lookup tables from ImageJ 1.x BinaryProcessor; each entry marks the
// neighborhood removable on the first, second, or either subiteration.
const FIRST: [u8; 256] = [
    0, 0, 0, 0, 0, 0, 1, 3, 0, 0, 3, 1, 1, 0, 1, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 3, 0, 3, 3,
    0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 3, 0, 2, 2,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    2, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 3, 0, 2, 0,
    0, 0, 3, 1, 0, 0, 1, 3, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1,
    3, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    2, 3, 1, 3, 0, 0, 1, 3, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    2, 3, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 1, 0, 0, 0, 0, 2, 2, 0, 0, 2, 0, 0, 0,
];
const SECOND: [u8; 256] = [
    0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 2, 2, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

pub(crate) fn skeletonize(frame: &Frame) -> Result<Frame, &'static str> {
    let Pixels::Gray8(source) = frame.pixels() else {
        return Err("骨架化需要 8 位二值图像。");
    };
    let (width, height) = frame.dimensions();
    let w = width.checked_add(2).ok_or("图像尺寸过大。")?;
    let h = height.checked_add(2).ok_or("图像尺寸过大。")?;
    let len = w.checked_mul(h).ok_or("图像尺寸过大。")?;
    let mut pixels = vec![0; len];
    for y in 0..height {
        pixels[(y + 1) * w + 1..(y + 1) * w + 1 + width]
            .copy_from_slice(&source[y * width..(y + 1) * width]);
    }
    for table in [&FIRST, &SECOND] {
        loop {
            let mut removed = 0;
            for pass in 0..2 {
                let previous = pixels.clone();
                for y in 1..=height {
                    for x in 1..=width {
                        let i = y * w + x;
                        if previous[i] == 0 {
                            continue;
                        }
                        let neighbors = [
                            i - w - 1,
                            i - w,
                            i - w + 1,
                            i + 1,
                            i + w + 1,
                            i + w,
                            i + w - 1,
                            i - 1,
                        ];
                        let index = neighbors.iter().enumerate().fold(0, |mask, (bit, &j)| {
                            mask | (usize::from(previous[j] != 0) << bit)
                        });
                        let code = table[index];
                        if code == 3 || code == pass + 1 {
                            pixels[i] = 0;
                            removed += 1;
                        }
                    }
                }
            }
            if removed == 0 {
                break;
            }
        }
    }
    let mut result = Vec::with_capacity(source.len());
    for y in 0..height {
        result.extend_from_slice(&pixels[(y + 1) * w + 1..(y + 1) * w + 1 + width]);
    }
    Frame::new(width, height, Pixels::Gray8(result))
}
