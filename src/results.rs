use eframe::egui::{self, Grid, RichText, ScrollArea, Ui};
use imagej_rust::{
    analysis::{Particle, Stats, Threshold},
    image_file::{self, FileResult},
    model::{Bounds, Calibration, Frame, Selection},
};
use std::{io::Write, path::Path};

use crate::workspace::{ACCENT, SUBTLE, short_number};

pub struct Row {
    pub image: String,
    pub slice: usize,
    pub kind: &'static str,
    pub count: Option<usize>,
    pub area: Option<f64>,
    pub length: Option<f64>,
    pub perimeter: Option<f64>,
    pub perimeter_unit: Option<String>,
    pub circularity: Option<f64>,
    pub solidity: Option<f64>,
    pub feret: Option<f64>,
    pub feret_unit: Option<String>,
    pub feret_coordinate_unit: Option<String>,
    pub feret_x: Option<f64>,
    pub feret_y: Option<f64>,
    pub feret_angle: Option<f64>,
    pub min_feret: Option<f64>,
    pub major: Option<f64>,
    pub minor: Option<f64>,
    pub ellipse_angle: Option<f64>,
    pub aspect_ratio: Option<f64>,
    pub roundness: Option<f64>,
    pub mean: Option<f64>,
    pub std_dev: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub raw_int_den: Option<f64>,
    pub int_den: Option<f64>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub xm: Option<f64>,
    pub ym: Option<f64>,
    pub skewness: Option<f64>,
    pub kurtosis: Option<f64>,
    pub median: Option<f64>,
    pub mode: Option<f64>,
    pub area_fraction: Option<f64>,
    pub fraction_threshold: Option<Threshold>,
    pub unit: String,
    pub threshold: Option<Threshold>,
    pub selection_name: Option<String>,
    pub bounds_x: Option<f64>,
    pub bounds_y: Option<f64>,
    pub bounds_width: Option<f64>,
    pub bounds_height: Option<f64>,
}

pub struct ParticleSummary {
    pub image: String,
    pub slice: usize,
    pub unit: String,
    pub count: usize,
    pub total_area: f64,
    pub average_size: Option<f64>,
    pub area_percent: f64,
    pub mean: Option<f64>,
    pub perimeter: Option<f64>,
    pub circularity: Option<f64>,
    pub integrated_density: Option<f64>,
    pub median: Option<f64>,
    pub mode: Option<f64>,
    pub skewness: Option<f64>,
    pub kurtosis: Option<f64>,
    pub solidity: Option<f64>,
    pub feret: Option<f64>,
    pub feret_x: Option<f64>,
    pub feret_y: Option<f64>,
    pub feret_angle: Option<f64>,
    pub min_feret: Option<f64>,
    pub major: Option<f64>,
    pub minor: Option<f64>,
    pub ellipse_angle: Option<f64>,
}

