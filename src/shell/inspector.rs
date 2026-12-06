use eframe::egui::{self, Button, RichText, Ui};
use imagej_rust::{analysis::Threshold, model::Selection};

use crate::{
    app::{Action, App, ParticleOutput},
    workspace::{self, ACCENT, Document, SUBTLE, short_number},
};

pub(super) fn adjust(
    ui: &mut Ui,
    doc: &mut Document,
    dark: &mut bool,
    action: &mut Option<Action>,
) {
    ui.heading("直方图");
    let roi = doc.state.roi.as_ref().and_then(Selection::bounds).is_some();
    ui.label(RichText::new(if roi { "当前选区" } else { "当前切片" }).color(SUBTLE));
    if let Some((_, hist)) = doc.summary() {
        workspace::draw_histogram(ui, hist);
    } else {
        ui.label("没有可统计的有限像素值。");
    }
    ui.add_space(5.0);
    ui.separator();
    let color = doc.frame().pixels().is_color();
    ui.heading("显示范围");
    if doc.state.stack.axes().channels > 1 && !color {
        let mut composite = doc.composite;
        if ui.checkbox(&mut composite, "复合显示多通道").changed() {
            doc.set_composite(composite);
        }
    }
    if color {
        ui.label(RichText::new("RGB 按原始通道值显示。").color(SUBTLE));
    } else if doc.composite {
        let axes = doc.state.stack.axes();
        let channel = axes.coordinates(doc.state.page).expect("valid page")[0];
        let mut changed = false;
        ui.label("参与显示的通道");
        ui.horizontal_wrapped(|ui| {
            for (i, style) in doc.composite_channels.iter_mut().enumerate() {
                changed |= ui
                    .checkbox(&mut style.enabled, format!("C{}", i + 1))
                    .changed();
            }
        });
        if let Some(style) = doc.composite_channels.get_mut(channel) {
            ui.label(format!("当前通道 C{}", channel + 1));
            egui::ComboBox::from_id_salt("composite_lut")
                .selected_text(style.lut.label())
                .show_ui(ui, |ui| {
                    for lut in imagej_rust::lut::Lut::ALL {
                        changed |= ui
                            .selectable_value(&mut style.lut, lut, lut.label())
                            .changed();
                    }
                });
            let gap = ((style.display[1] - style.display[0]).abs() * 0.000001).max(1e-9);
            let black_max = style.display[1] - gap;
            ui.horizontal(|ui| {
                ui.label("黑点");
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut style.display[0])
                            .speed(0.1)
                            .range(-f64::MAX..=black_max),
                    )
                    .changed();
            });
            let white_min = style.display[0] + gap;
            ui.horizontal(|ui| {
                ui.label("白点");
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut style.display[1])
                            .speed(0.1)
                            .range(white_min..=f64::MAX),
                    )
                    .changed();
            });
        }
        if changed {
            doc.invalidate_display();
        }
        ui.label(
            RichText::new(
                "测量使用当前通道的原始像素；颜色与范围可随 TIFF 保存，通道开关仅本程序保留。",
            )
            .color(SUBTLE),
        );
    } else {
        let domain = doc.domain;
        let max = if domain[0] == domain[1] {
            domain[1] + (domain[0].abs() * 0.0001).max(1.0)
        } else {
            domain[1]
        };
        let mut d = doc.display;
        let gap = (max - domain[0]).max(0.00001) / 10000.0;
        let mut changed = false;
        egui::Grid::new("display_range")
            .num_columns(2)
            .show(ui, |ui| {
                ui.label("黑点");
                let black = domain[0]..=(d[1] - gap);
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut d[0])
                            .speed((gap * 10.0).max(0.00001))
                            .range(black),
                    )
                    .changed();
                ui.end_row();
                ui.label("白点");
                let white = (d[0] + gap)..=max;
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut d[1])
                            .speed((gap * 10.0).max(0.00001))
                            .range(white),
                    )
                    .changed();
                ui.end_row();
            });
        if ui.small_button("重置显示范围").clicked() {
            d = [domain[0], max];
            changed = true;
        }
        if changed {
            doc.display = d;
            doc.invalidate_display();
        }
        ui.label("颜色查找表");
        let mut lut = doc.state.lut;
        egui::ComboBox::from_id_salt("display_lut")
            .selected_text(lut.label())
            .show_ui(ui, |ui| {
                for candidate in imagej_rust::lut::Lut::ALL {
                    ui.selectable_value(&mut lut, candidate, candidate.label());
                }
            });
        if lut != doc.state.lut {
            doc.set_lut(lut);
        }
        ui.horizontal(|ui| {
            if ui.small_button("导入 LUT").clicked() {
                *action = Some(Action::ImportLut);
            }
            if ui.small_button("导出 LUT").clicked() {
                *action = Some(Action::ExportLut);
            }
            if ui.small_button("反转 LUT").clicked() {
                *action = Some(Action::InvertLut);
            }
        });
        ui.label(
            RichText::new("TIFF 保留颜色查找表，显示范围仅用于预览。")
                .size(12.0)
                .color(SUBTLE),
        );
    }
    ui.add_space(5.0);
    ui.separator();
    ui.heading("阈值");
    ui.checkbox(dark, "自动阈值选择暗目标");
    ui.horizontal(|ui| {
        let mut enabled = doc.threshold.is_some();
        if ui.checkbox(&mut enabled, "叠加显示").changed() {
            doc.threshold = enabled.then_some(Threshold {
                low: doc.domain[0],
                high: doc.domain[1],
            });
            doc.invalidate_display();
        }
        if ui.button("自动（Otsu）").clicked() {
            *action = Some(Action::AutoThreshold);
        }
    });
    if ui.button("自动（均值法）").clicked() {
        *action = Some(Action::MeanThreshold);
    }
    ui.menu_button("更多自动阈值", |ui| {
        for method in imagej_rust::auto_threshold::Method::ALL {
            if ui.button(method.label()).clicked() {
                *action = Some(Action::OtherThreshold(method));
                ui.close();
            }
        }
    });
    if let Some(mut t) = doc.threshold {
        let domain = doc.domain;
        let speed = ((domain[1] - domain[0]) / 700.0).max(0.00001);
        let mut changed = false;
        egui::Grid::new("threshold_range")
            .num_columns(2)
            .show(ui, |ui| {
                ui.label("下限");
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut t.low)
                            .speed(speed)
                            .range(domain[0]..=t.high),
                    )
                    .changed();
                ui.end_row();
                ui.label("上限");
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut t.high)
                            .speed(speed)
                            .range(t.low..=domain[1]),
                    )
                    .changed();
                ui.end_row();
            });
        if changed {
            doc.threshold = Some(t);
            doc.invalidate_display();
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .button("新建掩膜")
                .on_hover_text("对整张当前切片生成二值掩膜")
                .clicked()
            {
                *action = Some(Action::Mask);
            }
            if ui.small_button("清除阈值").clicked() {
                *action = Some(Action::ResetThreshold);
            }
        });
    }
}

