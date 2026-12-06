// Algorithms follow ImageJ 1.x ij.process.AutoThresholder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Default,
    ImageJIsoData,
    IsoData,
    Percentile,
    Triangle,
    MaxEntropy,
    Moments,
    Yen,
    Li,
    Intermodes,
    Minimum,
    Huang,
    Shanbhag,
    MinError,
    RenyiEntropy,
}

impl Method {
    pub const ALL: [Self; 15] = [
        Self::Default,
        Self::ImageJIsoData,
        Self::IsoData,
        Self::Percentile,
        Self::Triangle,
        Self::MaxEntropy,
        Self::Moments,
        Self::Yen,
        Self::Li,
        Self::Intermodes,
        Self::Minimum,
        Self::Huang,
        Self::Shanbhag,
        Self::MinError,
        Self::RenyiEntropy,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "默认（Default）",
            Self::ImageJIsoData => "ImageJ IsoData",
            Self::IsoData => "IsoData",
            Self::Percentile => "百分位（Percentile）",
            Self::Triangle => "三角法（Triangle）",
            Self::MaxEntropy => "最大熵（MaxEntropy）",
            Self::Moments => "矩保持（Moments）",
            Self::Yen => "Yen",
            Self::Li => "Li",
            Self::Intermodes => "双峰均值（Intermodes）",
            Self::Minimum => "双峰谷底（Minimum）",
            Self::Huang => "Huang",
            Self::Shanbhag => "Shanbhag",
            Self::MinError => "最小误差（MinError）",
            Self::RenyiEntropy => "Rényi 熵（RenyiEntropy）",
        }
    }
}

/// Returns ImageJ's inclusive lower-class threshold bin.
pub fn threshold(bins: &[u64; 256], method: Method) -> Option<usize> {
    let occupied: Vec<_> = bins
        .iter()
        .enumerate()
        .filter(|(_, count)| **count != 0)
        .map(|(i, _)| i)
        .take(3)
        .collect();
    match occupied.as_slice() {
        [] => return None,
        [i] => return Some(i.saturating_sub(1)),
        [_, i] => return Some(i.saturating_sub(1)),
        _ => {}
    }
    Some(match method {
        Method::Default => {
            let mut data = *bins;
            let mut mode = 0;
            for i in 1..256 {
                if data[i] > data[mode] {
                    mode = i;
                }
            }
            let second = data
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != mode)
                .map(|(_, &n)| n)
                .max()
                .unwrap();
            if second > 0 && data[mode] as f64 > 2.0 * second as f64 {
                data[mode] = (second as f64 * 1.5) as u64;
            }
            ij_iso_data(&data)
        }
        Method::ImageJIsoData => ij_iso_data(bins),
        Method::IsoData => iso_data(bins),
        Method::Percentile => percentile(bins),
        Method::Triangle => triangle(bins),
        Method::MaxEntropy => max_entropy(bins),
        Method::Moments => moments(bins),
        Method::Yen => yen(bins),
        Method::Li => li(bins),
        Method::Intermodes => bimodal(bins, true),
        Method::Minimum => bimodal(bins, false),
        Method::Huang => huang(bins),
        Method::Shanbhag => shanbhag(bins),
        Method::MinError => min_error(bins),
        Method::RenyiEntropy => renyi_entropy(bins),
    })
}

fn renyi_entropy(bins: &[u64; 256]) -> usize {
    let p = probabilities(bins);
    let mut p1 = [0.0; 256];
    p1[0] = p[0];
    for i in 1..256 {
        p1[i] = p1[i - 1] + p[i];
    }
    let p2: [f64; 256] = std::array::from_fn(|i| 1.0 - p1[i]);
    let first = p1.iter().position(|x| x.abs() >= f64::EPSILON).unwrap_or(0);
    let last = (first..256)
        .rev()
        .find(|&i| p2[i].abs() >= f64::EPSILON)
        .unwrap_or(255);
    let mut thresholds = [0; 3];
    let mut best = [0.0; 3];
    for t in first..=last {
        let (mut shannon_low, mut shannon_high) = (0.0, 0.0);
        let (mut root_low, mut root_high, mut square_low, mut square_high) = (0.0, 0.0, 0.0, 0.0);
        for i in 0..=t {
            if bins[i] != 0 {
                let q = p[i] / p1[t];
                shannon_low -= q * q.ln();
            }
            root_low += (p[i] / p1[t]).sqrt();
            square_low += p[i] * p[i] / (p1[t] * p1[t]);
        }
        for i in t + 1..256 {
            if bins[i] != 0 {
                let q = p[i] / p2[t];
                shannon_high -= q * q.ln();
            }
            root_high += (p[i] / p2[t]).sqrt();
            square_high += p[i] * p[i] / (p2[t] * p2[t]);
        }
        let r = root_low * root_high;
        let s = square_low * square_high;
        let scores = [
            2.0 * if r > 0.0 { r.ln() } else { 0.0 },
            shannon_low + shannon_high,
            -(if s > 0.0 { s.ln() } else { 0.0 }),
        ];
        for i in 0..3 {
            if scores[i] > best[i] {
                best[i] = scores[i];
                thresholds[i] = t;
            }
        }
    }
    thresholds.sort_unstable();
    let [a, b, c] = thresholds;
    let weights = if b - a <= 5 {
        if c - b <= 5 {
            [1.0, 2.0, 1.0]
        } else {
            [0.0, 1.0, 3.0]
        }
    } else if c - b <= 5 {
        [3.0, 1.0, 0.0]
    } else {
        [1.0, 2.0, 1.0]
    };
    let omega = p1[c] - p1[a];
    (a as f64 * (p1[a] + 0.25 * omega * weights[0])
        + 0.25 * b as f64 * omega * weights[1]
        + c as f64 * (p2[c] + 0.25 * omega * weights[2])) as usize
}