impl ParticleSummary {
    pub fn new(
        image: &str,
        slice: usize,
        scale: &Calibration,
        region_pixels: usize,
        rows: &[Row],
    ) -> Self {
        // ImageJ's summary reads each results column as 32-bit floats.
        let mean = |values: Vec<f64>| -> Option<f64> {
            let values: Vec<_> = values
                .into_iter()
                .map(|v| v as f32)
                .filter(|v| v.is_finite())
                .collect();
            (!values.is_empty())
                .then(|| values.iter().map(|v| *v as f64).sum::<f64>() / values.len() as f64)
        };
        let total_area: f64 = rows
            .iter()
            .filter_map(|row| row.area)
            .map(|v| v as f32 as f64)
            .sum();
        let count = rows.len();
        Self {
            image: image.to_owned(),
            slice: slice + 1,
            unit: scale.unit.clone(),
            count,
            total_area,
            average_size: (count > 0).then(|| total_area / count as f64),
            area_percent: total_area * 100.0 / scale.area(region_pixels),
            mean: mean(rows.iter().filter_map(|row| row.mean).collect()),
            perimeter: mean(rows.iter().filter_map(|row| row.perimeter).collect()),
            circularity: mean(rows.iter().filter_map(|row| row.circularity).collect()),
            integrated_density: mean(rows.iter().filter_map(|row| row.int_den).collect()),
            median: mean(rows.iter().filter_map(|row| row.median).collect()),
            mode: mean(rows.iter().filter_map(|row| row.mode).collect()),
            skewness: mean(rows.iter().filter_map(|row| row.skewness).collect()),
            kurtosis: mean(rows.iter().filter_map(|row| row.kurtosis).collect()),
            solidity: mean(rows.iter().filter_map(|row| row.solidity).collect()),
            feret: mean(rows.iter().filter_map(|row| row.feret).collect()),
            feret_x: mean(rows.iter().filter_map(|row| row.feret_x).collect()),
            feret_y: mean(rows.iter().filter_map(|row| row.feret_y).collect()),
            feret_angle: mean(rows.iter().filter_map(|row| row.feret_angle).collect()),
            min_feret: mean(rows.iter().filter_map(|row| row.min_feret).collect()),
            major: mean(rows.iter().filter_map(|row| row.major).collect()),
            minor: mean(rows.iter().filter_map(|row| row.minor).collect()),
            ellipse_angle: mean(rows.iter().filter_map(|row| row.ellipse_angle).collect()),
        }
    }

    fn cells(&self, number: fn(f64) -> String) -> [String; 24] {
        let fmt = |v: Option<f64>| v.map(number).unwrap_or_default();
        [
            self.image.clone(),
            self.slice.to_string(),
            self.count.to_string(),
            number(self.total_area),
            fmt(self.average_size),
            number(self.area_percent),
            fmt(self.mean),
            fmt(self.perimeter),
            fmt(self.circularity),
            fmt(self.integrated_density),
            self.unit.clone(),
            fmt(self.median),
            fmt(self.mode),
            fmt(self.skewness),
            fmt(self.kurtosis),
            fmt(self.solidity),
            fmt(self.feret),
            fmt(self.feret_x),
            fmt(self.feret_y),
            fmt(self.feret_angle),
            fmt(self.min_feret),
            fmt(self.major),
            fmt(self.minor),
            fmt(self.ellipse_angle),
        ]
    }
}

pub fn summary_table(ui: &mut Ui, summaries: &[ParticleSummary]) {
    ScrollArea::both()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            Grid::new("particle_summary")
                .striped(true)
                .spacing([14.0, 6.0])
                .show(ui, |ui| {
                    for h in [
                        "图像",
                        "切片",
                        "颗粒数",
                        "总面积",
                        "平均面积",
                        "面积占比 (%)",
                        "均值",
                        "周长",
                        "圆度",
                        "积分密度",
                        "单位",
                        "中位数",
                        "众数",
                        "偏度",
                        "超额峰度",
                        "实度",
                        "最大费雷特径",
                        "费雷特起点 X",
                        "费雷特起点 Y",
                        "费雷特角度",
                        "最小费雷特径",
                        "椭圆长轴",
                        "椭圆短轴",
                        "椭圆角度",
                    ] {
                        ui.label(RichText::new(h).strong());
                    }
                    ui.end_row();
                    for summary in summaries {
                        for value in summary.cells(short_number) {
                            ui.label(value);
                        }
                        ui.end_row();
                    }
                });
        });
}

pub fn save_summaries(path: &Path, summaries: &[ParticleSummary]) -> FileResult<()> {
    image_file::write_file(path, |file| {
        file.write_all("\u{feff}".as_bytes())?;
        let mut writer = csv::Writer::from_writer(file);
        writer.write_record([
            "Image",
            "Slice",
            "Count",
            "Total Area",
            "Average Size",
            "%Area",
            "Mean",
            "Perim.",
            "Circ.",
            "IntDen",
            "Unit",
            "Median",
            "Mode",
            "Skew",
            "Kurt",
            "Solidity",
            "Feret",
            "FeretX",
            "FeretY",
            "FeretAngle",
            "MinFeret",
            "Major",
            "Minor",
            "Angle",
        ])?;
        for summary in summaries {
            let mut cells = summary.cells(|v| v.to_string());
            for i in [0, 10] {
                if cells[i].trim_start().starts_with(['=', '+', '-', '@']) {
                    cells[i].insert(0, '\'');
                }
            }
            writer.write_record(cells)?;
        }
        writer.flush()?;
        Ok(())
    })
}

