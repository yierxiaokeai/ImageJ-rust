use crate::model::{Bounds, Calibration, Frame, Pixels, Selection, Stack};

pub fn line_profile(
    frame: &Frame,
    scale: &Calibration,
    from: [usize; 2],
    to: [usize; 2],
) -> Result<Vec<(f64, f64)>, &'static str> {
    let (width, height) = frame.dimensions();
    if [from, to].iter().any(|p| p[0] >= width || p[1] >= height) {
        return Err("直线端点超出图像范围。");
    }
    let dx = to[0] as f64 - from[0] as f64;
    let dy = to[1] as f64 - from[1] as f64;
    let steps = dx.hypot(dy).round() as usize;
    let distance = scale.length(from, to);
    Ok((0..=steps)
        .map(|i| {
            let t = if steps == 0 {
                0.0
            } else {
                i as f64 / steps as f64
            };
            let x = (from[0] as f64 + dx * t).round() as usize;
            let y = (from[1] as f64 + dy * t).round() as usize;
            let index = y * width + x;
            let value = match frame.pixels().color(index) {
                Some([r, g, b, _]) => f64::from(((r as f64 + g as f64 + b as f64) / 3.0) as f32),
                None => frame.value_at(x, y),
            };
            (distance * t, value)
        })
        .collect())
}

/// Bilinear mode follows ImageJ's interpolated intensity sampling while
/// distances represent the actual evenly spaced locations along the line.
pub fn line_profile_interpolated(
    frame: &Frame,
    scale: &Calibration,
    from: [usize; 2],
    to: [usize; 2],
) -> Result<Vec<(f64, f64)>, &'static str> {
    let (width, height) = frame.dimensions();
    if [from, to].iter().any(|p| p[0] >= width || p[1] >= height) {
        return Err("直线端点超出图像范围。");
    }
    let dx = to[0] as f64 - from[0] as f64;
    let dy = to[1] as f64 - from[1] as f64;
    let steps = dx.hypot(dy).round() as usize;
    let distance = scale.length(from, to);
    let (sx, sy) = if steps == 0 {
        (0.0, 0.0)
    } else {
        (dx / steps as f64, dy / steps as f64)
    };
    let (mut x, mut y) = (from[0] as f64, from[1] as f64);
    let pixel = |x: usize, y: usize| -> f64 {
        match frame.pixels().color(y * width + x) {
            Some([r, g, b, _]) => {
                f64::from((r as f64 / 3.0 + g as f64 / 3.0 + b as f64 / 3.0) as f32)
            }
            None => frame.value_at(x, y),
        }
    };
    let mut out = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let bx = (x as isize).clamp(0, width as isize - 1) as usize;
        let by = (y as isize).clamp(0, height as isize - 1) as usize;
        let fx = (x - x.trunc()).max(0.0);
        let fy = (y - y.trunc()).max(0.0);
        let right = (bx + 1).min(width - 1);
        let down = (by + 1).min(height - 1);
        let ll = pixel(bx, by);
        let lr = pixel(right, by);
        let ul = pixel(bx, down);
        let ur = pixel(right, down);
        let lower = ll + fx * (lr - ll);
        let upper = ul + fx * (ur - ul);
        let value = lower + fy * (upper - lower);
        let t = if steps == 0 {
            0.0
        } else {
            i as f64 / steps as f64
        };
        out.push((distance * t, value));
        x += sx;
        y += sy;
    }
    Ok(out)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileDirection {
    Horizontal,
    Vertical,
}

/// Average the pixels across a rectangular selection, one column or row at a time.
pub fn rectangle_profile(
    frame: &Frame,
    scale: &Calibration,
    bounds: &Bounds,
    direction: ProfileDirection,
) -> Result<Vec<(f64, f64)>, &'static str> {
    let (width, height) = frame.dimensions();
    if bounds.x.start >= bounds.x.end
        || bounds.y.start >= bounds.y.end
        || bounds.x.end > width
        || bounds.y.end > height
    {
        return Err("矩形选区超出图像范围。");
    }
    let (length, cross_length, step) = match direction {
        ProfileDirection::Horizontal => (bounds.width(), bounds.height(), scale.pixel_width),
        ProfileDirection::Vertical => (bounds.height(), bounds.width(), scale.pixel_height),
    };
    let mut output = Vec::with_capacity(length);
    for i in 0..length {
        let mut sum = 0.0;
        let mut count = 0usize;
        for j in 0..cross_length {
            let (x, y) = match direction {
                ProfileDirection::Horizontal => (bounds.x.start + i, bounds.y.start + j),
                ProfileDirection::Vertical => (bounds.x.start + j, bounds.y.start + i),
            };
            let value = match frame.pixels().color(y * width + x) {
                Some([r, g, b, _]) => {
                    f64::from((r as f64 / 3.0 + g as f64 / 3.0 + b as f64 / 3.0) as f32)
                }
                None => frame.value_at(x, y),
            };
            if !value.is_nan() {
                sum += value;
                count += 1;
            }
        }
        output.push((i as f64 * step, sum / count as f64));
    }
    Ok(output)
}

/// Mean intensity per slice. Line ROIs use the chosen line-profile sampler;
/// area ROIs can restrict the mean to the current threshold.
pub fn z_profile(
    stack: &Stack,
    roi: Option<&Selection>,
    threshold: Option<Threshold>,
    interpolate: bool,
) -> Result<(String, Vec<(f64, f64)>), &'static str> {
    if stack.axes().is_hyperstack() {
        return Err("超栈的 Z 轴剖面尚不支持；请先提取单通道和时间点。");
    }
    if stack.frames().len() < 2 {
        return Err("Z 轴剖面需要至少两个切片。");
    }
    let scale = &stack.scale;
    let calibrated = scale.pixel_width != 1.0
        || scale.pixel_height != 1.0
        || scale.pixel_depth != 1.0
        || !matches!(scale.unit.as_str(), "px" | "pixel" | "pixels");
    let unit = if calibrated {
        scale.unit.clone()
    } else {
        "切片".into()
    };
    let mut samples = Vec::with_capacity(stack.frames().len());
    for (page, frame) in stack.frames().iter().enumerate() {
        let mean = match roi {
            Some(Selection::Line { from, to }) => {
                let profile = if interpolate {
                    line_profile_interpolated(frame, scale, *from, *to)?
                } else {
                    line_profile(frame, scale, *from, *to)?
                };
                let mut sum = 0.0;
                let mut count = 0usize;
                for (_, value) in profile {
                    let v = value as f32;
                    if v.is_finite() {
                        sum += v as f64;
                        count += 1;
                    }
                }
                sum / count as f64
            }
            _ => {
                let limit = if frame.pixels().is_color() {
                    None
                } else {
                    threshold
                };
                measure_core(frame, roi, limit).map_or(f64::NAN, |stats| stats.mean)
            }
        };
        let position = if calibrated {
            (page as f64 * (scale.pixel_depth as f32 as f64)) as f32 as f64
        } else {
            (page + 1) as f64
        };
        samples.push((position, mean as f32 as f64));
    }
    Ok((unit, samples))
}

#[derive(Clone, Copy)]
pub enum Projection {
    Maximum,
    Minimum,
    Mean,
    Sum,
    StdDev,
    Median,
}

pub fn project(stack: &Stack, method: Projection) -> Result<Frame, &'static str> {
    project_range(stack, method, 0..stack.frames().len())
}

