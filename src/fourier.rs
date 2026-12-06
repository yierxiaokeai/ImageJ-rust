//! ImageJ-compatible two-dimensional Fast Hartley Transform and spectra.
use crate::model::{Bounds, Frame, Pixels, Selection};

#[derive(Clone)]
pub struct Spectrum {
    size: usize,
    transformed: Vec<f32>,
    original: Frame,
}

/// Direction of the periodic stripes suppressed by the band-pass filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StripeDirection {
    None,
    Horizontal,
    Vertical,
}

impl StripeDirection {
    pub const ALL: [Self; 3] = [Self::None, Self::Horizontal, Self::Vertical];
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "无",
            Self::Horizontal => "水平条纹",
            Self::Vertical => "垂直条纹",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BandpassOptions {
    pub large: f64,
    pub small: f64,
    pub stripes: StripeDirection,
    pub tolerance: f64,
    pub autoscale: bool,
    pub saturate: bool,
}

impl Default for BandpassOptions {
    fn default() -> Self {
        Self {
            large: 40.0,
            small: 3.0,
            stripes: StripeDirection::None,
            tolerance: 5.0,
            autoscale: true,
            saturate: true,
        }
    }
}

/// Apply the ImageJ band-pass transform to a frame and preserve its pixel type.
pub fn bandpass(
    frame: &Frame,
    selection: Option<&Selection>,
    options: BandpassOptions,
) -> Result<(Frame, Frame), &'static str> {
    let (width, height) = frame.dimensions();
    let roi = selection.filter(|s| s.bounds().is_some());
    let bounds = roi
        .and_then(|s| s.bounds().cloned())
        .unwrap_or_else(|| Bounds::full(frame));
    if bounds.width() == 0 || bounds.height() == 0 || bounds.x.end > width || bounds.y.end > height
    {
        return Err("选区超出图像范围。");
    }
    let mut plane = Vec::with_capacity(bounds.width() * bounds.height());
    for y in bounds.y.clone() {
        for x in bounds.x.clone() {
            let i = y * width + x;
            let value = match frame.pixels() {
                Pixels::Rgb(p) => p[i * 3].max(p[i * 3 + 1]).max(p[i * 3 + 2]) as f32 / 255.0,
                Pixels::Rgba(p) => p[i * 4].max(p[i * 4 + 1]).max(p[i * 4 + 2]) as f32 / 255.0,
                _ => frame.pixels().value(i) as f32,
            };
            plane.push(value);
        }
    }
    let (filtered, filter) = bandpass_plane(
        &plane,
        bounds.width(),
        bounds.height(),
        options.large,
        options.small,
        options.stripes,
        options.tolerance,
    )?;
    let range = float_display_range(&filtered, options.autoscale && options.saturate);
    let mut out = frame.clone();
    for y in bounds.y.clone() {
        for x in bounds.x.clone() {
            if roi.is_some_and(|s| !s.contains(x, y)) {
                continue;
            }
            let i = y * width + x;
            let value = filtered[(y - bounds.y.start) * bounds.width() + x - bounds.x.start];
            match &mut out.pixels {
                Pixels::Gray8(p) => {
                    let value = if options.autoscale {
                        (value as f64 - range.0) * 255.0 / (range.1 - range.0)
                    } else {
                        value as f64
                    };
                    p[i] = (value + 0.5).clamp(0.0, 255.0) as u8;
                }
                Pixels::Gray16(p) => {
                    let value = if options.autoscale && range.1 != range.0 {
                        (value as f64 - range.0) * 65535.0 / (range.1 - range.0)
                    } else if options.autoscale {
                        value as f64 - range.0
                    } else {
                        value as f64
                    };
                    p[i] = (value + 0.5).clamp(0.0, 65535.0) as u16;
                }
                Pixels::Gray32(p) => p[i] = value,
                Pixels::Rgb(p) => {
                    let rgb = with_brightness([p[i * 3], p[i * 3 + 1], p[i * 3 + 2]], value);
                    p[i * 3..i * 3 + 3].copy_from_slice(&rgb);
                }
                Pixels::Rgba(p) => {
                    let rgb = with_brightness([p[i * 4], p[i * 4 + 1], p[i * 4 + 2]], value);
                    p[i * 4..i * 4 + 3].copy_from_slice(&rgb);
                }
            }
        }
    }
    Ok((out, filter))
}

