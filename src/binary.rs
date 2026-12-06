//! Binary operations using ImageJ's foreground and boundary conventions.
use crate::model::{Bounds, Frame, Pixels, Selection};

/// Keep the one-pixel foreground outline; ImageJ leaves image-edge pixels intact.
pub fn outline(
    frame: &Frame,
    selection: Option<&Selection>,
    background: u8,
) -> Result<Frame, &'static str> {
    let Pixels::Gray8(source) = frame.pixels() else {
        return Err("轮廓提取需要 8 位二值图像。");
    };
    if !matches!(background, 0 | 255) || source.iter().any(|&p| p != 0 && p != 255) {
        return Err("轮廓提取需要仅包含 0 和 255 的二值图像。");
    }
    let (w, h) = frame.dimensions();
    let roi = selection.filter(|s| s.bounds().is_some());
    let bounds = roi
        .and_then(|s| s.bounds().cloned())
        .unwrap_or_else(|| Bounds::full(frame));
    if bounds.x.end > w || bounds.y.end > h {
        return Err("选区超出图像范围。");
    }
    let mut out = source.clone();
    for y in bounds.y.clone() {
        for x in bounds.x.clone() {
            if x == 0
                || y == 0
                || x + 1 == w
                || y + 1 == h
                || roi.is_some_and(|s| !s.contains(x, y))
            {
                continue;
            }
            let i = y * w + x;
            if source[i] != background {
                let fully_inside = (-1..=1).all(|dy| {
                    (-1..=1).all(|dx| {
                        source[(y as isize + dy) as usize * w + (x as isize + dx) as usize]
                            != background
                    })
                });
                if fully_inside {
                    out[i] = background;
                }
            }
        }
    }
    Frame::new(w, h, Pixels::Gray8(out))
}
