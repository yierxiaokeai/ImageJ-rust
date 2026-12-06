use eframe::egui::{
    self, Color32, ColorImage, Context, FontId, Key, Pos2, Rect, Sense, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Ui, Vec2, pos2, vec2,
};
use imagej_rust::{
    analysis::{self, Histogram, Stats, Threshold},
    lut::Lut,
    model::{Bounds, Frame, Pixels, Selection, Stack},
};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

static NEXT_DOCUMENT_ID: AtomicU64 = AtomicU64::new(1);

pub const ACCENT: Color32 = Color32::from_rgb(26, 97, 195);
pub const SUBTLE: Color32 = Color32::from_rgb(77, 101, 132);
pub const CANVAS: Color32 = Color32::from_rgb(250, 252, 255);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Tool {
    #[default]
    Pan,
    Rectangle,
    Ellipse,
    Polygon,
    Line,
}

#[derive(Clone)]
pub struct State {
    pub stack: Stack,
    pub page: usize,
    pub roi: Option<Selection>,
    pub overlay: Vec<imagej_rust::roi_manager::Entry>,
    pub lut: Lut,
    revision: u64,
}

pub struct Document {
    pub id: u64,
    pub title: String,
    pub path: Option<PathBuf>,
    pub source_channel: Option<usize>,
    pub source_channels: Option<usize>,
    pub source_metadata_unpreserved: bool,
    pub frequency: Option<FrequencyData>,
    pub state: State,
    undo: Option<State>,
    redo: Option<State>,
    serial: u64,
    saved_revision: u64,
    pub zoom: Option<f32>,
    pan: Vec2,
    start: Option<[usize; 2]>,
    polygon_points: Vec<[usize; 2]>,
    texture: Option<TextureHandle>,
    pub domain: [f64; 2],
    pub display: [f64; 2],
    pub preserve_display_on_page: bool,
    pub composite: bool,
    pub composite_channels: Vec<imagej_rust::composite::Channel>,
    pub embedded_roi: Option<imagej_rust::roi_manager::Entry>,
    pub overlay_visible: bool,
    pub threshold: Option<Threshold>,
    region_summary: Option<Option<(Stats, Histogram)>>,
}

#[derive(Clone)]
pub struct FrequencyData {
    pub transform: Arc<imagej_rust::fourier::Spectrum>,
    pub original_lut: Lut,
    pub original_title: String,
}

impl Document {
    pub fn new(title: String, path: Option<PathBuf>, stack: Stack, unsaved: bool) -> Self {
        let source_metadata_unpreserved =
            path.as_ref()
                .and_then(|p| p.extension())
                .is_some_and(|ext| {
                    ["tif", "tiff", "fits", "fit", "fts", "gz"]
                        .iter()
                        .any(|name| ext.eq_ignore_ascii_case(name))
                });
        let mut doc = Self {
            id: NEXT_DOCUMENT_ID.fetch_add(1, Ordering::Relaxed),
            title,
            path,
            source_channel: None,
            source_channels: None,
            source_metadata_unpreserved,
            frequency: None,
            state: State {
                stack,
                page: 0,
                roi: None,
                overlay: Vec::new(),
                lut: Lut::Gray,
                revision: u64::from(unsaved),
            },
            undo: None,
            redo: None,
            serial: u64::from(unsaved),
            saved_revision: 0,
            zoom: None,
            pan: Vec2::ZERO,
            start: None,
            polygon_points: Vec::new(),
            texture: None,
            domain: [0.0, 255.0],
            display: [0.0, 255.0],
            preserve_display_on_page: false,
            composite: false,
            composite_channels: Vec::new(),
            embedded_roi: None,
            overlay_visible: true,
            threshold: None,
            region_summary: None,
        };
        doc.refresh_pixels();
        doc
    }

