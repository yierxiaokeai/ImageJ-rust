use crate::model::{Bounds, Frame, Pixels, Selection};
use std::{cmp::Ordering, collections::BTreeMap};

#[derive(Clone, Copy, Debug)]
struct OrderedFloat(f32);
impl PartialEq for OrderedFloat {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}
impl Eq for OrderedFloat {}
impl PartialOrd for OrderedFloat {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for OrderedFloat {
    fn cmp(&self, other: &Self) -> Ordering {
        if self.0 == other.0 {
            Ordering::Equal
        } else {
            self.0.total_cmp(&other.0)
        }
    }
}

#[derive(Default)]
struct Neighborhood {
    counts: BTreeMap<OrderedFloat, usize>,
    len: usize,
}
impl Neighborhood {
    fn add(&mut self, value: f32) {
        if !value.is_nan() {
            *self.counts.entry(OrderedFloat(value)).or_default() += 1;
            self.len += 1;
        }
    }
    fn remove(&mut self, value: f32) {
        if value.is_nan() {
            return;
        }
        let key = OrderedFloat(value);
        let count = self.counts.get_mut(&key).expect("neighborhood member");
        *count -= 1;
        if *count == 0 {
            self.counts.remove(&key);
        }
        self.len -= 1;
    }
    fn nth(&self, mut index: usize) -> f32 {
        for (&value, &count) in &self.counts {
            if index < count {
                return value.0;
            }
            index -= count;
        }
        unreachable!("neighborhood index")
    }
    fn median(&self, guess: f32) -> f32 {
        self.median_with_count(guess, self.len)
    }
    fn median_with_count(&self, guess: f32, count: usize) -> f32 {
        if count == 0 || guess.is_nan() {
            return f32::NAN;
        }
        let key = OrderedFloat(guess);
        let below: usize = self.counts.range(..key).map(|(_, &count)| count).sum();
        let equal = self.counts.get(&key).copied().unwrap_or(0);
        let above = self.len - below - equal;
        let half = count / 2;
        if below > half {
            self.nth(half)
        } else if above > half {
            self.nth(self.len - half - 1)
        } else {
            guess
        }
    }
    fn minimum(&self) -> f32 {
        self.counts
            .first_key_value()
            .map_or(f32::MAX, |(&v, _)| v.0.min(f32::MAX))
    }
    fn maximum(&self) -> f32 {
        self.counts
            .last_key_value()
            .map_or(-f32::MAX, |(&v, _)| v.0.max(-f32::MAX))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Mean,
    Minimum,
    Maximum,
    Variance,
    Median,
    BrightOutliers,
    DarkOutliers,
    RemoveNaN,
    Open,
    Close,
    TopHatDark,
    TopHatLight,
}

impl Method {
    pub fn label(self) -> &'static str {
        match self {
            Self::Mean => "均值滤波",
            Self::Minimum => "最小值滤波",
            Self::Maximum => "最大值滤波",
            Self::Variance => "方差滤波",
            Self::Median => "中值滤波",
            Self::BrightOutliers => "去除亮异常值",
            Self::DarkOutliers => "去除暗异常值",
            Self::RemoveNaN => "去除 NaN",
            Self::Open => "灰度开运算",
            Self::Close => "灰度闭运算",
            Self::TopHatDark => "顶帽滤波（暗背景）",
            Self::TopHatLight => "顶帽滤波（亮背景）",
        }
    }
    pub fn max_radius(self) -> f64 {
        if matches!(
            self,
            Self::Median | Self::BrightOutliers | Self::DarkOutliers | Self::RemoveNaN
        ) {
            100.0
        } else {
            1000.0
        }
    }
}

pub fn apply(
    frame: &Frame,
    selection: Option<&Selection>,
    method: Method,
    radius: f64,
) -> Result<Frame, &'static str> {
    apply_with_options(frame, selection, method, radius, 50.0, false)
}