/// Project Z separately for each channel and time point, or T when Z is singleton.
pub fn project_hyperstack(
    stack: &Stack,
    method: Projection,
    range: std::ops::Range<usize>,
    current_time: usize,
    all_times: bool,
) -> Result<Stack, &'static str> {
    let axes = stack.axes();
    if !axes.is_hyperstack() {
        return Err("需要多通道或时间序列图像。");
    }
    let project_time = axes.slices == 1 && axes.frames > 1;
    let extent = if project_time {
        axes.frames
    } else {
        axes.slices
    };
    if range.start >= range.end || range.end > extent || current_time >= axes.frames {
        return Err("投影范围无效。");
    }
    let times = if project_time || !all_times {
        current_time..current_time + 1
    } else {
        0..axes.frames
    };
    let output_times = times.len();
    let mut frames = Vec::with_capacity(output_times * axes.channels);
    for time in times {
        for channel in 0..axes.channels {
            let pages: Vec<usize> = range
                .clone()
                .map(|index| {
                    let (slice, time) = if project_time {
                        (0, index)
                    } else {
                        (index, time)
                    };
                    axes.page(channel, slice, time)
                        .expect("validated coordinates")
                })
                .collect();
            let source = stack.select_pages(&pages)?;
            frames.push(project(&source, method)?);
        }
    }
    let mut result = Stack::new(frames, stack.scale.clone())?;
    result.set_axes(crate::model::StackAxes {
        channels: axes.channels,
        slices: 1,
        frames: output_times,
    })?;
    Ok(result)
}

pub fn project_range(
    stack: &Stack,
    method: Projection,
    range: std::ops::Range<usize>,
) -> Result<Frame, &'static str> {
    if stack.axes().is_hyperstack() {
        return Err("超栈的 Z 轴投影尚不支持；请先提取单通道和时间点。");
    }
    if range.start >= range.end || range.end > stack.frames().len() {
        return Err("投影切片范围无效。");
    }
    let first = stack.frame(range.start);
    if matches!(first.pixels(), Pixels::Rgb(_)) {
        return project_rgb(stack, method, range);
    }
    if matches!(first.pixels(), Pixels::Rgba(_)) {
        return Err("RGBA 图像含透明度，请先拆分颜色与透明度通道再投影。");
    }
    if matches!(first.pixels(), Pixels::Gray32(_)) {
        return project_float(stack, method, range);
    }
    let (width, height) = first.dimensions();
    let mut values = Vec::with_capacity(width * height);
    let mut samples = Vec::with_capacity(range.len());
    for i in 0..width * height {
        let mut count = 0;
        let mut mean = 0.0;
        let mut m2 = 0.0;
        samples.clear();
        let mut value = match method {
            Projection::Maximum => f64::NEG_INFINITY,
            Projection::Minimum => f64::INFINITY,
            _ => 0.0,
        };
        for frame in &stack.frames()[range.clone()] {
            let sample = frame.pixels().value(i);
            if sample.is_finite() {
                count += 1;
                if matches!(method, Projection::StdDev) {
                    let delta = sample - mean;
                    mean += delta / count as f64;
                    m2 += delta * (sample - mean);
                }
                if matches!(method, Projection::Median) {
                    samples.push(sample);
                }
                value = match method {
                    Projection::Maximum => value.max(sample),
                    Projection::Minimum => value.min(sample),
                    _ => value + sample,
                };
            }
        }
        values.push(if count == 0 {
            f64::NAN
        } else if matches!(method, Projection::Mean) {
            value / count as f64
        } else if matches!(method, Projection::StdDev) {
            if count > 1 {
                (m2 / (count - 1) as f64).sqrt()
            } else {
                0.0
            }
        } else if matches!(method, Projection::Median) {
            samples.sort_unstable_by(f64::total_cmp);
            let middle = count / 2;
            if count % 2 == 0 {
                (samples[middle - 1] + samples[middle]) / 2.0
            } else {
                samples[middle]
            }
        } else {
            value
        });
    }
    let pixels = match (first.pixels(), method) {
        (Pixels::Gray8(_), Projection::Maximum | Projection::Minimum | Projection::Mean) => {
            Pixels::Gray8(values.into_iter().map(|v| v.round() as u8).collect())
        }
        (Pixels::Gray16(_), Projection::Maximum | Projection::Minimum | Projection::Mean) => {
            Pixels::Gray16(values.into_iter().map(|v| v.round() as u16).collect())
        }
        _ => Pixels::Gray32(values.into_iter().map(|v| v as f32).collect()),
    };
    Frame::new(width, height, pixels)
}

fn project_float(
    stack: &Stack,
    method: Projection,
    range: std::ops::Range<usize>,
) -> Result<Frame, &'static str> {
    let (width, height) = stack.frame(range.start).dimensions();
    let mut output = Vec::with_capacity(width * height);
    let mut samples = Vec::with_capacity(range.len());
    for i in 0..width * height {
        samples.clear();
        for frame in &stack.frames()[range.clone()] {
            let Pixels::Gray32(values) = frame.pixels() else {
                unreachable!()
            };
            samples.push(values[i]);
        }
        let value = match method {
            Projection::Mean => {
                let mut sum = 0.0_f64;
                let mut count = 0;
                for &v in &samples {
                    if !v.is_nan() {
                        sum += f64::from(v);
                        count += 1;
                    }
                }
                (sum / count as f64) as f32
            }
            Projection::Maximum => samples
                .iter()
                .fold(-f32::MAX, |a, &v| if v > a { v } else { a }),
            Projection::Minimum => samples
                .iter()
                .fold(f32::MAX, |a, &v| if v < a { v } else { a }),
            Projection::Sum => samples.iter().fold(0.0_f32, |a, &v| a + v),
            Projection::StdDev => {
                let n = samples.len() as f64;
                let sum: f64 = samples.iter().map(|&v| f64::from(v)).sum();
                let sum2: f64 = samples.iter().map(|&v| f64::from(v) * f64::from(v)).sum();
                let variance = (n * sum2 - sum * sum) / n;
                if n > 1.0 && variance > 0.0 {
                    (variance / (n - 1.0)).sqrt() as f32
                } else {
                    0.0
                }
            }
            Projection::Median => {
                samples.sort_unstable_by(|a, b| match (a.is_nan(), b.is_nan()) {
                    (true, false) => std::cmp::Ordering::Greater,
                    (false, true) => std::cmp::Ordering::Less,
                    _ => a.total_cmp(b),
                });
                let middle = samples.len() / 2;
                if samples.len() % 2 == 0 {
                    (samples[middle - 1] + samples[middle]) / 2.0
                } else {
                    samples[middle]
                }
            }
        };
        output.push(value);
    }
    Frame::new(width, height, Pixels::Gray32(output))
}