    pub fn frame(&self) -> &Frame {
        self.state.stack.frame(self.state.page)
    }
    pub fn revision(&self) -> u64 {
        self.state.revision
    }
    pub fn is_dirty(&self) -> bool {
        self.state.revision != self.saved_revision
    }
    pub fn saved(&mut self) {
        self.saved_revision = self.state.revision;
    }
    pub fn can_undo(&self) -> bool {
        self.undo.is_some()
    }
    pub fn can_redo(&self) -> bool {
        self.redo.is_some()
    }

    pub fn edit(&mut self, apply: impl FnOnce(&mut State)) {
        self.undo = Some(self.state.clone());
        self.redo = None;
        self.serial += 1;
        self.state.revision = self.serial;
        apply(&mut self.state);
        self.refresh_pixels();
    }

    pub fn edit_overlay(&mut self, apply: impl FnOnce(&mut Vec<imagej_rust::roi_manager::Entry>)) {
        self.undo = Some(self.state.clone());
        self.redo = None;
        self.serial += 1;
        self.state.revision = self.serial;
        apply(&mut self.state.overlay);
    }

    pub fn undo(&mut self) {
        if let Some(previous) = self.undo.take() {
            let pixels_unchanged = previous.page == self.state.page
                && previous.stack.frames().len() == self.state.stack.frames().len()
                && previous
                    .stack
                    .frames()
                    .iter()
                    .zip(self.state.stack.frames())
                    .all(|(a, b)| Arc::ptr_eq(a, b));
            self.redo = Some(std::mem::replace(&mut self.state, previous));
            if pixels_unchanged {
                self.region_summary = None;
                self.invalidate_display();
            } else {
                self.refresh_pixels();
            }
        }
    }

    pub fn redo(&mut self) {
        if let Some(next) = self.redo.take() {
            let pixels_unchanged = next.page == self.state.page
                && next.stack.frames().len() == self.state.stack.frames().len()
                && next
                    .stack
                    .frames()
                    .iter()
                    .zip(self.state.stack.frames())
                    .all(|(a, b)| Arc::ptr_eq(a, b));
            self.undo = Some(std::mem::replace(&mut self.state, next));
            if pixels_unchanged {
                self.region_summary = None;
                self.invalidate_display();
            } else {
                self.refresh_pixels();
            }
        }
    }

    pub fn fit(&mut self) {
        self.zoom = None;
        self.pan = Vec2::ZERO;
    }

    pub fn actual_pixels(&mut self, pixels_per_point: f32) {
        self.zoom = Some(1.0 / pixels_per_point);
        self.pan = Vec2::ZERO;
    }

    pub fn change_page(&mut self, page: usize) {
        if page != self.state.page {
            let display = self.display;
            self.state.page = page;
            self.refresh_pixels();
            if self.preserve_display_on_page {
                self.display = display;
            }
        }
    }

    pub fn set_roi(&mut self, roi: Option<Selection>) {
        if roi != self.state.roi {
            self.state.roi = roi;
            self.embedded_roi = None;
            self.region_summary = None;
        }
    }

    pub fn set_lut(&mut self, lut: Lut) {
        if self.state.lut == lut {
            return;
        }
        self.undo = Some(self.state.clone());
        self.redo = None;
        self.serial += 1;
        self.state.revision = self.serial;
        self.state.lut = lut;
        self.invalidate_display();
    }

    pub fn cancel_polygon(&mut self) -> bool {
        let had_points = !self.polygon_points.is_empty();
        self.polygon_points.clear();
        had_points
    }

    pub fn summary(&mut self) -> Option<&(Stats, Histogram)> {
        if self.region_summary.is_none() {
            let frame = self.frame();
            let roi = self.state.roi.as_ref();
            self.region_summary = Some(
                analysis::measure(frame, roi).map(|s| (s, analysis::histogram(frame, roi, s))),
            );
        }
        self.region_summary.as_ref().and_then(Option::as_ref)
    }

    pub fn invalidate_display(&mut self) {
        self.texture = None;
    }

