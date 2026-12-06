mod background;
mod demo;
#[cfg(test)]
mod tests;
use demo::demo;

use std::path::{Path, PathBuf};

use eframe::egui::{Context, Key, Modifiers, ViewportCommand};
use imagej_rust::{
    analysis::{self, BinaryOperation, Filter, Projection},
    image_file,
    model::{Calibration, Frame, Pixels, Selection, Stack},
    pixel_math, roi_manager,
};

use crate::{
    results::{self, Row},
    shell::{self, Inspector},
    workspace::{CanvasReadout, Document, Tool},
};

#[derive(Clone, Copy)]
pub enum Action {
    Open,
    NewImage,
    Demo,
    Save,
    ExportPng,
    ExportFits,
    Close(usize),
    Activate(usize),
    Undo,
    Redo,
    ClearSelection,
    Crop,
    Duplicate,
    DuplicateSlice,
    InsertBlankSlice(bool),
    RemoveSlice,
    ReverseSlices,
    SplitStack,
    ImagesToStack,
    ConcatenateStacks,
    FlipX,
    FlipY,
    Rotate,
    RotateArbitrary,
    Resize,
    Bin,
    Gray,
    Convert(imagej_rust::convert::Depth),
    SplitChannels,
    MergeChannels,
    ExportRgb16,
    ExportRgb16Png,
    Calculator,
    Equalize(bool),
    Gaussian,
    SubtractBackground,
    FourierForward,
    FourierInverse,
    FourierPower,
    FourierComplex,
    Bandpass,
    Convolve,
    FindEdges,
    Sharpen,
    DistanceMap,
    UltimatePoints,
    Voronoi,
    Watershed,
    Outline,
    ImportLut,
    ExportLut,
    InvertLut,
    RankFilter(imagej_rust::rank_filter::Method),
    Filter(Filter),
    Binary(BinaryOperation),
    PixelMath(pixel_math::Operation),
    Project(Projection),
    Fit,
    Actual,
    Tool(Tool),
    Measure,
    MeasureStack,
    Profile,
    RectangleProfile(analysis::ProfileDirection),
    StackProfile,
    ExportProfile,
    RoiManager,
    RoiAdd,
    RoiSelect(usize),
    RoiRemove(usize),
    RoiRename(usize),
    RoiSave,
    RoiLoad,
    RoiImportImageJ,
    RoiExportImageJ(usize),
    RoiImportSet,
    RoiExportSet,
    RoiMeasureAll,
    RoiMeasureStack,
    RoiMeasureBound,
    OverlayAdd,
    OverlaySelect(usize),
    OverlayReplace(usize),
    OverlayStyle(usize),
    OverlayRemove(usize),
    OverlayClear,
    AutoThreshold,
    MeanThreshold,
    OtherThreshold(imagej_rust::auto_threshold::Method),
    ResetThreshold,
    Mask,
    Particles,
    ParticlesStack,
    ExportParticleSummary,
    ClearParticleSummary,
    SetScale,
    SetScaleFromLine,
    ScaleBar,
    ToggleResults,
    ExportResults,
    ClearResults,
    About,
}

pub enum Prompt {
    OverlayStyle {
        index: usize,
        style: roi_manager::Style,
    },
    NewImage(imagej_rust::new_image::Options),
    Gaussian {
        sigma: f64,
        all_slices: bool,
    },
    SubtractBackground {
        options: imagej_rust::rolling_ball::Options,
        all_slices: bool,
    },
    Resize(imagej_rust::resize::Options),
    Bin {
        options: imagej_rust::binning::Options,
        max: [usize; 3],
    },
    RankFilter {
        method: imagej_rust::rank_filter::Method,
        radius: f64,
        threshold: f32,
        all_slices: bool,
    },
    Scale(Calibration),
    ScaleFromLine {
        from: [usize; 2],
        to: [usize; 2],
        known: f64,
        aspect: f64,
        unit: String,
    },
    ScaleBar(imagej_rust::scale_bar::Options),
    Bandpass {
        options: imagej_rust::fourier::BandpassOptions,
        all_slices: bool,
        show_filter: bool,
    },
    Convolve {
        text: String,
        normalize: bool,
        all_slices: bool,
    },
    FindEdges {
        all_slices: bool,
        sharpen: bool,
    },
    RotateArbitrary {
        options: imagej_rust::rotate::Options,
        all_slices: bool,
        enlarge: bool,
        use_background: bool,
        background: [u8; 3],
    },
    DistanceMap {
        depth: imagej_rust::distance::Depth,
        background: u8,
        edge_background: bool,
        all_slices: bool,
        mode: imagej_rust::distance::Mode,
    },
    Watershed {
        background: u8,
        all_slices: bool,
    },
    Outline {
        background: u8,
        all_slices: bool,
    },
    Projection {
        method: Projection,
        start: usize,
        end: usize,
        slices: usize,
        all_times: bool,
        is_hyperstack: bool,
        project_time: bool,
    },
    SaveMetadata(PathBuf),
    ExportFitsMetadata(PathBuf),
    ExportPngWithoutLut(PathBuf),
    PixelMath {
        operation: pixel_math::Operation,
        value: f64,
        all_slices: bool,
    },
    MergeChannels([Option<usize>; 4]),
    ExportRgb16([Option<usize>; 4]),
    ExportRgb16Png([Option<usize>; 4]),
    Calculator {
        first: usize,
        second: usize,
        operation: imagej_rust::calculator::Operation,
    },
    RenameRoi {
        index: usize,
        name: String,
    },
    Duplicate {
        start: usize,
        end: usize,
        slices: usize,
        crop: bool,
        can_crop: bool,
    },
    DuplicateHyper {
        ranges: [[usize; 2]; 3],
        limits: [usize; 3],
        crop: bool,
        can_crop: bool,
    },
    SplitStack {
        start: usize,
        end: usize,
        slices: usize,
    },
    ImagesToStack {
        selected: Vec<bool>,
        concatenate: bool,
    },
    Close(usize),
    Quit,
    About,
}

pub struct App {
    pub docs: Vec<Document>,
    pub active: usize,
    pub tool: Tool,
    pub inspector: Inspector,
    pub results: Vec<Row>,
    pub results_open: bool,
    pub particle_summaries: Vec<results::ParticleSummary>,
    pub particle_summary_open: bool,
    pub summarize_particles: bool,
    pub profile: Option<Profile>,
    pub profile_interpolate: bool,
    pub(crate) profile_revision: u64,
    pub roi_entries: Vec<roi_manager::Entry>,
    pub roi_open: bool,
    pub roi_dirty: bool,
    pub minimum_particle: f64,
    pub maximum_particle: f64,
    pub maximum_particle_enabled: bool,
    pub particle_area_calibrated: bool,
    pub minimum_circularity: f64,
    pub maximum_circularity: f64,
    pub particle_output: ParticleOutput,
    pub particle_include_holes: bool,
    pub particle_add_rois: bool,
    pub particle_four_connected: bool,
    pub exclude_edge: bool,
    pub limit_measurement_to_threshold: bool,
    pub auto_dark_foreground: bool,
    pub status: String,
    pub error: Option<String>,
    pub prompt: Option<Prompt>,
    pub canvas: CanvasReadout,
    pub(crate) processing: Option<background::Job>,
    allow_quit: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleOutput {
    None,
    Mask,
    NumberedMask,
}

impl ParticleOutput {
    pub const ALL: [Self; 3] = [Self::None, Self::Mask, Self::NumberedMask];
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "仅结果表",
            Self::Mask => "二值掩膜",
            Self::NumberedMask => "编号掩膜",
        }
    }
}

pub struct Profile {
    pub title: String,
    pub unit: String,
    pub description: &'static str,
    pub axis_label: &'static str,
    pub axis_column: &'static str,
    pub samples: Vec<(f64, f64)>,
}

impl App {
    pub fn new(paths: Vec<PathBuf>) -> Self {
        let mut app = Self {
            docs: Vec::new(),
            active: 0,
            tool: Tool::Pan,
            inspector: Inspector::Adjust,
            results: Vec::new(),
            results_open: false,
            particle_summaries: Vec::new(),
            particle_summary_open: false,
            summarize_particles: false,
            profile: None,
            profile_interpolate: false,
            profile_revision: 0,
            roi_entries: Vec::new(),
            roi_open: false,
            roi_dirty: false,
            minimum_particle: 1.0,
            maximum_particle: 1000.0,
            maximum_particle_enabled: false,
            particle_area_calibrated: false,
            minimum_circularity: 0.0,
            maximum_circularity: 1.0,
            particle_output: ParticleOutput::None,
            particle_include_holes: false,
            particle_add_rois: false,
            particle_four_connected: false,
            exclude_edge: false,
            limit_measurement_to_threshold: false,
            auto_dark_foreground: false,
            status: String::new(),
            error: None,
            prompt: None,
            canvas: CanvasReadout::default(),
            processing: None,
            allow_quit: false,
        };
        app.open(paths);
        app
    }

    pub fn doc(&self) -> Option<&Document> {
        self.docs.get(self.active)
    }

    pub fn doc_mut(&mut self) -> Option<&mut Document> {
        self.docs.get_mut(self.active)
    }

    fn add(&mut self, doc: Document) {
        self.docs.push(doc);
        self.active = self.docs.len() - 1;
        self.canvas = CanvasReadout::default();
    }

    fn open(&mut self, paths: Vec<PathBuf>) {
        let mut errors = Vec::new();
        for path in paths {
            let already_open = self
                .docs
                .iter()
                .filter(|d| d.path.as_ref() == Some(&path))
                .collect::<Vec<_>>();
            let complete_channels = already_open
                .first()
                .and_then(|doc| doc.source_channels)
                .is_some_and(|count| {
                    (0..count).all(|channel| {
                        already_open
                            .iter()
                            .any(|d| d.source_channel == Some(channel))
                    })
                });
            if already_open.iter().any(|d| d.source_channel.is_none()) || complete_channels {
                self.active = self
                    .docs
                    .iter()
                    .position(|d| d.path.as_ref() == Some(&path))
                    .unwrap();
                continue;
            }
            match image_file::open_detailed(&path) {
                Ok(images) => {
                    let name = file_label(&path);
                    let count = images.len();
                    let channels = count > 1;
                    self.status = if channels {
                        format!("已按 {count} 个通道分别打开 {name}。")
                    } else if images[0].format == "FITS" {
                        format!(
                            "已打开 {name}；FITS 原始头和世界坐标未保留，部分位深转换为 32 位浮点。"
                        )
                    } else if images[0].format == "DICOM" {
                        format!("已打开 {name}；DICOM 原始头及部分元数据未保留。")
                    } else if images[0].format == "GIF" {
                        let image = &images[0];
                        if matches!(image.stack.frame(0).pixels(), Pixels::Rgba(_)) {
                            format!(
                                "已打开 {name}；透明索引图已转换为 RGBA，动画时间和循环信息未保留。"
                            )
                        } else {
                            format!("已打开 {name}；GIF 动画时间和循环信息未保留。")
                        }
                    } else {
                        format!("已打开 {name}")
                    };
                    for (i, image) in images.into_iter().enumerate() {
                        if channels
                            && self.docs.iter().any(|d| {
                                d.path.as_ref() == Some(&path) && d.source_channel == Some(i)
                            })
                        {
                            continue;
                        }
                        let title = if channels {
                            let labels: &[&str] = if count == 2 {
                                &["灰度", "透明度"]
                            } else {
                                &["红", "绿", "蓝", "透明度"]
                            };
                            format!("{name} · {}通道", labels[i])
                        } else {
                            name.clone()
                        };
                        let mut document =
                            Document::new(title, Some(path.clone()), image.stack, false);
                        document.state.lut = image.lut;
                        document.source_metadata_unpreserved |= image.metadata_unpreserved;
                        if let Some(display) = image.display {
                            document.display = display;
                            document.preserve_display_on_page = true;
                        }
                        if let Some(composite) = image.composite {
                            document.composite_channels = composite.channels;
                            document.set_composite(composite.enabled);
                        }
                        document.state.overlay = image.overlay;
                        if let Some(warning) = image.roi_warning {
                            self.status = warning;
                        }
                        if let Some(roi) = image.roi {
                            let axes = document.state.stack.axes();
                            let (width, height) = document.frame().dimensions();
                            if let Some(page) = roi
                                .target_page(axes, document.state.page)
                                .filter(|_| roi.fits(width, height))
                            {
                                document.change_page(page);
                                document.set_roi(Some(roi.selection.clone()));
                                document.embedded_roi = Some(roi);
                            } else {
                                self.status = "TIFF 内嵌选区超出图像或轴范围，未自动应用。".into();
                            }
                        }
                        document.source_channel = channels.then_some(i);
                        document.source_channels = channels.then_some(count);
                        self.add(document);
                    }
                }
                Err(error) => errors.push(format!("{}\n{error}", path.display())),
            }
        }
        if !errors.is_empty() {
            self.error = Some(errors.join("\n\n"));
        }
    }