fn project_rgb(
    stack: &Stack,
    method: Projection,
    range: std::ops::Range<usize>,
) -> Result<Frame, &'static str> {
    let (width, height) = stack.frame(range.start).dimensions();
    if matches!(method, Projection::Sum | Projection::StdDev) {
        let mut raw = vec![0.0_f32; width * height * 3];
        let mut global_max = 0.0_f64;
        for (index, output) in raw.iter_mut().enumerate() {
            let mut sum = 0.0_f64;
            let mut sum2 = 0.0_f64;
            let mut float_sum = 0.0_f32;
            for frame in &stack.frames()[range.clone()] {
                let Pixels::Rgb(source) = frame.pixels() else {
                    unreachable!()
                };
                let value = f64::from(source[index]);
                float_sum += value as f32;
                sum += value;
                sum2 += value * value;
            }
            let n = range.len() as f64;
            *output = if matches!(method, Projection::Sum) {
                float_sum
            } else {
                let variance = (n * sum2 - sum * sum) / n;
                if n > 1.0 && variance > 0.0 {
                    (variance / (n - 1.0)).sqrt() as f32
                } else {
                    0.0
                }
            };
            global_max = global_max.max(f64::from(*output));
        }
        let scale = (255.0 / global_max) as f32;
        for value in &mut raw {
            *value *= scale;
        }
        let mut limits = [(f32::INFINITY, f32::NEG_INFINITY); 3];
        for (i, value) in raw.iter().enumerate() {
            if !value.is_nan() {
                let pair = &mut limits[i % 3];
                pair.0 = pair.0.min(*value);
                pair.1 = pair.1.max(*value);
            }
        }
        let output = raw
            .iter()
            .enumerate()
            .map(|(i, &value)| {
                let (min, max) = limits[i % 3];
                let scaled = (f64::from(value) - f64::from(min)).max(0.0)
                    * (255.0 / (f64::from(max) - f64::from(min)));
                (scaled + 0.5) as u8
            })
            .collect();
        return Frame::new(width, height, Pixels::Rgb(output));
    }
    let mut output = Vec::with_capacity(width * height * 3);
    let mut samples = Vec::with_capacity(range.len());
    for pixel in 0..width * height {
        for channel in 0..3 {
            samples.clear();
            for frame in &stack.frames()[range.clone()] {
                let Pixels::Rgb(source) = frame.pixels() else {
                    unreachable!()
                };
                samples.push(source[pixel * 3 + channel]);
            }
            let value = match method {
                Projection::Maximum => *samples.iter().max().unwrap(),
                Projection::Minimum => *samples.iter().min().unwrap(),
                Projection::Mean => {
                    let sum: u64 = samples.iter().map(|&x| u64::from(x)).sum();
                    (sum as f64 / samples.len() as f64).round() as u8
                }
                Projection::Median => {
                    samples.sort_unstable();
                    let i = samples.len() / 2;
                    if samples.len() % 2 == 0 {
                        ((u16::from(samples[i - 1]) + u16::from(samples[i]) + 1) / 2) as u8
                    } else {
                        samples[i]
                    }
                }
                _ => unreachable!(),
            };
            output.push(value);
        }
    }
    Frame::new(width, height, Pixels::Rgb(output))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stats {
    pub count: usize,
    pub mean: f64,
    pub std_dev: f64,
    pub min: f64,
    pub max: f64,
    pub sum: f64,
    pub centroid: [f64; 2],
    pub center_of_mass: [f64; 2],
    pub skewness: f64,
    pub kurtosis: f64,
    pub median: Option<f64>,
    pub mode: Option<f64>,
    pub area_fraction: Option<f64>,
    pub fraction_threshold: Option<Threshold>,
}

pub struct RegionGeometry {
    pub perimeter: f64,
    pub ellipse: crate::particle_shape::EllipseFit,
    pub shape: crate::particle_shape::ShapeMeasurements,
}

/// Selection perimeter is independent of the threshold; ellipse moments use
/// the threshold mask when measurements are limited to that range.
pub fn region_geometry(
    frame: &Frame,
    roi: Option<&Selection>,
    scale: &Calibration,
    threshold: Option<Threshold>,
    count: usize,
) -> Option<RegionGeometry> {
    use crate::particle_shape::{EllipseMoments, rectangle_ellipse, traced_perimeter};
    let roi = roi.filter(|selection| selection.bounds().is_some());
    let bounds = roi
        .and_then(Selection::bounds)
        .cloned()
        .unwrap_or_else(|| Bounds::full(frame));
    let pw = scale.pixel_width;
    let ph = scale.pixel_height;
    let perimeter = match roi {
        None => 2.0 * bounds.width() as f64 + 2.0 * bounds.height() as f64,
        Some(Selection::Rectangle(_)) => {
            2.0 * bounds.width() as f64 * pw + 2.0 * bounds.height() as f64 * ph
        }
        Some(Selection::Ellipse(_)) => {
            let a = bounds.width() as f64 * pw * 0.5;
            let b = bounds.height() as f64 * ph * 0.5;
            std::f64::consts::PI * (3.0 * (a + b) - ((3.0 * a + b) * (a + 3.0 * b)).sqrt())
        }
        Some(Selection::Polygon { points, .. }) => {
            if (0..points.len()).all(|i| {
                let a = points[i];
                let b = points[(i + 1) % points.len()];
                a[0] == b[0] || a[1] == b[1]
            }) {
                traced_perimeter(points).length(pw, ph)
            } else {
                (0..points.len())
                    .map(|i| {
                        let a = points[i];
                        let b = points[(i + 1) % points.len()];
                        (a[0].abs_diff(b[0]) as f64 * pw).hypot(a[1].abs_diff(b[1]) as f64 * ph)
                    })
                    .sum()
            }
        }
        Some(Selection::Line { .. }) => unreachable!(),
    };
    let ellipse =
        if threshold.is_none() && (roi.is_none() || matches!(roi, Some(Selection::Rectangle(_)))) {
            rectangle_ellipse(
                bounds.x.start,
                bounds.y.start,
                bounds.width(),
                bounds.height(),
            )
        } else {
            let mut moments = EllipseMoments::new();
            let mut count = 0;
            for y in bounds.y.clone() {
                for x in bounds.x.clone() {
                    if roi.is_some_and(|area| !area.contains(x, y)) {
                        continue;
                    }
                    let value = frame.value_at(x, y);
                    if threshold.is_some_and(|t| !value.is_nan() && !t.includes(value)) {
                        continue;
                    }
                    moments.add(x, y);
                    count += 1;
                }
            }
            if count == 0 {
                return None;
            }
            moments.fit_masked()
        };
    let mut shape = match roi {
        Some(Selection::Polygon { points, .. }) => {
            crate::particle_shape::shape_measurements(points, count, pw, ph)
        }
        Some(Selection::Ellipse(_)) => {
            let outline = crate::particle_shape::oval_float_outline(
                bounds.x.start,
                bounds.y.start,
                bounds.width(),
                bounds.height(),
            );
            let mut shape =
                crate::particle_shape::shape_measurements_float(&outline, count, pw, ph);
            let width = bounds.width() as f64;
            let height = bounds.height() as f64;
            let vertical = ph * height > pw * width;
            shape.feret = if vertical { height * ph } else { width * pw };
            shape.min_feret = if vertical { width * pw } else { height * ph };
            shape.feret_angle = if vertical { 90.0 } else { 0.0 };
            shape.feret_x = (bounds.x.start as f64 + if vertical { 0.5 * width } else { 0.0 }) * pw;
            shape.feret_y =
                (bounds.y.start as f64 + if vertical { height } else { 0.5 * height }) * ph;
            shape
        }
        None | Some(Selection::Rectangle(_)) => {
            let points = [
                [bounds.x.start, bounds.y.start],
                [bounds.x.end, bounds.y.start],
                [bounds.x.end, bounds.y.end],
                [bounds.x.start, bounds.y.end],
            ];
            let (sx, sy) = if roi.is_none() { (1.0, 1.0) } else { (pw, ph) };
            crate::particle_shape::shape_measurements(&points, count, sx, sy)
        }
        Some(Selection::Line { .. }) => unreachable!(),
    };
    if roi.is_none() {
        shape.solidity = 1.0;
    }
    Some(RegionGeometry {
        perimeter,
        ellipse,
        shape,
    })
}

