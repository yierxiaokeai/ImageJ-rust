use super::{Calibration, Frame, Pixels, Stack};

pub(super) fn demo() -> Stack {
    let (w, h) = (640, 420);
    let mut frames = Vec::new();
    for slice in 0..3 {
        let mut seed = 5971_u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f64 / 16_777_216.0
        };
        let cells: Vec<_> = (0..47)
            .map(|_| {
                let x = 16.0 + next() * (w as f64 - 32.0);
                let y = 12.0 + next() * (h as f64 - 24.0);
                (
                    x,
                    y,
                    7.0 + 26.0 * next(),
                    6.0 + 19.0 * next(),
                    6_000.0 + 23_000.0 * next(),
                    next(),
                )
            })
            .collect();
        let mut samples = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let mut p = 700.0 + 460.0 * next() + 440.0 * (x as f64 / w as f64);
                for &(cx, cy, rx, ry, peak, phase) in &cells {
                    let dx = (x as f64 - cx - slice as f64 * (phase - 0.5) * 6.0) / rx;
                    let dy = (y as f64 - cy) / ry;
                    let radius = dx * dx + dy * dy;
                    if radius < 3.0 {
                        let focus = 0.52 + 0.48 * (1.0 - (slice as f64 * 0.45 - phase).abs());
                        let core = (-radius * 2.8).exp();
                        let ring = (-(radius.sqrt() - 0.77).powi(2) * 80.0).exp();
                        p += peak * focus * (core + 0.22 * ring) * (0.91 + next() * 0.18);
                    }
                }
                samples.push(p as u16);
            }
        }
        frames.push(Frame::new(w, h, Pixels::Gray16(samples)).unwrap());
    }
    Stack::new(
        frames,
        Calibration {
            pixel_width: 0.26,
            pixel_height: 0.26,
            pixel_depth: 1.0,
            unit: "um".into(),
        },
    )
    .unwrap()
}