fn min_error(bins: &[u64; 256]) -> usize {
    let mut cumulative = [[0.0; 3]; 256];
    let mut running = [0.0; 3];
    for (i, &n) in bins.iter().enumerate() {
        let x = i as f64;
        running[0] += n as f64;
        running[1] += x * n as f64;
        running[2] += x * x * n as f64;
        cumulative[i] = running;
    }
    let total = cumulative[255];
    let mut threshold = (total[1] / total[0]) as usize;
    for _ in 0..10000 {
        let low = cumulative[threshold];
        let high = [total[0] - low[0], total[1] - low[1], total[2] - low[2]];
        let mu = low[1] / low[0];
        let nu = high[1] / high[0];
        let p = low[0] / total[0];
        let q = high[0] / total[0];
        let sigma2 = low[2] / low[0] - mu * mu;
        let tau2 = high[2] / high[0] - nu * nu;
        let w0 = 1.0 / sigma2 - 1.0 / tau2;
        let w1 = mu / sigma2 - nu / tau2;
        let w2 = mu * mu / sigma2 - nu * nu / tau2 + (sigma2 * q * q / (tau2 * p * p)).log10();
        let discriminant = w1 * w1 - w0 * w2;
        if discriminant < 0.0 {
            return threshold;
        }
        let next = ((w1 + discriminant.sqrt()) / w0).floor();
        if !next.is_finite() || !(0.0..=255.0).contains(&next) {
            return threshold;
        }
        let next = next as usize;
        if next == threshold {
            return threshold;
        }
        threshold = next;
    }
    threshold
}

fn huang(bins: &[u64; 256]) -> usize {
    let first = bins.iter().position(|&n| n != 0).unwrap();
    let last = bins.iter().rposition(|&n| n != 0).unwrap();
    let scale = 1.0 / (last - first) as f64;
    let (mut mean_low, mut mean_high) = ([0.0; 256], [0.0; 256]);
    let (mut sum, mut count) = (0.0, 0.0);
    for i in first..256 {
        sum += i as f64 * bins[i] as f64;
        count += bins[i] as f64;
        mean_low[i] = sum / count;
    }
    (sum, count) = (0.0, 0.0);
    for i in (1..=last).rev() {
        sum += i as f64 * bins[i] as f64;
        count += bins[i] as f64;
        mean_high[i - 1] = sum / count;
    }
    let (mut best, mut threshold) = (f64::MAX, 0);
    for t in 0..256 {
        let mut entropy = 0.0;
        for (i, &n) in bins.iter().enumerate() {
            let mean = if i <= t { mean_low[t] } else { mean_high[t] };
            let mu = 1.0 / (1.0 + scale * (i as f64 - mean).abs());
            if (0.000001..=0.999999).contains(&mu) {
                entropy += n as f64 * (-mu * mu.ln() - (1.0 - mu) * (1.0 - mu).ln());
            }
        }
        if entropy < best {
            best = entropy;
            threshold = t;
        }
    }
    threshold
}

fn shanbhag(bins: &[u64; 256]) -> usize {
    let p = probabilities(bins);
    let mut p1 = [0.0; 256];
    p1[0] = p[0];
    for i in 1..256 {
        p1[i] = p1[i - 1] + p[i];
    }
    let p2: [f64; 256] = std::array::from_fn(|i| 1.0 - p1[i]);
    let first = p1.iter().position(|x| x.abs() >= f64::EPSILON).unwrap_or(0);
    let last = (first..256)
        .rev()
        .find(|&i| p2[i].abs() >= f64::EPSILON)
        .unwrap_or(255);
    let (mut best, mut threshold) = (f64::MAX, 0);
    for t in first..=last {
        let low_factor = 0.5 / p1[t];
        let mut low = 0.0;
        for i in 1..=t {
            low -= p[i] * (1.0 - low_factor * p1[i - 1]).ln();
        }
        low *= low_factor;
        let high_factor = 0.5 / p2[t];
        let mut high = 0.0;
        for i in t + 1..256 {
            high -= p[i] * (1.0 - high_factor * p2[i]).ln();
        }
        high *= high_factor;
        let entropy = (low - high).abs();
        if entropy < best {
            best = entropy;
            threshold = t;
        }
    }
    threshold
}

