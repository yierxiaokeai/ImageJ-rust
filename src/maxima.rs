//! ImageJ's EDM ridge-height correction and tolerance-based maxima marking.
const MAXIMUM: u8 = 1;
const LISTED: u8 = 2;
const PROCESSED: u8 = 4;
pub(crate) const MAX_AREA: u8 = 8;
const EQUAL: u8 = 16;
pub(crate) const MAX_POINT: u8 = 32;
const DX: [isize; 8] = [0, 1, 1, 1, 0, -1, -1, -1];
const DY: [isize; 8] = [-1, -1, 0, 1, 1, 1, 0, -1];
const SQRT2: f32 = std::f32::consts::SQRT_2;

fn neighbor(x: usize, y: usize, d: usize, w: usize, h: usize) -> Option<usize> {
    let x = x.checked_add_signed(DX[d])?;
    let y = y.checked_add_signed(DY[d])?;
    if x < w && y < h {
        Some(y * w + x)
    } else {
        None
    }
}

fn true_height(p: &[f32], x: usize, y: usize, w: usize, h: usize) -> f32 {
    let i = y * w + x;
    let v = p[i];
    if x == 0 || y == 0 || x + 1 == w || y + 1 == h || v == 0.0 {
        return v;
    }
    let mut height = v + 0.5 * SQRT2;
    let mut ridge = false;
    for d in 0..4 {
        let a = p[neighbor(x, y, d, w, h).unwrap()];
        let b = p[neighbor(x, y, d + 4, w, h).unwrap()];
        let mut z = if v >= a && v >= b {
            ridge = true;
            (a + b) / 2.0
        } else {
            a.min(b)
        };
        z += if d % 2 == 0 { 1.0 } else { SQRT2 };
        if height > z {
            height = z;
        }
    }
    if ridge { height } else { v }
}

pub(crate) struct EdmMaxima {
    pub types: Vec<u8>,
    pub sorted: Vec<usize>,
}

pub(crate) fn edm_maxima(pixels: &[f32], w: usize, h: usize, tolerance: f32) -> EdmMaxima {
    find_maxima(pixels, w, h, tolerance, true)
}

fn find_maxima(pixels: &[f32], w: usize, h: usize, tolerance: f32, is_edm: bool) -> EdmMaxima {
    let mut types = vec![0u8; pixels.len()];
    let min = pixels.iter().copied().fold(f32::MAX, f32::min);
    let max = pixels.iter().copied().fold(-f32::MAX, f32::max);
    if max <= min {
        types.fill(PROCESSED | MAX_AREA);
        return EdmMaxima {
            types,
            sorted: Vec::new(),
        };
    }
    let heights: Vec<f32> = if is_edm {
        (0..pixels.len())
            .map(|i| true_height(pixels, i % w, i / w, w, h))
            .collect()
    } else {
        pixels.to_vec()
    };
    let mut maxima = Vec::new();
    let factor = (2e9f64 / (max - min) as f64) as f32;
    for i in 0..pixels.len() {
        let v = pixels[i];
        if v == min {
            continue;
        }
        let x = i % w;
        let y = i / w;
        if (0..8)
            .filter_map(|d| neighbor(x, y, d, w, h))
            .any(|n| pixels[n] > v && heights[n] > heights[i])
        {
            continue;
        }
        types[i] = MAXIMUM;
        maxima.push((((heights[i] - min) * factor) as i32, i));
    }
    maxima.sort_unstable();
    let sorted: Vec<usize> = maxima.iter().map(|&(_, i)| i).collect();
    let sorting_error = 1.1f32
        * if is_edm {
            SQRT2 / 2.0
        } else {
            (max - min) / 2e9f32
        };
    let mut list = Vec::new();
    for &start in sorted.iter().rev() {
        if types[start] & PROCESSED != 0 {
            continue;
        }
        let mut start = start;
        loop {
            let x0 = start % w;
            let y0 = start / w;
            let mut v0 = heights[start];
            list.clear();
            list.push(start);
            types[start] |= EQUAL | LISTED;
            let mut equal_x = x0 as f64;
            let mut equal_y = y0 as f64;
            let mut n_equal = 1usize;
            let mut possible = true;
            let mut sorting_error_found = false;
            let mut cursor = 0;
            while cursor < list.len() {
                let i = list[cursor];
                let x = i % w;
                let y = i / w;
                for d in 0..8 {
                    let Some(n) = neighbor(x, y, d, w, h) else {
                        continue;
                    };
                    if types[n] & LISTED != 0 || (is_edm && pixels[n] <= 0.0) {
                        continue;
                    }
                    if types[n] & PROCESSED != 0 {
                        possible = false;
                        break;
                    }
                    let value = heights[n];
                    if value > v0 + sorting_error {
                        possible = false;
                        break;
                    }
                    if value >= v0 - tolerance {
                        if value > v0 {
                            sorting_error_found = true;
                            start = n;
                            v0 = value;
                        }
                        list.push(n);
                        types[n] |= LISTED;
                        if value == v0 {
                            types[n] |= EQUAL;
                            equal_x += (n % w) as f64;
                            equal_y += (n / w) as f64;
                            n_equal += 1;
                        }
                    }
                }
                cursor += 1;
            }
            if sorting_error_found {
                for &i in &list {
                    types[i] = 0;
                }
                continue;
            }
            equal_x /= n_equal as f64;
            equal_y /= n_equal as f64;
            let mut nearest = 0;
            let mut min_distance = f64::INFINITY;
            for (j, &i) in list.iter().enumerate() {
                types[i] &= if possible { !LISTED } else { !(LISTED | EQUAL) };
                types[i] |= PROCESSED;
                if possible {
                    types[i] |= MAX_AREA;
                    if types[i] & EQUAL != 0 {
                        let dx = equal_x - (i % w) as f64;
                        let dy = equal_y - (i / w) as f64;
                        let d = dx * dx + dy * dy;
                        if d < min_distance {
                            min_distance = d;
                            nearest = j;
                        }
                    }
                }
            }
            if possible {
                types[list[nearest]] |= MAX_POINT;
            }
            break;
        }
    }
    if sorted.is_empty() {
        types.fill(PROCESSED | MAX_AREA);
    }
    EdmMaxima { types, sorted }
}

