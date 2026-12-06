//! Sliding-paraboloid background estimation from ImageJ's BackgroundSubtracter.

pub(super) fn estimate(
    mut pixels: Vec<f32>,
    width: usize,
    height: usize,
    radius: f32,
    invert: bool,
    smooth: bool,
) -> Vec<f32> {
    if invert {
        for v in &mut pixels {
            *v = -*v;
        }
    }
    let mut shift = 0.0;
    if smooth {
        let mut sum = 0.0f64;
        let mut count = 0u64;
        for y in 0..height {
            filter_line(&mut pixels, width, y * width, 1, true, &mut sum, &mut count);
        }
        for x in 0..width {
            filter_line(&mut pixels, height, x, width, true, &mut sum, &mut count);
        }
        shift = (sum / count as f64) as f32;
        for y in 0..height {
            filter_line(
                &mut pixels,
                width,
                y * width,
                1,
                false,
                &mut sum,
                &mut count,
            );
        }
        for x in 0..width {
            filter_line(&mut pixels, height, x, width, false, &mut sum, &mut count);
        }
    }
    let coeff = 0.5f32 / radius;
    let mut cache = vec![0.0; width.max(height)];
    let mut next = vec![0usize; width.max(height)];
    correct_corners(&mut pixels, width, height, coeff, &mut cache, &mut next);
    for direction in [0, 1, 0, 2, 3, 4, 5, 2, 3] {
        filter_direction(
            &mut pixels,
            width,
            height,
            direction,
            if direction < 2 { coeff } else { 1.0 / radius },
            &mut cache,
            &mut next,
        );
    }
    if invert {
        for v in &mut pixels {
            *v = -(*v - 2.0 * shift);
        }
    } else if smooth {
        for v in &mut pixels {
            *v -= 2.0 * shift;
        }
    }
    pixels
}

fn filter_line(
    pixels: &mut [f32],
    length: usize,
    start: usize,
    inc: usize,
    maximum: bool,
    sum: &mut f64,
    count: &mut u64,
) {
    let mut v3 = pixels[start];
    let mut v2 = v3;
    for i in 0..length {
        let p = start + i * inc;
        let v1 = v2;
        v2 = v3;
        if i + 1 < length {
            v3 = pixels[p + inc];
        }
        if maximum {
            let mut max = if v1 > v3 || v3.is_nan() { v1 } else { v3 };
            if v2 > max || max.is_nan() {
                max = v2;
            }
            let diff = max - v2;
            if !diff.is_nan() {
                *sum += diff as f64;
                *count += 1;
            }
            pixels[p] = max;
        } else {
            let mean = (v1 + v2 + v3) * 0.333333333f32;
            if !mean.is_nan() {
                pixels[p] = mean;
            }
        }
    }
}

fn filter_direction(
    pixels: &mut [f32],
    width: usize,
    height: usize,
    direction: u8,
    coeff: f32,
    cache: &mut [f32],
    next: &mut [usize],
) {
    let (start, lines, line_inc, point_inc) = match direction {
        0 => (0, height, width, 1isize),
        1 => (0, width, 1, width as isize),
        2 => (0, width.saturating_sub(2), 1, width as isize + 1),
        3 => (1, height.saturating_sub(2), width, width as isize + 1),
        4 => (2, width, 1, width as isize - 1),
        5 => (0, height.saturating_sub(2), width, width as isize - 1),
        _ => unreachable!(),
    };
    for i in start..lines {
        let first = i * line_inc + if direction == 5 { width - 1 } else { 0 };
        let len = match direction {
            0 => width,
            1 => height,
            2 => height.min(width - i),
            3 => width.min(height - i),
            4 => height.min(i + 1),
            5 => width.min(height - i),
            _ => unreachable!(),
        };
        slide_line(pixels, first, point_inc, len, coeff, cache, next, false);
    }
}