impl Row {
    fn base(image: &str, slice: usize, kind: &'static str, scale: &Calibration) -> Self {
        Self {
            image: image.to_owned(),
            slice: slice + 1,
            kind,
            count: None,
            area: None,
            length: None,
            perimeter: None,
            perimeter_unit: None,
            circularity: None,
            solidity: None,
            feret: None,
            feret_unit: None,
            feret_coordinate_unit: None,
            feret_x: None,
            feret_y: None,
            feret_angle: None,
            min_feret: None,
            major: None,
            minor: None,
            ellipse_angle: None,
            aspect_ratio: None,
            roundness: None,
            mean: None,
            std_dev: None,
            min: None,
            max: None,
            raw_int_den: None,
            int_den: None,
            x: None,
            y: None,
            xm: None,
            ym: None,
            skewness: None,
            kurtosis: None,
            median: None,
            mode: None,
            area_fraction: None,
            fraction_threshold: None,
            unit: scale.unit.clone(),
            threshold: None,
            selection_name: None,
            bounds_x: None,
            bounds_y: None,
            bounds_width: None,
            bounds_height: None,
        }
    }

    pub fn with_bounds(mut self, bounds: &Bounds, scale: &Calibration) -> Self {
        self.bounds_x = Some(bounds.x.start as f64 * scale.pixel_width);
        self.bounds_y = Some(bounds.y.start as f64 * scale.pixel_height);
        self.bounds_width = Some(bounds.width() as f64 * scale.pixel_width);
        self.bounds_height = Some(bounds.height() as f64 * scale.pixel_height);
        self
    }

    pub fn with_region_geometry(
        mut self,
        frame: &Frame,
        roi: Option<&Selection>,
        scale: &Calibration,
        threshold: Option<Threshold>,
    ) -> Self {
        let Some(geometry) = imagej_rust::analysis::region_geometry(
            frame,
            roi,
            scale,
            threshold,
            self.count.unwrap(),
        ) else {
            return self;
        };
        let psize = if ((scale.pixel_width - scale.pixel_height).abs() / scale.pixel_width) < 0.01 {
            scale.pixel_width
        } else {
            0.0
        };
        let major = geometry.ellipse.major * psize;
        let minor = geometry.ellipse.minor * psize;
        let area = self.area.unwrap();
        self.perimeter = Some(geometry.perimeter);
        self.perimeter_unit = Some(if roi.is_none_or(|region| region.bounds().is_none()) {
            "px".to_owned()
        } else {
            scale.unit.clone()
        });
        self.feret_unit = self.perimeter_unit.clone();
        self.feret_coordinate_unit = Some(if matches!(roi, Some(Selection::Ellipse(_))) {
            scale.unit.clone()
        } else {
            "px".to_owned()
        });
        self.solidity = Some(geometry.shape.solidity);
        self.feret = Some(geometry.shape.feret);
        self.feret_x = Some(geometry.shape.feret_x);
        self.feret_y = Some(geometry.shape.feret_y);
        self.feret_angle = Some(geometry.shape.feret_angle);
        self.min_feret = Some(geometry.shape.min_feret);
        self.circularity = Some(if geometry.perimeter == 0.0 {
            0.0
        } else {
            (4.0 * std::f64::consts::PI * area / geometry.perimeter.powi(2)).min(1.0)
        });
        self.major = Some(major);
        self.minor = Some(minor);
        self.ellipse_angle = Some(geometry.ellipse.angle);
        self.aspect_ratio = Some(major / minor);
        self.roundness = Some(4.0 * area / (std::f64::consts::PI * major * major));
        self.x = Some(geometry.ellipse.center[0] * scale.pixel_width);
        self.y = Some(geometry.ellipse.center[1] * scale.pixel_height);
        self
    }