pub fn apply_with_options(
    frame: &Frame,
    selection: Option<&Selection>,
    method: Method,
    radius: f64,
    threshold: f32,
    inverted_lut: bool,
) -> Result<Frame, &'static str> {
    if !radius.is_finite() || radius < 0.0 || radius > method.max_radius() {
        return Err("滤波半径超出范围。");
    }
    if !threshold.is_finite() || threshold < 0.0 {
        return Err("异常值阈值须为非负有限数值。");
    }
    if method == Method::RemoveNaN && !matches!(frame.pixels(), Pixels::Gray32(_)) {
        return Err("去除 NaN 需要 32 位浮点图像。");
    }
    if matches!(method, Method::TopHatDark | Method::TopHatLight) {
        let closing = inverted_lut != (method == Method::TopHatLight);
        let base = apply(
            frame,
            selection,
            if closing { Method::Close } else { Method::Open },
            radius,
        )?;
        let mut output = frame.clone();
        let (width, _) = frame.dimensions();
        let roi = selection.filter(|s| s.bounds().is_some());
        let bounds = roi
            .and_then(Selection::bounds)
            .cloned()
            .unwrap_or_else(|| Bounds::full(frame));
        for y in bounds.y {
            for x in bounds.x.clone() {
                if roi.is_some_and(|s| !s.contains(x, y)) {
                    continue;
                }
                let i = y * width + x;
                match (&frame.pixels, &base.pixels, &mut output.pixels) {
                    (Pixels::Gray8(src), Pixels::Gray8(bg), Pixels::Gray8(dst)) => {
                        dst[i] = (f32::from(src[i]) - f32::from(bg[i])
                            + if closing { 255.0 } else { 0.0 }
                            + 0.5)
                            .clamp(0.0, 255.0) as u8
                    }
                    (Pixels::Gray16(src), Pixels::Gray16(bg), Pixels::Gray16(dst)) => {
                        dst[i] = (f32::from(src[i]) - f32::from(bg[i])
                            + if closing { 65535.0 } else { 0.0 }
                            + 0.5)
                            .clamp(0.0, 65535.0) as u16
                    }
                    (Pixels::Gray32(src), Pixels::Gray32(bg), Pixels::Gray32(dst)) => {
                        dst[i] = src[i] - bg[i]
                    }
                    (Pixels::Rgb(src), Pixels::Rgb(bg), Pixels::Rgb(dst)) => {
                        for c in 0..3 {
                            let j = i * 3 + c;
                            dst[j] = (f32::from(src[j]) - f32::from(bg[j])
                                + if closing { 255.0 } else { 0.0 }
                                + 0.5)
                                .clamp(0.0, 255.0) as u8;
                        }
                    }
                    (Pixels::Rgba(src), Pixels::Rgba(bg), Pixels::Rgba(dst)) => {
                        for c in 0..3 {
                            let j = i * 4 + c;
                            dst[j] = (f32::from(src[j]) - f32::from(bg[j])
                                + if closing { 255.0 } else { 0.0 }
                                + 0.5)
                                .clamp(0.0, 255.0) as u8;
                        }
                    }
                    _ => unreachable!(),
                }
            }
        }
        return Ok(output);
    }
    if matches!(method, Method::Open | Method::Close) {
        let (first, second) = if method == Method::Open {
            (Method::Minimum, Method::Maximum)
        } else {
            (Method::Maximum, Method::Minimum)
        };
        let intermediate = apply(frame, None, first, radius)?;
        let filtered = apply(&intermediate, selection, second, radius)?;
        if let Some(roi) = selection.filter(|s| s.bounds().is_some()) {
            let mut output = frame.clone();
            let (width, _) = frame.dimensions();
            let bounds = roi.bounds().unwrap();
            for y in bounds.y.clone() {
                for x in bounds.x.clone() {
                    if !roi.contains(x, y) {
                        continue;
                    }
                    let i = y * width + x;
                    match (&filtered.pixels, &mut output.pixels) {
                        (Pixels::Gray8(src), Pixels::Gray8(dst)) => dst[i] = src[i],
                        (Pixels::Gray16(src), Pixels::Gray16(dst)) => dst[i] = src[i],
                        (Pixels::Gray32(src), Pixels::Gray32(dst)) => dst[i] = src[i],
                        (Pixels::Rgb(src), Pixels::Rgb(dst)) => {
                            dst[i * 3..i * 3 + 3].copy_from_slice(&src[i * 3..i * 3 + 3])
                        }
                        (Pixels::Rgba(src), Pixels::Rgba(dst)) => {
                            dst[i * 4..i * 4 + 4].copy_from_slice(&src[i * 4..i * 4 + 4])
                        }
                        _ => unreachable!(),
                    }
                }
            }
            return Ok(output);
        }
        return Ok(filtered);
    }
    let radius = if (1.5..1.75).contains(&radius) {
        1.75
    } else if (2.5..2.85).contains(&radius) {
        2.85
    } else {
        radius
    };
    let r2 = (radius * radius) as usize + 1;
    let r = (r2 as f64 + 1e-10).sqrt() as isize;
    let rows: Vec<isize> = (-r..=r)
        .map(|y| (r2 as f64 - (y * y) as f64 + 1e-10).sqrt() as isize)
        .collect();
    let n: usize = rows.iter().map(|dx| (2 * dx + 1) as usize).sum();
    let (width, height) = frame.dimensions();
    let roi = selection.filter(|s| s.bounds().is_some());
    let bounds = roi
        .and_then(Selection::bounds)
        .cloned()
        .unwrap_or_else(|| Bounds::full(frame));
    let (channels, stride, max_value) = match frame.pixels() {
        Pixels::Gray8(_) => (1, 1, 255.0),
        Pixels::Gray16(_) => (1, 1, 65535.0),
        Pixels::Gray32(_) => (1, 1, f32::INFINITY),
        Pixels::Rgb(_) => (3, 3, 255.0),
        Pixels::Rgba(_) => (3, 4, 255.0),
    };
    let mut output = frame.clone();
    for channel in 0..channels {
        let sample = |x: isize, y: isize| -> f32 {
            let x = x.clamp(0, width as isize - 1) as usize;
            let y = y.clamp(0, height as isize - 1) as usize;
            let i = y * width + x;
            match frame.pixels() {
                Pixels::Gray8(p) => p[i] as f32,
                Pixels::Gray16(p) => p[i] as f32,
                Pixels::Gray32(p) => p[i],
                Pixels::Rgb(p) | Pixels::Rgba(p) => p[i * stride + channel] as f32,
            }
        };
        for y in bounds.y.clone() {
            let mut sum = 0.0f64;
            let mut squares = 0.0f64;
            let mut neighborhood = Neighborhood::default();
            let first = sample(bounds.x.start as isize, y as isize);
            let mut median_guess = if first.is_nan() { 0.0 } else { first };
            for x in bounds.x.clone() {
                let x = x as isize;
                let y = y as isize;
                let summed = matches!(method, Method::Mean | Method::Variance);
                let recompute = x == bounds.x.start as isize || (summed && sum.is_nan());
                if recompute {
                    sum = 0.0;
                    squares = 0.0;
                    neighborhood = Neighborhood::default();
                    for (row, &dx) in rows.iter().enumerate() {
                        let yy = y + row as isize - r;
                        for xx in x - dx..=x + dx {
                            let v = sample(xx, yy);
                            match method {
                                Method::Mean | Method::Variance => {
                                    sum += f64::from(v);
                                    squares += f64::from(v) * f64::from(v);
                                }
                                Method::Minimum
                                | Method::Maximum
                                | Method::Median
                                | Method::BrightOutliers
                                | Method::DarkOutliers
                                | Method::RemoveNaN => neighborhood.add(v),
                                Method::Open
                                | Method::Close
                                | Method::TopHatDark
                                | Method::TopHatLight => unreachable!(),
                            }
                        }
                    }
                } else {
                    for (row, &dx) in rows.iter().enumerate() {
                        let yy = y + row as isize - r;
                        let old = sample(x - dx - 1, yy);
                        let new = sample(x + dx, yy);
                        if summed {
                            let (old, new) = (f64::from(old), f64::from(new));
                            sum += new - old;
                            squares += new * new - old * old;
                        } else {
                            neighborhood.remove(old);
                            neighborhood.add(new);
                        }
                    }
                }
                let result = match method {
                    Method::Mean => (sum / n as f64) as f32,
                    Method::Variance => {
                        (((squares - sum * sum / n as f64) / n as f64) as f32).clamp(0.0, max_value)
                    }
                    Method::Minimum => neighborhood.minimum(),
                    Method::Maximum => neighborhood.maximum(),
                    Method::Median => neighborhood.median(sample(x, y)),
                    Method::BrightOutliers | Method::DarkOutliers => {
                        let v = sample(x, y);
                        let bright = (method == Method::BrightOutliers) != inverted_lut;
                        let extreme = if bright {
                            neighborhood.minimum()
                        } else {
                            neighborhood.maximum()
                        };
                        let sign = if bright { -1.0 } else { 1.0 };
                        let possible = v * sign + threshold < extreme * sign;
                        if possible {
                            median_guess = neighborhood.median_with_count(median_guess, n);
                            if v * sign + threshold < median_guess * sign {
                                median_guess
                            } else {
                                v
                            }
                        } else {
                            v
                        }
                    }
                    Method::RemoveNaN => {
                        let value = sample(x, y);
                        if value.is_nan() {
                            median_guess = neighborhood.median(median_guess);
                        } else {
                            median_guess = value;
                        }
                        median_guess
                    }
                    Method::Open | Method::Close | Method::TopHatDark | Method::TopHatLight => {
                        unreachable!()
                    }
                };
                if roi.is_some_and(|s| !s.contains(x as usize, y as usize)) {
                    continue;
                }
                let i = y as usize * width + x as usize;
                match &mut output.pixels {
                    Pixels::Gray8(p) => p[i] = (result + 0.5) as u8,
                    Pixels::Gray16(p) => p[i] = (result + 0.5) as u16,
                    Pixels::Gray32(p) => p[i] = result,
                    Pixels::Rgb(p) | Pixels::Rgba(p) => {
                        p[i * stride + channel] = (result + 0.5) as u8
                    }
                }
            }
        }
    }
    Ok(output)
}
