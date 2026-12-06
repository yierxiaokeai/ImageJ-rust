//! ImageJ 1.x rolling-ball background estimation and subtraction.

use crate::model::{Frame, Pixels, Selection};
mod paraboloid;

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub radius: f64,
    pub light_background: bool,
    pub smooth: bool,
    pub create_background: bool,
    pub separate_colors: bool,
    pub paraboloid: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            radius: 50.0,
            light_background: false,
            smooth: true,
            create_background: false,
            separate_colors: false,
            paraboloid: false,
        }
    }
}

pub fn apply(
    frame: &Frame,
    selection: Option<&Selection>,
    options: Options,
    inverted_lut: bool,
) -> Result<Frame, &'static str> {
    if !options.radius.is_finite() || options.radius <= 0.0001 || options.radius > 10000.0 {
        return Err("滚动球半径须大于 0.0001 且不超过 10000。");
    }
    let (width, height) = frame.dimensions();
    let ball = (!options.paraboloid).then(|| Ball::new(options.radius));
    let roi = selection.filter(|s| s.bounds().is_some());
    let selected = |i: usize| !roi.is_some_and(|s| !s.contains(i % width, i / width));
    let mut output = frame.clone();
    let color = frame.pixels().is_color();
    if color && !options.separate_colors {
        let (stride, source) = match frame.pixels() {
            Pixels::Rgb(p) => (3, p),
            Pixels::Rgba(p) => (4, p),
            _ => unreachable!(),
        };
        let mut hues = Vec::with_capacity(width * height);
        let mut saturations = Vec::with_capacity(width * height);
        let mut brightness = Vec::with_capacity(width * height);
        for pixel in source.chunks_exact(stride) {
            let [h, s, b] = rgb_to_hsb(pixel[0], pixel[1], pixel[2]);
            hues.push(h);
            saturations.push(s);
            brightness.push(b as f32);
        }
        let background = calculate_background(
            brightness.clone(),
            width,
            height,
            ball.as_ref(),
            options.light_background,
            options,
        );
        let pixels = match &mut output.pixels {
            Pixels::Rgb(p) | Pixels::Rgba(p) => p,
            _ => unreachable!(),
        };
        for i in 0..brightness.len() {
            if !selected(i) {
                continue;
            }
            let v = output_value(
                brightness[i],
                background[i],
                255.0,
                options.light_background,
                options.create_background,
            ) as u8;
            let rgb = hsb_to_rgb(hues[i], saturations[i], v);
            pixels[i * stride..i * stride + 3].copy_from_slice(&rgb);
        }
        return Ok(output);
    }
    let channels = if color { 3 } else { 1 };
    let invert = if color {
        options.light_background
    } else {
        inverted_lut != options.light_background
    };
    for channel in 0..channels {
        let source: Vec<f32> = match frame.pixels() {
            Pixels::Gray8(p) => p.iter().map(|&v| v as f32).collect(),
            Pixels::Gray16(p) => p.iter().map(|&v| v as f32).collect(),
            Pixels::Gray32(p) => p.clone(),
            Pixels::Rgb(p) => p.chunks_exact(3).map(|v| v[channel] as f32).collect(),
            Pixels::Rgba(p) => p.chunks_exact(4).map(|v| v[channel] as f32).collect(),
        };
        let background = calculate_background(
            source.clone(),
            width,
            height,
            ball.as_ref(),
            invert,
            options,
        );
        for i in 0..source.len() {
            if !selected(i) {
                continue;
            }
            match &mut output.pixels {
                Pixels::Gray8(p) => {
                    p[i] = output_value(
                        source[i],
                        background[i],
                        255.0,
                        invert,
                        options.create_background,
                    ) as u8
                }
                Pixels::Gray16(p) => {
                    p[i] = output_value(
                        source[i],
                        background[i],
                        65535.0,
                        invert,
                        options.create_background,
                    ) as u16
                }
                Pixels::Gray32(p) => {
                    p[i] = if options.create_background {
                        background[i]
                    } else {
                        source[i] - background[i]
                    }
                }
                Pixels::Rgb(p) => {
                    p[i * 3 + channel] = output_value(
                        source[i],
                        background[i],
                        255.0,
                        invert,
                        options.create_background,
                    ) as u8
                }
                Pixels::Rgba(p) => {
                    p[i * 4 + channel] = output_value(
                        source[i],
                        background[i],
                        255.0,
                        invert,
                        options.create_background,
                    ) as u8
                }
            }
        }
    }
    Ok(output)
}