fn float_display_range(values: &[f32], saturate: bool) -> (f64, f64) {
    let finite: Vec<f64> = values
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .map(f64::from)
        .collect();
    if finite.is_empty() {
        return (0.0, 0.0);
    }
    let min = finite.iter().copied().fold(f64::INFINITY, f64::min);
    let max = finite.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if min == max {
        return (min, max);
    }
    let mut histogram = [0usize; 256];
    for &v in &finite {
        let i = (((v - min) * 256.0 / (max - min)) as usize).min(255);
        histogram[i] += 1;
    }
    let threshold = if saturate { finite.len() / 200 } else { 0 };
    let mut count = 0;
    let mut low = 0;
    for (i, &n) in histogram.iter().enumerate() {
        count += n;
        if count > threshold {
            low = i;
            break;
        }
    }
    count = 0;
    let mut high = 255;
    for (i, &n) in histogram.iter().enumerate().rev() {
        count += n;
        if count > threshold {
            high = i;
            break;
        }
    }
    if high > low {
        (
            min + low as f64 * (max - min) / 256.0,
            min + high as f64 * (max - min) / 256.0,
        )
    } else {
        (min, max)
    }
}

/// Filter a rectangular float plane with ImageJ's mirror padding and Gaussian
/// frequency response. The returned filter image has its DC point centered.
pub fn bandpass_plane(
    pixels: &[f32],
    width: usize,
    height: usize,
    large: f64,
    small: f64,
    stripes: StripeDirection,
    tolerance: f64,
) -> Result<(Vec<f32>, Frame), &'static str> {
    if width == 0 || height == 0 || width.checked_mul(height) != Some(pixels.len()) {
        return Err("频域滤波图像尺寸无效。");
    }
    if !large.is_finite() || !small.is_finite() || !tolerance.is_finite() {
        return Err("频域滤波参数必须为有限数值。");
    }
    let required = width
        .max(height)
        .checked_mul(3)
        .and_then(|n| n.checked_add(1))
        .map(|n| n / 2)
        .and_then(|n| n.max(2).checked_next_power_of_two())
        .ok_or("图像尺寸过大，无法进行频域滤波。")?;
    let count = required
        .checked_mul(required)
        .filter(|&n| n <= 512 * 1024 * 1024 / 4)
        .ok_or("频域滤波所需内存过大。")?;
    let x0 = (required - width + 1) / 2;
    let y0 = (required - height + 1) / 2;
    let mirror = |pos: usize, origin: usize, len: usize| -> usize {
        let p = (pos as isize - origin as isize).rem_euclid((2 * len) as isize) as usize;
        if p < len { p } else { 2 * len - 1 - p }
    };
    let mut data = vec![0.0f32; count];
    for y in 0..required {
        let sy = mirror(y, y0, height);
        for x in 0..required {
            data[y * required + x] = pixels[sy * width + mirror(x, x0, width)];
        }
    }
    transform_2d(&mut data, required, false);
    let large_scale = (2.0 * large / required as f64).powi(2);
    let small_scale = (2.0 * small / required as f64).powi(2);
    let stripe_scale = ((100.0 - tolerance) / 100.0).powi(2);
    let mut filter = vec![1.0f32; count];
    for y in 0..required {
        let fy = y.min(required - y) as f64;
        let yl = (-(fy * fy) * large_scale).exp() as f32;
        let ys = (-(fy * fy) * small_scale).exp() as f32;
        for x in 0..required {
            if x == 0 && y == 0 {
                continue;
            }
            let fx = x.min(required - x) as f64;
            let xl = (-(fx * fx) * large_scale).exp() as f32;
            let xs = (-(fx * fx) * small_scale).exp() as f32;
            let mut factor = (1.0 - yl * xl) * ys * xs;
            let frequency = match stripes {
                StripeDirection::None => None,
                StripeDirection::Horizontal => Some(fx),
                StripeDirection::Vertical => Some(fy),
            };
            if let Some(frequency) = frequency {
                factor *= 1.0 - (-(frequency * frequency) * stripe_scale).exp() as f32;
            }
            let index = y * required + x;
            data[index] *= factor;
            filter[index] = factor;
        }
    }
    transform_2d(&mut data, required, true);
    let mut result = Vec::with_capacity(width * height);
    for y in 0..height {
        result.extend_from_slice(&data[(y + y0) * required + x0..(y + y0) * required + x0 + width]);
    }
    swap_quadrants(&mut filter, required);
    Ok((
        result,
        Frame::new(required, required, Pixels::Gray32(filter)).unwrap(),
    ))
}