fn li(bins: &[u64; 256]) -> usize {
    let count = bins.iter().sum::<u64>() as f64;
    let mut next = bins
        .iter()
        .enumerate()
        .map(|(i, &n)| i as f64 * n as f64)
        .sum::<f64>()
        / count;
    for _ in 0..10000 {
        let old = next;
        let threshold = (old + 0.5) as usize;
        let mut low_sum = 0.0;
        let mut low_count = 0.0;
        let mut high_sum = 0.0;
        let mut high_count = 0.0;
        for (i, &n) in bins.iter().enumerate() {
            if i <= threshold {
                low_sum += i as f64 * n as f64;
                low_count += n as f64;
            } else {
                high_sum += i as f64 * n as f64;
                high_count += n as f64;
            }
        }
        let low = if low_count == 0.0 {
            0.0
        } else {
            low_sum / low_count
        };
        let high = if high_count == 0.0 {
            0.0
        } else {
            high_sum / high_count
        };
        let temp = (low - high) / (low.ln() - high.ln());
        next = if temp < -f64::EPSILON {
            (temp - 0.5) as i32 as f64
        } else {
            (temp + 0.5) as i32 as f64
        };
        if (next - old).abs() <= 0.5 {
            return threshold;
        }
    }
    0
}

fn bimodal(bins: &[u64; 256], intermodes: bool) -> usize {
    let mut histogram = bins.map(|n| n as f64);
    for _ in 0..=10000 {
        let peaks: Vec<_> = (1..255)
            .filter(|&i| histogram[i - 1] < histogram[i] && histogram[i + 1] < histogram[i])
            .take(3)
            .collect();
        if peaks.len() == 2 {
            if intermodes {
                return (peaks[0] + peaks[1]) / 2;
            }
            let last = bins.iter().rposition(|&n| n != 0).unwrap();
            return (1..last)
                .find(|&i| histogram[i - 1] > histogram[i] && histogram[i + 1] >= histogram[i])
                .unwrap_or(0);
        }
        let mut smoothed = [0.0; 256];
        smoothed[0] = (histogram[0] + histogram[1]) / 3.0;
        for i in 1..255 {
            smoothed[i] = (histogram[i - 1] + histogram[i] + histogram[i + 1]) / 3.0;
        }
        smoothed[255] = (histogram[254] + histogram[255]) / 3.0;
        histogram = smoothed;
    }
    0
}

fn probabilities(bins: &[u64; 256]) -> [f64; 256] {
    let total = bins.iter().sum::<u64>() as f64;
    std::array::from_fn(|i| bins[i] as f64 / total)
}

fn max_entropy(bins: &[u64; 256]) -> usize {
    let p = probabilities(bins);
    let mut cumulative = [0.0; 256];
    cumulative[0] = p[0];
    for i in 1..256 {
        cumulative[i] = cumulative[i - 1] + p[i];
    }
    let first = cumulative
        .iter()
        .position(|x| x.abs() >= f64::EPSILON)
        .unwrap_or(0);
    let last = (first..256)
        .rev()
        .find(|&i| (1.0 - cumulative[i]).abs() >= f64::EPSILON)
        .unwrap_or(255);
    let (mut best, mut threshold) = (f64::MIN_POSITIVE, 0);
    for i in first..=last {
        let p1 = cumulative[i];
        let p2 = 1.0 - p1;
        let mut entropy = 0.0;
        for &v in &p[..=i] {
            if v != 0.0 {
                let q = v / p1;
                entropy -= q * q.ln();
            }
        }
        for &v in &p[i + 1..] {
            if v != 0.0 {
                let q = v / p2;
                entropy -= q * q.ln();
            }
        }
        if entropy > best {
            best = entropy;
            threshold = i;
        }
    }
    threshold
}

fn moments(bins: &[u64; 256]) -> usize {
    let p = probabilities(bins);
    let (mut m1, mut m2, mut m3) = (0.0, 0.0, 0.0);
    for (i, &v) in p.iter().enumerate() {
        let x = i as f64;
        m1 += x * v;
        m2 += x * x * v;
        m3 += x * x * x * v;
    }
    let cd = m2 - m1 * m1;
    let c0 = (-m2 * m2 + m1 * m3) / cd;
    let c1 = (-m3 + m2 * m1) / cd;
    let root = (c1 * c1 - 4.0 * c0).sqrt();
    let z0 = 0.5 * (-c1 - root);
    let z1 = 0.5 * (-c1 + root);
    let fraction = (z1 - m1) / (z1 - z0);
    let mut sum = 0.0;
    for (i, &v) in p.iter().enumerate() {
        sum += v;
        if sum > fraction {
            return i;
        }
    }
    0
}

