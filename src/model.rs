use std::{ops::Range, sync::Arc};

#[derive(Clone, Debug, PartialEq)]
pub enum Pixels {
    Gray8(Vec<u8>),
    Gray16(Vec<u16>),
    Gray32(Vec<f32>),
    Rgb(Vec<u8>),
    Rgba(Vec<u8>),
}

impl Pixels {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Gray8(_) => "8 位灰度",
            Self::Gray16(_) => "16 位灰度",
            Self::Gray32(_) => "32 位浮点灰度",
            Self::Rgb(_) => "RGB",
            Self::Rgba(_) => "RGBA",
        }
    }

    pub fn is_color(&self) -> bool {
        matches!(self, Self::Rgb(_) | Self::Rgba(_))
    }

    pub fn bytes(&self) -> usize {
        match self {
            Self::Gray8(p) | Self::Rgb(p) | Self::Rgba(p) => p.len(),
            Self::Gray16(p) => p.len() * 2,
            Self::Gray32(p) => p.len() * 4,
        }
    }

    pub fn value(&self, index: usize) -> f64 {
        match self {
            Self::Gray8(p) => p[index].into(),
            Self::Gray16(p) => p[index].into(),
            Self::Gray32(p) => p[index].into(),
            Self::Rgb(p) => gray(&p[index * 3..]),
            Self::Rgba(p) => gray(&p[index * 4..]),
        }
    }

    pub fn color(&self, index: usize) -> Option<[u8; 4]> {
        match self {
            Self::Rgb(p) => {
                let i = index * 3;
                Some([p[i], p[i + 1], p[i + 2], 255])
            }
            Self::Rgba(p) => {
                let i = index * 4;
                Some([p[i], p[i + 1], p[i + 2], p[i + 3]])
            }
            _ => None,
        }
    }
}

fn gray(rgb: &[u8]) -> f64 {
    ((u16::from(rgb[0]) + u16::from(rgb[1]) + u16::from(rgb[2]) + 1) / 3).into()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) pixels: Pixels,
}