    fn save_tiff(&mut self) {
        let Some(doc) = self.doc() else {
            return;
        };
        let suggested =
            if doc.source_metadata_unpreserved || doc.frequency.is_some() || doc.composite {
                format!("{}-编辑", stem(&doc.title))
            } else {
                stem(&doc.title).to_owned()
            };
        let Some(path) = rfd::FileDialog::new()
            .set_title("保存 TIFF 图像栈")
            .add_filter("TIFF 图像", &["tif", "tiff"])
            .set_file_name(format!("{suggested}.tif"))
            .save_file()
        else {
            return;
        };
        if doc.source_metadata_unpreserved || doc.frequency.is_some() || doc.composite {
            self.prompt = Some(Prompt::SaveMetadata(path));
            return;
        }
        self.save_tiff_to(path);
    }

    pub fn save_tiff_to(&mut self, path: PathBuf) {
        let Some(doc) = self.doc() else { return };
        let composite =
            (!doc.composite_channels.is_empty()).then(|| image_file::CompositeDisplay {
                enabled: doc.composite,
                channels: doc.composite_channels.clone(),
            });
        let roi = doc.state.roi.as_ref().map(|selection| {
            doc.embedded_roi
                .as_ref()
                .filter(|entry| &entry.selection == selection)
                .cloned()
                .unwrap_or_else(|| roi_manager::Entry {
                    name: "选区".into(),
                    selection: selection.clone(),
                    slice: None,
                    czt: None,
                    offset: [0, 0],
                    style: Default::default(),
                })
        });
        match image_file::save_tiff_with_annotations(
            &path,
            &doc.state.stack,
            doc.state.lut,
            composite.as_ref(),
            roi.as_ref(),
            &doc.state.overlay,
        ) {
            Ok(()) => {
                let doc = self.doc_mut().unwrap();
                doc.title = file_label(&path);
                doc.path = Some(path);
                doc.source_channel = None;
                doc.source_channels = None;
                doc.source_metadata_unpreserved = false;
                doc.saved();
                self.status = "已保存 TIFF 图像栈。".to_owned();
            }
            Err(e) => self.error = Some(format!("无法保存 TIFF。\n{e}")),
        }
    }

    fn export_png(&mut self) {
        let Some(doc) = self.doc() else {
            return;
        };
        if matches!(doc.frame().pixels(), Pixels::Gray32(_)) {
            self.error = Some("PNG 无法保留 32 位浮点像素值。请另存为 TIFF。".into());
            return;
        }
        let name = format!("{}-切片-{}.png", stem(&doc.title), doc.state.page + 1);
        let Some(path) = rfd::FileDialog::new()
            .set_title("导出当前切片")
            .add_filter("PNG 图像", &["png"])
            .set_file_name(name)
            .save_file()
        else {
            return;
        };
        if doc.state.lut != imagej_rust::lut::Lut::Gray && !doc.frame().pixels().is_color() {
            self.prompt = Some(Prompt::ExportPngWithoutLut(path));
            return;
        }
        self.export_png_to(path);
    }

    pub fn export_png_to(&mut self, path: PathBuf) {
        let Some(doc) = self.doc() else { return };
        match image_file::export_png(&path, doc.frame()) {
            Ok(()) => self.status = "已将当前切片导出为 PNG。".into(),
            Err(e) => self.error = Some(format!("无法导出 PNG。\n{e}")),
        }
    }

    fn export_fits(&mut self) {
        let Some(doc) = self.doc() else { return };
        if doc.frame().pixels().is_color() {
            self.error = Some("FITS 导出仅支持灰度图像，请先拆分颜色通道。".into());
            return;
        }
        let name = format!("{}-导出.fits", stem(&doc.title));
        let Some(path) = rfd::FileDialog::new()
            .set_title("导出 FITS 灰度图像栈")
            .add_filter("FITS 图像", &["fits", "fit", "fts"])
            .set_file_name(name)
            .save_file()
        else {
            return;
        };
        self.prompt = Some(Prompt::ExportFitsMetadata(path));
    }

    pub fn export_fits_to(&mut self, path: PathBuf) {
        let Some(doc) = self.doc() else { return };
        match image_file::export_fits(&path, &doc.state.stack) {
            Ok(()) => self.status = "已导出 FITS 灰度图像栈。".into(),
            Err(error) => self.error = Some(format!("无法导出 FITS。\n{error}")),
        }
    }

    fn close(&mut self, index: usize) {
        self.docs.remove(index);
        if self.active > index {
            self.active -= 1;
        } else {
            self.active = self.active.min(self.docs.len().saturating_sub(1));
        }
        self.canvas = CanvasReadout::default();
    }

    fn append_measurement(&mut self) {
        let Some(doc) = self.doc() else {
            return;
        };
        let state = &doc.state;
        let scale = &state.stack.scale;
        let threshold = if self.limit_measurement_to_threshold
            && !matches!(state.roi, Some(Selection::Line { .. }))
        {
            let Some(threshold) = doc.threshold else {
                self.status = "请先设置阈值，或关闭阈值限定测量。".into();
                return;
            };
            Some(threshold)
        } else {
            None
        };
        let new_row = match &state.roi {
            Some(Selection::Line { from, to }) => {
                Some(Row::line(&doc.title, state.page, scale, *from, *to))
            }
            region => analysis::measure_with_active_threshold(
                doc.frame(),
                region.as_ref(),
                threshold,
                doc.threshold,
            )
            .map(|stats| {
                let kind = match region {
                    Some(Selection::Rectangle(_)) => "Rectangle",
                    Some(Selection::Ellipse(_)) => "Ellipse",
                    Some(Selection::Polygon { .. }) => "Polygon",
                    _ => "Image",
                };
                let bounds = region
                    .as_ref()
                    .and_then(Selection::bounds)
                    .cloned()
                    .unwrap_or_else(|| imagej_rust::model::Bounds::full(doc.frame()));
                Row::region(&doc.title, state.page, kind, scale, stats, threshold)
                    .with_bounds(&bounds, scale)
                    .with_region_geometry(doc.frame(), region.as_ref(), scale, threshold)
            }),
        };
        if let Some(row) = new_row {
            self.results.push(row);
            self.results_open = true;
            self.status = "已将测量加入结果表。".into();
        } else {
            self.status = "当前范围没有可统计的有限像素值。".into();
        }
    }

    fn measure_stack(&mut self) {
        let Some(doc) = self.doc() else { return };
        let state = &doc.state;
        if matches!(state.roi, Some(Selection::Line { .. })) {
            self.status = "图像栈批量测量需要面选区或整张图像。".into();
            return;
        }
        let threshold = if self.limit_measurement_to_threshold {
            let Some(threshold) = doc.threshold else {
                self.status = "请先设置阈值，或关闭阈值限定测量。".into();
                return;
            };
            Some(threshold)
        } else {
            None
        };
        let kind = match state.roi {
            Some(Selection::Rectangle(_)) => "Rectangle",
            Some(Selection::Ellipse(_)) => "Ellipse",
            Some(Selection::Polygon { .. }) => "Polygon",
            _ => "Image",
        };
        let total = state.stack.frames().len();
        let rows: Vec<_> = state
            .stack
            .frames()
            .iter()
            .enumerate()
            .filter_map(|(page, frame)| {
                analysis::measure_with_active_threshold(
                    frame,
                    state.roi.as_ref(),
                    threshold,
                    doc.threshold,
                )
                .map(|stats| {
                    let bounds = state
                        .roi
                        .as_ref()
                        .and_then(Selection::bounds)
                        .cloned()
                        .unwrap_or_else(|| imagej_rust::model::Bounds::full(frame));
                    Row::region(&doc.title, page, kind, &state.stack.scale, stats, threshold)
                        .with_bounds(&bounds, &state.stack.scale)
                        .with_region_geometry(
                            frame,
                            state.roi.as_ref(),
                            &state.stack.scale,
                            threshold,
                        )
                })
            })
            .collect();
        let count = rows.len();
        self.results.extend(rows);
        self.results_open = true;
        self.status = format!("已测量 {count}/{total} 张切片；无有效像素的切片未添加。");
    }

    fn auto_threshold(&mut self, mean: bool) {
        let dark_foreground = self.auto_dark_foreground;
        let Some(doc) = self.doc_mut() else {
            return;
        };
        let dark =
            dark_foreground != (!doc.frame().pixels().is_color() && doc.state.lut.is_inverted());
        let domain = doc.domain;
        let threshold = doc.summary().and_then(|(_, hist)| {
            let boundary = if mean {
                hist.mean_boundary()
            } else {
                hist.otsu_boundary()
            }?;
            hist.threshold_for_split(boundary, domain, dark)
        });
        if let Some(threshold) = threshold {
            doc.threshold = Some(threshold);
            doc.invalidate_display();
            self.inspector = Inspector::Adjust;
            self.status = if mean {
                "正在显示均值法阈值叠加。"
            } else {
                "正在显示 Otsu 阈值叠加。"
            }
            .into();
        } else {
            self.status = "没有可用于所选前景类别的阈值范围。".into();
        }
    }

    fn other_threshold(&mut self, method: imagej_rust::auto_threshold::Method) {
        let dark_foreground = self.auto_dark_foreground;
        let Some(doc) = self.doc_mut() else {
            return;
        };
        let dark =
            dark_foreground != (!doc.frame().pixels().is_color() && doc.state.lut.is_inverted());
        let domain = doc.domain;
        let threshold = doc.summary().and_then(|(_, hist)| {
            hist.threshold_for_split(hist.automatic_boundary(method)?, domain, dark)
        });
        if let Some(threshold) = threshold {
            doc.threshold = Some(threshold);
            doc.invalidate_display();
            self.inspector = Inspector::Adjust;
            self.status = format!("正在显示 {} 阈值叠加。", method.label());
        } else {
            self.status = "没有可用于所选前景类别的阈值范围。".into();
        }
    }

    fn make_mask(&mut self) {
        let Some(doc) = self.doc() else {
            return;
        };
        let Some(threshold) = doc.threshold else {
            return;
        };
        let mask = analysis::mask(doc.frame(), threshold);
        let title = format!("{} · 掩膜 {}", stem(&doc.title), doc.state.page + 1);
        let stack = Stack::single(mask, doc.state.stack.scale.clone());
        self.add(Document::new(title, None, stack, true));
        self.status = "已创建 8 位二值掩膜。".into();
    }