    pub fn set_composite(&mut self, enabled: bool) {
        let axes = self.state.stack.axes();
        if enabled && axes.channels > 1 && !self.frame().pixels().is_color() {
            if self.composite_channels.len() != axes.channels {
                let [_, z, t] = axes.coordinates(self.state.page).expect("valid page");
                let colors = [
                    Lut::Red,
                    Lut::Green,
                    Lut::Blue,
                    Lut::Cyan,
                    Lut::Magenta,
                    Lut::Yellow,
                ];
                self.composite_channels = (0..axes.channels)
                    .map(|c| {
                        let frame = self
                            .state
                            .stack
                            .frame(axes.page(c, z, t).expect("valid channel"));
                        let mut display = match frame.pixels() {
                            Pixels::Gray8(_) => [0.0, 255.0],
                            _ => analysis::measure(frame, None)
                                .map_or([0.0, 1.0], |s| [s.min, s.max]),
                        };
                        if display[0] == display[1] {
                            display[1] = display[0] + (display[0].abs() * 0.0001).max(1.0);
                        }
                        imagej_rust::composite::Channel {
                            enabled: true,
                            lut: colors[c % colors.len()],
                            display,
                        }
                    })
                    .collect();
            }
            self.composite = true;
        } else {
            self.composite = false;
        }
        self.invalidate_display();
    }

    fn refresh_pixels(&mut self) {
        self.domain = match self.frame().pixels() {
            Pixels::Gray8(_) | Pixels::Rgb(_) | Pixels::Rgba(_) => [0.0, 255.0],
            _ => analysis::measure(self.frame(), None).map_or([0.0, 1.0], |s| [s.min, s.max]),
        };
        self.display = self.domain;
        if self.display[0] == self.display[1] {
            self.display[1] = self.display[0] + (self.display[0].abs() * 0.0001).max(1.0);
        }
        self.threshold = None;
        self.region_summary = None;
        self.invalidate_display();
    }

    fn texture(&mut self, ctx: &Context) -> &TextureHandle {
        if self.texture.is_none() {
            let mut max = ctx.input(|input| input.max_texture_side);
            if max == 0 {
                max = 2048;
            }
            let max = max.min(4096);
            let frame = self.frame();
            let (w, h) = frame.dimensions();
            let reduction = (w.max(h) as f64 / max as f64).max(1.0);
            let (dw, dh) = (
                (w as f64 / reduction).round().max(1.0) as usize,
                (h as f64 / reduction).round().max(1.0) as usize,
            );
            let composite = if self.composite
                && self.composite_channels.len() == self.state.stack.axes().channels
            {
                let [_, z, t] = self
                    .state
                    .stack
                    .axes()
                    .coordinates(self.state.page)
                    .expect("valid page");
                imagej_rust::composite::render(
                    &self.state.stack,
                    z,
                    t,
                    &self.composite_channels,
                    [dw, dh],
                )
                .ok()
            } else {
                None
            };
            let mut pixels = Vec::with_capacity(dw * dh);
            for y in 0..dh {
                for x in 0..dw {
                    let i = (y * h / dh) * w + x * w / dw;
                    let sample = frame.pixels().value(i);
                    let color = if self.threshold.is_some_and(|limits| limits.includes(sample)) {
                        let l = to_display(sample, self.display);
                        Color32::from_rgb(178 + l / 4, l / 3, 36 + l / 3)
                    } else if let Some(rgb) = &composite {
                        let offset = (y * dw + x) * 3;
                        Color32::from_rgb(rgb[offset], rgb[offset + 1], rgb[offset + 2])
                    } else if let Some([r, g, b, a]) = frame.pixels().color(i) {
                        Color32::from_rgba_unmultiplied(r, g, b, a)
                    } else if sample.is_finite() {
                        let [r, g, b] = self.state.lut.color(to_display(sample, self.display));
                        Color32::from_rgb(r, g, b)
                    } else {
                        Color32::from_rgb(43, 30, 58)
                    };
                    pixels.push(color);
                }
            }
            self.texture = Some(ctx.load_texture(
                "image-plane",
                ColorImage::new([dw, dh], pixels),
                TextureOptions::NEAREST,
            ));
        }
        self.texture.as_ref().unwrap()
    }
}