fn for_region(frame: &Frame, region: Option<&Selection>, mut visit: impl FnMut(usize, usize, f64)) {
    let bounds = region
        .and_then(Selection::bounds)
        .cloned()
        .unwrap_or_else(|| Bounds::full(frame));
    for y in bounds.y {
        for x in bounds.x.clone() {
            if region.is_none_or(|r| r.bounds().is_none() || r.contains(x, y)) {
                let p = frame.value_at(x, y);
                if p.is_finite() {
                    visit(x, y, p);
                }
            }
        }
    }
}

pub fn measure(frame: &Frame, region: Option<&Selection>) -> Option<Stats> {
    measure_core(frame, region, None)
}

pub fn measure_with_threshold(
    frame: &Frame,
    region: Option<&Selection>,
    threshold: Option<Threshold>,
) -> Option<Stats> {
    let mut stats = measure_core(frame, region, threshold)?;
    stats.median = Some(if matches!(frame.pixels(), Pixels::Gray32(_)) {
        let mut samples = Vec::with_capacity(stats.count);
        for_region(frame, region, |_, _, value| {
            if threshold.is_none_or(|limit| limit.includes(value)) {
                samples.push(value as f32);
            }
        });
        let bin_size = (stats.max - stats.min) / 256.0;
        let mut histogram = [0usize; 256];
        for &value in &samples {
            let index = if bin_size == 0.0 {
                0
            } else {
                (((f64::from(value) - stats.min) / bin_size) as usize).min(255)
            };
            histogram[index] += 1;
        }
        let mut best = 0;
        for i in 1..256 {
            if histogram[i] > histogram[best] {
                best = i;
            }
        }
        stats.mode = Some(
            stats.min + best as f64 * bin_size + if bin_size == 1.0 { 0.0 } else { bin_size / 2.0 },
        );
        let middle = samples.len() / 2;
        let (lower, pivot, _) = samples.select_nth_unstable_by(middle, f32::total_cmp);
        let median = if stats.count % 2 == 0 {
            let previous = lower.iter().copied().max_by(f32::total_cmp).unwrap();
            (previous + *pivot) / 2.0
        } else {
            *pivot
        };
        f64::from(median)
    } else {
        let bins = if matches!(frame.pixels(), Pixels::Gray16(_)) {
            65536
        } else {
            256
        };
        let mut histogram = vec![0usize; bins];
        for_region(frame, region, |_, _, value| {
            if threshold.is_none_or(|limit| limit.includes(value)) {
                histogram[value as usize] += 1;
            }
        });
        let mut best = 0;
        for i in 1..bins {
            if histogram[i] > histogram[best] {
                best = i;
            }
        }
        stats.mode = Some(best as f64);
        let mut cumulative = 0;
        histogram
            .iter()
            .position(|&count| {
                cumulative += count;
                cumulative > stats.count / 2
            })
            .unwrap() as f64
    });
    Some(stats)
}

pub fn measure_with_active_threshold(
    frame: &Frame,
    region: Option<&Selection>,
    limit: Option<Threshold>,
    active: Option<Threshold>,
) -> Option<Stats> {
    let mut stats = measure_with_threshold(frame, region, limit)?;
    stats.area_fraction = area_fraction(frame, region, active);
    stats.fraction_threshold = active.filter(|_| stats.area_fraction.is_some());
    Some(stats)
}

fn area_fraction(
    frame: &Frame,
    region: Option<&Selection>,
    threshold: Option<Threshold>,
) -> Option<f64> {
    if frame.pixels().is_color() {
        return None;
    }
    let bounds = region
        .and_then(Selection::bounds)
        .cloned()
        .unwrap_or_else(|| Bounds::full(frame));
    let float = matches!(frame.pixels(), Pixels::Gray32(_));
    let threshold = threshold.map(|t| {
        if float {
            Threshold {
                low: (t.low as f32) as f64,
                high: (t.high as f32) as f64,
            }
        } else {
            Threshold {
                low: (t.low + 0.5).floor(),
                high: (t.high + 0.5).floor(),
            }
        }
    });
    let (mut count, mut selected) = (0usize, 0usize);
    for y in bounds.y {
        for x in bounds.x.clone() {
            if region.is_some_and(|r| r.bounds().is_some() && !r.contains(x, y)) {
                continue;
            }
            let value = frame.value_at(x, y);
            count += 1;
            if threshold.map_or(value != 0.0, |t| t.includes(value)) {
                selected += 1;
            }
        }
    }
    (count > 0).then_some(selected as f64 * 100.0 / count as f64)
}

fn measure_core(
    frame: &Frame,
    region: Option<&Selection>,
    threshold: Option<Threshold>,
) -> Option<Stats> {
    let mut stats = Stats {
        count: 0,
        mean: 0.0,
        std_dev: 0.0,
        min: f64::INFINITY,
        max: f64::NEG_INFINITY,
        sum: 0.0,
        centroid: [0.0; 2],
        center_of_mass: [0.0; 2],
        skewness: 0.0,
        kurtosis: 0.0,
        median: None,
        mode: None,
        area_fraction: None,
        fraction_threshold: None,
    };
    let mut m2 = 0.0;
    let mut mass = 0.0;
    let (mut sum2, mut sum3, mut sum4) = (0.0, 0.0, 0.0);
    for_region(frame, region, |x, y, value| {
        if threshold.is_some_and(|limit| !limit.includes(value)) {
            return;
        }
        stats.count += 1;
        let delta = value - stats.mean;
        stats.mean += delta / stats.count as f64;
        m2 += delta * (value - stats.mean);
        stats.sum += value;
        stats.centroid[0] += x as f64 + 0.5;
        stats.centroid[1] += y as f64 + 0.5;
        let weighted = match frame.pixels() {
            Pixels::Gray16(_) => value,
            Pixels::Gray8(_) | Pixels::Gray32(_) => value + f64::from_bits(1),
            Pixels::Rgb(_) | Pixels::Rgba(_) => {
                let [r, g, b, _] = frame.pixels().color(y * frame.dimensions().0 + x).unwrap();
                f64::from((f64::from(r) / 3.0 + f64::from(g) / 3.0 + f64::from(b) / 3.0) as f32)
            }
        };
        if !matches!(frame.pixels(), Pixels::Gray32(_))
            || threshold.is_none_or(|t| t.includes(weighted))
        {
            mass += weighted;
            let square = weighted * weighted;
            sum2 += square;
            sum3 += weighted * square;
            sum4 += square * square;
            stats.center_of_mass[0] += x as f64 * weighted;
            stats.center_of_mass[1] += y as f64 * weighted;
        }
        stats.min = stats.min.min(value);
        stats.max = stats.max.max(value);
    });
    if stats.count == 0 {
        return None;
    }
    stats.centroid[0] /= stats.count as f64;
    stats.centroid[1] /= stats.count as f64;
    stats.center_of_mass[0] = stats.center_of_mass[0] / mass + 0.5;
    stats.center_of_mass[1] = stats.center_of_mass[1] / mass + 0.5;
    let n = stats.count as f64;
    let mean2 = stats.mean * stats.mean;
    let variance = sum2 / n - mean2;
    stats.skewness = ((sum3 - 3.0 * stats.mean * sum2) / n + 2.0 * stats.mean * mean2)
        / (variance * variance.sqrt());
    stats.kurtosis = ((sum4 - 4.0 * stats.mean * sum3 + 6.0 * mean2 * sum2) / n
        - 3.0 * mean2 * mean2)
        / (variance * variance)
        - 3.0;
    if stats.count > 1 {
        stats.std_dev = (m2 / (stats.count - 1) as f64).sqrt();
    }
    Some(stats)
}