    fn analyze_particles(&mut self) {
        let Some(doc) = self.doc() else {
            return;
        };
        let Some(threshold) = doc.threshold else {
            self.status = "请先在「调整」中设置阈值，再分析颗粒。".into();
            return;
        };
        let state = &doc.state;
        let area_per_pixel = if self.particle_area_calibrated {
            state.stack.scale.pixel_width * state.stack.scale.pixel_height
        } else {
            1.0
        };
        let mut found = match analysis::particles_in_area_range_with_connectivity(
            doc.frame(),
            state.roi.as_ref(),
            threshold,
            self.minimum_particle,
            self.maximum_particle_enabled
                .then_some(self.maximum_particle),
            area_per_pixel,
            self.exclude_edge,
            self.particle_output != ParticleOutput::None,
            self.particle_include_holes,
            self.particle_four_connected,
        ) {
            Ok(found) => found,
            Err(error) => {
                self.error = Some(error.to_owned());
                return;
            }
        };
        if let Err(error) = analysis::filter_particle_circularity(
            &mut found,
            self.minimum_circularity,
            self.maximum_circularity,
        ) {
            self.error = Some(error.to_owned());
            return;
        }
        let count = found.len();
        let roi_slice = (state.stack.frames().len() > 1).then_some(state.page + 1);
        let selections: Vec<_> = if self.particle_add_rois {
            found
                .iter()
                .map(|particle| {
                    Selection::polygon(particle.outline.clone())
                        .expect("traced particle has an area")
                })
                .collect()
        } else {
            Vec::new()
        };
        let output = if self.particle_output == ParticleOutput::None {
            None
        } else {
            let (width, height) = doc.frame().dimensions();
            let frame = analysis::particle_mask(
                width,
                height,
                &found,
                self.particle_output == ParticleOutput::NumberedMask,
            );
            Some((
                format!("{} · {}", stem(&doc.title), self.particle_output.label()),
                Stack::single(frame, state.stack.scale.clone()),
            ))
        };
        let rows: Vec<_> = found
            .into_iter()
            .map(|p| {
                Row::particle(
                    &doc.title,
                    state.page,
                    &state.stack.scale,
                    p,
                    threshold,
                    self.maximum_circularity,
                )
            })
            .collect();
        let summary = if self.summarize_particles {
            let (width, height) = doc.frame().dimensions();
            let roi = state.roi.as_ref().filter(|r| r.bounds().is_some());
            let region_pixels = if let Some(roi) = roi {
                let bounds = roi.bounds().unwrap();
                (bounds.y.start.min(height)..bounds.y.end.min(height))
                    .map(|y| {
                        (bounds.x.start.min(width)..bounds.x.end.min(width))
                            .filter(|&x| roi.contains(x, y))
                            .count()
                    })
                    .sum()
            } else {
                width * height
            };
            Some(results::ParticleSummary::new(
                &doc.title,
                state.page,
                &state.stack.scale,
                region_pixels,
                &rows,
            ))
        } else {
            None
        };
        self.results.extend(rows);
        self.results_open = true;
        self.add_particle_rois(
            selections
                .into_iter()
                .map(|selection| (selection, roi_slice))
                .collect(),
        );
        if let Some(summary) = summary {
            self.particle_summaries.push(summary);
            self.particle_summary_open = true;
        }
        if let Some((title, stack)) = output {
            self.add(Document::new(title, None, stack, true));
        }
        self.status = format!("在当前切片中找到 {count} 个颗粒。");
    }

    fn add_particle_rois(&mut self, selections: Vec<(Selection, Option<usize>)>) {
        if !selections.is_empty() {
            let mut names: std::collections::HashSet<_> = self
                .roi_entries
                .iter()
                .map(|entry| entry.name.clone())
                .collect();
            let mut number = 1usize;
            for (selection, slice) in selections {
                let name = loop {
                    let candidate = format!("选区 {number}");
                    number += 1;
                    if names.insert(candidate.clone()) {
                        break candidate;
                    }
                };
                self.roi_entries.push(roi_manager::Entry {
                    name,
                    selection,
                    slice,
                    czt: None,
                    offset: [0, 0],
                    style: Default::default(),
                });
            }
            self.roi_open = true;
            self.roi_dirty = true;
        }
    }

    fn analyze_particle_stack(&mut self, ctx: &Context) {
        if self.processing.is_some() {
            return;
        }
        let Some(doc) = self.doc() else { return };
        let Some(threshold) = doc.threshold else {
            self.status = "请先设置阈值，再分析图像栈。".into();
            return;
        };
        let options = background::ParticleStackOptions {
            title: doc.title.clone(),
            threshold,
            minimum_area: self.minimum_particle,
            maximum_area: self
                .maximum_particle_enabled
                .then_some(self.maximum_particle),
            calibrated_area: self.particle_area_calibrated,
            minimum_circularity: self.minimum_circularity,
            maximum_circularity: self.maximum_circularity,
            exclude_edge: self.exclude_edge,
            include_holes: self.particle_include_holes,
            four_connected: self.particle_four_connected,
            add_rois: self.particle_add_rois,
            summarize: self.summarize_particles,
            output: self.particle_output,
        };
        self.start_filter(background::Operation::AnalyzeParticleStack(options), ctx);
    }

    fn stack_profile(&mut self, ctx: &Context) {
        if self.processing.is_some() {
            return;
        }
        let Some(doc) = self.doc() else { return };
        if doc.state.stack.frames().len() < 2 {
            return;
        }
        let threshold = if self.limit_measurement_to_threshold
            && !matches!(doc.state.roi, Some(Selection::Line { .. }))
        {
            let Some(threshold) = doc.threshold else {
                self.status = "请先设置阈值，或关闭阈值限定测量。".into();
                return;
            };
            Some(threshold)
        } else {
            None
        };
        let operation = background::Operation::ZProfile {
            title: doc.title.clone(),
            threshold,
            interpolate: self.profile_interpolate,
            profile_revision: self.profile_revision,
        };
        self.start_filter(operation, ctx);
    }