fn to_display(value: f64, display: [f64; 2]) -> u8 {
    ((value - display[0]) / (display[1] - display[0]) * 255.0)
        .round()
        .clamp(0.0, 255.0) as u8
}

#[derive(Default)]
pub struct CanvasReadout {
    pub zoom: f32,
    pub pixel: Option<([usize; 2], f64)>,
}

pub fn show_canvas(ui: &mut Ui, doc: &mut Document, tool: Tool) -> CanvasReadout {
    let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
    let area = response.rect;
    draw_grid(&painter, area);
    let frame = doc.frame();
    let (w, h) = frame.dimensions();
    let image_size = vec2(w as f32, h as f32);
    let fit = (((area.width() - 44.0) / image_size.x).min((area.height() - 44.0) / image_size.y))
        .clamp(0.00001, 8.0);
    let mut zoom = doc.zoom.unwrap_or(fit);
    if response.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            let adjusted = (zoom * (scroll / 420.0).exp()).clamp((fit * 0.5).min(0.03125), 48.0);
            if let Some(pointer) = response.hover_pos() {
                let origin = area.center() + doc.pan;
                doc.pan += (pointer - origin) * (1.0 - adjusted / zoom);
            }
            doc.zoom = Some(adjusted);
            zoom = adjusted;
        }
    }
    let pan_with_primary = tool == Tool::Pan || ui.input(|i| i.key_down(Key::Space));
    if response.dragged_by(egui::PointerButton::Middle)
        || (pan_with_primary && response.dragged_by(egui::PointerButton::Primary))
    {
        doc.pan += response.drag_delta();
    }
    let image = Rect::from_center_size(area.center() + doc.pan, image_size * zoom);
    let to_pixel = |screen: Pos2| {
        let p = (screen - image.min) / zoom;
        [
            (p.x.floor().max(0.0) as usize).min(w - 1),
            (p.y.floor().max(0.0) as usize).min(h - 1),
        ]
    };
    if tool != Tool::Polygon {
        doc.polygon_points.clear();
    }
    if !pan_with_primary && tool == Tool::Polygon {
        if response.clicked_by(egui::PointerButton::Primary) {
            if let Some(p) = response
                .interact_pointer_pos()
                .filter(|p| image.contains(*p))
                .map(to_pixel)
            {
                if doc.polygon_points.last() != Some(&p) {
                    doc.polygon_points.push(p);
                }
            }
        }
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            doc.polygon_points.clear();
        }
        if response.double_clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
            if let Ok(selection) = Selection::polygon(doc.polygon_points.clone()) {
                doc.set_roi(Some(selection));
                doc.polygon_points.clear();
            }
        }
    } else if !pan_with_primary && tool != Tool::Pan {
        let pressed = ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary));
        if pressed {
            doc.start = response
                .hover_pos()
                .filter(|p| image.contains(*p))
                .map(to_pixel);
            if let Some(start) = doc.start {
                doc.set_roi(Some(make_selection(tool, start, start)));
            }
        }
        if let Some(start) = doc.start {
            if let Some(pointer) = ui.input(|i| i.pointer.interact_pos()) {
                doc.set_roi(Some(make_selection(tool, start, to_pixel(pointer))));
            }
            if !ui.input(|i| i.pointer.primary_down()) {
                doc.start = None;
            }
        }
    } else {
        doc.start = None;
    }
    if response.hovered() {
        let cursor = if pan_with_primary {
            if response.dragged() {
                egui::CursorIcon::Grabbing
            } else {
                egui::CursorIcon::Grab
            }
        } else {
            egui::CursorIcon::Crosshair
        };
        ui.ctx().set_cursor_icon(cursor);
    }
    let texture_id = doc.texture(ui.ctx()).id();
    painter.rect_filled(image, 0.0, Color32::from_rgb(227, 236, 247));
    painter.image(
        texture_id,
        image,
        Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
        Color32::WHITE,
    );
    painter.rect_stroke(
        image.expand(1.0),
        0.0,
        Stroke::new(1.0_f32, Color32::from_rgb(175, 195, 219)),
        StrokeKind::Outside,
    );
    if doc.overlay_visible {
        let overlay_painter = painter.with_clip_rect(image);
        for entry in &doc.state.overlay {
            if entry.applies_to(doc.state.stack.axes(), doc.state.page) {
                draw_overlay(&overlay_painter, entry, image.min, zoom);
            }
        }
    }
    if let Some(roi) = &doc.state.roi {
        draw_selection(&painter, roi, image.min, zoom);
    }
    if tool == Tool::Polygon && !doc.polygon_points.is_empty() {
        let points: Vec<_> = doc
            .polygon_points
            .iter()
            .map(|p| image.min + vec2(p[0] as f32, p[1] as f32) * zoom)
            .collect();
        for pair in points.windows(2) {
            painter.line_segment([pair[0], pair[1]], Stroke::new(1.6_f32, ACCENT));
        }
        for p in points {
            painter.circle_filled(p, 3.5, ACCENT);
        }
    }
    let pixel = response
        .hover_pos()
        .filter(|p| image.contains(*p))
        .map(|p| {
            let [x, y] = to_pixel(p);
            ([x, y], doc.frame().value_at(x, y))
        });
    CanvasReadout {
        zoom: zoom * ui.ctx().pixels_per_point(),
        pixel,
    }
}