impl Spectrum {
    pub fn forward(frame: &Frame, selection: Option<&Selection>) -> Result<Self, &'static str> {
        let bounds = match selection {
            Some(Selection::Line { from, to }) => Some(Bounds::between(*from, *to)),
            Some(selection) => selection.bounds().cloned(),
            None => None,
        };
        let source = bounds.map_or_else(|| frame.clone(), |bounds| frame.crop(bounds));
        let (width, height) = source.dimensions();
        let size = width
            .max(height)
            .max(2)
            .checked_next_power_of_two()
            .ok_or("图像尺寸过大，无法进行傅里叶变换。")?;
        let count = size
            .checked_mul(size)
            .ok_or("图像尺寸过大，无法进行傅里叶变换。")?;
        if count
            .checked_mul(4)
            .is_none_or(|bytes| bytes > 512 * 1024 * 1024)
        {
            return Err("傅里叶变换所需内存过大。");
        }
        let source_values: Vec<f32> = match source.pixels() {
            Pixels::Gray8(p) => p.iter().map(|&v| v as f32).collect(),
            Pixels::Gray16(p) => p.iter().map(|&v| v as f32).collect(),
            Pixels::Gray32(p) => p.clone(),
            Pixels::Rgb(p) => p
                .chunks_exact(3)
                .map(|p| p[0].max(p[1]).max(p[2]) as f32 / 255.0)
                .collect(),
            Pixels::Rgba(p) => p
                .chunks_exact(4)
                .map(|p| p[0].max(p[1]).max(p[2]) as f32 / 255.0)
                .collect(),
        };
        let mut sum = 0.0;
        let mut n = 0usize;
        for &v in &source_values {
            if v.is_finite() {
                sum += v as f64;
                n += 1;
            }
        }
        let mean = if n == 0 { f64::NAN } else { sum / n as f64 };
        let padded_value = match source.pixels() {
            Pixels::Gray8(_) => mean.clamp(0.0, 255.0) as u8 as f32,
            Pixels::Gray16(_) => mean.clamp(0.0, 65535.0) as u16 as f32,
            _ => mean as f32,
        };
        let mut transformed = vec![padded_value; count];
        for y in 0..height {
            transformed[y * size..y * size + width]
                .copy_from_slice(&source_values[y * width..(y + 1) * width]);
        }
        drop(source_values);
        transform_2d(&mut transformed, size, false);
        Ok(Self {
            size,
            transformed,
            original: source,
        })
    }

    pub fn size(&self) -> usize {
        self.size
    }
    pub fn coefficients(&self) -> &[f32] {
        &self.transformed
    }

    pub fn power_spectrum(&self) -> Frame {
        let mut min = f32::MAX;
        let mut max = f32::from_bits(1);
        for i in 0..self.transformed.len() {
            let v = self.power_at(i);
            if v < min {
                min = v;
            }
            if v > max {
                max = v;
            }
        }
        max = (max as f64).ln() as f32;
        min = (min as f64).ln() as f32;
        if min.is_nan() || max - min > 50.0 {
            min = max - 50.0;
        }
        let scale = (253.999f64 / (max - min) as f64) as f32;
        let mut output = Vec::with_capacity(self.transformed.len());
        for i in 0..self.transformed.len() {
            let value = self.power_at(i);
            let mut r = ((value as f64).ln() as f32 - min) * scale;
            if r.is_nan() || r < 0.0 {
                r = 0.0;
            }
            output.push(((r + 1.0) as i32) as u8);
        }
        swap_quadrants(&mut output, self.size);
        Frame::new(self.size, self.size, Pixels::Gray8(output)).unwrap()
    }

    fn raw_power_values(&self) -> Vec<f32> {
        (0..self.transformed.len())
            .map(|i| self.power_at(i))
            .collect()
    }

    fn power_at(&self, i: usize) -> f32 {
        let n = self.size;
        let (y, x) = (i / n, i % n);
        let a = self.transformed[i];
        let b = self.transformed[((n - y) % n) * n + (n - x) % n];
        (a * a + b * b) / 2.0
    }

    pub fn raw_power_spectrum(&self) -> Frame {
        let mut values = self.raw_power_values();
        swap_quadrants(&mut values, self.size);
        Frame::new(self.size, self.size, Pixels::Gray32(values)).unwrap()
    }

    pub fn complex(&self) -> (Frame, Frame) {
        let n = self.size;
        let mut real = vec![0.0; n * n];
        let mut imaginary = vec![0.0; n * n];
        for y in 0..n {
            for x in 0..n {
                let a = self.transformed[y * n + x];
                let b = self.transformed[((n - y) % n) * n + (n - x) % n];
                real[y * n + x] = (a + b) * 0.5;
                imaginary[y * n + x] = (-a + b) * 0.5;
            }
        }
        swap_quadrants(&mut real, n);
        swap_quadrants(&mut imaginary, n);
        (
            Frame::new(n, n, Pixels::Gray32(real)).unwrap(),
            Frame::new(n, n, Pixels::Gray32(imaginary)).unwrap(),
        )
    }

    pub fn inverse(&self, displayed: &Frame) -> Result<Frame, &'static str> {
        if displayed.dimensions() != (self.size, self.size) {
            return Err("频谱图尺寸已改变，无法执行逆变换。");
        }
        let Pixels::Gray8(mask) = displayed.pixels() else {
            return Err("逆变换需要 8 位频谱图。");
        };
        let mut data = self.transformed.clone();
        if mask.contains(&0) || mask.contains(&255) {
            let pass = mask.contains(&255);
            let selected = if pass { 255 } else { 0 };
            let mut mask = mask.clone();
            symmetrize(&mut mask, self.size, selected, if pass { 0 } else { 255 });
            for _ in 0..3 {
                smooth_periodic(&mut mask, self.size);
            }
            swap_quadrants(&mut mask, self.size);
            for (v, m) in data.iter_mut().zip(mask) {
                *v = (*v as f64 * f64::from(m) / 255.0) as f32;
            }
        }
        transform_2d(&mut data, self.size, true);
        let (width, height) = self.original.dimensions();
        let mut output = self.original.clone();
        for y in 0..height {
            for x in 0..width {
                let i = y * width + x;
                let value = data[y * self.size + x];
                match &mut output.pixels {
                    Pixels::Gray8(p) => p[i] = (value + 0.5).clamp(0.0, 255.0) as u8,
                    Pixels::Gray16(p) => p[i] = (value + 0.5).clamp(0.0, 65535.0) as u16,
                    Pixels::Gray32(p) => p[i] = value,
                    Pixels::Rgb(p) => {
                        let rgb = with_brightness([p[i * 3], p[i * 3 + 1], p[i * 3 + 2]], value);
                        p[i * 3..i * 3 + 3].copy_from_slice(&rgb);
                    }
                    Pixels::Rgba(p) => {
                        let rgb = with_brightness([p[i * 4], p[i * 4 + 1], p[i * 4 + 2]], value);
                        p[i * 4..i * 4 + 3].copy_from_slice(&rgb);
                    }
                }
            }
        }
        Ok(output)
    }
}