    fn export_results(&mut self) {
        if self.results.is_empty() {
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .set_title("导出测量结果")
            .add_filter("CSV 表格", &["csv"])
            .set_file_name("测量结果.csv")
            .save_file()
        else {
            return;
        };
        match results::save(&path, &self.results) {
            Ok(()) => self.status = format!("已将 {} 行测量结果导出为 CSV。", self.results.len()),
            Err(e) => self.error = Some(format!("无法导出测量结果。\n{e}")),
        }
    }

    fn export_particle_summary(&mut self) {
        if self.particle_summaries.is_empty() {
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .set_title("导出颗粒汇总")
            .add_filter("CSV 表格", &["csv"])
            .set_file_name("颗粒汇总.csv")
            .save_file()
        else {
            return;
        };
        match results::save_summaries(&path, &self.particle_summaries) {
            Ok(()) => {
                self.status = format!("已导出 {} 行颗粒汇总。", self.particle_summaries.len())
            }
            Err(error) => self.error = Some(format!("无法导出颗粒汇总。\n{error}")),
        }
    }

    pub fn act(&mut self, action: Action, ctx: &Context) {
        if self.doc().is_some_and(|doc| !doc.state.overlay.is_empty())
            && matches!(
                action,
                Action::Crop
                    | Action::RotateArbitrary
                    | Action::Resize
                    | Action::Bin
                    | Action::DuplicateSlice
                    | Action::InsertBlankSlice(_)
                    | Action::RemoveSlice
                    | Action::ReverseSlices
            )
        {
            self.error = Some(
                "当前图像带叠加选区，此操作暂不能同步变换叠加层；请先保存原图并移除叠加层。".into(),
            );
            return;
        }
        match action {
            Action::NewImage => self.prompt = Some(Prompt::NewImage(Default::default())),
            Action::Gaussian if self.processing.is_none() => {
                self.prompt = Some(Prompt::Gaussian {
                    sigma: 2.0,
                    all_slices: false,
                })
            }
            Action::SubtractBackground => {
                if self.processing.is_none() {
                    self.prompt = Some(Prompt::SubtractBackground {
                        options: Default::default(),
                        all_slices: false,
                    });
                }
            }
            Action::FourierForward => self.start_filter(background::Operation::FourierForward, ctx),
            Action::Bandpass => {
                if self.processing.is_none() && self.doc().is_some_and(|d| d.frequency.is_none()) {
                    self.prompt = Some(Prompt::Bandpass {
                        options: Default::default(),
                        all_slices: false,
                        show_filter: false,
                    });
                }
            }
            Action::Convolve => {
                if self.processing.is_none() && self.doc().is_some() {
                    self.prompt = Some(Prompt::Convolve {
                        text: "-1 -1 -1 -1 -1\n-1 -1 -1 -1 -1\n-1 -1 24 -1 -1\n-1 -1 -1 -1 -1\n-1 -1 -1 -1 -1".into(),
                        normalize: true, all_slices: false,
                    });
                }
            }
            Action::FindEdges | Action::Sharpen => {
                let sharpen = matches!(action, Action::Sharpen);
                if self.processing.is_none() {
                    if self.doc().is_some_and(|d| d.state.stack.frames().len() > 1) {
                        self.prompt = Some(Prompt::FindEdges {
                            all_slices: false,
                            sharpen,
                        });
                    } else {
                        let operation = if sharpen {
                            background::Operation::Sharpen(false)
                        } else {
                            background::Operation::FindEdges(false)
                        };
                        self.start_filter(operation, ctx);
                    }
                }
            }
            Action::RotateArbitrary => {
                if self.processing.is_none() && self.doc().is_some() {
                    self.prompt = Some(Prompt::RotateArbitrary {
                        options: imagej_rust::rotate::Options {
                            degrees: 15.0,
                            interpolation: imagej_rust::resize::Interpolation::Bilinear,
                        },
                        all_slices: false,
                        enlarge: false,
                        use_background: false,
                        background: [255; 3],
                    });
                }
            }
            Action::DistanceMap | Action::UltimatePoints | Action::Voronoi => {
                if self.processing.is_none() && self.doc().is_some() {
                    self.prompt = Some(Prompt::DistanceMap {
                        depth: imagej_rust::distance::Depth::Float,
                        background: 0,
                        edge_background: false,
                        all_slices: false,
                        mode: match action {
                            Action::UltimatePoints => imagej_rust::distance::Mode::Ultimate,
                            Action::Voronoi => imagej_rust::distance::Mode::Voronoi,
                            _ => imagej_rust::distance::Mode::Map,
                        },
                    });
                }
            }
            Action::Watershed => {
                if self.processing.is_none() && self.doc().is_some() {
                    self.prompt = Some(Prompt::Watershed {
                        background: 0,
                        all_slices: false,
                    });
                }
            }
            Action::Outline => {
                if self.processing.is_none() && self.doc().is_some() {
                    self.prompt = Some(Prompt::Outline {
                        background: 0,
                        all_slices: false,
                    });
                }
            }
            Action::FourierInverse | Action::FourierPower | Action::FourierComplex => {
                if let Some(transform) = self
                    .doc()
                    .and_then(|doc| doc.frequency.as_ref())
                    .map(|data| data.transform.clone())
                {
                    let operation = match action {
                        Action::FourierInverse => background::Operation::FourierInverse(transform),
                        Action::FourierPower => background::Operation::FourierPower(transform),
                        Action::FourierComplex => background::Operation::FourierComplex(transform),
                        _ => unreachable!(),
                    };
                    self.start_filter(operation, ctx);
                }
            }
            Action::RankFilter(method) => {
                if self.processing.is_none() {
                    self.prompt = Some(Prompt::RankFilter {
                        method,
                        radius: 2.0,
                        threshold: 50.0,
                        all_slices: false,
                    });
                }
            }
            Action::Gaussian => {}
            Action::Resize => {
                if self.processing.is_none() {
                    if let Some(doc) = self.doc() {
                        let bounds = doc
                            .state
                            .roi
                            .as_ref()
                            .and_then(Selection::bounds)
                            .cloned()
                            .unwrap_or_else(|| imagej_rust::model::Bounds::full(doc.frame()));
                        self.prompt = Some(Prompt::Resize(imagej_rust::resize::Options {
                            width: bounds.width(),
                            height: bounds.height(),
                            interpolation: imagej_rust::resize::Interpolation::Bilinear,
                            average: true,
                        }));
                    }
                }
            }
            Action::Bin => {
                if self.processing.is_none() {
                    if let Some(doc) = self.doc() {
                        let (w, h) = doc.frame().dimensions();
                        let d = doc.state.stack.frames().len();
                        self.prompt = Some(Prompt::Bin {
                            options: imagej_rust::binning::Options {
                                x: 2.min(w),
                                y: 2.min(h),
                                z: 1,
                                method: imagej_rust::binning::Method::Average,
                            },
                            max: [w, h, d],
                        });
                    }
                }
            }
            Action::ImportLut => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("导入颜色查找表")
                    .add_filter("ImageJ LUT", &["lut", "txt"])
                    .pick_file()
                {
                    match imagej_rust::lut_file::load(&path) {
                        Ok(lut) => {
                            if let Some(doc) = self.doc_mut() {
                                doc.set_lut(lut);
                                self.status = "已导入颜色查找表。".into();
                            }
                        }
                        Err(error) => self.error = Some(format!("无法导入颜色查找表。\n{error}")),
                    }
                }
            }
            Action::ExportLut => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("导出颜色查找表")
                    .add_filter("ImageJ LUT", &["lut"])
                    .set_file_name("颜色表.lut")
                    .save_file()
                {
                    if let Some(doc) = self.doc() {
                        match imagej_rust::lut_file::save(&path, &doc.state.lut) {
                            Ok(()) => self.status = "已导出颜色查找表。".into(),
                            Err(error) => {
                                self.error = Some(format!("无法导出颜色查找表。\n{error}"))
                            }
                        }
                    }
                }
            }
            Action::InvertLut => {
                if let Some(doc) = self.doc_mut() {
                    doc.set_lut(doc.state.lut.inverted());
                    self.status = "已反转颜色查找表。".into();
                }
            }
            Action::Open => {
                if let Some(paths) = rfd::FileDialog::new()
                    .set_title("打开图像")
                    .add_filter(
                        "支持的图像文件",
                        &[
                            "tif", "tiff", "png", "jpg", "jpeg", "gif", "bmp", "pbm", "pgm", "ppm",
                            "pnm", "fits", "fit", "fts", "gz", "dcm", "dicom",
                        ],
                    )
                    .pick_files()
                {
                    self.open(paths);
                }
            }
            Action::Demo => {
                self.add(Document::new(
                    "示例 · 荧光图像栈".into(),
                    None,
                    demo(),
                    false,
                ));
                self.status = "已打开 16 位合成荧光图像栈。".into();
            }
            Action::Save => self.save_tiff(),
            Action::ExportPng => self.export_png(),
            Action::ExportFits => self.export_fits(),
            Action::Close(index) => {
                if self.docs[index].is_dirty()
                    || self
                        .processing
                        .as_ref()
                        .is_some_and(|job| job.document_id == self.docs[index].id)
                {
                    self.prompt = Some(Prompt::Close(index));
                } else {
                    self.close(index);
                }
            }
            Action::Activate(index) => {
                self.active = index;
                self.canvas = CanvasReadout::default();
            }
            Action::Undo => {
                if let Some(doc) = self.doc_mut().filter(|doc| doc.can_undo()) {
                    doc.undo();
                    self.status = "已撤销上一步图像编辑。".into();
                }
            }
            Action::Redo => {
                if let Some(doc) = self.doc_mut().filter(|doc| doc.can_redo()) {
                    doc.redo();
                    self.status = "已重做图像编辑。".into();
                }
            }
            Action::ClearSelection => {
                if let Some(doc) = self.doc_mut() {
                    if !doc.cancel_polygon() {
                        doc.set_roi(None);
                    }
                }
            }
            Action::SplitChannels => {
                if let Some(doc) = self.doc() {
                    match doc.state.stack.split_channels() {
                        Ok(channels) => {
                            let title = stem(&doc.title).to_owned();
                            let page = doc.state.page;
                            for (stack, label) in
                                channels.into_iter().zip(["红", "绿", "蓝", "透明度"])
                            {
                                let mut channel = Document::new(
                                    format!("{title} · {label}通道"),
                                    None,
                                    stack,
                                    true,
                                );
                                channel.change_page(page);
                                self.add(channel);
                            }
                            self.status = "已拆分颜色通道，原图保持打开。".into();
                        }
                        Err(error) => self.error = Some(error.to_owned()),
                    }
                }
            }
            Action::MergeChannels => {
                self.prompt = Some(Prompt::MergeChannels([None; 4]));
            }
            Action::ExportRgb16 => {
                self.prompt = Some(Prompt::ExportRgb16([None; 4]));
            }
            Action::ExportRgb16Png => {
                self.prompt = Some(Prompt::ExportRgb16Png([None; 4]));
            }
            Action::Calculator => {
                self.prompt = Some(Prompt::Calculator {
                    first: self.active,
                    second: self.active,
                    operation: imagej_rust::calculator::Operation::Add,
                });
            }
            Action::Crop => {
                if let Some(doc) = self.doc_mut()
                    && let Some(Selection::Rectangle(b)) = doc.state.roi.clone()
                {
                    doc.edit(|state| {
                        state.stack.map(|frame| frame.crop(b.clone()));
                        state.roi = None;
                    });
                    doc.fit();
                }
            }
            Action::Duplicate => {
                if let Some(doc) = self.doc() {
                    let axes = doc.state.stack.axes();
                    if axes.is_hyperstack() {
                        let can_crop = matches!(doc.state.roi, Some(Selection::Rectangle(_)));
                        let limits = [axes.channels, axes.slices, axes.frames];
                        self.prompt = Some(Prompt::DuplicateHyper {
                            ranges: limits.map(|limit| [1, limit]),
                            limits,
                            crop: can_crop,
                            can_crop,
                        });
                        return;
                    }
                    if !doc.state.overlay.is_empty() {
                        self.error = Some("当前图像带叠加选区，普通图像栈复制暂不能同步变换叠加层；请先保存原图并移除叠加层。".into());
                        return;
                    }
                    let page = doc.state.page + 1;
                    let can_crop = matches!(doc.state.roi, Some(Selection::Rectangle(_)));
                    self.prompt = Some(Prompt::Duplicate {
                        start: page,
                        end: page,
                        slices: doc.state.stack.frames().len(),
                        crop: can_crop,
                        can_crop,
                    });
                }
            }
            Action::DuplicateSlice => {
                if self
                    .doc()
                    .is_some_and(|doc| doc.state.stack.axes().is_hyperstack())
                {
                    self.error = Some("超栈暂不支持按单页增删切片。".into());
                    return;
                }
                if let Some(doc) = self.doc_mut() {
                    doc.edit(|state| {
                        state
                            .stack
                            .duplicate_slice_after(state.page)
                            .expect("current slice exists");
                        state.page += 1;
                    });
                    self.status = "已复制当前切片到下一位置。".into();
                }
            }
            Action::InsertBlankSlice(before) => {
                if self
                    .doc()
                    .is_some_and(|doc| doc.state.stack.axes().is_hyperstack())
                {
                    self.error = Some("超栈暂不支持按单页增删切片。".into());
                    return;
                }
                if let Some(doc) = self.doc_mut() {
                    doc.edit(|state| {
                        state
                            .stack
                            .insert_blank_slice(state.page, before)
                            .expect("current slice exists");
                        if !before {
                            state.page += 1;
                        }
                    });
                    self.status = "已插入空白切片，可用撤销恢复。".into();
                }
            }
            Action::RemoveSlice => {
                if self
                    .doc()
                    .is_some_and(|doc| doc.state.stack.axes().is_hyperstack())
                {
                    self.error = Some("超栈暂不支持按单页增删切片。".into());
                    return;
                }
                if let Some(doc) = self.doc_mut().filter(|d| d.state.stack.frames().len() > 1) {
                    doc.edit(|state| {
                        state
                            .stack
                            .remove_slice(state.page)
                            .expect("current slice exists and stack has multiple slices");
                        state.page = state.page.min(state.stack.frames().len() - 1);
                    });
                    self.status = "已移除当前切片，可用撤销恢复。".into();
                }
            }
            Action::ReverseSlices => {
                if self
                    .doc()
                    .is_some_and(|doc| doc.state.stack.axes().is_hyperstack())
                {
                    self.error = Some("超栈暂不支持反转全部图像页。".into());
                    return;
                }
                if let Some(doc) = self.doc_mut() {
                    doc.edit(|state| {
                        state.page = state.stack.frames().len() - 1 - state.page;
                        state.stack.reverse_slices().expect("ordinary stack");
                    });
                    self.status = "已反转图像栈的切片顺序。".into();
                }
            }
            Action::SplitStack => {
                if let Some(doc) = self.doc() {
                    let slices = doc.state.stack.frames().len();
                    if slices > 1 {
                        self.prompt = Some(Prompt::SplitStack {
                            start: 1,
                            end: slices,
                            slices,
                        });
                    }
                }
            }
            Action::ImagesToStack => {
                if self.docs.len() >= 2 {
                    self.prompt = Some(Prompt::ImagesToStack {
                        selected: vec![true; self.docs.len()],
                        concatenate: false,
                    });
                }
            }
            Action::ConcatenateStacks => {
                if self.docs.len() >= 2 {
                    self.prompt = Some(Prompt::ImagesToStack {
                        selected: vec![true; self.docs.len()],
                        concatenate: true,
                    });
                }
            }
            Action::Convert(depth) => {
                if let Some(doc) = self.doc_mut() {
                    let display = doc.display;
                    if doc.frame().pixels().is_color() {
                        self.error = Some("请先将彩色图像转换为灰度图。".into());
                    } else {
                        doc.edit(|state| {
                            state.stack.map(|frame| {
                                imagej_rust::convert::frame(frame, depth, display)
                                    .expect("灰度图像尺寸保持不变")
                            })
                        });
                        self.status = format!("已转换图像栈：{}。", depth.label());
                    }
                }
            }
            Action::FlipX | Action::FlipY | Action::Rotate | Action::Gray => {
                let transform = match action {
                    Action::FlipX => Some(roi_manager::SpatialTransform::FlipX),
                    Action::FlipY => Some(roi_manager::SpatialTransform::FlipY),
                    Action::Rotate => Some(roi_manager::SpatialTransform::RotateCw),
                    _ => None,
                };
                let transformed = if let (Some(doc), Some(transform)) = (self.doc(), transform) {
                    let (width, height) = doc.frame().dimensions();
                    let result = doc
                        .state
                        .overlay
                        .iter()
                        .map(|entry| roi_manager::transform_entry(entry, width, height, transform))
                        .collect::<Result<Vec<_>, &'static str>>();
                    match result {
                        Ok(value) => Some(value),
                        Err(error) => {
                            self.error = Some(error.into());
                            return;
                        }
                    }
                } else {
                    None
                };
                if let Some(doc) = self.doc_mut() {
                    doc.edit(|state| {
                        match action {
                            Action::FlipX => state.stack.map(Frame::flip_x),
                            Action::FlipY => state.stack.map(Frame::flip_y),
                            Action::Rotate => {
                                state.stack.map(Frame::rotate_cw);
                                let scale = &mut state.stack.scale;
                                std::mem::swap(&mut scale.pixel_width, &mut scale.pixel_height);
                            }
                            Action::Gray => state.stack.map(Frame::grayscale),
                            _ => unreachable!(),
                        }
                        if let Some(overlay) = transformed {
                            state.overlay = overlay;
                        }
                        state.roi = None;
                    });
                    doc.fit();
                }
            }
            Action::Filter(filter) => {
                if let Some(doc) = self.doc_mut() {
                    doc.edit(|state| {
                        let frame = analysis::filter(
                            state.stack.frame(state.page),
                            filter,
                            state.roi.as_ref(),
                        );
                        state.stack.replace_page(state.page, frame);
                    });
                }
            }
            Action::Binary(BinaryOperation::Skeletonize) => {
                self.start_filter(background::Operation::Skeletonize, ctx);
            }
            Action::Binary(operation) => {
                if let Some(doc) = self.doc_mut() {
                    match analysis::binary_operation(doc.frame(), operation) {
                        Ok(output) => {
                            doc.edit(|state| state.stack.replace_page(state.page, output));
                            self.status = "已处理当前二值切片。".into();
                        }
                        Err(error) => self.error = Some(error.to_owned()),
                    }
                }
            }
            Action::Equalize(classic) => {
                if let Some(doc) = self.doc_mut() {
                    match imagej_rust::contrast::equalize(doc.frame(), classic) {
                        Ok(output) => {
                            doc.edit(|state| state.stack.replace_page(state.page, output));
                            self.status = "已均衡当前切片的直方图。".into();
                        }
                        Err(error) => self.error = Some(error.to_owned()),
                    }
                }
            }
            Action::PixelMath(operation) => {
                if matches!(
                    operation,
                    pixel_math::Operation::Square
                        | pixel_math::Operation::SquareRoot
                        | pixel_math::Operation::Absolute
                        | pixel_math::Operation::Log
                        | pixel_math::Operation::Exp
                ) && self
                    .doc()
                    .is_some_and(|doc| doc.state.stack.frames().len() == 1)
                {
                    self.apply_pixel_math(operation, 0.0);
                    return;
                }
                let value = match operation {
                    pixel_math::Operation::Multiply
                    | pixel_math::Operation::Divide
                    | pixel_math::Operation::Gamma => 1.0,
                    _ => 0.0,
                };
                self.prompt = Some(Prompt::PixelMath {
                    operation,
                    value,
                    all_slices: false,
                });
            }
            Action::Project(method) => {
                if let Some(doc) = self.doc() {
                    let axes = doc.state.stack.axes();
                    let project_time = axes.is_hyperstack() && axes.slices == 1 && axes.frames > 1;
                    let slices = if project_time {
                        axes.frames
                    } else {
                        axes.slices
                    };
                    self.prompt = Some(Prompt::Projection {
                        method,
                        start: 1,
                        end: slices,
                        slices,
                        all_times: true,
                        is_hyperstack: axes.is_hyperstack(),
                        project_time,
                    });
                }
            }
            Action::Fit => {
                if let Some(doc) = self.doc_mut() {
                    doc.fit();
                }
            }
            Action::Actual => {
                if let Some(doc) = self.doc_mut() {
                    doc.actual_pixels(ctx.pixels_per_point());
                }
            }
            Action::Tool(tool) => self.tool = tool,
            Action::Measure => self.append_measurement(),
            Action::MeasureStack => self.measure_stack(),
            Action::Profile => {
                if let Some(doc) = self.doc()
                    && let Some(Selection::Line { from, to }) = doc.state.roi
                {
                    let samples = if self.profile_interpolate {
                        analysis::line_profile_interpolated(
                            doc.frame(),
                            &doc.state.stack.scale,
                            from,
                            to,
                        )
                    } else {
                        analysis::line_profile(doc.frame(), &doc.state.stack.scale, from, to)
                    };
                    match samples {
                        Ok(samples) => {
                            self.profile = Some(Profile {
                                title: format!("{} · 切片 {}", doc.title, doc.state.page + 1),
                                unit: doc.state.stack.scale.unit.clone(),
                                description: if self.profile_interpolate {
                                    "直线双线性插值采样"
                                } else {
                                    "直线最近邻采样"
                                },
                                axis_label: "距离",
                                axis_column: "Distance",
                                samples,
                            });
                            self.profile_revision += 1;
                        }
                        Err(error) => self.error = Some(error.to_owned()),
                    }
                }
            }
            Action::RectangleProfile(direction) => {
                if let Some(doc) = self.doc()
                    && let Some(Selection::Rectangle(bounds)) = doc.state.roi.as_ref()
                {
                    match analysis::rectangle_profile(
                        doc.frame(),
                        &doc.state.stack.scale,
                        bounds,
                        direction,
                    ) {
                        Ok(samples) => {
                            self.profile = Some(Profile {
                                title: format!("{} · 切片 {}", doc.title, doc.state.page + 1),
                                unit: doc.state.stack.scale.unit.clone(),
                                description: match direction {
                                    analysis::ProfileDirection::Horizontal => "矩形列平均（水平）",
                                    analysis::ProfileDirection::Vertical => "矩形行平均（垂直）",
                                },
                                axis_label: "距离",
                                axis_column: "Distance",
                                samples,
                            });
                            self.profile_revision += 1;
                        }
                        Err(error) => self.error = Some(error.to_owned()),
                    }
                }
            }
            Action::StackProfile => self.stack_profile(ctx),
            Action::ExportProfile => self.export_profile(),
            Action::RoiManager => self.roi_open = true,
            Action::OverlayAdd => {
                if let Some(doc) = self.doc_mut() {
                    if let Some(selection) = doc.state.roi.clone() {
                        let axes = doc.state.stack.axes();
                        let (slice, czt) = if axes.is_hyperstack() {
                            (
                                None,
                                Some(
                                    axes.coordinates(doc.state.page)
                                        .expect("valid page")
                                        .map(|v| v + 1),
                                ),
                            )
                        } else {
                            ((axes.slices > 1).then_some(doc.state.page + 1), None)
                        };
                        let entry = roi_manager::Entry {
                            name: roi_manager::next_name(&doc.state.overlay),
                            selection,
                            slice,
                            czt,
                            offset: [0, 0],
                            style: Default::default(),
                        };
                        doc.edit_overlay(|overlay| overlay.push(entry));
                        self.status = "已将当前选区加入叠加层。".into();
                    }
                }
            }
            Action::OverlaySelect(index) => {
                if let Some(doc) = self.doc_mut() {
                    let entry = doc.state.overlay.get(index).cloned();
                    if let Some(entry) = entry {
                        let (width, height) = doc.frame().dimensions();
                        if !entry.fits(width, height) {
                            self.error =
                                Some("此叠加选区跨越图像边界，暂不能作为当前选区编辑。".into());
                            return;
                        }
                        let axes = doc.state.stack.axes();
                        if let Some(page) = entry.target_page(axes, doc.state.page) {
                            doc.change_page(page);
                            doc.set_roi(Some(entry.selection));
                        } else {
                            self.error = Some("叠加选区的位置超出当前图像范围。".into());
                        }
                    }
                }
            }
            Action::OverlayReplace(index) => {
                if let Some(doc) = self.doc_mut() {
                    if let Some(selection) = doc.state.roi.clone() {
                        if index < doc.state.overlay.len() {
                            doc.edit_overlay(|overlay| {
                                overlay[index].selection = selection;
                                overlay[index].offset = [0, 0];
                            });
                            self.status = "已更新叠加选区。".into();
                        }
                    }
                }
            }
            Action::OverlayStyle(index) => {
                if let Some(entry) = self.doc().and_then(|doc| doc.state.overlay.get(index)) {
                    self.prompt = Some(Prompt::OverlayStyle {
                        index,
                        style: entry.style,
                    });
                }
            }
            Action::OverlayRemove(index) => {
                if let Some(doc) = self.doc_mut() {
                    if index < doc.state.overlay.len() {
                        doc.edit_overlay(|overlay| {
                            overlay.remove(index);
                        });
                        self.status = "已移除叠加选区。".into();
                    }
                }
            }
            Action::OverlayClear => {
                if let Some(doc) = self.doc_mut() {
                    if !doc.state.overlay.is_empty() {
                        doc.edit_overlay(Vec::clear);
                        self.status = "已清空叠加层，可撤销恢复。".into();
                    }
                }
            }
            Action::RoiAdd => {
                if let Some(selection) = self.doc().and_then(|doc| doc.state.roi.clone()) {
                    let czt = self.doc().and_then(|doc| {
                        let axes = doc.state.stack.axes();
                        axes.is_hyperstack().then(|| {
                            axes.coordinates(doc.state.page)
                                .expect("valid page")
                                .map(|v| v + 1)
                        })
                    });
                    self.roi_entries.push(roi_manager::Entry {
                        name: roi_manager::next_name(&self.roi_entries),
                        selection,
                        slice: None,
                        czt,
                        offset: [0, 0],
                        style: Default::default(),
                    });
                    self.roi_dirty = true;
                }
            }
            Action::RoiSelect(index) => {
                let offset = self.roi_entries[index].offset;
                let selection = self.roi_entries[index].selection.clone();
                let slice = self.roi_entries[index].slice;
                let czt = self.roi_entries[index].czt;
                if let Some(doc) = self.doc_mut() {
                    let (width, height) = doc.frame().dimensions();
                    let axes = doc.state.stack.axes();
                    let invalid_czt = czt.is_some_and(|p| {
                        p[0] > axes.channels || p[1] > axes.slices || p[2] > axes.frames
                    });
                    if invalid_czt
                        || slice.is_some_and(|slice| slice > doc.state.stack.frames().len())
                    {
                        self.error = Some("选区记录的切片超出当前图像栈范围，无法应用。".into());
                    } else if offset == [0, 0] && roi_manager::fits(&selection, width, height) {
                        if let Some(slice) = slice {
                            doc.change_page(slice - 1);
                        } else if let Some(czt) = czt {
                            let mut position =
                                axes.coordinates(doc.state.page).expect("valid page");
                            for i in 0..3 {
                                if czt[i] > 0 {
                                    position[i] = czt[i] - 1;
                                }
                            }
                            doc.change_page(
                                axes.page(position[0], position[1], position[2])
                                    .expect("validated position"),
                            );
                        }
                        doc.set_roi(Some(selection));
                    } else {
                        self.error = Some("选区超出当前图像范围，无法应用。".into());
                    }
                }
            }
            Action::RoiRemove(index) => {
                self.roi_entries.remove(index);
                self.roi_dirty = true;
            }
            Action::RoiRename(index) => {
                self.prompt = Some(Prompt::RenameRoi {
                    index,
                    name: self.roi_entries[index].name.clone(),
                });
            }
            Action::RoiSave => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("保存选区列表")
                    .add_filter("选区列表 CSV", &["csv"])
                    .set_file_name("选区列表.csv")
                    .save_file()
                {
                    match roi_manager::save(&path, &self.roi_entries) {
                        Ok(()) => {
                            self.roi_dirty = false;
                            self.status = "已保存选区列表。".into();
                        }
                        Err(error) => self.error = Some(format!("无法保存选区列表。\n{error}")),
                    }
                }
            }
            Action::RoiLoad => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("导入选区列表")
                    .add_filter("选区列表 CSV", &["csv"])
                    .pick_file()
                {
                    match roi_manager::load(&path) {
                        Ok(entries) => {
                            let count = entries.len();
                            self.roi_entries.extend(entries);
                            self.roi_dirty |= count > 0;
                            self.status = format!("已导入 {count} 个选区。");
                        }
                        Err(error) => self.error = Some(format!("无法导入选区列表。\n{error}")),
                    }
                }
            }
            Action::RoiImportImageJ => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("导入 ImageJ 选区")
                    .add_filter("ImageJ ROI", &["roi"])
                    .pick_file()
                {
                    match imagej_rust::imagej_roi::load(&path) {
                        Ok(entry) => {
                            self.roi_entries.push(entry);
                            self.roi_dirty = true;
                            self.status = "已导入 ImageJ 选区。".into();
                        }
                        Err(error) => self.error = Some(format!("无法导入 ImageJ 选区。\n{error}")),
                    }
                }
            }
            Action::RoiImportSet => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("导入 ImageJ 选区集")
                    .add_filter("ImageJ ROI ZIP", &["zip"])
                    .pick_file()
                {
                    match imagej_rust::imagej_roi::load_set(&path) {
                        Ok(entries) => {
                            let count = entries.len();
                            self.roi_entries.extend(entries);
                            self.roi_dirty = true;
                            self.status = format!("已导入 {count} 个 ImageJ 选区。");
                        }
                        Err(error) => {
                            self.error = Some(format!("无法导入 ImageJ 选区集。\n{error}"))
                        }
                    }
                }
            }
            Action::RoiExportSet => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("保存 ImageJ 选区集")
                    .add_filter("ImageJ ROI ZIP", &["zip"])
                    .set_file_name("RoiSet.zip")
                    .save_file()
                {
                    match imagej_rust::imagej_roi::save_set(&path, &self.roi_entries) {
                        Ok(()) => {
                            self.roi_dirty = false;
                            self.status = "已保存 ImageJ 选区集。".into();
                        }
                        Err(error) => {
                            self.error = Some(format!("无法保存 ImageJ 选区集。\n{error}"))
                        }
                    }
                }
            }
            Action::RoiExportImageJ(index) => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("导出 ImageJ 选区")
                    .add_filter("ImageJ ROI", &["roi"])
                    .set_file_name("选区.roi")
                    .save_file()
                {
                    match imagej_rust::imagej_roi::save(&path, &self.roi_entries[index]) {
                        Ok(()) => self.status = "已导出 ImageJ 选区。".into(),
                        Err(error) => self.error = Some(format!("无法导出 ImageJ 选区。\n{error}")),
                    }
                }
            }
            Action::RoiMeasureAll | Action::RoiMeasureStack | Action::RoiMeasureBound => {
                if let Some(doc) = self.doc() {
                    let bound = matches!(action, Action::RoiMeasureBound);
                    let all_slices =
                        matches!(action, Action::RoiMeasureStack | Action::RoiMeasureBound);
                    let has_area = self
                        .roi_entries
                        .iter()
                        .any(|entry| !matches!(entry.selection, Selection::Line { .. }));
                    let threshold = if self.limit_measurement_to_threshold && has_area {
                        let Some(threshold) = doc.threshold else {
                            self.status = "请先设置阈值，或关闭阈值限定测量。".into();
                            return;
                        };
                        Some(threshold)
                    } else {
                        None
                    };
                    let (width, height) = doc.frame().dimensions();
                    let mut rows = Vec::new();
                    let state = &doc.state;
                    let pages = if all_slices {
                        0..state.stack.frames().len()
                    } else {
                        state.page..state.page + 1
                    };
                    let mut total = 0usize;
                    for page in pages {
                        for entry in &self.roi_entries {
                            if bound && !entry.applies_to(state.stack.axes(), page) {
                                continue;
                            }
                            total += 1;
                            if !entry.fits(width, height) {
                                continue;
                            }
                            let scale = &state.stack.scale;
                            let mut row = match &entry.selection {
                                Selection::Line { from, to } => {
                                    Some(Row::line(&doc.title, page, scale, *from, *to))
                                }
                                selection => analysis::measure_with_active_threshold(
                                    state.stack.frame(page),
                                    Some(selection),
                                    threshold,
                                    doc.threshold,
                                )
                                .map(|stats| {
                                    let kind = match selection {
                                        Selection::Rectangle(_) => "Rectangle",
                                        Selection::Ellipse(_) => "Ellipse",
                                        Selection::Polygon { .. } => "Polygon",
                                        Selection::Line { .. } => unreachable!(),
                                    };
                                    Row::region(&doc.title, page, kind, scale, stats, threshold)
                                        .with_bounds(selection.bounds().unwrap(), scale)
                                        .with_region_geometry(
                                            state.stack.frame(page),
                                            Some(selection),
                                            scale,
                                            threshold,
                                        )
                                }),
                            };
                            if let Some(row) = &mut row {
                                row.selection_name = Some(entry.name.clone());
                            }
                            rows.extend(row);
                        }
                    }
                    let count = rows.len();
                    self.results.extend(rows);
                    self.results_open = true;
                    self.status =
                        format!("已生成 {count}/{total} 条测量；越界或无有效像素的选区已跳过。");
                }
            }
            Action::AutoThreshold => self.auto_threshold(false),
            Action::MeanThreshold => self.auto_threshold(true),
            Action::OtherThreshold(method) => self.other_threshold(method),
            Action::ResetThreshold => {
                if let Some(doc) = self.doc_mut() {
                    doc.threshold = None;
                    doc.invalidate_display();
                }
            }
            Action::Mask => self.make_mask(),
            Action::Particles => self.analyze_particles(),
            Action::ParticlesStack => self.analyze_particle_stack(ctx),
            Action::ExportParticleSummary => self.export_particle_summary(),
            Action::ClearParticleSummary => self.particle_summaries.clear(),
            Action::SetScale => {
                if let Some(doc) = self.doc() {
                    self.prompt = Some(Prompt::Scale(doc.state.stack.scale.clone()));
                }
            }
            Action::SetScaleFromLine => {
                if let Some(doc) = self.doc() {
                    if let Some(Selection::Line { from, to }) = doc.state.roi.as_ref() {
                        let scale = &doc.state.stack.scale;
                        self.prompt = Some(Prompt::ScaleFromLine {
                            from: *from,
                            to: *to,
                            known: scale.length(*from, *to),
                            aspect: scale.pixel_height / scale.pixel_width,
                            unit: scale.unit.clone(),
                        });
                    }
                }
            }
            Action::ScaleBar => {
                if let Some(doc) = self.doc() {
                    let (w, h) = doc.frame().dimensions();
                    self.prompt = Some(Prompt::ScaleBar(imagej_rust::scale_bar::Options {
                        length: (w as f64 * 0.2 * doc.state.stack.scale.pixel_width)
                            .max(doc.state.stack.scale.pixel_width),
                        orientation: imagej_rust::scale_bar::Orientation::Horizontal,
                        thickness: (h / 200).max(2),
                        font_size: (h as f32 / 25.0).clamp(8.0, 32.0),
                        corner: imagej_rust::scale_bar::Corner::LowerRight,
                        foreground: [255; 3],
                        background: Some([0; 3]),
                        show_label: true,
                    }));
                }
            }
            Action::ToggleResults => self.results_open = !self.results_open,
            Action::ExportResults => self.export_results(),
            Action::ClearResults => self.results.clear(),
            Action::About => self.prompt = Some(Prompt::About),
        }
    }

    pub fn project(
        &mut self,
        method: Projection,
        start: usize,
        end: usize,
        all_times: bool,
        ctx: &Context,
    ) {
        if let Some(doc) = self.doc() {
            if doc.state.stack.axes().is_hyperstack() {
                let time = doc
                    .state
                    .stack
                    .axes()
                    .coordinates(doc.state.page)
                    .expect("valid page")[2];
                self.start_filter(
                    background::Operation::HyperProjection(method, start - 1..end, time, all_times),
                    ctx,
                );
                return;
            }
            match analysis::project_range(&doc.state.stack, method, start - 1..end) {
                Ok(frame) => {
                    let name = match method {
                        Projection::Maximum => "最大值投影",
                        Projection::Minimum => "最小值投影",
                        Projection::Mean => "平均值投影",
                        Projection::Sum => "总和投影",
                        Projection::StdDev => "标准差投影",
                        Projection::Median => "中位数投影",
                    };
                    let title = format!("{} · {} {}-{}", stem(&doc.title), name, start, end);
                    let stack = Stack::single(frame, doc.state.stack.scale.clone());
                    self.add(Document::new(title, None, stack, true));
                    self.status = format!("已创建{name}。");
                }
                Err(error) => self.error = Some(error.to_owned()),
            }
        }
    }

    pub fn add_scale_bar(&mut self, options: imagej_rust::scale_bar::Options) {
        let Some(doc) = self.doc() else { return };
        let result = imagej_rust::scale_bar::render(
            doc.frame(),
            &doc.state.stack.scale,
            doc.display,
            doc.state.lut,
            &options,
        );
        match result {
            Ok((frame, length)) => {
                let title = format!("{} · 比例尺", stem(&doc.title));
                let scale = doc.state.stack.scale.clone();
                self.add(Document::new(
                    title,
                    None,
                    Stack::single(frame, scale),
                    true,
                ));
                self.status = format!(
                    "已创建比例尺图片：{} 像素，对应 {}。",
                    length.pixels,
                    imagej_rust::scale_bar::format_length(length.represented)
                );
            }
            Err(error) => self.error = Some(error.to_owned()),
        }
    }

    pub fn apply_line_calibration(
        &mut self,
        from: [usize; 2],
        to: [usize; 2],
        known: f64,
        aspect: f64,
        unit: &str,
    ) {
        let Some(doc) = self.doc_mut() else { return };
        match doc
            .state
            .stack
            .scale
            .from_known_line(from, to, known, aspect, unit)
        {
            Ok(scale) => {
                doc.edit(|state| state.stack.scale = scale);
                self.status = "已根据直线的已知长度更新空间标定。".into();
            }
            Err(error) => self.error = Some(error.to_owned()),
        }
    }

    pub fn merge_channels(&mut self, selected: [Option<usize>; 4]) {
        let channels = selected.map(|index| index.map(|i| &self.docs[i].state.stack));
        match Stack::merge_channels(channels) {
            Ok(stack) => {
                self.add(Document::new("合成 RGB".into(), None, stack, true));
                self.status = "已合成颜色通道。".into();
            }
            Err(error) => self.error = Some(error.to_owned()),
        }
    }

    pub fn export_rgb16(&mut self, selected: [Option<usize>; 4]) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("导出 16 位彩色 TIFF")
            .add_filter("TIFF 图像", &["tif", "tiff"])
            .set_file_name("合成-16位.tif")
            .save_file()
        else {
            return;
        };
        let channels = selected.map(|index| index.map(|i| &self.docs[i].state.stack));
        match image_file::save_rgb16_tiff(&path, channels) {
            Ok(()) => self.status = "已导出 16 位彩色 TIFF。".into(),
            Err(error) => self.error = Some(format!("无法导出 16 位彩色 TIFF。\n{error}")),
        }
    }

    pub fn export_rgb16_png(&mut self, selected: [Option<usize>; 4]) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("导出 16 位彩色 PNG")
            .add_filter("PNG 图像", &["png"])
            .set_file_name("合成-16位.png")
            .save_file()
        else {
            return;
        };
        let channels = selected
            .map(|index| index.map(|i| (&self.docs[i].state.stack, self.docs[i].state.page)));
        match image_file::save_rgb16_png(&path, channels) {
            Ok(()) => self.status = "已导出 16 位彩色 PNG；PNG 未保存空间标定。".into(),
            Err(error) => self.error = Some(format!("无法导出 16 位彩色 PNG。\n{error}")),
        }
    }

    pub fn create_image(&mut self, options: imagej_rust::new_image::Options) {
        match imagej_rust::new_image::create(&options) {
            Ok(stack) => {
                let mut document =
                    Document::new(options.title.trim().to_owned(), None, stack, true);
                if options.inverted_lut() {
                    document.state.lut = imagej_rust::lut::Lut::GrayInverted;
                }
                self.add(document);
                self.status = "已新建图像。".into();
            }
            Err(error) => self.error = Some(error.to_owned()),
        }
    }

    pub fn apply_gaussian(&mut self, sigma: f64, all_slices: bool, ctx: &Context) {
        if sigma == 0.0 && self.doc().is_some() {
            self.status = "高斯半径为 0，图像未改变。".into();
            return;
        }
        self.start_filter(background::Operation::Gaussian(sigma, all_slices), ctx);
    }

    pub fn subtract_background(
        &mut self,
        options: imagej_rust::rolling_ball::Options,
        all_slices: bool,
        ctx: &Context,
    ) {
        let inverted = self
            .doc()
            .is_some_and(|doc| !doc.frame().pixels().is_color() && doc.state.lut.is_inverted());
        self.start_filter(
            background::Operation::RollingBall(options, inverted, all_slices),
            ctx,
        );
    }

    pub fn bandpass(
        &mut self,
        options: imagej_rust::fourier::BandpassOptions,
        all_slices: bool,
        show_filter: bool,
        ctx: &Context,
    ) {
        self.start_filter(
            background::Operation::Bandpass(options, all_slices, show_filter),
            ctx,
        );
    }

    pub fn convolve(
        &mut self,
        kernel: imagej_rust::convolve::Kernel,
        all_slices: bool,
        ctx: &Context,
    ) {
        self.start_filter(background::Operation::Convolve(kernel, all_slices), ctx);
    }

    pub fn find_edges(&mut self, all_slices: bool, ctx: &Context) {
        self.start_filter(background::Operation::FindEdges(all_slices), ctx);
    }

    pub fn sharpen(&mut self, all_slices: bool, ctx: &Context) {
        self.start_filter(background::Operation::Sharpen(all_slices), ctx);
    }

    pub fn rotate_arbitrary(
        &mut self,
        options: imagej_rust::rotate::Options,
        all_slices: bool,
        enlarge: bool,
        background: Option<[u8; 3]>,
        ctx: &Context,
    ) {
        if options.degrees % 360.0 == 0.0 {
            self.status = "旋转角度为 0，图像未改变。".into();
            return;
        }
        let fill = if let Some(color) = background {
            let Some(doc) = self.doc() else { return };
            match imagej_rust::rotate::color_to_fill(doc.frame(), doc.state.lut, doc.display, color)
            {
                Ok(fill) => fill,
                Err(error) => {
                    self.error = Some(error.to_owned());
                    return;
                }
            }
        } else {
            [0.0; 4]
        };
        self.start_filter(
            background::Operation::Rotate(options, all_slices, enlarge, fill),
            ctx,
        );
    }

    pub fn distance_map(
        &mut self,
        depth: imagej_rust::distance::Depth,
        background: u8,
        edge_background: bool,
        all_slices: bool,
        mode: imagej_rust::distance::Mode,
        ctx: &Context,
    ) {
        self.start_filter(
            background::Operation::DistanceMap(
                depth,
                background,
                edge_background,
                all_slices,
                mode,
            ),
            ctx,
        );
    }

    pub fn watershed(&mut self, background: u8, all_slices: bool, ctx: &Context) {
        self.start_filter(
            background::Operation::Watershed(background, all_slices),
            ctx,
        );
    }

    pub fn outline(&mut self, background: u8, all_slices: bool, ctx: &Context) {
        self.start_filter(background::Operation::Outline(background, all_slices), ctx);
    }

    pub fn resize_stack(&mut self, options: imagej_rust::resize::Options, ctx: &Context) {
        self.start_filter(background::Operation::Resize(options), ctx);
    }

    pub fn bin_stack(&mut self, options: imagej_rust::binning::Options, ctx: &Context) {
        if let Some(doc) = self.doc() {
            let inverted = !doc.frame().pixels().is_color() && doc.state.lut.is_inverted();
            self.start_filter(
                background::Operation::Bin(options, inverted, doc.display),
                ctx,
            );
        }
    }

    pub fn apply_rank_filter(
        &mut self,
        method: imagej_rust::rank_filter::Method,
        radius: f64,
        threshold: f32,
        all_slices: bool,
        ctx: &Context,
    ) {
        let inverted = self
            .doc()
            .is_some_and(|doc| !doc.frame().pixels().is_color() && doc.state.lut.is_inverted());
        self.start_filter(
            background::Operation::Rank(method, radius, threshold, inverted, all_slices),
            ctx,
        );
    }

    fn start_filter(&mut self, operation: background::Operation, ctx: &Context) {
        if self.processing.is_some() {
            return;
        }
        if let Some(doc) = self.doc() {
            let job = background::Job::start(doc, operation, ctx);
            self.status = format!("正在后台计算{}。", job.label);
            self.processing = Some(job);
        }
    }

    fn poll_filter(&mut self) {
        let Some(result) = self.processing.as_ref().and_then(background::Job::result) else {
            return;
        };
        let job = self.processing.take().unwrap();
        match result {
            Err(error) => self.error = Some(error.to_owned()),
            Ok(output) => match self.docs.iter_mut().find(|doc| doc.id == job.document_id) {
                None => self.status = format!("{}完成，原图像已关闭，结果未应用。", job.label),
                Some(doc) if doc.revision() != job.revision => {
                    self.status = format!("{}完成，原图像已更改，结果未应用。", job.label)
                }
                Some(doc) => match output {
                    background::Output::Profile(profile, revision) => {
                        if self.profile_revision == revision {
                            self.profile = Some(profile);
                            self.profile_revision += 1;
                            self.status = "已生成 Z 轴灰度剖面。".into();
                        } else {
                            self.status = "Z 轴剖面已计算；当前剖面已更换，结果未覆盖。".into();
                        }
                    }
                    background::Output::Particles(batch) => {
                        let count = batch.rows.len();
                        let slices = batch.summaries.len();
                        self.results.extend(batch.rows);
                        self.results_open = true;
                        self.add_particle_rois(
                            batch
                                .selections
                                .into_iter()
                                .map(|(selection, slice)| (selection, Some(slice)))
                                .collect(),
                        );
                        if !batch.summaries.is_empty() {
                            self.particle_summaries.extend(batch.summaries);
                            self.particle_summary_open = true;
                        }
                        if let Some(stack) = batch.mask {
                            self.add(Document::new(batch.title, None, stack, true));
                        }
                        self.status = if slices > 0 {
                            format!("已分析 {slices} 张切片，找到 {count} 个颗粒。")
                        } else {
                            format!("图像栈分析完成，共找到 {count} 个颗粒。")
                        };
                    }
                    background::Output::Frame(frame) => {
                        doc.edit(|state| state.stack.replace_page(job.page, frame));
                        self.status = format!("已应用{}。", job.label);
                    }
                    background::Output::Stack(stack) => {
                        let title = format!("{} · 已调整尺寸", stem(&doc.title));
                        let lut = doc.state.lut;
                        let mut result = Document::new(title, None, stack, true);
                        result.state.lut = lut;
                        self.add(result);
                        self.status = format!("已创建{}的图像栈。", job.label);
                    }
                    background::Output::ReplaceStack(stack) => {
                        doc.edit(|state| {
                            state.stack = stack;
                            state.page = 0;
                            state.roi = None;
                        });
                        doc.fit();
                        self.status = format!("已应用{}。", job.label);
                    }
                    background::Output::EditedStack(stack) => {
                        doc.edit(|state| state.stack = stack);
                        self.status = format!("已对整个图像栈应用{}。", job.label);
                    }
                    background::Output::HyperProjection(stack) => {
                        let title = format!("{} · 超栈投影", stem(&doc.title));
                        let lut = doc.state.lut;
                        let mut result = Document::new(title, None, stack, true);
                        result.state.lut = lut;
                        self.add(result);
                        self.status = "已生成超栈投影。".into();
                    }
                    background::Output::EnlargedStack(stack) => {
                        doc.edit(|state| {
                            state.stack = stack;
                            state.roi = None;
                        });
                        doc.fit();
                        self.status = format!("已扩大画布并应用{}。", job.label);
                    }
                    background::Output::DistanceMap(stack, mode) => {
                        let name = mode.label();
                        let title = format!("{} · {}", stem(&doc.title), name);
                        self.add(Document::new(title, None, stack, true));
                        self.status = format!("已生成{name}，像素值单位为像素。");
                    }
                    background::Output::Bandpass(stack, filter) => {
                        doc.edit(|state| state.stack = stack);
                        self.status = "已应用 FFT 带通滤波。".into();
                        if let Some(frame) = filter {
                            self.add(Document::new(
                                "FFT 带通滤波器".into(),
                                None,
                                Stack::single(frame, Calibration::default()),
                                true,
                            ));
                        }
                    }
                    background::Output::Fourier(spectrum, frame) => {
                        let title = stem(&doc.title).to_owned();
                        let scale = doc.state.stack.scale.clone();
                        let lut = doc.state.lut;
                        let mut result = Document::new(
                            format!("FFT · {title}"),
                            None,
                            Stack::single(frame, scale),
                            true,
                        );
                        result.frequency = Some(crate::workspace::FrequencyData {
                            transform: std::sync::Arc::new(spectrum),
                            original_lut: lut,
                            original_title: title,
                        });
                        self.add(result);
                        self.status = "已生成傅里叶功率频谱。".into();
                    }
                    background::Output::FourierInverse(frame) => {
                        let frequency = doc.frequency.as_ref().expect("frequency document");
                        let title = format!("逆 FFT · {}", frequency.original_title);
                        let lut = frequency.original_lut;
                        let scale = doc.state.stack.scale.clone();
                        let mut result =
                            Document::new(title, None, Stack::single(frame, scale), true);
                        result.state.lut = lut;
                        self.add(result);
                        self.status = "已生成傅里叶逆变换结果。".into();
                    }
                    background::Output::FourierPower(frame) => {
                        let frequency = doc.frequency.as_ref().expect("frequency document");
                        let title = format!("原始功率谱 · {}", frequency.original_title);
                        let scale = doc.state.stack.scale.clone();
                        self.add(Document::new(
                            title,
                            None,
                            Stack::single(frame, scale),
                            true,
                        ));
                        self.status = "已生成 32 位原始功率谱。".into();
                    }
                    background::Output::FourierComplex(real, imaginary) => {
                        let frequency = doc.frequency.as_ref().expect("frequency document");
                        let title = format!("复数频谱 · {}", frequency.original_title);
                        let scale = doc.state.stack.scale.clone();
                        let stack = Stack::new(vec![real, imaginary], scale)
                            .expect("matching spectrum dimensions");
                        self.add(Document::new(title, None, stack, true));
                        self.status = "已生成复数频谱：第 1 片为实部，第 2 片为虚部。".into();
                    }
                },
            },
        }
    }

    pub fn calculate_images(
        &mut self,
        first: usize,
        second: usize,
        operation: imagej_rust::calculator::Operation,
    ) {
        let result = imagej_rust::calculator::calculate_with_lut(
            &self.docs[first].state.stack,
            &self.docs[second].state.stack,
            operation,
            self.docs[second].state.lut,
        );
        match result {
            Ok(stack) => {
                let color = stack.frame(0).pixels().is_color();
                self.add(Document::new(
                    format!("计算结果：{}", operation.label()),
                    None,
                    stack,
                    true,
                ));
                self.status = if color {
                    "已生成彩色图像。"
                } else {
                    "已生成 32 位浮点图像。"
                }
                .into();
            }
            Err(error) => self.error = Some(error.to_owned()),
        }
    }

    pub fn apply_pixel_math(&mut self, operation: pixel_math::Operation, value: f64) {
        if let Some(doc) = self.doc_mut() {
            match pixel_math::apply_with_display(
                doc.frame(),
                doc.state.roi.as_ref(),
                operation,
                value,
                doc.display,
            ) {
                Ok(frame) => {
                    doc.edit(|state| state.stack.replace_page(state.page, frame));
                    self.status = if matches!(
                        operation,
                        pixel_math::Operation::Square
                            | pixel_math::Operation::SquareRoot
                            | pixel_math::Operation::Absolute
                            | pixel_math::Operation::Log
                            | pixel_math::Operation::Exp
                    ) {
                        format!("已对当前切片执行像素运算：{}。", operation.label())
                    } else {
                        format!("已对当前切片执行像素运算：{} {value}。", operation.label())
                    };
                }
                Err(error) => self.error = Some(error.to_owned()),
            }
        }
    }

    pub fn apply_pixel_math_stack(
        &mut self,
        operation: pixel_math::Operation,
        value: f64,
        all_slices: bool,
        ctx: &Context,
    ) {
        if all_slices {
            if let Some(doc) = self.doc() {
                self.start_filter(
                    background::Operation::PixelMath(operation, value, doc.display),
                    ctx,
                );
            }
        } else {
            self.apply_pixel_math(operation, value);
        }
    }

    fn export_profile(&mut self) {
        let Some(profile) = &self.profile else { return };
        let Some(path) = rfd::FileDialog::new()
            .set_title("导出直线剖面")
            .add_filter("CSV 表格", &["csv"])
            .set_file_name("直线剖面.csv")
            .save_file()
        else {
            return;
        };
        match results::save_profile(&path, profile) {
            Ok(()) => self.status = "已导出直线剖面。".into(),
            Err(error) => self.error = Some(format!("无法导出直线剖面。\n{error}")),
        }
    }

    pub fn duplicate(&mut self, start: usize, end: usize, crop: bool) {
        if let Some(doc) = self.doc() {
            let bounds = match (&doc.state.roi, crop) {
                (Some(Selection::Rectangle(bounds)), true) => Some(bounds),
                _ => None,
            };
            match doc.state.stack.duplicate_range(start - 1..end, bounds) {
                Ok(stack) => {
                    let title = format!("{} · 副本 {}-{}", stem(&doc.title), start, end);
                    self.add(Document::new(title, None, stack, true));
                    self.status = "已创建图像副本。".into();
                }
                Err(error) => self.error = Some(error.to_owned()),
            }
        }
    }

    pub fn duplicate_hyper(&mut self, ranges: [[usize; 2]; 3], crop: bool) {
        let Some(doc) = self.doc() else { return };
        let limits = [
            doc.state.stack.axes().channels,
            doc.state.stack.axes().slices,
            doc.state.stack.axes().frames,
        ];
        if ranges
            .iter()
            .zip(limits)
            .any(|(r, limit)| r[0] == 0 || r[0] > r[1] || r[1] > limit)
        {
            self.error = Some("通道、Z 切片或时间范围无效。".into());
            return;
        }
        let bounds = if crop {
            match &doc.state.roi {
                Some(Selection::Rectangle(bounds)) => Some(bounds),
                _ => {
                    self.error = Some("请选择矩形选区后裁剪。".into());
                    return;
                }
            }
        } else {
            None
        };
        let selected = ranges.map(|[first, last]| first - 1..last);
        let stack = match doc.state.stack.duplicate_axes(selected.clone(), bounds) {
            Ok(stack) => stack,
            Err(error) => {
                self.error = Some(error.into());
                return;
            }
        };
        let old_axes = doc.state.stack.axes();
        let new_axes = stack.axes();
        let mut output = Document::new(
            format!("{} · 超栈副本", stem(&doc.title)),
            None,
            stack,
            true,
        );
        output.state.lut = doc.state.lut;
        output.display = doc.display;
        output.preserve_display_on_page = doc.preserve_display_on_page;
        output.source_metadata_unpreserved = doc.source_metadata_unpreserved;
        output.overlay_visible = doc.overlay_visible;
        if doc.composite_channels.len() == old_axes.channels {
            output.composite_channels = doc.composite_channels[selected[0].clone()].to_vec();
            if doc.composite && new_axes.channels == 1 {
                output.state.lut = output.composite_channels[0].lut;
                output.display = output.composite_channels[0].display;
                output.preserve_display_on_page = true;
            }
            output.set_composite(doc.composite && new_axes.channels > 1);
        }
        for entry in &doc.state.overlay {
            let mut entry = entry.clone();
            if let Some(page) = entry.slice {
                let Some(coords) = page.checked_sub(1).and_then(|p| old_axes.coordinates(p)) else {
                    continue;
                };
                if (0..3).any(|i| !selected[i].contains(&coords[i])) {
                    continue;
                }
                entry.slice = Some(
                    new_axes
                        .page(
                            coords[0] - selected[0].start,
                            coords[1] - selected[1].start,
                            coords[2] - selected[2].start,
                        )
                        .expect("validated positions")
                        + 1,
                );
            } else if let Some(mut czt) = entry.czt {
                if (0..3).any(|i| czt[i] > 0 && !selected[i].contains(&(czt[i] - 1))) {
                    continue;
                }
                for i in 0..3 {
                    if czt[i] > 0 {
                        czt[i] -= selected[i].start;
                    }
                }
                entry.czt = Some(czt);
            }
            if let Some(bounds) = bounds {
                match roi_manager::crop_translation(&entry, bounds) {
                    Ok(Some(translated)) => entry = translated,
                    Ok(None) => continue,
                    Err(error) => {
                        self.error = Some(error.into());
                        return;
                    }
                }
            }
            output.state.overlay.push(entry);
        }
        self.add(output);
        self.status = "已创建 C/Z/T 范围副本。".into();
    }

    pub fn split_stack(&mut self, start: usize, end: usize) {
        let Some(doc) = self.doc() else { return };
        let stack = &doc.state.stack;
        if start == 0 || start > end || end > stack.frames().len() {
            self.error = Some("切片范围无效。".into());
            return;
        }
        let mut images = Vec::with_capacity(end - start + 1);
        let title = stem(&doc.title).to_owned();
        for page in start..=end {
            let slice = stack
                .duplicate_range(page - 1..page, None)
                .expect("validated range");
            let mut image = Document::new(format!("{title} · 切片 {page}"), None, slice, true);
            image.state.lut = doc.state.lut;
            image.display = doc.display;
            image.source_metadata_unpreserved = doc.source_metadata_unpreserved;
            image.state.overlay = doc
                .state
                .overlay
                .iter()
                .filter(|entry| entry.applies_to(stack.axes(), page - 1))
                .map(|entry| {
                    let mut entry = entry.clone();
                    entry.slice = None;
                    entry.czt = None;
                    entry
                })
                .collect();
            image.overlay_visible = doc.overlay_visible;
            images.push(image);
        }
        for image in images {
            self.add(image);
        }
        self.status = format!(
            "已创建 {} 张单切片图像，原图像栈保持打开。",
            end - start + 1
        );
    }

    pub fn combine_images(&mut self, selected: &[bool], concatenate: bool) {
        if selected.len() != self.docs.len() {
            self.error = Some("图像列表已改变，请重新选择。".into());
            return;
        }
        let docs: Vec<_> = self
            .docs
            .iter()
            .zip(selected)
            .filter_map(|(doc, selected)| selected.then_some(doc))
            .collect();
        if docs.len() < 2 {
            self.error = Some("请至少选择两张图像。".into());
            return;
        }
        if docs.iter().any(|doc| !doc.state.overlay.is_empty()) {
            self.error = Some("暂不能合并带叠加层的图像；请先保存原图并移除叠加层。".into());
            return;
        }
        let lut = docs[0].state.lut;
        if docs.iter().any(|doc| doc.state.lut != lut) {
            self.error = Some("所选图像的查找表必须一致。".into());
            return;
        }
        let sources: Vec<_> = docs
            .iter()
            .flat_map(|doc| {
                let pages = if concatenate {
                    0..doc.state.stack.frames().len()
                } else {
                    doc.state.page..doc.state.page + 1
                };
                pages.map(|page| (&doc.state.stack, page))
            })
            .collect();
        match Stack::from_slices(&sources) {
            Ok(stack) => {
                let metadata = docs.iter().any(|doc| doc.source_metadata_unpreserved);
                let display = docs[0].display;
                let mut doc = Document::new(
                    if concatenate {
                        "连接图像栈"
                    } else {
                        "合成图像栈"
                    }
                    .into(),
                    None,
                    stack,
                    true,
                );
                doc.state.lut = lut;
                doc.display = display;
                doc.source_metadata_unpreserved = metadata;
                self.add(doc);
                self.status = "已合成图像栈，源图像保持打开。".into();
            }
            Err(error) => self.error = Some(error.into()),
        }
    }

    pub fn close_confirmed(&mut self, ctx: &Context, index: Option<usize>) {
        if let Some(index) = index {
            self.close(index);
        } else {
            self.allow_quit = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    fn keyboard(&self, ctx: &Context) -> Option<Action> {
        let mappings = [
            (Modifiers::CTRL, Key::O, Action::Open),
            (Modifiers::CTRL, Key::S, Action::Save),
            (Modifiers::CTRL | Modifiers::SHIFT, Key::Z, Action::Redo),
            (Modifiers::CTRL, Key::Y, Action::Redo),
            (Modifiers::CTRL, Key::Z, Action::Undo),
            (Modifiers::CTRL, Key::W, Action::Close(self.active)),
        ];
        if let Some(action) = mappings.into_iter().find_map(|(modifier, key, action)| {
            ctx.input_mut(|i| i.consume_key(modifier, key))
                .then_some(action)
        }) {
            return if self.docs.is_empty() && !matches!(action, Action::Open) {
                None
            } else {
                Some(action)
            };
        }
        if self.doc().is_none() || ctx.wants_keyboard_input() {
            return None;
        }
        [
            (Key::Escape, Action::ClearSelection),
            (Key::F, Action::Fit),
            (Key::M, Action::Measure),
            (Key::H, Action::Tool(Tool::Pan)),
            (Key::R, Action::Tool(Tool::Rectangle)),
            (Key::E, Action::Tool(Tool::Ellipse)),
            (Key::L, Action::Tool(Tool::Line)),
        ]
        .into_iter()
        .find_map(|(key, action)| {
            ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key))
                .then_some(action)
        })
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.poll_filter();
        if ctx.input(|i| i.viewport().close_requested())
            && !self.allow_quit
            && (self.docs.iter().any(Document::is_dirty)
                || self.roi_dirty
                || self.processing.is_some())
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.prompt = Some(Prompt::Quit);
        }
        if self.prompt.is_none() && self.error.is_none() {
            let dropped: Vec<_> = ctx.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|f| f.path.clone())
                    .collect()
            });
            if !dropped.is_empty() {
                self.open(dropped);
            }
            if let Some(action) = self.keyboard(ctx) {
                self.act(action, ctx);
            }
        }
        if let Some(action) = shell::render(self, ctx) {
            self.act(action, ctx);
        }
        shell::dialogs(self, ctx);
    }
}

fn file_label(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

fn stem(filename: &str) -> &str {
    Path::new(filename)
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or(filename)
}