    pub fn region(
        image: &str,
        slice: usize,
        kind: &'static str,
        scale: &Calibration,
        stats: Stats,
        threshold: Option<Threshold>,
    ) -> Self {
        Self {
            count: Some(stats.count),
            area: Some(scale.area(stats.count)),
            mean: Some(stats.mean),
            std_dev: Some(stats.std_dev),
            min: Some(stats.min),
            max: Some(stats.max),
            raw_int_den: Some(stats.sum),
            int_den: Some(scale.area(stats.count) * stats.mean),
            x: Some(stats.centroid[0] * scale.pixel_width),
            y: Some(stats.centroid[1] * scale.pixel_height),
            xm: Some(stats.center_of_mass[0] * scale.pixel_width),
            ym: Some(stats.center_of_mass[1] * scale.pixel_height),
            skewness: Some(stats.skewness),
            kurtosis: Some(stats.kurtosis),
            median: stats.median,
            mode: stats.mode,
            area_fraction: stats.area_fraction,
            fraction_threshold: stats.fraction_threshold,
            threshold,
            ..Self::base(image, slice, kind, scale)
        }
    }

    pub fn line(
        image: &str,
        slice: usize,
        scale: &Calibration,
        from: [usize; 2],
        to: [usize; 2],
    ) -> Self {
        Self {
            length: Some(scale.length(from, to)),
            bounds_x: Some(from[0].min(to[0]) as f64 * scale.pixel_width),
            bounds_y: Some(from[1].min(to[1]) as f64 * scale.pixel_height),
            bounds_width: Some((from[0].abs_diff(to[0]) + 1) as f64 * scale.pixel_width),
            bounds_height: Some((from[1].abs_diff(to[1]) + 1) as f64 * scale.pixel_height),
            ..Self::base(image, slice, "Line", scale)
        }
    }

    pub fn particle(
        image: &str,
        slice: usize,
        scale: &Calibration,
        particle: Particle,
        threshold: Threshold,
        maximum_circularity: f64,
    ) -> Self {
        let shape = imagej_rust::particle_shape::shape_measurements(
            &particle.outline,
            particle.count,
            scale.pixel_width,
            scale.pixel_height,
        );
        let bounds = Bounds {
            x: particle.outline.iter().map(|point| point[0]).min().unwrap()
                ..particle.outline.iter().map(|point| point[0]).max().unwrap(),
            y: particle.outline.iter().map(|point| point[1]).min().unwrap()
                ..particle.outline.iter().map(|point| point[1]).max().unwrap(),
        };
        let pixel_size =
            if ((scale.pixel_width - scale.pixel_height).abs() / scale.pixel_width) < 0.01 {
                scale.pixel_width
            } else {
                0.0
            };
        let major = particle.ellipse.major * pixel_size;
        let minor = particle.ellipse.minor * pixel_size;
        let perimeter = particle
            .perimeter
            .length(scale.pixel_width, scale.pixel_height);
        let mut circularity = if perimeter == 0.0 {
            0.0
        } else {
            (4.0 * std::f64::consts::PI * scale.area(particle.count) / perimeter.powi(2)).min(1.0)
        };
        if maximum_circularity > 1.0 && circularity == 1.0 {
            circularity = if perimeter == 0.0 {
                0.0
            } else {
                4.0 * std::f64::consts::PI * (particle.count as f64 / perimeter.powi(2))
            };
        }
        Self {
            count: Some(particle.count),
            area: Some(scale.area(particle.count)),
            perimeter: Some(perimeter),
            perimeter_unit: Some(scale.unit.clone()),
            circularity: Some(circularity),
            solidity: Some(shape.solidity),
            feret: Some(shape.feret),
            feret_unit: Some(scale.unit.clone()),
            feret_coordinate_unit: Some("px".into()),
            feret_x: Some(shape.feret_x),
            feret_y: Some(shape.feret_y),
            feret_angle: Some(shape.feret_angle),
            min_feret: Some(shape.min_feret),
            major: Some(major),
            minor: Some(minor),
            ellipse_angle: Some(particle.ellipse.angle),
            aspect_ratio: Some(major / minor),
            roundness: Some(
                4.0 * scale.area(particle.count) / (std::f64::consts::PI * major * major),
            ),
            mean: Some(particle.mean),
            std_dev: Some(particle.std_dev),
            min: Some(particle.min),
            max: Some(particle.max),
            raw_int_den: Some(particle.sum),
            int_den: Some(scale.area(particle.count) * particle.mean),
            x: Some(particle.ellipse.center[0] * scale.pixel_width),
            y: Some(particle.ellipse.center[1] * scale.pixel_height),
            xm: Some(particle.center_of_mass[0] * scale.pixel_width),
            ym: Some(particle.center_of_mass[1] * scale.pixel_height),
            skewness: Some(particle.skewness),
            kurtosis: Some(particle.kurtosis),
            median: Some(particle.median),
            mode: Some(particle.mode),
            threshold: Some(threshold),
            ..Self::base(image, slice, "Particle", scale)
        }
        .with_bounds(&bounds, scale)
    }