fn output_value(original: f32, background: f32, max: f32, invert: bool, create: bool) -> f32 {
    let value = if create {
        background + 0.5
    } else {
        original - background + if invert { max + 0.5 } else { 0.5 }
    };
    value.clamp(0.0, max)
}

fn calculate_background(
    pixels: Vec<f32>,
    width: usize,
    height: usize,
    ball: Option<&Ball>,
    invert: bool,
    options: Options,
) -> Vec<f32> {
    if options.paraboloid {
        paraboloid::estimate(
            pixels,
            width,
            height,
            options.radius as f32,
            invert,
            options.smooth,
        )
    } else {
        estimate(
            pixels,
            width,
            height,
            ball.expect("rolling ball"),
            invert,
            options.smooth,
        )
    }
}

struct Ball {
    width: usize,
    shrink: usize,
    data: Vec<f32>,
}
impl Ball {
    fn new(radius: f64) -> Self {
        let (shrink, trim) = if radius <= 10.0 {
            (1, 24)
        } else if radius <= 30.0 {
            (2, 24)
        } else if radius <= 100.0 {
            (4, 32)
        } else {
            (8, 40)
        };
        let r = (radius / shrink as f64).max(1.0);
        let cut = (trim as f64 * r) as usize / 100;
        let half = (r - cut as f64 + 0.5).floor() as usize;
        let width = 2 * half + 1;
        let mut data = Vec::with_capacity(width * width);
        for y in 0..width {
            for x in 0..width {
                let dx = x as f64 - half as f64;
                let dy = y as f64 - half as f64;
                let z = r * r - dx * dx - dy * dy;
                data.push(if z > 0.0 { z.sqrt() as f32 } else { 0.0 });
            }
        }
        Self {
            width,
            shrink,
            data,
        }
    }
}

fn estimate(
    mut pixels: Vec<f32>,
    width: usize,
    height: usize,
    ball: &Ball,
    invert: bool,
    smooth: bool,
) -> Vec<f32> {
    if invert {
        for v in &mut pixels {
            *v = -*v;
        }
    }
    if smooth {
        for y in 0..height {
            smooth_line(&mut pixels, width, y * width, 1);
        }
        for x in 0..width {
            smooth_line(&mut pixels, height, x, width);
        }
    }
    if ball.shrink == 1 {
        roll(&mut pixels, width, height, ball);
    } else {
        let sw = width.div_ceil(ball.shrink);
        let sh = height.div_ceil(ball.shrink);
        let mut small = vec![f32::MAX; sw * sh];
        for sy in 0..sh {
            for sx in 0..sw {
                let mut v = f32::MAX;
                for y in sy * ball.shrink..((sy + 1) * ball.shrink).min(height) {
                    for x in sx * ball.shrink..((sx + 1) * ball.shrink).min(width) {
                        if pixels[y * width + x] < v {
                            v = pixels[y * width + x];
                        }
                    }
                }
                small[sy * sw + sx] = v;
            }
        }
        roll(&mut small, sw, sh, ball);
        for y in 0..height {
            for x in 0..width {
                let (y0, y1, yw) = interpolation(y, sh, ball.shrink);
                let (x0, x1, xw) = interpolation(x, sw, ball.shrink);
                let a = small[y0 * sw + x0] * xw + small[y0 * sw + x1] * (1.0 - xw);
                let b = small[y1 * sw + x0] * xw + small[y1 * sw + x1] * (1.0 - xw);
                pixels[y * width + x] = a * yw + b * (1.0 - yw);
            }
        }
    }
    if invert {
        for v in &mut pixels {
            *v = -*v;
        }
    }
    pixels
}