/// Reproduce ImageJ's EDM watershed, using its eight directional dilation passes.
pub(crate) fn segment_edm(edm: &[f32], w: usize, h: usize) -> Vec<u8> {
    segment(edm, w, h, true)
}

pub(crate) fn segment_minima(inverted_edm: &[f32], w: usize, h: usize) -> Vec<u8> {
    segment(inverted_edm, w, h, false)
}

fn segment(edm: &[f32], w: usize, h: usize, is_edm: bool) -> Vec<u8> {
    const ELIMINATED: u8 = 64;
    let maxima = find_maxima(edm, w, h, 0.5, is_edm);
    let mut types = maxima.types;
    let min = edm.iter().copied().fold(f32::MAX, f32::min) as f64;
    let max = edm.iter().copied().fold(-f32::MAX, f32::max) as f64;
    let min_value = if is_edm { 1.0 } else { min };
    let offset = min_value - (max - min_value) * (1.0 / 253.0 / 2.0 - 1e-6);
    let mut factor = 253.0 / (max - min_value);
    if is_edm && factor > 1.0 {
        factor = 1.0;
    }
    let mut pixels: Vec<u8> = edm
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            if is_edm && v < 0.5 {
                0
            } else if types[i] & MAX_AREA != 0 {
                255
            } else {
                (1.0 + ((v as f64 - offset) * factor + 0.5).floor()).clamp(1.0, 254.0) as u8
            }
        })
        .collect();
    let mut list = Vec::new();
    for &start in maxima.sorted.iter().rev() {
        if types[start] & (MAX_AREA | ELIMINATED) != 0 {
            continue;
        }
        let mut level = pixels[start] as i32 + 1;
        list.clear();
        list.push(start);
        types[start] |= LISTED;
        let mut last_len = 1;
        let mut saddle = false;
        while !saddle && level > 0 {
            level -= 1;
            last_len = list.len();
            let mut cursor = 0;
            while cursor < list.len() {
                let i = list[cursor];
                let x = i % w;
                let y = i / w;
                for d in 0..8 {
                    let Some(n) = neighbor(x, y, d, w, h) else {
                        continue;
                    };
                    if types[n] & LISTED != 0 {
                        continue;
                    }
                    if types[n] & MAX_AREA != 0
                        || (types[n] & ELIMINATED != 0 && pixels[n] as i32 >= level)
                    {
                        saddle = true;
                        break;
                    } else if pixels[n] as i32 >= level && types[n] & ELIMINATED == 0 {
                        list.push(n);
                        types[n] |= LISTED;
                    }
                }
                if saddle {
                    break;
                }
                cursor += 1;
            }
        }
        for &i in &list {
            types[i] &= !LISTED;
        }
        for &i in &list[..last_len] {
            pixels[i] = level as u8;
            types[i] |= ELIMINATED;
        }
    }
    let mut levels: Vec<Vec<usize>> = (0..256).map(|_| Vec::new()).collect();
    for (i, &v) in pixels.iter().enumerate() {
        if v > 0 && v < 255 {
            levels[v as usize].push(i);
        }
    }
    let mut table = [0u8; 256];
    for item in 0..256usize {
        let mut set = std::array::from_fn::<_, 8, _>(|i| item & (1 << i) != 0);
        let mut fate = 0u8;
        for i in 0..8 {
            if set[(i + 4) % 8] {
                fate |= 1 << i;
            }
        }
        for i in (0..8).step_by(2) {
            if set[i] {
                set[(i + 1) % 8] = true;
                set[(i + 7) % 8] = true;
            }
        }
        let transitions = (0..8).filter(|&i| set[i] != set[(i + 1) % 8]).count();
        if transitions < 4 {
            table[item] = fate;
        }
    }
    let order = [7, 3, 1, 5, 0, 4, 2, 6];
    for level in (1..255).rev() {
        let mut remaining = std::mem::take(&mut levels[level]);
        let mut idle = 0;
        let mut pass = 0;
        while !remaining.is_empty() && idle <= 8 {
            let mut unchanged = Vec::with_capacity(remaining.len());
            let mut changed = Vec::new();
            for &i in &remaining {
                let x = i % w;
                let y = i / w;
                let mut index = 0usize;
                for d in 0..8 {
                    if neighbor(x, y, d, w, h).is_some_and(|n| pixels[n] == 255) {
                        index |= 1 << d;
                    }
                }
                if table[index] & (1 << order[pass % 8]) != 0 {
                    changed.push(i);
                } else {
                    unchanged.push(i);
                }
            }
            for &i in &changed {
                pixels[i] = 255;
            }
            if !changed.is_empty() {
                idle = 0;
            }
            remaining = unchanged;
            pass += 1;
            if !remaining.is_empty() {
                idle += 1;
            }
        }
        if !remaining.is_empty() && level > 1 {
            let mut next = level - 1;
            while next > 1 && levels[next].is_empty() {
                next -= 1;
            }
            for i in remaining {
                let x = i % w;
                let y = i / w;
                if x == 0
                    || y == 0
                    || x + 1 == w
                    || y + 1 == h
                    || (0..8)
                        .filter_map(|d| neighbor(x, y, d, w, h))
                        .any(|n| pixels[n] == 0)
                {
                    levels[next].push(i);
                }
            }
        }
    }
    if !is_edm {
        cleanup_extra_lines(&mut pixels, w, h);
    }
    pixels
        .into_iter()
        .map(|v| if v == 255 { 255 } else { 0 })
        .collect()
}