#[derive(Clone, Debug)]
pub struct Histogram {
    pub bins: [u64; 256],
    pub min: f64,
    pub max: f64,
    step: f64,
    discrete: bool,
}

impl Histogram {
    pub fn automatic_boundary(&self, method: crate::auto_threshold::Method) -> Option<f64> {
        let occupied: Vec<_> = self
            .bins
            .iter()
            .enumerate()
            .filter(|(_, n)| **n > 0)
            .map(|(i, _)| i)
            .take(3)
            .collect();
        let cutoff = match occupied.as_slice() {
            [] => return None,
            [i] => *i,
            [_, i] => *i,
            _ => (crate::auto_threshold::threshold(&self.bins, method)? + 1).min(255),
        };
        let edge = self.min + cutoff as f64 * self.step;
        Some(if self.discrete { edge.ceil() } else { edge })
    }
    pub fn threshold_for_split(
        &self,
        boundary: f64,
        domain: [f64; 2],
        dark: bool,
    ) -> Option<Threshold> {
        let (low, high) = if dark {
            let upper = if self.discrete {
                boundary - 1.0
            } else {
                boundary.next_down()
            };
            (domain[0], upper.min(domain[1]))
        } else {
            (boundary.max(domain[0]), domain[1])
        };
        (low <= high).then_some(Threshold { low, high })
    }
    pub fn otsu_boundary(&self) -> Option<f64> {
        let occupied: Vec<_> = self
            .bins
            .iter()
            .enumerate()
            .filter(|&(_, n)| *n > 0)
            .take(3)
            .collect();
        let [(first, _), ..] = occupied.as_slice() else {
            return None;
        };
        let cutoff = match occupied.as_slice() {
            [(i, _)] => *i,
            [_, (i, _)] => *i,
            _ => (otsu_bin(&self.bins)? + 1).clamp(*first, 255),
        };
        let edge = self.min + cutoff as f64 * self.step;
        Some(if self.discrete { edge.ceil() } else { edge })
    }

    pub fn mean_boundary(&self) -> Option<f64> {
        let occupied: Vec<_> = self
            .bins
            .iter()
            .enumerate()
            .filter(|(_, n)| **n > 0)
            .take(3)
            .collect();
        let cutoff = match occupied.as_slice() {
            [] => return None,
            [(i, _)] => *i,
            [_, (i, _)] => *i,
            _ => {
                let total: u64 = self.bins.iter().sum();
                let sum: u64 = self
                    .bins
                    .iter()
                    .enumerate()
                    .map(|(i, n)| i as u64 * n)
                    .sum();
                ((sum / total) as usize + 1).min(255)
            }
        };
        let edge = self.min + cutoff as f64 * self.step;
        Some(if self.discrete { edge.ceil() } else { edge })
    }
}

pub fn histogram(frame: &Frame, region: Option<&Selection>, stats: Stats) -> Histogram {
    let (min, max, exclusive_max, discrete) = match frame.pixels() {
        Pixels::Gray8(_) | Pixels::Rgb(_) | Pixels::Rgba(_) => (0.0, 255.0, 256.0, true),
        Pixels::Gray16(_) => (stats.min, stats.max, stats.max + 1.0, true),
        Pixels::Gray32(_) => (stats.min, stats.max, stats.max, false),
    };
    let step = (exclusive_max - min) / 256.0;
    let mut bins = [0; 256];
    for_region(frame, region, |_, _, p| {
        let bin = if step > 0.0 {
            (((p - min) / step) as usize).min(255)
        } else {
            0
        };
        bins[bin] += 1;
    });
    Histogram {
        bins,
        min,
        max,
        step,
        discrete,
    }
}

// ImageJ's Otsu criterion uses cumulative normalized counts and takes the first maximum.
fn otsu_bin(bins: &[u64; 256]) -> Option<usize> {
    let probability = 1.0 / bins.iter().sum::<u64>() as f64;
    let total_mean: f64 = bins
        .iter()
        .enumerate()
        .map(|(i, n)| i as f64 * (probability * *n as f64))
        .sum();
    let (mut cumulative, mut mean, mut maximum) = (0.0, 0.0, 0.0);
    let mut threshold = None;
    for (i, &n) in bins.iter().enumerate() {
        let frequency = probability * n as f64;
        cumulative += frequency;
        mean += i as f64 * frequency;
        if cumulative > 0.0 && cumulative < 1.0 {
            let delta = total_mean * cumulative - mean;
            let score = delta * (delta / (cumulative * (1.0 - cumulative)));
            if score > maximum {
                maximum = score;
                threshold = Some(i);
            }
        }
    }
    threshold
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Threshold {
    pub low: f64,
    pub high: f64,
}

impl Threshold {
    pub fn includes(self, value: f64) -> bool {
        value.is_finite() && value >= self.low && value <= self.high
    }
}

pub fn mask(frame: &Frame, threshold: Threshold) -> Frame {
    let (width, height) = frame.dimensions();
    let pixels = (0..width * height)
        .map(|i| {
            if threshold.includes(frame.pixels.value(i)) {
                255
            } else {
                0
            }
        })
        .collect();
    Frame {
        width,
        height,
        pixels: Pixels::Gray8(pixels),
    }
}

#[derive(Clone, Copy)]
pub enum BinaryOperation {
    Dilate,
    Erode,
    Open,
    Close,
    FillHoles,
    Skeletonize,
}

/// White pixels are foreground; pixels outside the image are background.
pub fn binary_operation(frame: &Frame, operation: BinaryOperation) -> Result<Frame, &'static str> {
    let Pixels::Gray8(pixels) = frame.pixels() else {
        return Err("二值操作需要 8 位二值图像（0 为背景、255 为前景）。");
    };
    if pixels.iter().any(|&p| p != 0 && p != 255) {
        return Err("图像包含非二值像素，请先创建二值掩膜。");
    }
    fn pass(frame: &Frame, dilate: bool) -> Frame {
        let (w, h) = frame.dimensions();
        let Pixels::Gray8(source) = frame.pixels() else {
            unreachable!()
        };
        let mut output = vec![0; source.len()];
        for y in 0..h {
            for x in 0..w {
                let mut selected = !dilate;
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let xx = x.checked_add_signed(dx);
                        let yy = y.checked_add_signed(dy);
                        let foreground = match (xx, yy) {
                            (Some(xx), Some(yy)) if xx < w && yy < h => source[yy * w + xx] == 255,
                            _ => false,
                        };
                        if dilate {
                            selected |= foreground;
                        } else {
                            selected &= foreground;
                        }
                    }
                }
                output[y * w + x] = if selected { 255 } else { 0 };
            }
        }
        Frame::new(w, h, Pixels::Gray8(output)).unwrap()
    }
    fn fill_holes(frame: &Frame) -> Frame {
        let (width, height) = frame.dimensions();
        let Pixels::Gray8(source) = frame.pixels() else {
            unreachable!()
        };
        let mut exterior = vec![false; source.len()];
        let mut pending = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let i = y * width + x;
                if (x == 0 || y == 0 || x == width - 1 || y == height - 1) && source[i] == 0 {
                    exterior[i] = true;
                    pending.push(i);
                }
            }
        }
        while let Some(i) = pending.pop() {
            let x = i % width;
            let y = i / width;
            for (nx, ny) in [
                (x.checked_sub(1), Some(y)),
                (x.checked_add(1).filter(|v| *v < width), Some(y)),
                (Some(x), y.checked_sub(1)),
                (Some(x), y.checked_add(1).filter(|v| *v < height)),
            ] {
                if let (Some(nx), Some(ny)) = (nx, ny) {
                    let next = ny * width + nx;
                    if source[next] == 0 && !exterior[next] {
                        exterior[next] = true;
                        pending.push(next);
                    }
                }
            }
        }
        let pixels = exterior
            .into_iter()
            .map(|outside| if outside { 0 } else { 255 })
            .collect();
        Frame::new(width, height, Pixels::Gray8(pixels)).unwrap()
    }
    Ok(match operation {
        BinaryOperation::Dilate => pass(frame, true),
        BinaryOperation::Erode => pass(frame, false),
        BinaryOperation::Open => pass(&pass(frame, false), true),
        BinaryOperation::Close => pass(&pass(frame, true), false),
        BinaryOperation::FillHoles => fill_holes(frame),
        BinaryOperation::Skeletonize => crate::skeleton::skeletonize(frame)?,
    })
}

