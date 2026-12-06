use crate::model::{Frame, Pixels, Selection};

pub fn blur(
    frame: &Frame,
    selection: Option<&Selection>,
    sigma: f64,
) -> Result<Frame, &'static str> {
    if !sigma.is_finite() || !(0.0..=10000.0).contains(&sigma) {
        return Err("高斯半径须为 0 到 10000 之间的有限数值。");
    }
    if sigma == 0.0 {
        return Ok(frame.clone());
    }
    let (width, height) = frame.dimensions();
    let (channels, accuracy) = match frame.pixels() {
        Pixels::Gray8(_) => (1, 0.002),
        Pixels::Gray16(_) | Pixels::Gray32(_) => (1, 0.0002),
        Pixels::Rgb(_) | Pixels::Rgba(_) => (3, 0.002),
    };
    let mut result = frame.clone();
    let roi = selection.filter(|s| s.bounds().is_some());
    for channel in 0..channels {
        let source: Vec<f32> = match frame.pixels() {
            Pixels::Gray8(p) => p.iter().map(|&v| v as f32).collect(),
            Pixels::Gray16(p) => p.iter().map(|&v| v as f32).collect(),
            Pixels::Gray32(p) => p.clone(),
            Pixels::Rgb(p) => p.chunks_exact(3).map(|v| v[channel] as f32).collect(),
            Pixels::Rgba(p) => p.chunks_exact(4).map(|v| v[channel] as f32).collect(),
        };
        let blurred = blur_plane(source, width, height, sigma, accuracy);
        for (i, &value) in blurred.iter().enumerate() {
            if roi.is_some_and(|s| !s.contains(i % width, i / width)) {
                continue;
            }
            match &mut result.pixels {
                Pixels::Gray8(p) => p[i] = (value + 0.5).clamp(0.0, 255.0) as u8,
                Pixels::Gray16(p) => p[i] = (value + 0.5).clamp(0.0, 65535.0) as u16,
                Pixels::Gray32(p) => p[i] = value,
                Pixels::Rgb(p) => p[i * 3 + channel] = (value + 0.5).clamp(0.0, 255.0) as u8,
                Pixels::Rgba(p) => p[i * 4 + channel] = (value + 0.5).clamp(0.0, 255.0) as u8,
            }
        }
    }
    Ok(result)
}

fn blur_plane(
    mut input: Vec<f32>,
    width: usize,
    height: usize,
    sigma: f64,
    accuracy: f64,
) -> Vec<f32> {
    let horizontal = LinePlan::new(width, sigma, accuracy);
    let vertical = LinePlan::new(height, sigma, accuracy);
    for y in 0..height {
        let row = &input[y * width..(y + 1) * width];
        let blurred = horizontal.apply(row);
        input[y * width..(y + 1) * width].copy_from_slice(&blurred);
    }
    for x in 0..width {
        let column: Vec<_> = (0..height).map(|y| input[y * width + x]).collect();
        for (y, value) in vertical.apply(&column).into_iter().enumerate() {
            input[y * width + x] = value;
        }
    }
    input
}

fn gaussian_kernel(sigma: f64, accuracy: f64, max_length: usize) -> (Vec<f32>, Vec<f32>) {
    let max_radius = max_length.max(50);
    let radius = ((sigma * (-2.0 * accuracy.ln()).sqrt()).ceil() as usize + 1).min(max_radius);
    let mut kernel: Vec<f32> = (0..radius)
        .map(|i| (-0.5 * (i as f64).powi(2) / sigma / sigma).exp() as f32)
        .collect();
    if radius < max_radius && radius > 3 {
        let mut slope = f64::MAX;
        let mut r = radius;
        while r > radius / 2 {
            r -= 1;
            let candidate = f64::from(kernel[r]).sqrt() / (radius - r) as f64;
            if candidate < slope {
                slope = candidate;
            } else {
                break;
            }
        }
        for (i, v) in kernel.iter_mut().enumerate().skip(r + 2) {
            *v = ((radius - i).pow(2) as f64 * slope * slope) as f32;
        }
    }
    let sum = if radius < max_radius {
        f64::from(kernel[0]) + kernel[1..].iter().map(|&v| f64::from(2.0 * v)).sum::<f64>()
    } else {
        sigma * (2.0 * std::f64::consts::PI).sqrt()
    };
    let mut running = 0.5 + 0.5 * f64::from(kernel[0]) / sum;
    let mut tail = vec![0.0; radius];
    for i in 0..radius {
        let v = f64::from(kernel[i]) / sum;
        kernel[i] = v as f32;
        running -= v;
        tail[i] = running as f32;
    }
    (kernel, tail)
}