pub(super) fn analyze(ui: &mut Ui, app: &mut App, action: &mut Option<Action>) {
    let doc = &mut app.docs[app.active];
    ui.heading("测量");
    ui.checkbox(
        &mut app.limit_measurement_to_threshold,
        "仅统计阈值范围内的像素",
    );
    let unit = doc.state.stack.scale.unit.clone();
    if let Some(Selection::Line { from, to }) = doc.state.roi {
        let length = doc.state.stack.scale.length(from, to);
        ui.label(
            RichText::new(format!("{} {unit}", short_number(length)))
                .size(21.0)
                .color(ACCENT),
        );
        ui.label(RichText::new("线长").color(SUBTLE));
        ui.checkbox(&mut app.profile_interpolate, "直线剖面使用双线性插值");
        if ui.button("绘制灰度剖面").clicked() {
            *action = Some(Action::Profile);
        }
    } else {
        let kind = match doc.state.roi {
            Some(Selection::Rectangle(_)) => "矩形选区",
            Some(Selection::Ellipse(_)) => "椭圆选区",
            Some(Selection::Polygon { .. }) => "多边形选区",
            _ => "整张切片",
        };
        ui.label(RichText::new(kind).color(SUBTLE));
        let scale = doc.state.stack.scale.clone();
        let stats = if app.limit_measurement_to_threshold {
            doc.threshold.and_then(|threshold| {
                imagej_rust::analysis::measure_with_threshold(
                    doc.frame(),
                    doc.state.roi.as_ref(),
                    Some(threshold),
                )
            })
        } else {
            doc.summary().map(|(stats, _)| *stats)
        };
        if let Some(stats) = stats {
            egui::Grid::new("stat_grid")
                .spacing([20.0, 6.0])
                .striped(true)
                .show(ui, |ui| {
                    for (label, value) in [
                        ("像素数", stats.count.to_string()),
                        (
                            "面积",
                            format!("{} {unit}²", short_number(scale.area(stats.count))),
                        ),
                        ("均值", short_number(stats.mean)),
                        ("标准差", short_number(stats.std_dev)),
                        ("最小值", short_number(stats.min)),
                        ("最大值", short_number(stats.max)),
                    ] {
                        ui.label(label);
                        ui.monospace(value);
                        ui.end_row();
                    }
                });
        } else if app.limit_measurement_to_threshold {
            ui.label(
                RichText::new(if doc.threshold.is_none() {
                    "请先设置阈值。"
                } else {
                    "阈值范围内没有有效像素。"
                })
                .color(SUBTLE),
            );
        }
    }
    if matches!(doc.state.roi, Some(Selection::Rectangle(_))) {
        ui.horizontal(|ui| {
            if ui.button("水平平均剖面").clicked() {
                *action = Some(Action::RectangleProfile(
                    imagej_rust::analysis::ProfileDirection::Horizontal,
                ));
            }
            if ui.button("垂直平均剖面").clicked() {
                *action = Some(Action::RectangleProfile(
                    imagej_rust::analysis::ProfileDirection::Vertical,
                ));
            }
        });
    }
    if ui.button("加入结果表").clicked() {
        *action = Some(Action::Measure);
    }
    if doc.state.stack.frames().len() > 1
        && !matches!(doc.state.roi, Some(Selection::Line { .. }))
        && ui.button("逐切片测量图像栈").clicked()
    {
        *action = Some(Action::MeasureStack);
    }
    if doc.state.stack.frames().len() > 1
        && ui
            .add_enabled(
                app.processing.is_none(),
                egui::Button::new("绘制 Z 轴灰度剖面"),
            )
            .clicked()
    {
        *action = Some(Action::StackProfile);
    }
    ui.add_space(5.0);
    ui.separator();
    ui.heading("空间标定");
    let scale = &doc.state.stack.scale;
    ui.monospace(format!(
        "{} × {} × {} {} / px",
        short_number(scale.pixel_width),
        short_number(scale.pixel_height),
        short_number(scale.pixel_depth),
        scale.unit
    ));
    if ui.button("设置空间标定…").clicked() {
        *action = Some(Action::SetScale);
    }
    if doc.state.roi.is_none() && (scale.pixel_width != 1.0 || scale.pixel_height != 1.0) {
        ui.label(
            RichText::new(
                "未画选区时，整图周长和费雷特径按像素计算；其圆度不适合物理定量。需使用覆盖全图的矩形选区。",
            )
            .color(SUBTLE),
        );
    }
    ui.add_space(5.0);
    ui.separator();
    ui.heading("颗粒分析");
    if ((scale.pixel_width - scale.pixel_height).abs() / scale.pixel_width) >= 0.01 {
        ui.label(RichText::new("像素宽高不一致：椭圆轴长、长宽比和圆整度不可用。 ").color(SUBTLE));
    }
    let pixel_area = scale.pixel_width * scale.pixel_height;
    let was_calibrated = app.particle_area_calibrated;
    if ui
        .checkbox(&mut app.particle_area_calibrated, "使用标定面积单位")
        .changed()
        && pixel_area.is_finite()
        && pixel_area > 0.0
    {
        let factor = if was_calibrated {
            1.0 / pixel_area
        } else {
            pixel_area
        };
        app.minimum_particle *= factor;
        app.maximum_particle *= factor;
    }
    let area_unit = if app.particle_area_calibrated {
        format!(" {}²", scale.unit)
    } else {
        " px²".to_owned()
    };
    ui.horizontal(|ui| {
        ui.label("最小面积");
        ui.add(
            egui::DragValue::new(&mut app.minimum_particle)
                .range(0.0..=f64::MAX)
                .max_decimals(8)
                .suffix(&area_unit),
        );
    });
    ui.horizontal(|ui| {
        ui.checkbox(&mut app.maximum_particle_enabled, "最大面积");
        ui.add_enabled(
            app.maximum_particle_enabled,
            egui::DragValue::new(&mut app.maximum_particle)
                .range(0.0..=f64::MAX)
                .max_decimals(8)
                .suffix(&area_unit),
        );
    });
    ui.horizontal(|ui| {
        ui.label("圆度范围");
        ui.add(
            egui::DragValue::new(&mut app.minimum_circularity)
                .range(0.0..=f64::MAX)
                .speed(0.01),
        );
        ui.label("至");
        ui.add(
            egui::DragValue::new(&mut app.maximum_circularity)
                .range(0.0..=f64::MAX)
                .speed(0.01),
        );
    });
    ui.label(RichText::new("圆度筛选按像素尺寸计算；结果表按空间标定计算。").color(SUBTLE));
    ui.horizontal(|ui| {
        ui.label("输出图像");
        egui::ComboBox::from_id_salt("particle_output")
            .selected_text(app.particle_output.label())
            .show_ui(ui, |ui| {
                for output in ParticleOutput::ALL {
                    ui.selectable_value(&mut app.particle_output, output, output.label());
                }
            });
    });
    ui.checkbox(&mut app.exclude_edge, "排除贴边颗粒")
        .on_hover_text("排除接触图像或选区边缘的连通区域。");
    if ui
        .checkbox(&mut app.particle_four_connected, "按四邻域连接颗粒")
        .changed()
        && app.particle_four_connected
    {
        app.particle_include_holes = true;
    }
    ui.add_enabled(
        !app.particle_four_connected,
        egui::Checkbox::new(&mut app.particle_include_holes, "包含颗粒内部孔洞"),
    )
    .on_hover_text("以颗粒外轮廓包围的区域计算面积和灰度，孔洞也计入。");
    if app.particle_four_connected {
        ui.label(RichText::new("四邻域模式包含内部孔洞。 ").color(SUBTLE));
    }
    ui.checkbox(&mut app.particle_add_rois, "将外轮廓加入选区管理器")
        .on_hover_text("每个颗粒生成一个外轮廓选区；选区内部孔洞会被包含。");
    ui.checkbox(&mut app.summarize_particles, "生成汇总表");
    if !app.particle_summaries.is_empty() && ui.button("查看颗粒汇总").clicked() {
        app.particle_summary_open = true;
    }
    let valid = app.minimum_particle.is_finite()
        && app.minimum_particle >= 0.0
        && (!app.maximum_particle_enabled
            || (app.maximum_particle.is_finite() && app.maximum_particle >= app.minimum_particle))
        && app.minimum_circularity.is_finite()
        && app.maximum_circularity.is_finite()
        && app.minimum_circularity >= 0.0
        && app.maximum_circularity >= app.minimum_circularity
        && (!app.particle_area_calibrated || (pixel_area.is_finite() && pixel_area > 0.0));
    if !valid {
        ui.label(RichText::new("请检查面积、圆度上下限和空间标定。").color(SUBTLE));
    }
    if ui
        .add_enabled(
            doc.threshold.is_some() && valid,
            Button::new("分析当前切片"),
        )
        .clicked()
    {
        *action = Some(Action::Particles);
    }
    if doc.threshold.is_none() {
        ui.label(RichText::new("请先在「调整」中设置阈值。").color(SUBTLE));
    }
    if doc.state.stack.frames().len() > 1 {
        if ui
            .add_enabled(
                doc.threshold.is_some() && valid && app.processing.is_none(),
                Button::new("后台分析整个图像栈"),
            )
            .clicked()
        {
            *action = Some(Action::ParticlesStack);
        }
        ui.label(RichText::new("各切片使用启动时的阈值、选区和筛选设置。").color(SUBTLE));
    }
}