#[derive(Clone, Copy)]
pub enum Filter {
    Invert,
    Smooth,
    Median,
}

pub fn filter(frame: &Frame, filter: Filter, selection: Option<&Selection>) -> Frame {
    let (w, h) = frame.dimensions();
    let selection = selection.filter(|selection| selection.bounds().is_some());
    let bounds = selection
        .and_then(Selection::bounds)
        .cloned()
        .unwrap_or_else(|| Bounds::full(frame));
    let mut output = frame.clone();
    match (&frame.pixels, &mut output.pixels) {
        (Pixels::Gray8(src), Pixels::Gray8(dst)) => {
            for y in bounds.y.clone() {
                for x in bounds.x.clone() {
                    if selection.is_none_or(|roi| roi.contains(x, y)) {
                        let i = y * w + x;
                        dst[i] = match filter {
                            Filter::Invert => 255 - src[i],
                            _ => filtered(w, h, x, y, filter, |i| src[i].into()).round() as u8,
                        };
                    }
                }
            }
        }
        (Pixels::Gray16(src), Pixels::Gray16(dst)) => {
            let span = if matches!(filter, Filter::Invert) {
                let (min, max) = src.iter().fold((u16::MAX, u16::MIN), |(min, max), &p| {
                    (min.min(p), max.max(p))
                });
                u32::from(min) + u32::from(max)
            } else {
                0
            };
            for y in bounds.y.clone() {
                for x in bounds.x.clone() {
                    if selection.is_none_or(|roi| roi.contains(x, y)) {
                        let i = y * w + x;
                        dst[i] = match filter {
                            Filter::Invert => (span - u32::from(src[i])) as u16,
                            _ => filtered(w, h, x, y, filter, |i| src[i].into()).round() as u16,
                        };
                    }
                }
            }
        }
        (Pixels::Gray32(src), Pixels::Gray32(dst)) => {
            let span = if matches!(filter, Filter::Invert) {
                measure(frame, None).map(|s| s.min + s.max).unwrap_or(0.0)
            } else {
                0.0
            };
            for y in bounds.y.clone() {
                for x in bounds.x.clone() {
                    if selection.is_none_or(|roi| roi.contains(x, y)) {
                        let i = y * w + x;
                        dst[i] = match filter {
                            Filter::Invert => (span - f64::from(src[i])) as f32,
                            _ => filtered(w, h, x, y, filter, |i| src[i].into()) as f32,
                        };
                    }
                }
            }
        }
        (Pixels::Rgb(src), Pixels::Rgb(dst)) | (Pixels::Rgba(src), Pixels::Rgba(dst)) => {
            let stride = if matches!(frame.pixels, Pixels::Rgb(_)) {
                3
            } else {
                4
            };
            for y in bounds.y.clone() {
                for x in bounds.x.clone() {
                    if selection.is_none_or(|roi| roi.contains(x, y)) {
                        for channel in 0..3 {
                            let i = (y * w + x) * stride + channel;
                            dst[i] = match filter {
                                Filter::Invert => 255 - src[i],
                                _ => filtered(w, h, x, y, filter, |i| {
                                    src[i * stride + channel].into()
                                })
                                .round() as u8,
                            };
                        }
                    }
                }
            }
        }
        _ => unreachable!("Output is cloned from the input plane."),
    }
    output
}

fn filtered(
    w: usize,
    h: usize,
    x: usize,
    y: usize,
    filter: Filter,
    sample: impl Fn(usize) -> f64,
) -> f64 {
    let mut values = [0.0; 9];
    let mut count = 0;
    for yy in [y.saturating_sub(1), y, (y + 1).min(h - 1)] {
        for xx in [x.saturating_sub(1), x, (x + 1).min(w - 1)] {
            let value = sample(yy * w + xx);
            if value.is_finite() {
                values[count] = value;
                count += 1;
            }
        }
    }
    if count == 0 {
        return f64::NAN;
    }
    match filter {
        Filter::Smooth => values[..count].iter().sum::<f64>() / count as f64,
        Filter::Median => {
            values[..count].sort_unstable_by(f64::total_cmp);
            values[count / 2]
        }
        Filter::Invert => unreachable!(),
    }
}

#[derive(Clone, Debug)]
pub struct Particle {
    pub count: usize,
    pub centroid: [f64; 2],
    pub mean: f64,
    pub std_dev: f64,
    pub min: f64,
    pub max: f64,
    pub sum: f64,
    pub perimeter: crate::particle_shape::TracedPerimeter,
    /// ImageJ traced outer contour in source-image coordinates.
    pub outline: Vec<[usize; 2]>,
    pub ellipse: crate::particle_shape::EllipseFit,
    pub center_of_mass: [f64; 2],
    pub skewness: f64,
    pub kurtosis: f64,
    pub median: f64,
    pub mode: f64,
    /// Source-image pixel indices, collected only when an output mask is requested.
    pub pixels: Vec<usize>,
}

struct ParticleMeasurements {
    samples: Vec<f64>,
    mass: f64,
    weighted_x: f64,
    weighted_y: f64,
    sum2: f64,
    sum3: f64,
    sum4: f64,
}

impl ParticleMeasurements {
    fn new() -> Self {
        Self {
            samples: Vec::new(),
            mass: 0.0,
            weighted_x: 0.0,
            weighted_y: 0.0,
            sum2: 0.0,
            sum3: 0.0,
            sum4: 0.0,
        }
    }

    fn add(&mut self, frame: &Frame, x: usize, y: usize, value: f64, original: bool) {
        self.samples.push(value);
        let weight = match frame.pixels() {
            Pixels::Gray16(_) => value,
            Pixels::Gray8(_) | Pixels::Gray32(_) => value + f64::from_bits(1),
            Pixels::Rgb(_) | Pixels::Rgba(_) if original => {
                let [r, g, b, _] = frame.pixels().color(y * frame.dimensions().0 + x).unwrap();
                f64::from((f64::from(r) / 3.0 + f64::from(g) / 3.0 + f64::from(b) / 3.0) as f32)
            }
            _ => value,
        };
        self.mass += weight;
        self.weighted_x += x as f64 * weight;
        self.weighted_y += y as f64 * weight;
        let square = weight * weight;
        self.sum2 += square;
        self.sum3 += square * weight;
        self.sum4 += square * square;
    }