fn n_radii(pixels: &[u8], x: usize, y: usize, w: usize, h: usize) -> usize {
    let mut transitions = 0;
    let mut previous = true;
    let mut first = true;
    for d in 0..8 {
        let mut set = previous;
        if let Some(n) = neighbor(x, y, d, w, h) {
            let is_set = pixels[n] != 255;
            if d % 2 == 0 {
                set = is_set;
            } else if !is_set {
                set = false;
            }
        } else {
            set = true;
        }
        if set && !previous {
            transitions += 1;
        }
        previous = set;
        if d == 0 {
            first = set;
        }
    }
    if first && !previous {
        transitions += 1;
    }
    transitions
}

fn cleanup_extra_lines(pixels: &mut [u8], w: usize, h: usize) {
    for i in 0..pixels.len() {
        if pixels[i] == 0 || pixels[i] == 255 {
            continue;
        }
        let (mut x, mut y) = (i % w, i / w);
        let radii = n_radii(pixels, x, y, w, h);
        if radii == 0 {
            pixels[i] = 255;
        } else if radii == 1 {
            pixels[i] = 255;
            loop {
                let mut next = None;
                for d in (0..8).step_by(2) {
                    let Some(n) = neighbor(x, y, d, w, h) else {
                        continue;
                    };
                    if pixels[n] != 0 && pixels[n] != 255 {
                        let nx = n % w;
                        let ny = n / w;
                        let count = n_radii(pixels, nx, ny, w, h);
                        if count <= 1 {
                            next = Some((n, nx, ny, count));
                            break;
                        }
                    }
                }
                let Some((n, nx, ny, count)) = next else {
                    break;
                };
                pixels[n] = 255;
                x = nx;
                y = ny;
                if count != 1 {
                    break;
                }
            }
        }
    }
}