fn convolve(input: &[f32], kernel: &[f32], tail: &[f32], from: usize, to: usize) -> Vec<f32> {
    let n = input.len();
    let radius = kernel.len();
    let mut output = vec![0.0; n];
    for i in from..to {
        let mut value = input[i] * kernel[0];
        if i < radius {
            value += tail[i] * input[0];
        }
        if (i < radius && i + radius > n) || (i >= radius && i + radius >= n) {
            value += tail[n - i - 1] * input[n - 1];
        }
        for k in 1..radius {
            let mut pair = 0.0;
            if k <= i {
                pair += input[i - k];
            }
            if i + k < n {
                pair += input[i + k];
            }
            value += kernel[k] * pair;
        }
        output[i] = value;
    }
    output
}

enum LinePlan {
    Direct {
        kernel: Vec<f32>,
        tail: Vec<f32>,
    },
    Reduced {
        reduce: usize,
        new_length: usize,
        down: Vec<f32>,
        kernel: Vec<f32>,
        tail: Vec<f32>,
        up: Vec<f32>,
    },
}

impl LinePlan {
    fn new(n: usize, sigma: f64, accuracy: f64) -> Self {
        if sigma <= 8.5 {
            let (kernel, tail) = gaussian_kernel(sigma, accuracy, n);
            return Self::Direct { kernel, tail };
        }
        let reduce = ((sigma / 4.0).floor() as usize).clamp(1, n);
        let scaled_sigma =
            (sigma * sigma / (reduce * reduce) as f64 - 1.0 / 3.0 - 1.0 / 4.0).sqrt();
        let new_length = n.div_ceil(reduce) + 6;
        let (kernel, tail) = gaussian_kernel(scaled_sigma, accuracy, new_length);
        Self::Reduced {
            reduce,
            new_length,
            down: down_kernel(reduce),
            kernel,
            tail,
            up: up_kernel(reduce),
        }
    }

    fn apply(&self, input: &[f32]) -> Vec<f32> {
        let n = input.len();
        let Self::Reduced {
            reduce,
            new_length,
            down,
            kernel,
            tail,
            up,
        } = self
        else {
            let Self::Direct { kernel, tail } = self else {
                unreachable!()
            };
            return convolve(input, kernel, tail, 0, n);
        };
        let (reduce, new_length) = (*reduce, *new_length);
        let unscaled0 = -(3 * reduce as isize);
        let mut cache = vec![0.0f32; new_length];
        let mut p = unscaled0 - (reduce * 3 / 2) as isize;
        for xout in -1isize..=new_length as isize {
            let (mut a, mut b, mut c) = (0.0f32, 0.0f32, 0.0f32);
            for x in 0..reduce {
                let v = input[p.clamp(0, n as isize - 1) as usize];
                a += v * down[x + 2 * reduce];
                b += v * down[x + reduce];
                c += v * down[x];
                p += 1;
            }
            if xout > 0 {
                cache[xout as usize - 1] += a;
            }
            if xout >= 0 && xout < new_length as isize {
                cache[xout as usize] += b;
            }
            if xout + 1 < new_length as isize {
                cache[(xout + 1) as usize] = c;
            }
        }
        let cache = convolve(&cache, kernel, tail, 1, new_length - 1);
        (0..n)
            .map(|xout| {
                let offset = xout + 3 * reduce + reduce - 1;
                let xin = offset / reduce;
                let x = reduce - 1 - offset % reduce;
                cache[xin - 2] * up[x]
                    + cache[xin - 1] * up[x + reduce]
                    + cache[xin] * up[x + 2 * reduce]
                    + cache[xin + 1] * up[x + 3 * reduce]
            })
            .collect()
    }
}

fn down_kernel(unit: usize) -> Vec<f32> {
    let mid = unit * 3 / 2;
    let mut kernel = vec![0.0; 3 * unit];
    for i in 0..=unit / 2 {
        let x = i as f64 / unit as f64;
        let value = ((0.75 - x * x) / unit as f64) as f32;
        kernel[mid - i] = value;
        kernel[mid + i] = value;
    }
    for i in unit / 2 + 1..(unit * 3 + 1) / 2 {
        let x = i as f64 / unit as f64;
        let value = ((0.125 + 0.5 * (x - 1.0) * (x - 2.0)) / unit as f64) as f32;
        kernel[mid - i] = value;
        kernel[mid + i] = value;
    }
    kernel
}

fn up_kernel(unit: usize) -> Vec<f32> {
    let mid = 2 * unit;
    let mut kernel = vec![0.0; 4 * unit];
    for i in 0..unit {
        let x = i as f64 / unit as f64;
        let value = (2.0 / 3.0 - x * x * (1.0 - 0.5 * x)) as f32;
        kernel[mid + i] = value;
        kernel[mid - i] = value;
    }
    for i in unit..2 * unit {
        let x = i as f64 / unit as f64;
        let value = ((2.0 - x).powi(3) / 6.0) as f32;
        kernel[mid + i] = value;
        kernel[mid - i] = value;
    }
    kernel
}
