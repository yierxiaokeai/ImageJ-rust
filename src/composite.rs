//! View-only, saturating additive display of grayscale hyperstack channels.
use crate::{lut::Lut, model::Stack};

#[derive(Clone, Copy, Debug)]
pub struct Channel {
    pub enabled: bool,
    pub lut: Lut,
    pub display: [f64; 2],
}

pub fn render(
    stack: &Stack,
    z: usize,
    t: usize,
    channels: &[Channel],
    output: [usize; 2],
) -> Result<Vec<u8>, &'static str> {
    let axes = stack.axes();
    if channels.len() != axes.channels
        || z >= axes.slices
        || t >= axes.frames
        || output.contains(&0)
    {
        return Err("复合显示的维度无效。");
    }
    let planes = channels
        .iter()
        .enumerate()
        .map(|(c, style)| {
            if !style.display[0].is_finite()
                || !style.display[1].is_finite()
                || style.display[0] >= style.display[1]
            {
                return Err("通道显示范围无效。");
            }
            let page = axes.page(c, z, t).ok_or("通道位置无效。")?;
            let frame = stack.frame(page);
            if frame.pixels().is_color() {
                return Err("复合显示需要灰度通道。");
            }
            Ok((frame, style))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let (w, h) = stack.frame(0).dimensions();
    let size = output[0]
        .checked_mul(output[1])
        .and_then(|n| n.checked_mul(3))
        .ok_or("复合显示尺寸过大。")?;
    if size > 768 * 1024 * 1024 {
        return Err("复合显示尺寸过大。");
    }
    let mut rgb = Vec::with_capacity(size);
    for y in 0..output[1] {
        for x in 0..output[0] {
            let index = (y * h / output[1]) * w + x * w / output[0];
            let mut result = [0u8; 3];
            for (frame, style) in &planes {
                if !style.enabled {
                    continue;
                }
                let value = frame.pixels().value(index);
                if !value.is_finite() {
                    continue;
                }
                let v = ((value - style.display[0]) / (style.display[1] - style.display[0]) * 255.0)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                let color = style.lut.color(v);
                for c in 0..3 {
                    result[c] = result[c].saturating_add(color[c]);
                }
            }
            rgb.extend_from_slice(&result);
        }
    }
    Ok(rgb)
}