    fn cells(&self, number: fn(f64) -> String) -> [String; 48] {
        let convert = |value: Option<f64>| value.map(number).unwrap_or_default();
        [
            self.image.clone(),
            self.slice.to_string(),
            self.kind.to_owned(),
            self.count.map(|v| v.to_string()).unwrap_or_default(),
            convert(self.area),
            convert(self.length),
            convert(self.mean),
            convert(self.std_dev),
            convert(self.min),
            convert(self.max),
            convert(self.raw_int_den),
            convert(self.x),
            convert(self.y),
            self.unit.clone(),
            if self.area.is_some() {
                format!("{}^2", self.unit)
            } else {
                String::new()
            },
            convert(self.threshold.map(|t| t.low)),
            convert(self.threshold.map(|t| t.high)),
            self.selection_name.clone().unwrap_or_default(),
            convert(self.xm),
            convert(self.ym),
            convert(self.skewness),
            convert(self.kurtosis),
            convert(self.median),
            convert(self.mode),
            convert(self.int_den),
            convert(self.area_fraction),
            convert(self.fraction_threshold.map(|t| t.low)),
            convert(self.fraction_threshold.map(|t| t.high)),
            convert(self.perimeter),
            convert(self.circularity),
            convert(self.solidity),
            convert(self.feret),
            convert(self.feret_x),
            convert(self.feret_y),
            convert(self.feret_angle),
            convert(self.min_feret),
            convert(self.major),
            convert(self.minor),
            convert(self.ellipse_angle),
            convert(self.aspect_ratio),
            convert(self.roundness),
            convert(self.bounds_x),
            convert(self.bounds_y),
            convert(self.bounds_width),
            convert(self.bounds_height),
            self.perimeter_unit.clone().unwrap_or_default(),
            self.feret_unit.clone().unwrap_or_default(),
            self.feret_coordinate_unit.clone().unwrap_or_default(),
        ]
    }

    fn kind_label(&self) -> &'static str {
        match self.kind {
            "Image" => "整张切片",
            "Rectangle" => "矩形选区",
            "Ellipse" => "椭圆选区",
            "Line" => "直线",
            "Particle" => "颗粒",
            _ => self.kind,
        }
    }
}

