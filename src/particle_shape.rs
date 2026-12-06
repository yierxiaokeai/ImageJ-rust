//! ImageJ-compatible eight-connected wand tracing and perimeter correction.

#[derive(Clone, Copy, Debug)]
pub struct TracedPerimeter {
    horizontal: usize,
    vertical: usize,
    corners: usize,
}

impl TracedPerimeter {
    pub fn length(self, pixel_width: f64, pixel_height: f64) -> f64 {
        self.horizontal as f64 * pixel_width + self.vertical as f64 * pixel_height
            - self.corners as f64 * (pixel_width + pixel_height - pixel_width.hypot(pixel_height))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ShapeMeasurements {
    pub feret: f64,
    pub feret_x: f64,
    pub feret_y: f64,
    pub feret_angle: f64,
    pub min_feret: f64,
    pub solidity: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct EllipseFit {
    pub major: f64,
    pub minor: f64,
    pub angle: f64,
    pub center: [f64; 2],
}

pub struct EllipseMoments {
    count: usize,
    xsum: f64,
    ysum: f64,
    x2sum: f64,
    y2sum: f64,
    xysum: f64,
    left: usize,
    right: usize,
    top: usize,
    bottom: usize,
}

impl EllipseMoments {
    pub fn new() -> Self {
        Self {
            count: 0,
            xsum: 0.0,
            ysum: 0.0,
            x2sum: 0.0,
            y2sum: 0.0,
            xysum: 0.0,
            left: usize::MAX,
            right: 0,
            top: usize::MAX,
            bottom: 0,
        }
    }

    pub fn add(&mut self, x: usize, y: usize) {
        self.count += 1;
        self.left = self.left.min(x);
        self.right = self.right.max(x);
        self.top = self.top.min(y);
        self.bottom = self.bottom.max(y);
        let (x, y) = (x as f64, y as f64);
        self.xsum += x;
        self.ysum += y;
        self.x2sum += x * x;
        self.y2sum += y * y;
        self.xysum += x * y;
    }

    pub fn fit(&self) -> EllipseFit {
        let width = self.right - self.left + 1;
        let height = self.bottom - self.top + 1;
        if width == 1 || height == 1 {
            return rectangle_ellipse(self.left, self.top, width, height);
        }
        self.fit_masked()
    }

    pub fn fit_masked(&self) -> EllipseFit {
        let n = self.count as f64;
        let left = self.left as f64;
        let top = self.top as f64;
        let xs = self.xsum - left * n;
        let ys = self.ysum - top * n;
        let xx = self.x2sum - 2.0 * left * self.xsum + left * left * n + 0.08333333 * n;
        let yy = self.y2sum - 2.0 * top * self.ysum + top * top * n + 0.08333333 * n;
        let xy = self.xysum - left * self.ysum - top * self.xsum + left * top * n;
        let xm = xs / n;
        let ym = ys / n;
        let u20 = xx / n - xm * xm;
        let u02 = yy / n - ym * ym;
        let u11 = xy / n - xm * ym;
        let m4 = (4.0 * (u02 * u20 - u11 * u11).abs()).max(0.000001);
        let (mut a11, a12, mut a22) = (u02 / m4, u11 / m4, u20 / m4);
        let mut tmp = a11 - a22;
        if tmp == 0.0 {
            tmp = 0.000001;
        }
        let mut theta = 0.5 * (2.0 * a12 / tmp).atan();
        const HALFPI: f64 = 1.5707963267949;
        if theta < 0.0 {
            theta += HALFPI;
        }
        if a12 > 0.0 {
            theta += HALFPI;
        } else if a12 == 0.0 {
            if a22 > a11 {
                theta = 0.0;
                std::mem::swap(&mut a11, &mut a22);
            } else if a11 != a22 {
                theta = HALFPI;
            }
        }
        tmp = theta.sin();
        if tmp == 0.0 {
            tmp = 0.000001;
        }
        let z = a12 * theta.cos() / tmp;
        let mut major = (1.0 / (a22 + z).abs()).sqrt();
        let mut minor = (1.0 / (a11 - z).abs()).sqrt();
        let scale = (n / (std::f64::consts::PI * major * minor)).sqrt();
        major *= scale * 2.0;
        minor *= scale * 2.0;
        let mut angle = 180.0 * theta / std::f64::consts::PI;
        if angle == 180.0 {
            angle = 0.0;
        }
        if major < minor {
            std::mem::swap(&mut major, &mut minor);
        }
        EllipseFit {
            major,
            minor,
            angle,
            center: [left + xm + 0.5, top + ym + 0.5],
        }
    }
}

pub fn rectangle_ellipse(left: usize, top: usize, width: usize, height: usize) -> EllipseFit {
    let (mut major, mut minor) = (
        width as f64 * 2.0 / 1.772453851,
        height as f64 * 2.0 / 1.772453851,
    );
    let mut angle = 0.0;
    if major < minor {
        std::mem::swap(&mut major, &mut minor);
        angle = 90.0;
    }
    EllipseFit {
        major,
        minor,
        angle,
        center: [
            left as f64 + width as f64 / 2.0,
            top as f64 + height as f64 / 2.0,
        ],
    }
}

/// Match ImageJ's hull traversal, including its ordering for equal diameters.
pub fn shape_measurements(
    points: &[[usize; 2]],
    count: usize,
    pw: f64,
    ph: f64,
) -> ShapeMeasurements {
    let vertices: Vec<[f32; 2]> = points.iter().map(|p| [p[0] as f32, p[1] as f32]).collect();
    shape_measurements_float(&vertices, count, pw, ph)
}

pub fn shape_measurements_float(
    points: &[[f32; 2]],
    count: usize,
    pw: f64,
    ph: f64,
) -> ShapeMeasurements {
    let vertices: Vec<[f64; 2]> = points.iter().map(|p| [p[0] as f64, p[1] as f64]).collect();
    let n = vertices.len();
    let start = (0..n)
        .min_by(|&a, &b| {
            vertices[a][1]
                .total_cmp(&vertices[b][1])
                .then_with(|| vertices[a][0].total_cmp(&vertices[b][0]))
        })
        .unwrap();
    let mut hull = Vec::new();
    let mut p1 = start;
    loop {
        let [x1, y1] = vertices[p1];
        let mut p2 = p1;
        loop {
            p2 = (p2 + 1) % n;
            if p2 == p1 || vertices[p2] != vertices[p1] {
                break;
            }
        }
        let [mut x2, mut y2] = vertices[p2];
        let mut p3 = (p2 + 1) % n;
        if p2 != p1 {
            loop {
                let [x3, y3] = vertices[p3];
                let determinant = x1 * (y2 - y3) - y1 * (x2 - x3) + (y3 * x2 - y2 * x3);
                let d2 = (x2 - x1).powi(2) + (y2 - y1).powi(2);
                let d3 = (x3 - x1).powi(2) + (y3 - y1).powi(2);
                if determinant > 0.0 || (determinant == 0.0 && p3 != p2 && d3 > d2) {
                    x2 = x3;
                    y2 = y3;
                    p2 = p3;
                }
                p3 = (p3 + 1) % n;
                if p3 == p1 {
                    break;
                }
            }
        }
        hull.push([x1, y1]);
        if p2 == p1 || (hull.len() > 1 && vertices[p2] == hull[0]) {
            break;
        }
        p1 = p2;
        if p1 == start {
            break;
        }
    }
    let mut best = 0.0;
    let (mut p1, mut p2) = (0, 0);
    for i in 0..hull.len() {
        for j in i + 1..hull.len() {
            let dx = ((hull[i][0] as f32 - hull[j][0] as f32) as f64) * pw;
            let dy = ((hull[i][1] as f32 - hull[j][1] as f32) as f64) * ph;
            let distance = dx * dx + dy * dy;
            if distance > best {
                best = distance;
                p1 = i;
                p2 = j;
            }
        }
    }
    if hull[p1][0] > hull[p2][0] {
        std::mem::swap(&mut p1, &mut p2);
    }
    let [x1, y1] = hull[p1];
    let [x2, y2] = hull[p2];
    let mut angle = (180.0 / std::f64::consts::PI) * ((y1 - y2) * ph).atan2((x2 - x1) * pw);
    if angle < 0.0 {
        angle += 180.0;
    }
    let mut min_feret = f64::MAX;
    let mut area = 0.0;
    for i in 0..hull.len() {
        let [x, y] = hull[i];
        let [xp, yp] = hull[(i + hull.len() - 1) % hull.len()];
        let (rx, ry, rxp, ryp) = (
            (x + 0.5).floor(),
            (y + 0.5).floor(),
            (xp + 0.5).floor(),
            (yp + 0.5).floor(),
        );
        area += (rx + rxp) * (ry - ryp);
        let nx = (y - yp) * ph;
        let ny = (xp - x) * pw;
        let norm = 1.0 / (nx * nx + ny * ny).sqrt();
        let nx = nx * norm * pw;
        let ny = ny * norm * ph;
        let mut widest = 0.0f64;
        for point in &hull {
            widest = widest.max((point[0] - x) * nx + (point[1] - y) * ny);
        }
        min_feret = min_feret.min(widest);
    }
    ShapeMeasurements {
        feret: best.sqrt(),
        feret_x: x1,
        feret_y: y1,
        feret_angle: angle,
        min_feret,
        solidity: count as f64 / (area.abs() / 2.0),
    }
}

/// ImageJ flattens Java's four cubic ellipse arcs with 0.1 pixel flatness.
pub fn oval_float_outline(left: usize, top: usize, width: usize, height: usize) -> Vec<[f32; 2]> {
    const CV: f64 = 0.5522847498307933;
    let origin_x = left as f64 - 1.0;
    let origin_y = top as f64 - 1.0;
    let x = 0.9996;
    let y = 0.9996;
    let w = width as f64 + 0.0008;
    let h = height as f64 + 0.0008;
    let s = 0.5 - CV * 0.5;
    let t = 0.5 + CV * 0.5;
    let raw = [
        [[1.0, 0.5], [1.0, t], [t, 1.0], [0.5, 1.0]],
        [[0.5, 1.0], [s, 1.0], [0.0, t], [0.0, 0.5]],
        [[0.0, 0.5], [0.0, s], [s, 0.0], [0.5, 0.0]],
        [[0.5, 0.0], [t, 0.0], [1.0, s], [1.0, 0.5]],
    ];
    let local = |p: [f64; 2]| -> [f64; 2] {
        [
            ((x + p[0] * w) as f32) as f64,
            ((y + p[1] * h) as f32) as f64,
        ]
    };
    let mut flattened = vec![local(raw[0][0])];
    fn segment_distance_sq(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let len = dx * dx + dy * dy;
        let t = if len == 0.0 {
            0.0
        } else {
            (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len).clamp(0.0, 1.0)
        };
        (p[0] - a[0] - t * dx).powi(2) + (p[1] - a[1] - t * dy).powi(2)
    }
    fn flatten(p: [[f64; 2]; 4], depth: usize, out: &mut Vec<[f64; 2]>) {
        if depth == 10
            || segment_distance_sq(p[1], p[0], p[3]).max(segment_distance_sq(p[2], p[0], p[3]))
                < 0.01
        {
            out.push(p[3]);
            return;
        }
        let mid = |a: [f64; 2], b: [f64; 2]| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        let a = mid(p[0], p[1]);
        let b = mid(p[1], p[2]);
        let c = mid(p[2], p[3]);
        let d = mid(a, b);
        let e = mid(b, c);
        let f = mid(d, e);
        flatten([p[0], a, d, f], depth + 1, out);
        flatten([f, e, c, p[3]], depth + 1, out);
    }
    for curve in raw {
        flatten(
            [
                local(curve[0]),
                local(curve[1]),
                local(curve[2]),
                local(curve[3]),
            ],
            0,
            &mut flattened,
        );
    }
    flattened.pop(); // the closing point duplicates the first
    flattened
        .into_iter()
        .map(|p| {
            [
                (p[0] as f32) + (origin_x as f32),
                (p[1] as f32) + (origin_y as f32),
            ]
        })
        .collect()
}

pub fn trace(mask: &[bool], w: usize, h: usize, seed: usize) -> TracedPerimeter {
    trace_with_outline(mask, w, h, seed).0
}

/// Rasterize one row using ImageJ's polygon scan-conversion rule.
pub fn row_spans(points: &[[usize; 2]], y: usize) -> Vec<std::ops::Range<usize>> {
    let mut crossings = Vec::new();
    for i in 0..points.len() {
        let (mut a, mut b) = (points[i], points[(i + 1) % points.len()]);
        if a[1] > b[1] {
            std::mem::swap(&mut a, &mut b);
        }
        if a[1] == b[1] || y < a[1] || y >= b[1] {
            continue;
        }
        let slope = (b[0] as f64 - a[0] as f64) / (b[1] - a[1]) as f64;
        crossings
            .push((a[0] as f64 + (y - a[1]) as f64 * slope + 0.5 * slope + 1e-8 + 0.5) as usize);
    }
    crossings.sort_unstable();
    crossings
        .chunks_exact(2)
        .map(|pair| pair[0]..pair[1])
        .collect()
}

pub fn trace_with_outline(
    mask: &[bool],
    w: usize,
    h: usize,
    seed: usize,
) -> (TracedPerimeter, Vec<[usize; 2]>) {
    trace_with_connectivity(mask, w, h, seed, false)
}

pub fn trace_with_connectivity(
    mask: &[bool],
    w: usize,
    h: usize,
    seed: usize,
    four_connected: bool,
) -> (TracedPerimeter, Vec<[usize; 2]>) {
    let inside = |x: isize, y: isize| {
        x >= 0
            && y >= 0
            && (x as usize) < w
            && (y as usize) < h
            && mask[y as usize * w + x as usize]
    };
    let (mut x, y) = ((seed % w) as isize, (seed / w) as isize);
    while inside(x, y) {
        x += 1;
    }
    let start_x = x;
    let start_y = y + 1;
    let (mut x, mut y) = (start_x, start_y);
    let mut direction = 3isize;
    let mut points = Vec::new();
    loop {
        let inside_direction = |next: isize| {
            let (px, py) = match next & 3 {
                0 => (x, y),
                1 => (x, y - 1),
                2 => (x - 1, y - 1),
                _ => (x - 1, y),
            };
            inside(px, py)
        };
        let mut next = if four_connected {
            direction
        } else {
            direction + 1
        };
        if four_connected {
            loop {
                if !inside_direction(next) {
                    break;
                }
                next += 1;
                if next >= direction + 2 {
                    break;
                }
            }
            next -= 1;
        } else {
            loop {
                if inside_direction(next) {
                    break;
                }
                next -= 1;
                if next < direction {
                    break;
                }
            }
        }
        if next != direction {
            points.push((x, y));
        }
        match next & 3 {
            0 => x += 1,
            1 => y -= 1,
            2 => x -= 1,
            _ => y += 1,
        }
        direction = next;
        if x == start_x && y == start_y && direction & 3 == 3 {
            break;
        }
    }
    if points.first().is_some_and(|p| p.0 != x) {
        points.push((x, y));
    }
    let points: Vec<[usize; 2]> = points
        .into_iter()
        .map(|(x, y)| [x as usize, y as usize])
        .collect();
    (traced_perimeter(&points), points)
}

pub fn traced_perimeter(points: &[[usize; 2]]) -> TracedPerimeter {
    if points.len() < 4 {
        return TracedPerimeter {
            horizontal: 0,
            vertical: 0,
            corners: 0,
        };
    }
    let last = points.len() - 1;
    let mut dx = points[0][0].abs_diff(points[last][0]);
    let mut dy = points[0][1].abs_diff(points[last][1]);
    let mut side = dx + dy;
    let (mut sx, mut sy, mut corners) = (0, 0, 0);
    let mut corner = false;
    for i in 0..points.len() {
        let j = (i + 1) % points.len();
        let dx2 = points[j][0].abs_diff(points[i][0]);
        let dy2 = points[j][1].abs_diff(points[i][1]);
        sx += dx;
        sy += dy;
        let next_side = dx2 + dy2;
        if side > 1 || !corner {
            corner = true;
            corners += 1;
        } else {
            corner = false;
        }
        dx = dx2;
        dy = dy2;
        side = next_side;
    }
    TracedPerimeter {
        horizontal: sx,
        vertical: sy,
        corners,
    }
}
