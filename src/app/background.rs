use std::sync::{
    Arc,
    mpsc::{self, Receiver, TryRecvError},
};

use crate::{
    app::{ParticleOutput, Profile},
    results::{ParticleSummary, Row},
    workspace::Document,
};
use eframe::egui::Context;
use imagej_rust::{
    analysis::{self, Threshold},
    binning,
    model::{Frame, Selection, Stack},
    rank_filter, resize,
};

#[derive(Clone)]
pub(super) enum Operation {
    Gaussian(f64, bool),
    Rank(rank_filter::Method, f64, f32, bool, bool),
    Resize(resize::Options),
    Bin(binning::Options, bool, [f64; 2]),
    Skeletonize,
    RollingBall(imagej_rust::rolling_ball::Options, bool, bool),
    FourierForward,
    FourierInverse(Arc<imagej_rust::fourier::Spectrum>),
    FourierPower(Arc<imagej_rust::fourier::Spectrum>),
    FourierComplex(Arc<imagej_rust::fourier::Spectrum>),
    Bandpass(imagej_rust::fourier::BandpassOptions, bool, bool),
    Convolve(imagej_rust::convolve::Kernel, bool),
    FindEdges(bool),
    Sharpen(bool),
    Rotate(imagej_rust::rotate::Options, bool, bool, [f64; 4]),
    DistanceMap(
        imagej_rust::distance::Depth,
        u8,
        bool,
        bool,
        imagej_rust::distance::Mode,
    ),
    Watershed(u8, bool),
    Outline(u8, bool),
    PixelMath(imagej_rust::pixel_math::Operation, f64, [f64; 2]),
    HyperProjection(analysis::Projection, std::ops::Range<usize>, usize, bool),
    AnalyzeParticleStack(ParticleStackOptions),
    ZProfile {
        title: String,
        threshold: Option<Threshold>,
        interpolate: bool,
        profile_revision: u64,
    },
}

#[derive(Clone)]
pub(super) struct ParticleStackOptions {
    pub title: String,
    pub threshold: Threshold,
    pub minimum_area: f64,
    pub maximum_area: Option<f64>,
    pub calibrated_area: bool,
    pub minimum_circularity: f64,
    pub maximum_circularity: f64,
    pub exclude_edge: bool,
    pub include_holes: bool,
    pub four_connected: bool,
    pub add_rois: bool,
    pub summarize: bool,
    pub output: ParticleOutput,
}

pub(super) struct ParticleStackOutput {
    pub title: String,
    pub rows: Vec<Row>,
    pub summaries: Vec<ParticleSummary>,
    pub selections: Vec<(Selection, usize)>,
    pub mask: Option<Stack>,
}

pub(super) enum Output {
    Frame(Frame),
    Stack(Stack),
    ReplaceStack(Stack),
    EditedStack(Stack),
    HyperProjection(Stack),
    EnlargedStack(Stack),
    DistanceMap(Stack, imagej_rust::distance::Mode),
    Fourier(imagej_rust::fourier::Spectrum, Frame),
    FourierInverse(Frame),
    FourierPower(Frame),
    FourierComplex(Frame, Frame),
    Bandpass(Stack, Option<Frame>),
    Particles(ParticleStackOutput),
    Profile(Profile, u64),
}