fn draw_overlay(
    painter: &egui::Painter,
    entry: &imagej_rust::roi_manager::Entry,
    origin: Pos2,
    zoom: f32,
) {
    let selection = &entry.selection;
    let origin = origin + vec2(entry.offset[0] as f32, entry.offset[1] as f32) * zoom;
    let color = entry
        .style
        .stroke
        .map(|[r, g, b, a]| Color32::from_rgba_unmultiplied(r, g, b, a))
        .unwrap_or(Color32::from_rgb(255, 184, 0));
    let width = entry
        .style
        .width
        .map(|w| if entry.style.scale_width { w * zoom } else { w })
        .unwrap_or(1.6);
    let stroke = Stroke::new(width, color);
    let fill = entry
        .style
        .fill
        .map(|[r, g, b, a]| Color32::from_rgba_unmultiplied(r, g, b, a));
    let draw_outline = fill.is_none() || entry.style.stroke.is_some();
    match selection {
        Selection::Polygon { points, .. } => {
            let vertices: Vec<_> = points
                .iter()
                .map(|p| origin + vec2(p[0] as f32, p[1] as f32) * zoom)
                .collect();
            if let Some(fill) = fill {
                fill_polygon(painter, &vertices, fill);
            }
            if draw_outline {
                for i in 0..vertices.len() {
                    painter.line_segment([vertices[i], vertices[(i + 1) % vertices.len()]], stroke);
                }
            }
        }
        Selection::Line { from, to } => {
            let at = |p: [usize; 2]| origin + vec2(p[0] as f32 + 0.5, p[1] as f32 + 0.5) * zoom;
            painter.line_segment([at(*from), at(*to)], stroke);
        }
        Selection::Rectangle(bounds) | Selection::Ellipse(bounds) => {
            let rect = Rect::from_min_max(
                origin + vec2(bounds.x.start as f32, bounds.y.start as f32) * zoom,
                origin + vec2(bounds.x.end as f32, bounds.y.end as f32) * zoom,
            );
            if matches!(selection, Selection::Ellipse(_)) {
                painter.add(egui::epaint::EllipseShape {
                    center: rect.center(),
                    radius: rect.size() / 2.0,
                    fill: fill.unwrap_or(Color32::TRANSPARENT),
                    stroke: if draw_outline { stroke } else { Stroke::NONE },
                });
            } else {
                if let Some(fill) = fill {
                    painter.rect_filled(rect, 0.0, fill);
                }
                if draw_outline {
                    painter.rect_stroke(rect, 0.0, stroke, StrokeKind::Inside);
                }
            }
        }
    }
}