fn smooth_line(pixels: &mut [f32], length: usize, start: usize, stride: usize) {
    let mut v3 = pixels[start];
    let mut v2 = v3;
    for i in 0..length {
        let p = start + i * stride;
        let v1 = v2;
        v2 = v3;
        if i + 1 < length {
            v3 = pixels[p + stride];
        }
        let mean = (v1 + v2 + v3) * 0.333333333f32;
        if !mean.is_nan() {
            pixels[p] = mean;
        }
    }
}

fn interpolation(i: usize, small: usize, factor: usize) -> (usize, usize, f32) {
    if small == 1 {
        return (0, 0, 1.0);
    }
    // Java integer division truncates toward zero, including at the left edge.
    let index =
        ((i as isize - factor as isize / 2) / factor as isize).min(small as isize - 2) as usize;
    let distance = (i as f32 + 0.5) / factor as f32 - (index as f32 + 0.5);
    (index, index + 1, 1.0 - distance)
}

fn roll(pixels: &mut [f32], width: usize, height: usize, ball: &Ball) {
    let bw = ball.width;
    let radius = (bw / 2) as isize;
    let mut cache = vec![0.0f32; width * bw];
    for y in -radius..height as isize + radius {
        let incoming = y + radius;
        if incoming < height as isize {
            let row = incoming as usize;
            let ci = row % bw * width;
            cache[ci..ci + width].copy_from_slice(&pixels[row * width..(row + 1) * width]);
            pixels[row * width..(row + 1) * width].fill(-f32::MAX);
        }
        let y0 = (y - radius).max(0);
        let yend = (y + radius).min(height as isize - 1);
        for x in -radius..width as isize + radius {
            let x0 = (x - radius).max(0);
            let xend = (x + radius).min(width as isize - 1);
            let mut z = f32::MAX;
            for yp in y0..=yend {
                for xp in x0..=xend {
                    let bp = ((yp - y + radius) as usize) * bw + (xp - x + radius) as usize;
                    let reduced = cache[(yp as usize % bw) * width + xp as usize] - ball.data[bp];
                    if z > reduced {
                        z = reduced;
                    }
                }
            }
            for yp in y0..=yend {
                for xp in x0..=xend {
                    let bp = ((yp - y + radius) as usize) * bw + (xp - x + radius) as usize;
                    let i = yp as usize * width + xp as usize;
                    let candidate = z + ball.data[bp];
                    if pixels[i] < candidate {
                        pixels[i] = candidate;
                    }
                }
            }
        }
    }
}

fn rgb_to_hsb(r: u8, g: u8, b: u8) -> [u8; 3] {
    let (r, g, b) = (r as i32, g as i32, b as i32);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let saturation = if max == 0 {
        0.0
    } else {
        delta as f32 / max as f32
    };
    let mut hue = 0.0f32;
    if delta != 0 {
        let rc = (max - r) as f32 / delta as f32;
        let gc = (max - g) as f32 / delta as f32;
        let bc = (max - b) as f32 / delta as f32;
        hue = if r == max {
            bc - gc
        } else if g == max {
            2.0 + rc - bc
        } else {
            4.0 + gc - rc
        };
        hue /= 6.0;
        if hue < 0.0 {
            hue += 1.0;
        }
    }
    [
        (hue as f64 * 255.0) as u8,
        (saturation as f64 * 255.0) as u8,
        ((max as f32 / 255.0) as f64 * 255.0) as u8,
    ]
}

fn hsb_to_rgb(h: u8, s: u8, v: u8) -> [u8; 3] {
    let (h, s, v) = (
        (h as f64 / 255.0) as f32,
        (s as f64 / 255.0) as f32,
        (v as f64 / 255.0) as f32,
    );
    if s == 0.0 {
        let c = (v * 255.0 + 0.5) as u8;
        return [c, c, c];
    }
    let sector = (h - h.floor()) * 6.0;
    let f = sector - sector.floor();
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    let (r, g, b) = match sector as i32 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    [
        (r * 255.0 + 0.5) as u8,
        (g * 255.0 + 0.5) as u8,
        (b * 255.0 + 0.5) as u8,
    ]
}