const CSV_HEADERS: [&str; 48] = [
    "Image",
    "Slice",
    "Type",
    "Pixels",
    "Area",
    "Length",
    "Mean",
    "StdDev",
    "Min",
    "Max",
    "RawIntDen",
    "X",
    "Y",
    "Unit",
    "Area unit",
    "Threshold min",
    "Threshold max",
    "Selection",
    "XM",
    "YM",
    "Skew",
    "Kurt",
    "Median",
    "Mode",
    "IntDen",
    "%Area",
    "Area threshold min",
    "Area threshold max",
    "Perim.",
    "Circ.",
    "Solidity",
    "Feret",
    "FeretX",
    "FeretY",
    "FeretAngle",
    "MinFeret",
    "Major",
    "Minor",
    "Angle",
    "AR",
    "Round",
    "BX",
    "BY",
    "Width",
    "Height",
    "Perimeter unit",
    "Feret unit",
    "Feret coordinate unit",
];
const TABLE_HEADERS: [&str; 48] = [
    "图像",
    "切片",
    "类型",
    "像素数",
    "面积",
    "长度",
    "均值",
    "标准差",
    "最小值",
    "最大值",
    "原始积分密度",
    "X",
    "Y",
    "单位",
    "面积单位",
    "阈值下限",
    "阈值上限",
    "选区名称",
    "重心 X",
    "重心 Y",
    "偏度",
    "超额峰度",
    "中位数",
    "众数",
    "积分密度",
    "面积占比 (%)",
    "占比阈值下限",
    "占比阈值上限",
    "周长",
    "圆度",
    "实度",
    "最大费雷特径",
    "费雷特起点 X",
    "费雷特起点 Y",
    "费雷特角度（度）",
    "最小费雷特径",
    "椭圆长轴",
    "椭圆短轴",
    "椭圆角度（度）",
    "长宽比",
    "圆整度",
    "边界 X",
    "边界 Y",
    "边界宽度",
    "边界高度",
    "周长单位",
    "费雷特径单位",
    "费雷特起点单位",
];

pub fn table(ui: &mut Ui, entries: &[Row]) {
    if entries.is_empty() {
        ui.label(RichText::new("点击「测量」添加结果。").color(SUBTLE));
        return;
    }
    ScrollArea::both()
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show(ui, |ui| {
            Grid::new("results_table")
                .spacing([14.0, 6.0])
                .striped(true)
                .show(ui, |ui| {
                    ui.label(RichText::new("#").color(ACCENT).strong());
                    for header in TABLE_HEADERS {
                        ui.label(RichText::new(header).strong());
                    }
                    ui.end_row();
                    for (i, row) in entries.iter().enumerate() {
                        ui.monospace((i + 1).to_string());
                        for (j, value) in row.cells(short_number).into_iter().enumerate() {
                            if j == 0 {
                                ui.add(egui::Label::new(value.clone()).truncate())
                                    .on_hover_text(value);
                            } else if j == 2 {
                                ui.label(row.kind_label());
                            } else {
                                ui.monospace(value);
                            }
                        }
                        ui.end_row();
                    }
                });
        });
}

pub fn save(path: &Path, rows: &[Row]) -> FileResult<()> {
    image_file::write_file(path, |file| {
        file.write_all("\u{feff}".as_bytes())?;
        let mut writer = csv::Writer::from_writer(file);
        writer.write_record(CSV_HEADERS)?;
        for row in rows {
            let mut cells = row.cells(|v| v.to_string());
            // File names and calibration units are untrusted spreadsheet text.
            for i in [0, 13, 14, 17, 45, 46, 47] {
                if cells[i].trim_start().starts_with(['=', '+', '-', '@']) {
                    cells[i].insert(0, '\'');
                }
            }
            writer.write_record(cells)?;
        }
        writer.flush()?;
        Ok(())
    })
}

pub fn save_profile(path: &Path, profile: &crate::app::Profile) -> FileResult<()> {
    image_file::write_file(path, |file| {
        file.write_all("\u{feff}".as_bytes())?;
        let mut writer = csv::Writer::from_writer(file);
        writer.write_record([profile.axis_column, "Value", "Unit"])?;
        let mut unit = profile.unit.clone();
        if unit.trim_start().starts_with(['=', '+', '-', '@']) {
            unit.insert(0, '\'');
        }
        for (distance, value) in &profile.samples {
            writer.write_record([distance.to_string(), value.to_string(), unit.clone()])?;
        }
        writer.flush()?;
        Ok(())
    })
}