/// Even-odd scan conversion supports concave and self-intersecting ImageJ polygons.
fn fill_polygon(painter: &egui::Painter, vertices: &[Pos2], color: Color32) {
    let clip = painter.clip_rect();
    let min_y = vertices
        .iter()
        .map(|p| p.y)
        .fold(f32::INFINITY, f32::min)
        .max(clip.top());
    let max_y = vertices
        .iter()
        .map(|p| p.y)
        .fold(f32::NEG_INFINITY, f32::max)
        .min(clip.bottom());
    let step = 1.0 / painter.ctx().pixels_per_point();
    let mut y = min_y;
    let mut mesh = egui::Mesh::default();
    let mut crossings = Vec::new();
    while y < max_y {
        let next = (y + step).min(max_y);
        let sample = (y + next) * 0.5;
        crossings.clear();
        for i in 0..vertices.len() {
            let a = vertices[i];
            let b = vertices[(i + 1) % vertices.len()];
            if (a.y <= sample && sample < b.y) || (b.y <= sample && sample < a.y) {
                crossings.push(a.x + (sample - a.y) * (b.x - a.x) / (b.y - a.y));
            }
        }
        crossings.sort_by(f32::total_cmp);
        for pair in crossings.chunks_exact(2) {
            let left = pair[0].max(clip.left());
            let right = pair[1].min(clip.right());
            if left < right {
                mesh.add_colored_rect(Rect::from_min_max(pos2(left, y), pos2(right, next)), color);
            }
        }
        y = next;
    }
    painter.add(egui::Shape::mesh(mesh));
}

#[cfg(test)]
mod overlay_render_tests {
    use super::*;

    #[test]
    fn concave_polygon_fill_has_no_spurious_triangles() {
        let ctx = egui::Context::default();
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            let painter = ctx
                .layer_painter(egui::LayerId::background())
                .with_clip_rect(Rect::from_min_max(pos2(0.0, 0.0), pos2(10.0, 10.0)));
            fill_polygon(
                &painter,
                &[
                    pos2(0.0, 0.0),
                    pos2(6.0, 0.0),
                    pos2(6.0, 2.0),
                    pos2(2.0, 2.0),
                    pos2(2.0, 6.0),
                    pos2(0.0, 6.0),
                ],
                Color32::BLUE,
            );
        });
        let mesh = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Mesh(mesh) => Some(mesh),
                _ => None,
            })
            .expect("polygon mesh");
        let area: f32 = mesh
            .indices
            .chunks_exact(3)
            .map(|tri| {
                let a = mesh.vertices[tri[0] as usize].pos;
                let b = mesh.vertices[tri[1] as usize].pos;
                let c = mesh.vertices[tri[2] as usize].pos;
                ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)).abs() / 2.0
            })
            .sum();
        assert!((area - 20.0).abs() < 0.01, "filled area: {area}");
    }
}

fn make_selection(tool: Tool, a: [usize; 2], b: [usize; 2]) -> Selection {
    match tool {
        Tool::Rectangle => Selection::Rectangle(Bounds::between(a, b)),
        Tool::Ellipse => Selection::Ellipse(Bounds::between(a, b)),
        Tool::Line => Selection::Line { from: a, to: b },
        Tool::Pan | Tool::Polygon => unreachable!(),
    }
}