    fn finish(
        mut self,
        frame: &Frame,
        mean: f64,
        min: f64,
        max: f64,
    ) -> ([f64; 2], f64, f64, f64, f64) {
        let count = self.samples.len();
        let n = count as f64;
        let center = [
            self.weighted_x / self.mass + 0.5,
            self.weighted_y / self.mass + 0.5,
        ];
        let mean2 = mean * mean;
        let variance = self.sum2 / n - mean2;
        let skew = ((self.sum3 - 3.0 * mean * self.sum2) / n + 2.0 * mean * mean2)
            / (variance * variance.sqrt());
        let kurtosis = ((self.sum4 - 4.0 * mean * self.sum3 + 6.0 * mean2 * self.sum2) / n
            - 3.0 * mean2 * mean2)
            / (variance * variance)
            - 3.0;
        let mode = if matches!(frame.pixels(), Pixels::Gray32(_)) {
            let step = (max - min) / 256.0;
            let mut histogram = [0usize; 256];
            for &sample in &self.samples {
                let bin = if step == 0.0 {
                    0
                } else {
                    (((sample - min) / step) as usize).min(255)
                };
                histogram[bin] += 1;
            }
            let mut best = 0;
            for i in 1..256 {
                if histogram[i] > histogram[best] {
                    best = i;
                }
            }
            min + best as f64 * step + if step == 1.0 { 0.0 } else { step / 2.0 }
        } else {
            self.samples.sort_unstable_by(f64::total_cmp);
            let (mut best_value, mut best_count, mut run_value, mut run_count) =
                (self.samples[0], 0, self.samples[0], 0);
            for &value in &self.samples {
                if value != run_value {
                    if run_count > best_count {
                        best_value = run_value;
                        best_count = run_count;
                    }
                    run_value = value;
                    run_count = 0;
                }
                run_count += 1;
            }
            if run_count > best_count {
                best_value = run_value;
            }
            best_value
        };
        if matches!(frame.pixels(), Pixels::Gray32(_)) {
            self.samples.sort_unstable_by(f64::total_cmp);
        }
        let median = if matches!(frame.pixels(), Pixels::Gray32(_)) && count % 2 == 0 {
            f64::from(((self.samples[count / 2 - 1] as f32) + self.samples[count / 2] as f32) / 2.0)
        } else {
            self.samples[count / 2]
        };
        (center, skew, kurtosis, median, mode)
    }
}

pub fn particles(
    frame: &Frame,
    roi: Option<&Selection>,
    threshold: Threshold,
    minimum: usize,
    exclude_edge: bool,
) -> Vec<Particle> {
    particles_impl(frame, roi, threshold, minimum, exclude_edge, false)
}

fn particles_impl(
    frame: &Frame,
    roi: Option<&Selection>,
    threshold: Threshold,
    minimum: usize,
    exclude_edge: bool,
    collect_pixels: bool,
) -> Vec<Particle> {
    let (w, h) = frame.dimensions();
    let roi = roi.filter(|region| region.bounds().is_some());
    let bounds = roi
        .and_then(Selection::bounds)
        .cloned()
        .unwrap_or_else(|| Bounds::full(frame));
    let mut foreground = vec![false; w * h];
    for_region(frame, roi, |x, y, value| {
        foreground[y * w + x] = threshold.includes(value)
    });
    let trace_mask = foreground.clone();
    let mut pending = Vec::new();
    let mut found = Vec::new();
    for y in bounds.y.clone() {
        for x in bounds.x.clone() {
            let first = y * w + x;
            if !foreground[first] {
                continue;
            }
            foreground[first] = false;
            pending.push(first);
            let (mut count, mut sx, mut sy, mut sum, mut edge) = (0, 0.0, 0.0, 0.0, false);
            let (mut mean, mut m2, mut min, mut max) = (0.0, 0.0, f64::INFINITY, f64::NEG_INFINITY);
            let mut pixels = Vec::new();
            let mut measurements = ParticleMeasurements::new();
            let mut ellipse = crate::particle_shape::EllipseMoments::new();
            while let Some(index) = pending.pop() {
                if collect_pixels {
                    pixels.push(index);
                }
                let (px, py) = (index % w, index / w);
                ellipse.add(px, py);
                count += 1;
                sx += px as f64 + 0.5;
                sy += py as f64 + 0.5;
                let value = frame.pixels.value(index);
                measurements.add(frame, px, py, value, true);
                sum += value;
                let delta = value - mean;
                mean += delta / count as f64;
                m2 += delta * (value - mean);
                min = min.min(value);
                max = max.max(value);
                edge |= px == 0 || py == 0 || px == w - 1 || py == h - 1;
                for ny in py.saturating_sub(1)..=(py + 1).min(h - 1) {
                    for nx in px.saturating_sub(1)..=(px + 1).min(w - 1) {
                        if roi.is_some_and(|region| !region.contains(nx, ny)) {
                            edge = true;
                        }
                        let i = ny * w + nx;
                        if foreground[i] {
                            foreground[i] = false;
                            pending.push(i);
                        }
                    }
                }
            }
            if count >= minimum && !(exclude_edge && edge) {
                let n = count as f64;
                let (center_of_mass, skewness, kurtosis, median, mode) =
                    measurements.finish(frame, mean, min, max);
                let (perimeter, outline) =
                    crate::particle_shape::trace_with_outline(&trace_mask, w, h, first);
                found.push(Particle {
                    count,
                    centroid: [sx / n, sy / n],
                    mean,
                    std_dev: if count > 1 {
                        (m2 / (n - 1.0)).sqrt()
                    } else {
                        0.0
                    },
                    min,
                    max,
                    sum,
                    perimeter,
                    outline,
                    ellipse: ellipse.fit(),
                    center_of_mass,
                    skewness,
                    kurtosis,
                    median,
                    mode,
                    pixels,
                });
            }
        }
    }
    found
}

/// Filter connected particles by an inclusive area range. The area scale is
/// one for pixel units, or pixel width × height for calibrated units.
pub fn particles_in_area_range(
    frame: &Frame,
    roi: Option<&Selection>,
    threshold: Threshold,
    minimum: f64,
    maximum: Option<f64>,
    area_per_pixel: f64,
    exclude_edge: bool,
) -> Result<Vec<Particle>, &'static str> {
    particles_in_area_range_with_pixels(
        frame,
        roi,
        threshold,
        minimum,
        maximum,
        area_per_pixel,
        exclude_edge,
        false,
    )
}

pub fn particles_in_area_range_with_pixels(
    frame: &Frame,
    roi: Option<&Selection>,
    threshold: Threshold,
    minimum: f64,
    maximum: Option<f64>,
    area_per_pixel: f64,
    exclude_edge: bool,
    collect_pixels: bool,
) -> Result<Vec<Particle>, &'static str> {
    particles_in_area_range_with_options(
        frame,
        roi,
        threshold,
        minimum,
        maximum,
        area_per_pixel,
        exclude_edge,
        collect_pixels,
        false,
    )
}

pub fn particles_in_area_range_with_options(
    frame: &Frame,
    roi: Option<&Selection>,
    threshold: Threshold,
    minimum: f64,
    maximum: Option<f64>,
    area_per_pixel: f64,
    exclude_edge: bool,
    collect_pixels: bool,
    include_holes: bool,
) -> Result<Vec<Particle>, &'static str> {
    particles_in_area_range_with_connectivity(
        frame,
        roi,
        threshold,
        minimum,
        maximum,
        area_per_pixel,
        exclude_edge,
        collect_pixels,
        include_holes,
        false,
    )
}