fn transform_2d(values: &mut [f32], size: usize, inverse: bool) {
    let mut cos = Vec::with_capacity(size / 4);
    let mut sin = Vec::with_capacity(size / 4);
    let mut theta = 0.0f64;
    let delta = 2.0 * std::f64::consts::PI / size as f64;
    for _ in 0..size / 4 {
        cos.push(theta.cos() as f32);
        sin.push(theta.sin() as f32);
        theta += delta;
    }
    let bits = size.ilog2();
    let reversed: Vec<usize> = (0..size)
        .map(|i| i.reverse_bits() >> (usize::BITS - bits))
        .collect();
    let mut tmp = vec![0.0; size];
    for row in 0..size {
        transform_row(
            values,
            row * size,
            inverse,
            size,
            &cos,
            &sin,
            &reversed,
            &mut tmp,
        );
    }
    transpose(values, size);
    for row in 0..size {
        transform_row(
            values,
            row * size,
            inverse,
            size,
            &cos,
            &sin,
            &reversed,
            &mut tmp,
        );
    }
    transpose(values, size);
    for row in 0..=size / 2 {
        for col in 0..=size / 2 {
            let mr = (size - row) % size;
            let mc = (size - col) % size;
            let (a, b, c, d) = (
                values[row * size + col],
                values[mr * size + col],
                values[row * size + mc],
                values[mr * size + mc],
            );
            let e = ((a + d) - (b + c)) / 2.0;
            values[row * size + col] = a - e;
            values[mr * size + col] = b + e;
            values[row * size + mc] = c + e;
            values[mr * size + mc] = d - e;
        }
    }
}