impl Frame {
    pub fn new(width: usize, height: usize, pixels: Pixels) -> Result<Self, &'static str> {
        let sample_count = match &pixels {
            Pixels::Gray8(p) => p.len(),
            Pixels::Gray16(p) => p.len(),
            Pixels::Gray32(p) => p.len(),
            Pixels::Rgb(p) if p.len() % 3 == 0 => p.len() / 3,
            Pixels::Rgba(p) if p.len() % 4 == 0 => p.len() / 4,
            _ => return Err("像素通道数据无效。"),
        };
        if width == 0 || height == 0 || width.checked_mul(height) != Some(sample_count) {
            return Err("图像尺寸与像素数量不一致。");
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    pub fn dimensions(&self) -> (usize, usize) {
        (self.width, self.height)
    }

    pub fn pixels(&self) -> &Pixels {
        &self.pixels
    }

    pub fn value_at(&self, x: usize, y: usize) -> f64 {
        self.pixels.value(y * self.width + x)
    }

    pub fn remap(
        &self,
        width: usize,
        height: usize,
        at: impl Fn(usize, usize) -> (usize, usize),
    ) -> Self {
        fn map<T: Copy>(
            src: &[T],
            stride: usize,
            components: usize,
            width: usize,
            height: usize,
            at: impl Fn(usize, usize) -> (usize, usize),
        ) -> Vec<T> {
            let mut out = Vec::with_capacity(width * height * components);
            for y in 0..height {
                for x in 0..width {
                    let (px, py) = at(x, y);
                    let offset = (py * stride + px) * components;
                    out.extend_from_slice(&src[offset..offset + components]);
                }
            }
            out
        }
        let stride = self.width;
        let pixels = match &self.pixels {
            Pixels::Gray8(p) => Pixels::Gray8(map(p, stride, 1, width, height, at)),
            Pixels::Gray16(p) => Pixels::Gray16(map(p, stride, 1, width, height, at)),
            Pixels::Gray32(p) => Pixels::Gray32(map(p, stride, 1, width, height, at)),
            Pixels::Rgb(p) => Pixels::Rgb(map(p, stride, 3, width, height, at)),
            Pixels::Rgba(p) => Pixels::Rgba(map(p, stride, 4, width, height, at)),
        };
        Self {
            width,
            height,
            pixels,
        }
    }

    pub fn crop(&self, bounds: Bounds) -> Self {
        self.remap(bounds.width(), bounds.height(), |x, y| {
            (bounds.x.start + x, bounds.y.start + y)
        })
    }

    pub fn flip_x(&self) -> Self {
        self.remap(self.width, self.height, |x, y| (self.width - 1 - x, y))
    }

    pub fn flip_y(&self) -> Self {
        self.remap(self.width, self.height, |x, y| (x, self.height - 1 - y))
    }

    pub fn rotate_cw(&self) -> Self {
        self.remap(self.height, self.width, |x, y| (y, self.height - 1 - x))
    }

    pub fn grayscale(&self) -> Self {
        if !self.pixels.is_color() {
            return self.clone();
        }
        let pixels = (0..self.width * self.height)
            .map(|i| self.pixels.value(i) as u8)
            .collect();
        Self {
            width: self.width,
            height: self.height,
            pixels: Pixels::Gray8(pixels),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bounds {
    pub x: Range<usize>,
    pub y: Range<usize>,
}

impl Bounds {
    pub fn between(a: [usize; 2], b: [usize; 2]) -> Self {
        Self {
            x: a[0].min(b[0])..a[0].max(b[0]) + 1,
            y: a[1].min(b[1])..a[1].max(b[1]) + 1,
        }
    }

    pub fn full(frame: &Frame) -> Self {
        Self {
            x: 0..frame.width,
            y: 0..frame.height,
        }
    }

    pub fn width(&self) -> usize {
        self.x.len()
    }
    pub fn height(&self) -> usize {
        self.y.len()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Selection {
    Rectangle(Bounds),
    Ellipse(Bounds),
    Polygon {
        points: Vec<[usize; 2]>,
        bounds: Bounds,
    },
    Line {
        from: [usize; 2],
        to: [usize; 2],
    },
}

impl Selection {
    pub fn polygon(points: Vec<[usize; 2]>) -> Result<Self, &'static str> {
        if points.len() < 3 {
            return Err("多边形至少需要三个顶点。");
        }
        let min_x = points.iter().map(|p| p[0]).min().unwrap();
        let max_x = points.iter().map(|p| p[0]).max().unwrap();
        let min_y = points.iter().map(|p| p[1]).min().unwrap();
        let max_y = points.iter().map(|p| p[1]).max().unwrap();
        if min_x == max_x || min_y == max_y {
            return Err("多边形的宽和高必须大于零。");
        }
        Ok(Self::Polygon {
            points,
            bounds: Bounds {
                x: min_x..max_x,
                y: min_y..max_y,
            },
        })
    }

    pub fn bounds(&self) -> Option<&Bounds> {
        match self {
            Self::Rectangle(b) | Self::Ellipse(b) | Self::Polygon { bounds: b, .. } => Some(b),
            Self::Line { .. } => None,
        }
    }

    pub fn contains(&self, x: usize, y: usize) -> bool {
        let Some(bounds) = self.bounds() else {
            return false;
        };
        if !bounds.x.contains(&x) || !bounds.y.contains(&y) {
            return false;
        }
        if let Self::Polygon { points, .. } = self {
            let mut crossings = 0usize;
            for i in 0..points.len() {
                let (mut a, mut b) = (points[i], points[(i + 1) % points.len()]);
                if a[1] > b[1] {
                    std::mem::swap(&mut a, &mut b);
                }
                if a[1] == b[1] || y < a[1] || y >= b[1] {
                    continue;
                }
                let slope = (b[0] as f64 - a[0] as f64) / (b[1] - a[1]) as f64;
                let edge =
                    (a[0] as f64 + (y - a[1]) as f64 * slope + 0.5 * slope + 1e-8 + 0.5) as usize;
                if edge <= x {
                    crossings += 1;
                }
            }
            crossings % 2 == 1
        } else if matches!(self, Self::Ellipse(_)) {
            let a = bounds.width() as f64 / 2.0;
            let b = bounds.height() as f64 / 2.0;
            let dx = (x - bounds.x.start) as f64 - (a - 0.5);
            let dy = (y - bounds.y.start) as f64 - (b - 0.5);
            dx * dx / (a * a) + dy * dy / (b * b) <= 1.0
        } else {
            true
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Calibration {
    pub pixel_width: f64,
    pub pixel_height: f64,
    pub pixel_depth: f64,
    pub unit: String,
}

impl Default for Calibration {
    fn default() -> Self {
        Self {
            pixel_width: 1.0,
            pixel_height: 1.0,
            pixel_depth: 1.0,
            unit: "px".to_owned(),
        }
    }
}

impl Calibration {
    pub fn length(&self, from: [usize; 2], to: [usize; 2]) -> f64 {
        let dx = from[0].abs_diff(to[0]) as f64 * self.pixel_width;
        let dy = from[1].abs_diff(to[1]) as f64 * self.pixel_height;
        dx.hypot(dy)
    }

    pub fn area(&self, pixel_count: usize) -> f64 {
        pixel_count as f64 * self.pixel_width * self.pixel_height
    }

    /// Derive pixel dimensions from a known physical distance and the
    /// height/width aspect ratio. The Z spacing remains unchanged.
    pub fn from_known_line(
        &self,
        from: [usize; 2],
        to: [usize; 2],
        distance: f64,
        aspect: f64,
        unit: &str,
    ) -> Result<Self, &'static str> {
        if !distance.is_finite() || distance <= 0.0 || !aspect.is_finite() || aspect <= 0.0 {
            return Err("已知长度和像素高宽比必须是大于零的有限数值。");
        }
        let unit = unit.trim();
        if unit.is_empty() || unit.chars().any(char::is_control) {
            return Err("请输入有效的长度单位。");
        }
        let dx = from[0].abs_diff(to[0]) as f64;
        let dy = from[1].abs_diff(to[1]) as f64;
        let normalized_length = dx.hypot(dy * aspect);
        if !normalized_length.is_finite() || normalized_length == 0.0 {
            return Err("请绘制长度大于零的直线。");
        }
        let pixel_width = distance / normalized_length;
        let pixel_height = pixel_width * aspect;
        if !pixel_width.is_finite()
            || pixel_width <= 0.0
            || !pixel_height.is_finite()
            || pixel_height <= 0.0
        {
            return Err("计算出的像素尺寸无效。");
        }
        Ok(Self {
            pixel_width,
            pixel_height,
            pixel_depth: self.pixel_depth,
            unit: unit.to_owned(),
        })
    }
}

#[derive(Clone)]
pub struct Stack {
    frames: Vec<Arc<Frame>>,
    pub scale: Calibration,
    axes: StackAxes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StackAxes {
    pub channels: usize,
    pub slices: usize,
    pub frames: usize,
}

impl StackAxes {
    pub fn page(self, channel: usize, slice: usize, frame: usize) -> Option<usize> {
        if channel >= self.channels || slice >= self.slices || frame >= self.frames {
            return None;
        }
        Some((frame * self.slices + slice) * self.channels + channel)
    }
    pub fn coordinates(self, page: usize) -> Option<[usize; 3]> {
        if page
            >= self
                .channels
                .checked_mul(self.slices)?
                .checked_mul(self.frames)?
        {
            return None;
        }
        Some([
            page % self.channels,
            (page / self.channels) % self.slices,
            page / (self.channels * self.slices),
        ])
    }
    pub fn is_hyperstack(self) -> bool {
        self.channels > 1 || self.frames > 1
    }
}

impl Stack {
    pub fn new(frames: Vec<Frame>, scale: Calibration) -> Result<Self, &'static str> {
        let Some(first) = frames.first() else {
            return Err("此图像没有可用切片。");
        };
        if frames
            .iter()
            .any(|f| f.dimensions() != first.dimensions() || f.pixels.name() != first.pixels.name())
        {
            return Err("多页 TIFF 的每页必须使用相同的尺寸和像素类型。");
        }
        let count = frames.len();
        Ok(Self {
            frames: frames.into_iter().map(Arc::new).collect(),
            scale,
            axes: StackAxes {
                channels: 1,
                slices: count,
                frames: 1,
            },
        })
    }

    pub fn single(frame: Frame, scale: Calibration) -> Self {
        Self {
            frames: vec![Arc::new(frame)],
            scale,
            axes: StackAxes {
                channels: 1,
                slices: 1,
                frames: 1,
            },
        }
    }

    /// Build a stack from selected current slices, centering smaller images.
    pub fn from_slices(sources: &[(&Stack, usize)]) -> Result<Self, &'static str> {
        let Some((first_stack, first_page)) = sources.first() else {
            return Err("请至少选择两张图像。");
        };
        if sources.len() < 2 {
            return Err("请至少选择两张图像。");
        }
        let first = first_stack
            .frames
            .get(*first_page)
            .ok_or("切片编号无效。")?;
        let mut width = 0usize;
        let mut height = 0usize;
        for (stack, page) in sources {
            let frame = stack.frames.get(*page).ok_or("切片编号无效。")?;
            if frame.pixels().name() != first.pixels().name() {
                return Err("所选图像的像素类型必须一致。");
            }
            if stack.scale != first_stack.scale {
                return Err("所选图像的空间标定必须一致。");
            }
            width = width.max(frame.width);
            height = height.max(frame.height);
        }
        let bytes_per_pixel = first.pixels().bytes() / (first.width * first.height);
        let bytes = width
            .checked_mul(height)
            .and_then(|n| n.checked_mul(bytes_per_pixel))
            .and_then(|n| n.checked_mul(sources.len()))
            .ok_or("图像栈尺寸过大。")?;
        if bytes > 768 * 1024 * 1024 {
            return Err("合成图像栈超过 768 MiB。");
        }
        let mut frames = Vec::with_capacity(sources.len());
        for (stack, page) in sources {
            let frame = &stack.frames[*page];
            if frame.dimensions() == (width, height) {
                frames.push(Arc::clone(frame));
            } else {
                frames.push(Arc::new(crate::rotate::pad_center(frame, width, height)?));
            }
        }
        Ok(Self {
            frames,
            scale: first_stack.scale.clone(),
            axes: StackAxes {
                channels: 1,
                slices: sources.len(),
                frames: 1,
            },
        })
    }

    pub fn axes(&self) -> StackAxes {
        self.axes
    }

    pub fn set_axes(&mut self, axes: StackAxes) -> Result<(), &'static str> {
        if axes.channels == 0
            || axes.slices == 0
            || axes.frames == 0
            || axes
                .channels
                .checked_mul(axes.slices)
                .and_then(|n| n.checked_mul(axes.frames))
                != Some(self.frames.len())
        {
            return Err("通道、Z 切片和时间帧的乘积必须等于图像页数。");
        }
        self.axes = axes;
        Ok(())
    }

    pub fn frames(&self) -> &[Arc<Frame>] {
        &self.frames
    }

    pub fn select_pages(&self, pages: &[usize]) -> Result<Self, &'static str> {
        if pages.is_empty() {
            return Err("请至少选择一张图像页。");
        }
        let frames = pages
            .iter()
            .map(|&page| self.frames.get(page).cloned().ok_or("图像页编号无效。"))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            frames,
            scale: self.scale.clone(),
            axes: StackAxes {
                channels: 1,
                slices: pages.len(),
                frames: 1,
            },
        })
    }

    pub fn reverse_slices(&mut self) -> Result<(), &'static str> {
        if self.axes.is_hyperstack() {
            return Err("超栈暂不支持反转全部图像页。");
        }
        self.frames.reverse();
        Ok(())
    }

    pub fn duplicate_slice_after(&mut self, page: usize) -> Result<(), &'static str> {
        if self.axes.is_hyperstack() {
            return Err("超栈暂不支持按单页增删切片。");
        }
        let frame = self.frames.get(page).ok_or("切片编号无效。")?.clone();
        self.frames.insert(page + 1, frame);
        self.axes.slices += 1;
        Ok(())
    }