fn slide_line(
    pixels: &mut [f32],
    start: usize,
    inc: isize,
    len: usize,
    coeff: f32,
    cache: &mut [f32],
    next: &mut [usize],
    edges: bool,
) -> [f32; 2] {
    let mut min_value = f32::MAX;
    let mut last = 0usize;
    let (mut prev1, mut prev2) = (0.0f32, 0.0f32);
    let curvature = 1.999f32 * coeff;
    for i in 0..len {
        let p = (start as isize + i as isize * inc) as usize;
        let v = pixels[p];
        cache[i] = v;
        if v < min_value {
            min_value = v;
        }
        if i >= 2
            && (prev1 + prev1 - prev2 - v < curvature
                || ((prev2.is_nan() || v.is_nan()) && !prev1.is_nan()))
        {
            next[last] = i - 1;
            last = i - 1;
        }
        prev2 = prev1;
        prev1 = v;
    }
    if cache[len - 1].is_nan() {
        next[last] = usize::MAX;
    } else {
        next[last] = len - 1;
        next[len - 1] = usize::MAX;
    }
    let mut first_corner = len;
    let mut last_corner = 0usize;
    let mut i1 = 0usize;
    if cache[i1].is_nan() {
        i1 = next[i1];
    }
    while i1 < len - 1 {
        let v1 = cache[i1];
        let mut min_slope = f32::MAX;
        let mut i2 = 0usize;
        let mut search_to = len;
        let mut recalc = 0i32;
        let mut j = next[i1];
        while j < search_to {
            let v2 = cache[j];
            if v2.is_nan() {
                i1 = len - 1;
                break;
            }
            let distance = (j - i1) as f32;
            let slope = (v2 - v1) / distance + coeff * distance;
            if slope < min_slope {
                min_slope = slope;
                i2 = j;
                recalc = -3;
            }
            if recalc == 0 {
                let b = (0.5f32 * min_slope / coeff) as f64;
                let v = ((v1 - min_value) / coeff) as f64;
                let max_search = (i1 as i32).wrapping_add((b + (b * b + v).sqrt() + 1.0) as i32);
                if max_search > 0 && (max_search as usize) < search_to {
                    search_to = max_search as usize;
                }
            }
            j = next[j];
            recalc += 1;
        }
        if i2 <= i1 {
            i2 = len - 1;
        }
        if first_corner >= len && i1 > 0 {
            first_corner = i1;
        }
        if i2 < len - 1 {
            last_corner = i2;
        }
        for j in i1 + 1..i2 {
            let distance = (j - i1) as f32;
            pixels[(start as isize + j as isize * inc) as usize] =
                v1 + distance * (min_slope - distance * coeff);
        }
        i1 = i2;
    }
    if !edges || first_corner > last_corner {
        return [f32::NAN; 2];
    }
    if 4 * first_corner >= len && !cache[0].is_nan() {
        first_corner = 0;
    }
    if 4 * (len - 1 - last_corner) >= len && !cache[len - 1].is_nan() {
        last_corner = len - 1;
    }
    let v1 = cache[first_corner];
    let v2 = cache[last_corner];
    let span = last_corner as isize - first_corner as isize;
    let slope = if span > len as isize / 4 + 1 {
        (v2 - v1) / span as f32
    } else {
        f32::NAN
    };
    let value0 = v1 - slope * first_corner as f32;
    let mut coeff6 = 0.0f32;
    let mid = 0.5f32 * (last_corner + first_corner) as f32;
    for i in (len + 2) / 3..=2 * len / 3 {
        let dx = (i as f32 - mid) * 2.0 / span as f32;
        let poly = dx * dx * dx * dx * dx * dx - 1.0;
        if cache[i] < value0 + slope * i as f32 + coeff6 * poly {
            coeff6 = -(value0 + slope * i as f32 - cache[i]) / poly;
        }
    }
    let dx = (first_corner as f32 - mid) * 2.0 / span as f32;
    let left = value0
        + coeff6 * (dx * dx * dx * dx * dx * dx - 1.0)
        + coeff * first_corner as f32 * first_corner as f32;
    let dx = (last_corner as f32 - mid) * 2.0 / span as f32;
    let tail = (len - 1 - last_corner) as f32;
    let right = value0
        + (len - 1) as f32 * slope
        + coeff6 * (dx * dx * dx * dx * dx * dx - 1.0)
        + coeff * tail * tail;
    [left, right]
}

fn correct_corners(
    pixels: &mut [f32],
    width: usize,
    height: usize,
    coeff: f32,
    cache: &mut [f32],
    next: &mut [usize],
) {
    let mut sums = [0.0f32; 4];
    let mut counts = [0u8; 4];
    let diagonals = width.min(height);
    let lines = [
        (0, 1isize, width, coeff, 0, Some(1)),
        ((height - 1) * width, 1, width, coeff, 2, Some(3)),
        (0, width as isize, height, coeff, 0, Some(2)),
        (width - 1, width as isize, height, coeff, 1, Some(3)),
        (0, width as isize + 1, diagonals, 2.0 * coeff, 0, None),
        (
            width - 1,
            width as isize - 1,
            diagonals,
            2.0 * coeff,
            1,
            None,
        ),
        (
            (height - 1) * width,
            1 - width as isize,
            diagonals,
            2.0 * coeff,
            2,
            None,
        ),
        (
            width * height - 1,
            -1 - width as isize,
            diagonals,
            2.0 * coeff,
            3,
            None,
        ),
    ];
    for (start, inc, len, c, left, right) in lines {
        let edge = slide_line(pixels, start, inc, len, c, cache, next, true);
        if !edge[0].is_nan() {
            sums[left] += edge[0];
            counts[left] += 1;
        }
        if let Some(index) = right {
            if !edge[1].is_nan() {
                sums[index] += edge[1];
                counts[index] += 1;
            }
        }
    }
    for (i, index) in [0, width - 1, (height - 1) * width, width * height - 1]
        .into_iter()
        .enumerate()
    {
        let average = sums[i] / counts[i] as f32;
        if pixels[index] > average || pixels[index].is_nan() {
            pixels[index] = average;
        }
    }
}