fn draw_selection(painter: &egui::Painter, selection: &Selection, origin: Pos2, zoom: f32) {
    let stroke = Stroke::new(1.6_f32, Color32::from_rgb(70, 151, 255));
    let fill = Color32::from_rgba_unmultiplied(52, 126, 237, 29);
    if let Selection::Polygon { points, .. } = selection {
        let vertices: Vec<_> = points
            .iter()
            .map(|p| origin + vec2(p[0] as f32, p[1] as f32) * zoom)
            .collect();
        for i in 0..vertices.len() {
            painter.line_segment([vertices[i], vertices[(i + 1) % vertices.len()]], stroke);
        }
        for p in vertices {
            painter.circle_filled(p, 3.0, ACCENT);
        }
    } else if let Selection::Line { from, to } = selection {
        let center = |p: [usize; 2]| origin + vec2(p[0] as f32 + 0.5, p[1] as f32 + 0.5) * zoom;
        painter.line_segment([center(*from), center(*to)], stroke);
        for endpoint in [*from, *to] {
            painter.circle_filled(center(endpoint), 3.5, ACCENT);
        }
    } else if let Some(bounds) = selection.bounds() {
        let screen = Rect::from_min_max(
            origin + vec2(bounds.x.start as f32, bounds.y.start as f32) * zoom,
            origin + vec2(bounds.x.end as f32, bounds.y.end as f32) * zoom,
        );
        if matches!(selection, Selection::Ellipse(_)) {
            painter.add(egui::epaint::EllipseShape {
                center: screen.center(),
                radius: screen.size() / 2.0,
                fill,
                stroke,
            });
        } else {
            painter.rect(screen, 0.0, fill, stroke, StrokeKind::Inside);
        }
        for corner in [
            screen.left_top(),
            screen.right_top(),
            screen.left_bottom(),
            screen.right_bottom(),
        ] {
            painter.rect_filled(
                Rect::from_center_size(corner, Vec2::splat(5.0)),
                1.0,
                ACCENT,
            );
        }
    }
}

pub fn draw_grid(painter: &egui::Painter, area: Rect) {
    painter.rect_filled(area, 0.0, CANVAS);
    let ink = Color32::from_rgb(216, 228, 244);
    for y in (area.top() as i32 + 13..area.bottom() as i32).step_by(24) {
        for x in (area.left() as i32 + 13..area.right() as i32).step_by(24) {
            painter.circle_filled(pos2(x as f32, y as f32), 0.75, ink);
        }
    }
}

pub fn draw_histogram(ui: &mut Ui, histogram: &Histogram) {
    let (response, painter) = ui.allocate_painter(vec2(ui.available_width(), 92.0), Sense::hover());
    let r = response.rect;
    painter.rect_filled(r, 5.0, CANVAS);
    let baseline = r.bottom() - 16.0;
    let max = (*histogram.bins.iter().max().unwrap_or(&1)).max(1) as f32;
    let plot = Rect::from_min_max(r.min + vec2(8.0, 8.0), pos2(r.right() - 8.0, baseline));
    let bar = plot.width() / 256.0;
    for (bin, n) in histogram.bins.iter().enumerate().filter(|&(_, n)| *n != 0) {
        let x = plot.left() + bar * bin as f32;
        let height = (plot.height() * *n as f32 / max).max(1.0);
        painter.rect_filled(
            Rect::from_min_size(pos2(x, baseline - height), vec2(bar.max(1.0), height)),
            0.0,
            ACCENT,
        );
    }
    let labels = [
        (plot.left(), egui::Align2::LEFT_BOTTOM, histogram.min),
        (plot.right(), egui::Align2::RIGHT_BOTTOM, histogram.max),
    ];
    for (x, align, value) in labels {
        painter.text(
            pos2(x, r.bottom() - 2.0),
            align,
            short_number(value),
            FontId::monospace(10.0),
            SUBTLE,
        );
    }
    if let Some(pointer) = response.hover_pos().filter(|p| plot.contains(*p)) {
        let index = (((pointer.x - plot.left()) / bar).floor() as usize).min(255);
        response.on_hover_text(format!(
            "第 {} 组 · {} 个像素",
            index, histogram.bins[index]
        ));
    }
}

pub fn short_number(value: f64) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    if !value.is_finite() {
        return value.to_string();
    }
    if value.abs() >= 1e7 || value.abs() < 0.001 {
        return format!("{value:.3e}");
    }
    let s = format!("{value:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}