    pub fn insert_blank_slice(&mut self, page: usize, before: bool) -> Result<(), &'static str> {
        if self.axes.is_hyperstack() {
            return Err("超栈暂不支持按单页增删切片。");
        }
        let frame = self.frames.get(page).ok_or("切片编号无效。")?;
        let (width, height) = frame.dimensions();
        let size = width * height;
        let pixels = match frame.pixels() {
            Pixels::Gray8(_) => Pixels::Gray8(vec![0; size]),
            Pixels::Gray16(_) => Pixels::Gray16(vec![0; size]),
            Pixels::Gray32(_) => Pixels::Gray32(vec![0.0; size]),
            Pixels::Rgb(_) => Pixels::Rgb(vec![0; size * 3]),
            Pixels::Rgba(_) => Pixels::Rgba(vec![0; size * 4]),
        };
        let blank = Frame::new(width, height, pixels)?;
        self.frames
            .insert(page + usize::from(!before), Arc::new(blank));
        self.axes.slices += 1;
        Ok(())
    }

    pub fn remove_slice(&mut self, page: usize) -> Result<(), &'static str> {
        if self.axes.is_hyperstack() {
            return Err("超栈暂不支持按单页增删切片。");
        }
        if self.frames.len() == 1 {
            return Err("图像栈至少需要保留一张切片。");
        }
        if page >= self.frames.len() {
            return Err("切片编号无效。");
        }
        self.frames.remove(page);
        self.axes.slices -= 1;
        Ok(())
    }

    pub fn duplicate_range(
        &self,
        range: Range<usize>,
        crop: Option<&Bounds>,
    ) -> Result<Stack, &'static str> {
        if range.start >= range.end || range.end > self.frames.len() {
            return Err("复制切片范围无效。");
        }
        let (width, height) = self.frame(0).dimensions();
        if crop.is_some_and(|b| {
            b.x.start >= b.x.end || b.y.start >= b.y.end || b.x.end > width || b.y.end > height
        }) {
            return Err("复制选区超出图像范围。");
        }
        let axes = if range.start == 0 && range.end == self.frames.len() {
            self.axes
        } else {
            StackAxes {
                channels: 1,
                slices: range.end - range.start,
                frames: 1,
            }
        };
        let frames = self.frames[range]
            .iter()
            .map(|frame| {
                if let Some(bounds) = crop {
                    Arc::new(frame.crop(bounds.clone()))
                } else {
                    Arc::clone(frame)
                }
            })
            .collect();
        Ok(Stack {
            frames,
            scale: self.scale.clone(),
            axes,
        })
    }

    /// Copy a rectangular C/Z/T subvolume while retaining ImageJ's channel-fastest order.
    pub fn duplicate_axes(
        &self,
        ranges: [Range<usize>; 3],
        crop: Option<&Bounds>,
    ) -> Result<Stack, &'static str> {
        let limits = [self.axes.channels, self.axes.slices, self.axes.frames];
        if ranges
            .iter()
            .zip(limits)
            .any(|(r, max)| r.start >= r.end || r.end > max)
        {
            return Err("通道、Z 切片或时间范围无效。");
        }
        let (width, height) = self.frame(0).dimensions();
        if crop.is_some_and(|b| {
            b.x.start >= b.x.end || b.y.start >= b.y.end || b.x.end > width || b.y.end > height
        }) {
            return Err("复制选区超出图像范围。");
        }
        let axes = StackAxes {
            channels: ranges[0].len(),
            slices: ranges[1].len(),
            frames: ranges[2].len(),
        };
        let mut frames = Vec::with_capacity(axes.channels * axes.slices * axes.frames);
        for t in ranges[2].clone() {
            for z in ranges[1].clone() {
                for c in ranges[0].clone() {
                    let frame = &self.frames[self.axes.page(c, z, t).expect("validated axes")];
                    frames.push(if let Some(bounds) = crop {
                        Arc::new(frame.crop(bounds.clone()))
                    } else {
                        Arc::clone(frame)
                    });
                }
            }
        }
        Ok(Stack {
            frames,
            scale: self.scale.clone(),
            axes,
        })
    }

    pub fn split_channels(&self) -> Result<Vec<Stack>, &'static str> {
        let channels = match self.frame(0).pixels() {
            Pixels::Rgb(_) => 3,
            Pixels::Rgba(_) => 4,
            _ => return Err("通道拆分需要 RGB 或 RGBA 图像。"),
        };
        let mut planes: Vec<Vec<Frame>> = (0..channels)
            .map(|_| Vec::with_capacity(self.frames.len()))
            .collect();
        for frame in &self.frames {
            let source = match frame.pixels() {
                Pixels::Rgb(p) | Pixels::Rgba(p) => p,
                _ => unreachable!("Stack planes share a pixel type"),
            };
            let mut output: Vec<Vec<u8>> = (0..channels)
                .map(|_| Vec::with_capacity(frame.width * frame.height))
                .collect();
            for pixel in source.chunks_exact(channels) {
                for (channel, &value) in output.iter_mut().zip(pixel) {
                    channel.push(value);
                }
            }
            for (planes, pixels) in planes.iter_mut().zip(output) {
                planes.push(Frame::new(
                    frame.width,
                    frame.height,
                    Pixels::Gray8(pixels),
                )?);
            }
        }
        planes
            .into_iter()
            .map(|frames| {
                let mut stack = Stack::new(frames, self.scale.clone())?;
                stack.set_axes(self.axes)?;
                Ok(stack)
            })
            .collect()
    }

    pub fn merge_channels(channels: [Option<&Stack>; 4]) -> Result<Stack, &'static str> {
        let Some(reference) = channels.iter().flatten().next().copied() else {
            return Err("请至少选择一个灰度通道。");
        };
        let (width, height) = reference.frame(0).dimensions();
        let n = reference.frames().len();
        for stack in channels.iter().flatten() {
            if !matches!(stack.frame(0).pixels(), Pixels::Gray8(_)) {
                return Err("合成 RGB 需要 8 位灰度通道。");
            }
            if stack.frames().len() != n || stack.frame(0).dimensions() != (width, height) {
                return Err("通道图像的尺寸和切片数量必须一致。");
            }
            if stack.scale != reference.scale {
                return Err("通道图像的空间标定必须一致。");
            }
            if stack.axes != reference.axes {
                return Err("通道图像的 C/Z/T 维度必须一致。");
            }
        }
        let components = if channels[3].is_some() { 4 } else { 3 };
        let mut frames = Vec::with_capacity(n);
        for page in 0..n {
            let mut pixels = Vec::with_capacity(width * height * components);
            for i in 0..width * height {
                for channel in &channels[..components] {
                    let value = channel.map_or(0, |stack| {
                        let Pixels::Gray8(source) = stack.frame(page).pixels() else {
                            unreachable!()
                        };
                        source[i]
                    });
                    pixels.push(value);
                }
            }
            let pixels = if components == 4 {
                Pixels::Rgba(pixels)
            } else {
                Pixels::Rgb(pixels)
            };
            frames.push(Frame::new(width, height, pixels)?);
        }
        let mut result = Stack::new(frames, reference.scale.clone())?;
        result.set_axes(reference.axes)?;
        Ok(result)
    }

    pub fn frame(&self, page: usize) -> &Frame {
        &self.frames[page]
    }

    pub fn replace_page(&mut self, page: usize, frame: Frame) {
        assert_eq!(self.frames[page].dimensions(), frame.dimensions());
        assert!(self.frames.len() == 1 || self.frames[page].pixels.name() == frame.pixels.name());
        self.frames[page] = Arc::new(frame);
    }

    pub fn map(&mut self, op: impl Fn(&Frame) -> Frame) {
        self.frames = self
            .frames
            .iter()
            .map(|frame| Arc::new(op(frame)))
            .collect();
    }
}