pub fn particles_in_area_range_with_connectivity(
    frame: &Frame,
    roi: Option<&Selection>,
    threshold: Threshold,
    minimum: f64,
    maximum: Option<f64>,
    area_per_pixel: f64,
    exclude_edge: bool,
    collect_pixels: bool,
    include_holes: bool,
    four_connected: bool,
) -> Result<Vec<Particle>, &'static str> {
    if !minimum.is_finite()
        || minimum < 0.0
        || !area_per_pixel.is_finite()
        || area_per_pixel <= 0.0
        || maximum.is_some_and(|max| !max.is_finite() || max < minimum)
    {
        return Err("颗粒面积范围无效，请检查上下限及空间标定。");
    }
    let min_pixels = minimum / area_per_pixel;
    let max_pixels = maximum
        .map(|value| value / area_per_pixel)
        .unwrap_or(f64::INFINITY);
    let particles = if include_holes || four_connected {
        particles_including_holes(
            frame,
            roi,
            threshold,
            exclude_edge,
            collect_pixels,
            four_connected,
        )
    } else {
        particles_impl(frame, roi, threshold, 1, exclude_edge, collect_pixels)
    };
    Ok(particles
        .into_iter()
        .filter(|particle| {
            (particle.count as f64) >= min_pixels && (particle.count as f64) <= max_pixels
        })
        .collect())
}

fn particles_including_holes(
    frame: &Frame,
    roi: Option<&Selection>,
    threshold: Threshold,
    exclude_edge: bool,
    collect_pixels: bool,
    four_connected: bool,
) -> Vec<Particle> {
    let (w, h) = frame.dimensions();
    let roi = roi.filter(|region| region.bounds().is_some());
    let bounds = roi
        .and_then(Selection::bounds)
        .cloned()
        .unwrap_or_else(|| Bounds::full(frame));
    let mut foreground = vec![false; w * h];
    for_region(frame, roi, |x, y, value| {
        foreground[y * w + x] = threshold.includes(value)
    });
    let fill = match frame.pixels() {
        Pixels::Gray16(_) => {
            if threshold.low > 0.0 {
                0.0
            } else {
                65535.0
            }
        }
        Pixels::Gray32(_) => -(f32::MAX as f64),
        _ => {
            if threshold.low > 0.0 {
                0.0
            } else {
                255.0
            }
        }
    };
    let mut found = Vec::new();
    for y in bounds.y.clone() {
        for x in bounds.x.clone() {
            let first = y * w + x;
            if !foreground[first] {
                continue;
            }
            let (perimeter, points) = crate::particle_shape::trace_with_connectivity(
                &foreground,
                w,
                h,
                first,
                four_connected,
            );
            let top = points.iter().map(|point| point[1]).min().unwrap();
            let bottom = points.iter().map(|point| point[1]).max().unwrap();
            let (mut count, mut sx, mut sy, mut sum, mut edge) = (0usize, 0.0, 0.0, 0.0, false);
            let (mut mean, mut m2, mut min, mut max) = (0.0, 0.0, f64::INFINITY, f64::NEG_INFINITY);
            let mut pixels = Vec::new();
            let mut measurements = ParticleMeasurements::new();
            let mut ellipse = crate::particle_shape::EllipseMoments::new();
            for py in top..bottom {
                for px in crate::particle_shape::row_spans(&points, py)
                    .into_iter()
                    .flatten()
                {
                    let index = py * w + px;
                    ellipse.add(px, py);
                    foreground[index] = false;
                    if collect_pixels {
                        pixels.push(index);
                    }
                    edge |= px == 0 || py == 0 || px == w - 1 || py == h - 1;
                    if let Some(area) = roi {
                        for ny in py.saturating_sub(1)..=(py + 1).min(h - 1) {
                            for nx in px.saturating_sub(1)..=(px + 1).min(w - 1) {
                                edge |= !area.contains(nx, ny);
                            }
                        }
                    }
                    let value = if roi.is_some_and(|r| !r.contains(px, py)) {
                        fill
                    } else {
                        frame.pixels.value(index)
                    };
                    if !value.is_finite() {
                        continue;
                    }
                    measurements.add(frame, px, py, value, roi.is_none_or(|r| r.contains(px, py)));
                    count += 1;
                    sx += px as f64 + 0.5;
                    sy += py as f64 + 0.5;
                    sum += value;
                    let delta = value - mean;
                    mean += delta / count as f64;
                    m2 += delta * (value - mean);
                    min = min.min(value);
                    max = max.max(value);
                }
            }
            if count > 0 && !(exclude_edge && edge) {
                let (center_of_mass, skewness, kurtosis, median, mode) =
                    measurements.finish(frame, mean, min, max);
                found.push(Particle {
                    count,
                    centroid: [sx / count as f64, sy / count as f64],
                    mean,
                    std_dev: if count > 1 {
                        (m2 / (count - 1) as f64).sqrt()
                    } else {
                        0.0
                    },
                    min,
                    max,
                    sum,
                    perimeter,
                    outline: points,
                    ellipse: ellipse.fit(),
                    center_of_mass,
                    skewness,
                    kurtosis,
                    median,
                    mode,
                    pixels,
                });
            }
        }
    }
    found
}

/// ImageJ applies the circularity filter in pixel coordinates, before the
/// calibrated ROI is attached for reporting the measurements.
pub fn filter_particle_circularity(
    particles: &mut Vec<Particle>,
    minimum: f64,
    maximum: f64,
) -> Result<(), &'static str> {
    if !minimum.is_finite() || !maximum.is_finite() || minimum < 0.0 || maximum < minimum {
        return Err("颗粒圆度范围无效，请检查上下限。 ");
    }
    if minimum == 0.0 && maximum == 1.0 {
        return Ok(());
    }
    particles.retain(|particle| {
        let perimeter = particle.perimeter.length(1.0, 1.0);
        let mut circularity = if perimeter == 0.0 {
            0.0
        } else {
            4.0 * std::f64::consts::PI * (particle.count as f64 / (perimeter * perimeter))
        };
        if circularity > 1.0 && maximum <= 1.0 {
            circularity = 1.0;
        }
        circularity >= minimum && circularity <= maximum
    });
    Ok(())
}

/// Build either an 8-bit binary mask or a 16-bit numbered-particle mask.
pub fn particle_mask(width: usize, height: usize, particles: &[Particle], numbered: bool) -> Frame {
    particle_mask_with_offset(width, height, particles, numbered, 0)
}

pub fn particle_mask_with_offset(
    width: usize,
    height: usize,
    particles: &[Particle],
    numbered: bool,
    offset: usize,
) -> Frame {
    if numbered {
        let mut pixels = vec![0u16; width * height];
        for (index, particle) in particles.iter().enumerate() {
            let label = offset
                .saturating_add(index)
                .saturating_add(1)
                .min(u16::MAX as usize) as u16;
            for &pixel in &particle.pixels {
                pixels[pixel] = label;
            }
        }
        Frame::new(width, height, Pixels::Gray16(pixels)).expect("valid source dimensions")
    } else {
        let mut pixels = vec![0u8; width * height];
        for particle in particles {
            for &pixel in &particle.pixels {
                pixels[pixel] = 255;
            }
        }
        Frame::new(width, height, Pixels::Gray8(pixels)).expect("valid source dimensions")
    }
}