impl Operation {
    pub(super) fn label(&self) -> String {
        match self {
            Self::Gaussian(sigma, _) => format!("高斯模糊（半径 {sigma}）"),
            Self::Rank(method, radius, _, _, _) => format!("{}（半径 {radius}）", method.label()),
            Self::Resize(options) => format!("调整尺寸至 {} × {}", options.width, options.height),
            Self::Bin(options, _, _) => {
                format!("分箱 {} × {} × {}", options.x, options.y, options.z)
            }
            Self::Skeletonize => "骨架化".into(),
            Self::RollingBall(options, _, _) => format!(
                "{}背景处理（半径 {}）",
                if options.paraboloid {
                    "滑动抛物面"
                } else {
                    "滚动球"
                },
                options.radius
            ),
            Self::FourierForward => "傅里叶变换".into(),
            Self::FourierInverse(_) => "傅里叶逆变换".into(),
            Self::FourierPower(_) => "原始功率谱".into(),
            Self::FourierComplex(_) => "复数频谱".into(),
            Self::Bandpass(..) => "FFT 带通滤波".into(),
            Self::Convolve(kernel, _) => format!("卷积（{} × {}）", kernel.width, kernel.height),
            Self::FindEdges(_) => "边缘检测".into(),
            Self::Sharpen(_) => "锐化".into(),
            Self::Rotate(options, _, _, _) => format!("旋转 {}°", options.degrees),
            Self::DistanceMap(_, _, _, _, mode) => mode.label().into(),
            Self::Watershed(..) => "分水岭分割".into(),
            Self::Outline(..) => "二值轮廓提取".into(),
            Self::PixelMath(operation, _, _) => format!("像素运算：{}", operation.label()),
            Self::HyperProjection(..) => "超栈投影".into(),
            Self::AnalyzeParticleStack(_) => "图像栈颗粒分析".into(),
            Self::ZProfile { .. } => "Z 轴剖面".into(),
        }
    }
    fn apply(
        self,
        stack: &Stack,
        page: usize,
        roi: Option<&Selection>,
    ) -> Result<Output, &'static str> {
        match self {
            Self::HyperProjection(method, range, time, all_times) => {
                analysis::project_hyperstack(stack, method, range, time, all_times)
                    .map(Output::HyperProjection)
            }
            Self::PixelMath(operation, value, display) => {
                let mut result = stack.clone();
                for page in 0..stack.frames().len() {
                    let frame = imagej_rust::pixel_math::apply_with_display(
                        stack.frame(page),
                        roi,
                        operation,
                        value,
                        display,
                    )?;
                    result.replace_page(page, frame);
                }
                Ok(Output::EditedStack(result))
            }
            Self::ZProfile {
                title,
                threshold,
                interpolate,
                profile_revision,
            } => {
                let (unit, samples) = analysis::z_profile(stack, roi, threshold, interpolate)?;
                Ok(Output::Profile(
                    Profile {
                        title: format!("{title} · Z 轴"),
                        unit,
                        description: "逐切片平均灰度",
                        axis_label: "Z 位置",
                        axis_column: "Z",
                        samples,
                    },
                    profile_revision,
                ))
            }
            Self::AnalyzeParticleStack(options) => {
                let (width, height) = stack.frame(0).dimensions();
                let roi = roi.filter(|r| r.bounds().is_some());
                let region_pixels = if let Some(roi) = roi {
                    let b = roi.bounds().unwrap();
                    (b.y.start.min(height)..b.y.end.min(height))
                        .map(|y| {
                            (b.x.start.min(width)..b.x.end.min(width))
                                .filter(|&x| roi.contains(x, y))
                                .count()
                        })
                        .sum()
                } else {
                    width * height
                };
                let area_per_pixel = if options.calibrated_area {
                    stack.scale.pixel_width * stack.scale.pixel_height
                } else {
                    1.0
                };
                let mut rows = Vec::new();
                let mut summaries = Vec::new();
                let mut selections = Vec::new();
                let mut masks = Vec::new();
                let mut offset = 0usize;
                for (page, frame) in stack.frames().iter().enumerate() {
                    let mut found = analysis::particles_in_area_range_with_connectivity(
                        frame,
                        roi,
                        options.threshold,
                        options.minimum_area,
                        options.maximum_area,
                        area_per_pixel,
                        options.exclude_edge,
                        options.output != ParticleOutput::None,
                        options.include_holes,
                        options.four_connected,
                    )?;
                    analysis::filter_particle_circularity(
                        &mut found,
                        options.minimum_circularity,
                        options.maximum_circularity,
                    )?;
                    if options.add_rois {
                        for particle in &found {
                            selections
                                .push((Selection::polygon(particle.outline.clone())?, page + 1));
                        }
                    }
                    if options.output != ParticleOutput::None {
                        masks.push(analysis::particle_mask_with_offset(
                            width,
                            height,
                            &found,
                            options.output == ParticleOutput::NumberedMask,
                            offset,
                        ));
                    }
                    offset = offset.saturating_add(found.len());
                    let page_rows: Vec<_> = found
                        .into_iter()
                        .map(|p| {
                            Row::particle(
                                &options.title,
                                page,
                                &stack.scale,
                                p,
                                options.threshold,
                                options.maximum_circularity,
                            )
                        })
                        .collect();
                    if options.summarize {
                        summaries.push(ParticleSummary::new(
                            &options.title,
                            page,
                            &stack.scale,
                            region_pixels,
                            &page_rows,
                        ));
                    }
                    rows.extend(page_rows);
                }
                let mask = if options.output == ParticleOutput::None {
                    None
                } else {
                    let mut output = Stack::new(masks, stack.scale.clone())?;
                    output.set_axes(stack.axes())?;
                    Some(output)
                };
                Ok(Output::Particles(ParticleStackOutput {
                    title: format!("{} · {}", options.title, options.output.label()),
                    rows,
                    summaries,
                    selections,
                    mask,
                }))
            }
            Self::Gaussian(sigma, all_slices) => {
                if all_slices {
                    let mut result = stack.clone();
                    for page in 0..stack.frames().len() {
                        result.replace_page(
                            page,
                            imagej_rust::gaussian::blur(stack.frame(page), roi, sigma)?,
                        );
                    }
                    Ok(Output::EditedStack(result))
                } else {
                    imagej_rust::gaussian::blur(stack.frame(page), roi, sigma).map(Output::Frame)
                }
            }
            Self::Rank(method, radius, threshold, inverted, all_slices) => {
                if all_slices {
                    let mut result = stack.clone();
                    for page in 0..stack.frames().len() {
                        result.replace_page(
                            page,
                            rank_filter::apply_with_options(
                                stack.frame(page),
                                roi,
                                method,
                                radius,
                                threshold,
                                inverted,
                            )?,
                        );
                    }
                    Ok(Output::EditedStack(result))
                } else {
                    rank_filter::apply_with_options(
                        stack.frame(page),
                        roi,
                        method,
                        radius,
                        threshold,
                        inverted,
                    )
                    .map(Output::Frame)
                }
            }
            Self::Resize(options) => resize::stack(stack, roi, options).map(Output::Stack),
            Self::Bin(options, inverted, display) => {
                binning::stack(stack, options, inverted, display).map(Output::ReplaceStack)
            }
            Self::Skeletonize => imagej_rust::analysis::binary_operation(
                stack.frame(page),
                imagej_rust::analysis::BinaryOperation::Skeletonize,
            )
            .map(Output::Frame),
            Self::RollingBall(options, inverted, all_slices) => {
                if all_slices {
                    let mut result = stack.clone();
                    for page in 0..stack.frames().len() {
                        let frame = imagej_rust::rolling_ball::apply(
                            stack.frame(page),
                            roi,
                            options,
                            inverted,
                        )?;
                        result.replace_page(page, frame);
                    }
                    Ok(Output::EditedStack(result))
                } else {
                    imagej_rust::rolling_ball::apply(stack.frame(page), roi, options, inverted)
                        .map(Output::Frame)
                }
            }
            Self::FourierForward => {
                let spectrum = imagej_rust::fourier::Spectrum::forward(stack.frame(page), roi)?;
                let display = spectrum.power_spectrum();
                Ok(Output::Fourier(spectrum, display))
            }
            Self::FourierInverse(spectrum) => spectrum
                .inverse(stack.frame(page))
                .map(Output::FourierInverse),
            Self::FourierPower(spectrum) => Ok(Output::FourierPower(spectrum.raw_power_spectrum())),
            Self::FourierComplex(spectrum) => {
                let (real, imag) = spectrum.complex();
                Ok(Output::FourierComplex(real, imag))
            }
            Self::Bandpass(options, all_slices, show_filter) => {
                let mut result = stack.clone();
                let pages = if all_slices {
                    0..stack.frames().len()
                } else {
                    page..page + 1
                };
                let mut display = None;
                for page in pages {
                    let (frame, filter) =
                        imagej_rust::fourier::bandpass(stack.frame(page), roi, options)?;
                    result.replace_page(page, frame);
                    if show_filter && display.is_none() {
                        display = Some(filter);
                    }
                }
                Ok(Output::Bandpass(result, display))
            }
            Self::Convolve(kernel, all_slices) => {
                if all_slices {
                    let mut result = stack.clone();
                    for page in 0..stack.frames().len() {
                        result.replace_page(
                            page,
                            imagej_rust::convolve::apply(stack.frame(page), roi, &kernel)?,
                        );
                    }
                    Ok(Output::EditedStack(result))
                } else {
                    imagej_rust::convolve::apply(stack.frame(page), roi, &kernel).map(Output::Frame)
                }
            }
            Self::FindEdges(all_slices) => {
                if all_slices {
                    let mut result = stack.clone();
                    for page in 0..stack.frames().len() {
                        result
                            .replace_page(page, imagej_rust::edges::find(stack.frame(page), roi)?);
                    }
                    Ok(Output::EditedStack(result))
                } else {
                    imagej_rust::edges::find(stack.frame(page), roi).map(Output::Frame)
                }
            }
            Self::Sharpen(all_slices) => {
                if all_slices {
                    let mut result = stack.clone();
                    for page in 0..stack.frames().len() {
                        result.replace_page(
                            page,
                            imagej_rust::edges::sharpen(stack.frame(page), roi)?,
                        );
                    }
                    Ok(Output::EditedStack(result))
                } else {
                    imagej_rust::edges::sharpen(stack.frame(page), roi).map(Output::Frame)
                }
            }
            Self::Rotate(options, all_slices, enlarge, fill) => {
                if enlarge {
                    let (w, h) = stack.frame(0).dimensions();
                    if roi
                        .and_then(Selection::bounds)
                        .is_some_and(|b| b.x != (0..w) || b.y != (0..h))
                    {
                        return Err("扩大画布需要整张图像，或覆盖整张图像的选区。");
                    }
                    let (new_w, new_h) =
                        imagej_rust::rotate::enlarged_dimensions(w, h, options.degrees)?;
                    let bpp = stack.frame(0).pixels().bytes() / (w * h);
                    let bytes = new_w
                        .checked_mul(new_h)
                        .and_then(|n| n.checked_mul(bpp))
                        .and_then(|n| n.checked_mul(stack.frames().len()))
                        .ok_or("旋转图像栈过大。")?;
                    if bytes > 768 * 1024 * 1024 {
                        return Err("旋转后的图像栈超过 768 MiB。");
                    }
                    let mut frames = Vec::with_capacity(stack.frames().len());
                    for i in 0..stack.frames().len() {
                        let padded = imagej_rust::rotate::pad_center_with_fill(
                            stack.frame(i),
                            new_w,
                            new_h,
                            fill,
                        )?;
                        let frame = if all_slices || i == page {
                            imagej_rust::rotate::frame_with_fill(&padded, None, options, fill)?
                        } else {
                            padded
                        };
                        frames.push(frame);
                    }
                    let mut output = Stack::new(frames, stack.scale.clone())?;
                    output.set_axes(stack.axes())?;
                    Ok(Output::EnlargedStack(output))
                } else if all_slices {
                    let mut result = stack.clone();
                    for page in 0..stack.frames().len() {
                        result.replace_page(
                            page,
                            imagej_rust::rotate::frame_with_fill(
                                stack.frame(page),
                                roi,
                                options,
                                fill,
                            )?,
                        );
                    }
                    Ok(Output::EditedStack(result))
                } else {
                    imagej_rust::rotate::frame_with_fill(stack.frame(page), roi, options, fill)
                        .map(Output::Frame)
                }
            }
            Self::DistanceMap(depth, background, edge_background, all_slices, mode) => {
                let pages = if all_slices {
                    0..stack.frames().len()
                } else {
                    page..page + 1
                };
                let frames = pages
                    .map(|i| match mode {
                        imagej_rust::distance::Mode::Ultimate => {
                            imagej_rust::distance::ultimate(stack.frame(i), background, depth)
                        }
                        imagej_rust::distance::Mode::Voronoi => {
                            imagej_rust::distance::voronoi(stack.frame(i), background, depth)
                        }
                        imagej_rust::distance::Mode::Map => imagej_rust::distance::map(
                            stack.frame(i),
                            background,
                            edge_background,
                            depth,
                        ),
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let mut output = Stack::new(frames, stack.scale.clone())?;
                if all_slices {
                    output.set_axes(stack.axes())?;
                }
                Ok(Output::DistanceMap(output, mode))
            }
            Self::Watershed(background, all_slices) => {
                if all_slices {
                    let mut result = stack.clone();
                    for i in 0..stack.frames().len() {
                        result.replace_page(
                            i,
                            imagej_rust::distance::watershed(stack.frame(i), background)?,
                        );
                    }
                    Ok(Output::EditedStack(result))
                } else {
                    imagej_rust::distance::watershed(stack.frame(page), background)
                        .map(Output::Frame)
                }
            }
            Self::Outline(background, all_slices) => {
                if all_slices {
                    let mut result = stack.clone();
                    for i in 0..stack.frames().len() {
                        result.replace_page(
                            i,
                            imagej_rust::binary::outline(stack.frame(i), roi, background)?,
                        );
                    }
                    Ok(Output::EditedStack(result))
                } else {
                    imagej_rust::binary::outline(stack.frame(page), roi, background)
                        .map(Output::Frame)
                }
            }
        }
    }
}

pub(crate) struct Job {
    pub document_id: u64,
    pub revision: u64,
    pub page: usize,
    pub label: String,
    pub(super) receiver: Receiver<Result<Output, &'static str>>,
}

impl Job {
    pub(super) fn start(doc: &Document, operation: Operation, ctx: &Context) -> Self {
        let stack = doc.state.stack.clone();
        let page = doc.state.page;
        let roi = doc.state.roi.clone();
        let label = operation.label();
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(|| operation.apply(&stack, page, roi.as_ref()))
                .unwrap_or(Err("后台处理线程意外终止。"));
            let _ = sender.send(result);
            ctx.request_repaint();
        });
        Self {
            document_id: doc.id,
            revision: doc.revision(),
            page: doc.state.page,
            label,
            receiver,
        }
    }

    pub(super) fn result(&self) -> Option<Result<Output, &'static str>> {
        match self.receiver.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("后台处理线程意外终止。")),
        }
    }
}