fn transform_row(
    x: &mut [f32],
    base: usize,
    inverse: bool,
    n: usize,
    cos: &[f32],
    sin: &[f32],
    reverse: &[usize],
    tmp: &mut [f32],
) {
    for i in 0..n {
        tmp[i] = x[base + reverse[i]];
    }
    x[base..base + n].copy_from_slice(tmp);
    // ImageJ 1.x skips the two-point butterfly, making 1×1 and 2×2
    // forward/inverse results numerically incorrect. Handle it explicitly.
    if n == 2 {
        let a = x[base];
        let b = x[base + 1];
        x[base] = a + b;
        x[base + 1] = a - b;
        if inverse {
            x[base] /= 2.0;
            x[base + 1] /= 2.0;
        }
        return;
    }
    let mut groups = n / 4;
    for group in 0..groups {
        let a = base + group * 4;
        let (r1, r2, r3, r4) = (
            x[a] + x[a + 1],
            x[a] - x[a + 1],
            x[a + 2] + x[a + 3],
            x[a + 2] - x[a + 3],
        );
        x[a] = r1 + r3;
        x[a + 1] = r2 + r4;
        x[a + 2] = r1 - r3;
        x[a + 3] = r2 - r4;
    }
    let mut group_size = 4;
    let mut butterflies = 2;
    groups /= 2;
    for _ in 2..n.ilog2() {
        for group in 0..groups {
            let a = base + group * group_size * 2;
            let b = a + group_size;
            let c = a + group_size / 2;
            let d = c + group_size;
            let t = x[a];
            x[a] += x[b];
            x[b] = t - x[b];
            let t = x[c];
            x[c] += x[d];
            x[d] = t - x[d];
            for k in 1..butterflies {
                let a = base + group * group_size * 2 + k;
                let b = a + group_size;
                let c = base + group * group_size * 2 + group_size - k;
                let d = c + group_size;
                let ci = k * groups;
                let r1 = x[b] * cos[ci] + x[d] * sin[ci];
                let r2 = x[d] * cos[ci] - x[b] * sin[ci];
                x[b] = x[a] - r1;
                x[a] += r1;
                x[d] = x[c] + r2;
                x[c] -= r2;
            }
        }
        group_size *= 2;
        butterflies *= 2;
        groups /= 2;
    }
    if inverse {
        for v in &mut x[base..base + n] {
            *v /= n as f32;
        }
    }
}

fn transpose<T: Copy>(values: &mut [T], size: usize) {
    for y in 0..size {
        for x in y + 1..size {
            values.swap(y * size + x, x * size + y);
        }
    }
}
fn swap_quadrants<T: Copy>(values: &mut [T], size: usize) {
    let h = size / 2;
    for y in 0..h {
        for x in 0..h {
            values.swap(y * size + x, (y + h) * size + x + h);
            values.swap(y * size + x + h, (y + h) * size + x);
        }
    }
}

fn symmetrize(mask: &mut [u8], n: usize, selected: u8, other: u8) {
    for i in 0..mask.len() {
        if mask[i] == selected {
            let opposite = if i % n == 0 {
                if i > 0 { n * n - i } else { 0 }
            } else if i < n {
                n - i
            } else {
                n * (n + 1) - i
            };
            mask[opposite] = selected;
        } else {
            mask[i] = other;
        }
    }
}
fn smooth_periodic(mask: &mut [u8], n: usize) {
    let input = mask.to_vec();
    for y in 0..n {
        for x in 0..n {
            let mut sum = 0u32;
            for dy in [n - 1, 0, 1] {
                for dx in [n - 1, 0, 1] {
                    sum += u32::from(input[((y + dy) % n) * n + (x + dx) % n]);
                }
            }
            mask[y * n + x] = ((sum + 4) / 9) as u8;
        }
    }
}

fn with_brightness(rgb: [u8; 3], brightness: f32) -> [u8; 3] {
    let (r, g, b) = (i32::from(rgb[0]), i32::from(rgb[1]), i32::from(rgb[2]));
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
    let v = brightness.clamp(0.0, 1.0);
    if saturation == 0.0 {
        let c = (v * 255.0 + 0.5) as u8;
        return [c, c, c];
    }
    let h = (hue - hue.floor()) * 6.0;
    let f = h - h.floor();
    let p = v * (1.0 - saturation);
    let q = v * (1.0 - saturation * f);
    let t = v * (1.0 - saturation * (1.0 - f));
    let (r, g, b) = match h as i32 {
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