fn yen(bins: &[u64; 256]) -> usize {
    let p = probabilities(bins);
    let (mut p1, mut p1_sq, mut p2_sq) = ([0.0; 256], [0.0; 256], [0.0; 256]);
    p1[0] = p[0];
    p1_sq[0] = p[0] * p[0];
    for i in 1..256 {
        p1[i] = p1[i - 1] + p[i];
        p1_sq[i] = p1_sq[i - 1] + p[i] * p[i];
    }
    for i in (0..255).rev() {
        p2_sq[i] = p2_sq[i + 1] + p[i + 1] * p[i + 1];
    }
    let (mut best, mut threshold) = (f64::MIN_POSITIVE, 0);
    for i in 0..256 {
        let a = p1_sq[i] * p2_sq[i];
        let b = p1[i] * (1.0 - p1[i]);
        let criterion =
            -(if a > 0.0 { a.ln() } else { 0.0 }) + 2.0 * if b > 0.0 { b.ln() } else { 0.0 };
        if criterion > best {
            best = criterion;
            threshold = i;
        }
    }
    threshold
}

fn ij_iso_data(bins: &[u64; 256]) -> usize {
    let mut data = *bins;
    data[0] = 0;
    data[255] = 0;
    let min = data.iter().position(|&n| n > 0).unwrap_or(255);
    let max = data.iter().rposition(|&n| n > 0).unwrap_or(0);
    if min >= max {
        return 128;
    }
    let mut moving = min;
    loop {
        let (mut sum1, mut count1, mut sum2, mut count2) = (0.0, 0.0, 0.0, 0.0);
        for (i, &n) in data.iter().enumerate().take(moving + 1).skip(min) {
            sum1 += i as f64 * n as f64;
            count1 += n as f64;
        }
        for (i, &n) in data.iter().enumerate().take(max + 1).skip(moving + 1) {
            sum2 += i as f64 * n as f64;
            count2 += n as f64;
        }
        let result = (sum1 / count1 + sum2 / count2) / 2.0;
        moving += 1;
        if (moving + 1) as f64 > result || moving >= max - 1 {
            return result.round() as usize;
        }
    }
}

fn iso_data(bins: &[u64; 256]) -> usize {
    let mut g = (1..256).find(|&i| bins[i] > 0).map_or(0, |i| i + 1);
    loop {
        if g > 254 {
            return 0;
        }
        let (mut low, mut low_count, mut high, mut high_count) = (0u64, 0u64, 0u64, 0u64);
        for (i, &n) in bins.iter().enumerate().take(g) {
            low += i as u64 * n;
            low_count += n;
        }
        for (i, &n) in bins.iter().enumerate().skip(g + 1) {
            high += i as u64 * n;
            high_count += n;
        }
        if low_count > 0
            && high_count > 0
            && g == (((low / low_count + high / high_count) as f64 / 2.0).round() as usize)
        {
            return g;
        }
        g += 1;
    }
}

fn percentile(bins: &[u64; 256]) -> usize {
    let total = bins.iter().sum::<u64>() as f64;
    let (mut sum, mut best, mut result) = (0u64, 1.0f64, 0);
    for (i, &n) in bins.iter().enumerate() {
        sum += n;
        let distance = (sum as f64 / total - 0.5).abs();
        if distance < best {
            best = distance;
            result = i;
        }
    }
    result
}

fn triangle(bins: &[u64; 256]) -> usize {
    let mut data = *bins;
    let mut min = data.iter().position(|&n| n > 0).unwrap().saturating_sub(1);
    let min2 = (data.iter().rposition(|&n| n > 0).unwrap() + 1).min(255);
    let mut max = 0;
    for i in 1..256 {
        if data[i] > data[max] {
            max = i;
        }
    }
    let inverted = max - min < min2 - max;
    if inverted {
        data.reverse();
        min = 255 - min2;
        max = 255 - max;
    }
    if min == max {
        return min;
    }
    let norm = (data[max] as f64).hypot(min as f64 - max as f64);
    let nx = data[max] as f64 / norm;
    let ny = (min as f64 - max as f64) / norm;
    let d = nx * min as f64 + ny * data[min] as f64;
    let (mut split, mut distance) = (min, 0.0);
    for (i, &n) in data.iter().enumerate().take(max + 1).skip(min + 1) {
        let next = nx * i as f64 + ny * n as f64 - d;
        if next > distance {
            split = i;
            distance = next;
        }
    }
    let split = split.saturating_sub(1);
    if inverted { 255 - split } else { split }
}
