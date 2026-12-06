mod dialogs;
mod inspector;
pub use dialogs::dialogs;

use eframe::egui::{
    self, Align, Align2, Button, Color32, Context, FontId, Frame, Layout, Margin, Rect, RichText,
    ScrollArea, Stroke, StrokeKind, TextStyle, Ui, pos2, vec2,
};
use imagej_rust::{
    analysis::{BinaryOperation, Filter, Projection},
    model::Selection,
};

use crate::{
    app::{Action, App},
    results,
    workspace::{self, ACCENT, CanvasReadout, Document, SUBTLE, Tool, short_number},
};

const BACK: Color32 = Color32::from_rgb(244, 248, 253);
const PANEL: Color32 = Color32::WHITE;
const SURFACE: Color32 = Color32::from_rgb(234, 242, 252);
const STROKE: Color32 = Color32::from_rgb(199, 215, 235);
const TEXT: Color32 = Color32::from_rgb(24, 47, 77);

#[derive(Clone, Copy, PartialEq)]
pub enum Inspector {
    Adjust,
    Analyze,
}

pub fn style(ctx: &Context) {
    ctx.set_theme(egui::ThemePreference::Light);
    let mut definitions = egui::FontDefinitions::default();
    let name = "ImageJ UI Chinese".to_owned();
    definitions.font_data.insert(
        name.clone(),
        egui::FontData::from_static(include_bytes!("../assets/ImageJ-UI-Chinese.otf")).into(),
    );
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        definitions
            .families
            .entry(family)
            .or_default()
            .push(name.clone());
    }
    if let Some(font) = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .and_then(|folder| std::fs::read(folder.join("Fonts").join("msyh.ttc")).ok())
    {
        let name = "Windows YaHei".to_owned();
        definitions
            .font_data
            .insert(name.clone(), egui::FontData::from_owned(font).into());
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            definitions
                .families
                .entry(family)
                .or_default()
                .push(name.clone());
        }
    }
    ctx.set_fonts(definitions);
    let mut style = (*ctx.style()).clone();
    let mut visual = egui::Visuals::light();
    visual.override_text_color = Some(TEXT);
    visual.window_fill = PANEL;
    visual.panel_fill = PANEL;
    visual.extreme_bg_color = Color32::WHITE;
    visual.faint_bg_color = BACK;
    visual.window_stroke = Stroke::new(1.0_f32, STROKE);
    visual.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, STROKE);
    visual.widgets.inactive.bg_fill = SURFACE;
    visual.widgets.inactive.weak_bg_fill = SURFACE;
    visual.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, STROKE);
    visual.widgets.hovered.weak_bg_fill = Color32::from_rgb(220, 234, 253);
    visual.widgets.hovered.bg_fill = visual.widgets.hovered.weak_bg_fill;
    visual.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(132, 174, 230));
    visual.widgets.active.bg_fill = Color32::from_rgb(204, 224, 251);
    visual.widgets.active.weak_bg_fill = visual.widgets.active.bg_fill;
    visual.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visual.selection.bg_fill = Color32::from_rgb(215, 232, 255);
    visual.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    visual.hyperlink_color = ACCENT;
    style.visuals = visual;
    style.spacing.item_spacing = vec2(8.0, 7.0);
    style.spacing.button_padding = vec2(10.0, 5.0);
    style.spacing.interact_size.y = 27.0;
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(14.0));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(13.5));
    style
        .text_styles
        .insert(TextStyle::Heading, FontId::proportional(21.0));
    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(12.0));
    style
        .text_styles
        .insert(TextStyle::Monospace, FontId::monospace(12.0));
    ctx.set_style(style);
}

fn panel_frame(fill: Color32) -> Frame {
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, STROKE))
        .inner_margin(Margin::symmetric(11, 6))
}

fn accent_button(text: &str) -> Button<'_> {
    Button::new(RichText::new(text).strong().color(Color32::WHITE))
        .fill(ACCENT)
        .stroke(Stroke::new(1.0_f32, ACCENT))
}

fn menu_item(
    ui: &mut Ui,
    action: &mut Option<Action>,
    name: &str,
    shortcut: &str,
    enabled: bool,
    value: Action,
) {
    if ui
        .add_enabled(enabled, Button::new(name).shortcut_text(shortcut))
        .clicked()
    {
        *action = Some(value);
        ui.close();
    }
}

pub fn render(app: &mut App, ctx: &Context) -> Option<Action> {
    let mut action = None;
    let is_open = app.doc().is_some();
    egui::TopBottomPanel::top("menu")
        .frame(panel_frame(BACK).inner_margin(Margin::symmetric(12, 1)))
        .show(ctx, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("文件", |ui| {
                    menu_item(ui, &mut action, "新建图像…", "", true, Action::NewImage);
                    menu_item(ui, &mut action, "打开图像…", "Ctrl+O", true, Action::Open);
                    menu_item(ui, &mut action, "打开示例图像栈", "", true, Action::Demo);
                    ui.separator();
                    menu_item(
                        ui,
                        &mut action,
                        "另存为 TIFF…",
                        "Ctrl+S",
                        is_open,
                        Action::Save,
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "将当前切片导出为 PNG…",
                        "",
                        is_open,
                        Action::ExportPng,
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "导出灰度 FITS 图像栈…",
                        "",
                        is_open,
                        Action::ExportFits,
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "关闭图像",
                        "Ctrl+W",
                        is_open,
                        Action::Close(app.active),
                    );
                });
                ui.menu_button("编辑", |ui| {
                    menu_item(
                        ui,
                        &mut action,
                        "撤销",
                        "Ctrl+Z",
                        app.doc().is_some_and(Document::can_undo),
                        Action::Undo,
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "重做",
                        "Ctrl+Y",
                        app.doc().is_some_and(Document::can_redo),
                        Action::Redo,
                    );
                    ui.separator();
                    menu_item(
                        ui,
                        &mut action,
                        "清除选区",
                        "Esc",
                        app.doc().is_some_and(|d| d.state.roi.is_some()),
                        Action::ClearSelection,
                    );
                });
                ui.menu_button("图像", |ui| {
                    menu_item(
                        ui,
                        &mut action,
                        "复制图像或切片…",
                        "",
                        is_open,
                        Action::Duplicate,
                    );
                    let can_crop = app
                        .doc()
                        .is_some_and(|d| matches!(d.state.roi, Some(Selection::Rectangle(_))));
                    menu_item(
                        ui,
                        &mut action,
                        "按矩形选区裁剪图像栈",
                        "",
                        can_crop,
                        Action::Crop,
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "调整尺寸…",
                        "",
                        is_open && app.processing.is_none(),
                        Action::Resize,
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "分箱…",
                        "",
                        is_open && app.processing.is_none(),
                        Action::Bin,
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "水平翻转图像栈",
                        "",
                        is_open,
                        Action::FlipX,
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "垂直翻转图像栈",
                        "",
                        is_open,
                        Action::FlipY,
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "顺时针旋转图像栈 90°",
                        "",
                        is_open,
                        Action::Rotate,
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "任意角度旋转…",
                        "",
                        is_open && app.processing.is_none(),
                        Action::RotateArbitrary,
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "将彩色图像栈转换为 8 位灰度",
                        "",
                        app.doc().is_some_and(|d| d.frame().pixels().is_color()),
                        Action::Gray,
                    );
                    ui.menu_button("灰度位深转换", |ui| {
                        for depth in [
                            imagej_rust::convert::Depth::Eight,
                            imagej_rust::convert::Depth::EightRaw,
                            imagej_rust::convert::Depth::Sixteen,
                            imagej_rust::convert::Depth::SixteenRaw,
                            imagej_rust::convert::Depth::Float,
                        ] {
                            menu_item(
                                ui,
                                &mut action,
                                depth.label(),
                                "",
                                is_open,
                                Action::Convert(depth),
                            );
                        }
                    });
                    menu_item(
                        ui,
                        &mut action,
                        "拆分颜色通道",
                        "",
                        app.doc().is_some_and(|d| d.frame().pixels().is_color()),
                        Action::SplitChannels,
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "合成颜色通道…",
                        "",
                        is_open,
                        Action::MergeChannels,
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "导出 16 位彩色 TIFF…",
                        "",
                        is_open,
                        Action::ExportRgb16,
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "导出 16 位彩色 PNG…",
                        "",
                        is_open,
                        Action::ExportRgb16Png,
                    );
                    ui.separator();
                    menu_item(ui, &mut action, "适应画布", "F", is_open, Action::Fit);
                    menu_item(ui, &mut action, "实际像素大小", "", is_open, Action::Actual);
                    ui.separator();
                    let stack = app.doc().is_some_and(|d| d.state.stack.frames().len() > 1);
                    let ordinary_stack = app
                        .doc()
                        .is_some_and(|d| !d.state.stack.axes().is_hyperstack());
                    ui.menu_button("图像栈", |ui| {
                        menu_item(
                            ui,
                            &mut action,
                            "在当前切片前插入空白切片",
                            "",
                            is_open && ordinary_stack,
                            Action::InsertBlankSlice(true),
                        );
                        menu_item(
                            ui,
                            &mut action,
                            "在当前切片后插入空白切片",
                            "",
                            is_open && ordinary_stack,
                            Action::InsertBlankSlice(false),
                        );
                        menu_item(
                            ui,
                            &mut action,
                            "复制当前切片到下一位置",
                            "",
                            is_open && ordinary_stack,
                            Action::DuplicateSlice,
                        );
                        menu_item(
                            ui,
                            &mut action,
                            "移除当前切片",
                            "",
                            stack && ordinary_stack,
                            Action::RemoveSlice,
                        );
                        menu_item(
                            ui,
                            &mut action,
                            "反转切片顺序",
                            "",
                            stack && ordinary_stack,
                            Action::ReverseSlices,
                        );
                        menu_item(
                            ui,
                            &mut action,
                            "将切片拆分为单图…",
                            "",
                            stack,
                            Action::SplitStack,
                        );
                        menu_item(
                            ui,
                            &mut action,
                            "将图像合成为图像栈…",
                            "",
                            app.docs.len() >= 2,
                            Action::ImagesToStack,
                        );
                        menu_item(
                            ui,
                            &mut action,
                            "连接图像栈…",
                            "",
                            app.docs.len() >= 2,
                            Action::ConcatenateStacks,
                        );
                    });
                    menu_item(
                        ui,
                        &mut action,
                        "图像栈最大值投影",
                        "",
                        stack && app.processing.is_none(),
                        Action::Project(Projection::Maximum),
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "图像栈最小值投影",
                        "",
                        stack && app.processing.is_none(),
                        Action::Project(Projection::Minimum),
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "图像栈平均值投影",
                        "",
                        stack && app.processing.is_none(),
                        Action::Project(Projection::Mean),
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "图像栈总和投影",
                        "",
                        stack && app.processing.is_none(),
                        Action::Project(Projection::Sum),
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "图像栈标准差投影",
                        "",
                        stack && app.processing.is_none(),
                        Action::Project(Projection::StdDev),
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "图像栈中位数投影",
                        "",
                        stack && app.processing.is_none(),
                        Action::Project(Projection::Median),
                    );
                });
                ui.menu_button("处理", |ui| {
                    ui.menu_button("傅里叶变换", |ui| {
                        let ready = app.processing.is_none();
                        let frequency = app.doc().is_some_and(|doc| doc.frequency.is_some());
                        menu_item(
                            ui,
                            &mut action,
                            "傅里叶变换（FFT）",
                            "",
                            is_open && ready,
                            Action::FourierForward,
                        );
                        menu_item(
                            ui,
                            &mut action,
                            "逆傅里叶变换",
                            "",
                            frequency && ready,
                            Action::FourierInverse,
                        );
                        menu_item(
                            ui,
                            &mut action,
                            "显示原始功率谱",
                            "",
                            frequency && ready,
                            Action::FourierPower,
                        );
                        menu_item(
                            ui,
                            &mut action,
                            "显示复数频谱",
                            "",
                            frequency && ready,
                            Action::FourierComplex,
                        );
                        menu_item(
                            ui,
                            &mut action,
                            "带通滤波…",
                            "",
                            is_open && ready && !frequency,
                            Action::Bandpass,
                        );
                    });
                    menu_item(
                        ui,
                        &mut action,
                        "扣除背景…",
                        "",
                        is_open && app.processing.is_none(),
                        Action::SubtractBackground,
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "高斯模糊…",
                        "",
                        is_open && app.processing.is_none(),
                        Action::Gaussian,
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "自定义卷积…",
                        "",
                        is_open && app.processing.is_none(),
                        Action::Convolve,
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "查找边缘",
                        "",
                        is_open && app.processing.is_none(),
                        Action::FindEdges,
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "锐化",
                        "",
                        is_open && app.processing.is_none(),
                        Action::Sharpen,
                    );
                    ui.menu_button("直方图均衡", |ui| {
                        menu_item(
                            ui,
                            &mut action,
                            "ImageJ 加权均衡",
                            "",
                            is_open,
                            Action::Equalize(false),
                        );
                        menu_item(
                            ui,
                            &mut action,
                            "经典均衡",
                            "",
                            is_open,
                            Action::Equalize(true),
                        );
                    });
                    menu_item(
                        ui,
                        &mut action,
                        "图像计算器…",
                        "",
                        is_open,
                        Action::Calculator,
                    );
                    ui.menu_button("像素运算", |ui| {
                        use imagej_rust::pixel_math::Operation;
                        for operation in [
                            Operation::Add,
                            Operation::Subtract,
                            Operation::Multiply,
                            Operation::Divide,
                            Operation::Set,
                            Operation::Square,
                            Operation::SquareRoot,
                            Operation::Absolute,
                            Operation::Log,
                            Operation::Exp,
                            Operation::Gamma,
                        ] {
                            menu_item(
                                ui,
                                &mut action,
                                operation.label(),
                                "",
                                is_open && app.processing.is_none(),
                                Action::PixelMath(operation),
                            );
                        }
                    });
                    menu_item(
                        ui,
                        &mut action,
                        "反相当前切片",
                        "",
                        is_open,
                        Action::Filter(Filter::Invert),
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "平滑当前切片（3 × 3）",
                        "",
                        is_open,
                        Action::Filter(Filter::Smooth),
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "对当前切片做中值滤波（3 × 3）",
                        "",
                        is_open,
                        Action::Filter(Filter::Median),
                    );
                    ui.menu_button("邻域滤波…", |ui| {
                        use imagej_rust::rank_filter::Method;
                        for method in [
                            Method::Mean,
                            Method::Minimum,
                            Method::Maximum,
                            Method::Variance,
                            Method::Median,
                            Method::BrightOutliers,
                            Method::DarkOutliers,
                            Method::RemoveNaN,
                            Method::Open,
                            Method::Close,
                            Method::TopHatDark,
                            Method::TopHatLight,
                        ] {
                            menu_item(
                                ui,
                                &mut action,
                                method.label(),
                                "",
                                is_open
                                    && app.processing.is_none()
                                    && (method != Method::RemoveNaN
                                        || app.doc().is_some_and(|doc| {
                                            matches!(
                                                doc.frame().pixels(),
                                                imagej_rust::model::Pixels::Gray32(_)
                                            )
                                        })),
                                Action::RankFilter(method),
                            );
                        }
                    });
                    ui.menu_button("二值处理（白色前景）", |ui| {
                        menu_item(
                            ui,
                            &mut action,
                            "欧氏距离图…",
                            "",
                            is_open && app.processing.is_none(),
                            Action::DistanceMap,
                        );
                        menu_item(
                            ui,
                            &mut action,
                            "最终腐蚀点…",
                            "",
                            is_open && app.processing.is_none(),
                            Action::UltimatePoints,
                        );
                        menu_item(
                            ui,
                            &mut action,
                            "Voronoi 分区…",
                            "",
                            is_open && app.processing.is_none(),
                            Action::Voronoi,
                        );
                        menu_item(
                            ui,
                            &mut action,
                            "分水岭分割…",
                            "",
                            is_open && app.processing.is_none(),
                            Action::Watershed,
                        );
                        menu_item(
                            ui,
                            &mut action,
                            "提取轮廓…",
                            "",
                            is_open && app.processing.is_none(),
                            Action::Outline,
                        );
                        for (label, op) in [
                            ("膨胀", BinaryOperation::Dilate),
                            ("腐蚀", BinaryOperation::Erode),
                            ("开运算", BinaryOperation::Open),
                            ("闭运算", BinaryOperation::Close),
                            ("填充孔洞", BinaryOperation::FillHoles),
                            ("骨架化", BinaryOperation::Skeletonize),
                        ] {
                            menu_item(ui, &mut action, label, "", is_open, Action::Binary(op));
                        }
                    });
                    ui.separator();
                    menu_item(
                        ui,
                        &mut action,
                        "Otsu 自动阈值",
                        "",
                        is_open,
                        Action::AutoThreshold,
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "均值法自动阈值",
                        "",
                        is_open,
                        Action::MeanThreshold,
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "新建二值掩膜",
                        "",
                        app.doc().is_some_and(|d| d.threshold.is_some()),
                        Action::Mask,
                    );
                });
                ui.menu_button("分析", |ui| {
                    menu_item(ui, &mut action, "测量", "M", is_open, Action::Measure);
                    menu_item(ui, &mut action, "选区管理器…", "", true, Action::RoiManager);
                    menu_item(
                        ui,
                        &mut action,
                        "逐切片测量图像栈",
                        "",
                        app.doc().is_some_and(|d| {
                            d.state.stack.frames().len() > 1
                                && !matches!(d.state.roi, Some(Selection::Line { .. }))
                        }),
                        Action::MeasureStack,
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "绘制 Z 轴灰度剖面",
                        "",
                        app.doc().is_some_and(|d| d.state.stack.frames().len() > 1)
                            && app.processing.is_none(),
                        Action::StackProfile,
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "绘制直线灰度剖面",
                        "",
                        app.doc()
                            .is_some_and(|d| matches!(d.state.roi, Some(Selection::Line { .. }))),
                        Action::Profile,
                    );
                    let rectangle = app
                        .doc()
                        .is_some_and(|d| matches!(d.state.roi, Some(Selection::Rectangle(_))));
                    menu_item(
                        ui,
                        &mut action,
                        "绘制矩形水平平均剖面",
                        "",
                        rectangle,
                        Action::RectangleProfile(
                            imagej_rust::analysis::ProfileDirection::Horizontal,
                        ),
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "绘制矩形垂直平均剖面",
                        "",
                        rectangle,
                        Action::RectangleProfile(imagej_rust::analysis::ProfileDirection::Vertical),
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "设置空间标定…",
                        "",
                        is_open,
                        Action::SetScale,
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "用已知直线长度标定…",
                        "",
                        app.doc()
                            .is_some_and(|d| matches!(d.state.roi, Some(Selection::Line { .. }))),
                        Action::SetScaleFromLine,
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "添加比例尺…",
                        "",
                        is_open,
                        Action::ScaleBar,
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "颗粒分析",
                        "",
                        app.doc().is_some_and(|d| d.threshold.is_some()),
                        Action::Particles,
                    );
                    ui.separator();
                    menu_item(
                        ui,
                        &mut action,
                        "显示或隐藏结果",
                        "",
                        true,
                        Action::ToggleResults,
                    );
                    menu_item(
                        ui,
                        &mut action,
                        "将结果导出为 CSV…",
                        "",
                        !app.results.is_empty(),
                        Action::ExportResults,
                    );
                });
                ui.menu_button("帮助", |ui| {
                    menu_item(ui, &mut action, "关于 ImageJ Rust", "", true, Action::About);
                });
            });
        });

    egui::TopBottomPanel::top("tools")
        .frame(panel_frame(PANEL))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .add(accent_button("打开图像"))
                    .on_hover_text("打开一张或多张图像 · Ctrl+O")
                    .clicked()
                {
                    action = Some(Action::Open);
                }
                if ui
                    .add_enabled(is_open, Button::new("保存 TIFF"))
                    .on_hover_text("保存整个图像栈 · Ctrl+S")
                    .clicked()
                {
                    action = Some(Action::Save);
                }
                ui.separator();
                ui.add_enabled_ui(is_open, |ui| {
                    for (tool, label, hint) in [
                        (Tool::Pan, "平移", "拖动平移图像 · H"),
                        (Tool::Rectangle, "矩形", "拖动框选矩形区域 · R"),
                        (Tool::Ellipse, "椭圆", "拖动框选椭圆区域 · E"),
                        (
                            Tool::Polygon,
                            "多边形",
                            "点击添加顶点，双击或按 Enter 完成，Esc 取消",
                        ),
                        (Tool::Line, "直线", "拖出直线，测量两点间距离 · L"),
                    ] {
                        if ui
                            .selectable_label(app.tool == tool, label)
                            .on_hover_text(hint)
                            .clicked()
                        {
                            action = Some(Action::Tool(tool));
                        }
                    }
                    ui.separator();
                    if ui
                        .button("适应画布")
                        .on_hover_text("缩放图像以适应画布 · F")
                        .clicked()
                    {
                        action = Some(Action::Fit);
                    }
                    if ui
                        .button("1:1")
                        .on_hover_text("按实际像素大小显示")
                        .clicked()
                    {
                        action = Some(Action::Actual);
                    }
                    let zoom = if app.canvas.zoom > 0.0 {
                        format!("{:.0}%", app.canvas.zoom * 100.0)
                    } else {
                        "—".into()
                    };
                    ui.label(RichText::new(zoom).monospace().color(SUBTLE));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_enabled(is_open, Button::new("测量"))
                        .on_hover_text("将当前测量加入结果表 · M")
                        .clicked()
                    {
                        action = Some(Action::Measure);
                    }
                });
            });
        });

    if is_open {
        egui::TopBottomPanel::top("image_tabs")
            .frame(panel_frame(BACK).inner_margin(Margin::symmetric(10, 4)))
            .show(ctx, |ui| {
                ScrollArea::horizontal()
                    .id_salt("documents")
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (index, doc) in app.docs.iter().enumerate() {
                                let label = if doc.is_dirty() {
                                    format!("{} *", doc.title)
                                } else {
                                    doc.title.clone()
                                };
                                if ui
                                    .selectable_label(index == app.active, label)
                                    .on_hover_text(
                                        doc.path
                                            .as_ref()
                                            .map(|p| p.display().to_string())
                                            .unwrap_or_default(),
                                    )
                                    .clicked()
                                {
                                    action = Some(Action::Activate(index));
                                }
                                if ui.small_button("×").on_hover_text("关闭图像").clicked() {
                                    action = Some(Action::Close(index));
                                }
                                ui.separator();
                            }
                        });
                    });
            });
    }

    egui::TopBottomPanel::bottom("status")
        .frame(panel_frame(BACK))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                if let Some(doc) = app.doc() {
                    let (w, h) = doc.frame().dimensions();
                    ui.label(RichText::new(format!("{w} × {h} px")).monospace());
                    ui.separator();
                    ui.label(RichText::new(doc.frame().pixels().name()).color(SUBTLE));
                    if let Some(([x, y], p)) = app.canvas.pixel {
                        ui.separator();
                        let readout =
                            if let Some([r, g, b, _]) = doc.frame().pixels().color(y * w + x) {
                                format!("x {x}   y {y}   RGB {r}, {g}, {b}")
                            } else {
                                format!("x {x}   y {y}   像素值 {}", short_number(p))
                            };
                        ui.label(RichText::new(readout).monospace().color(ACCENT));
                    }
                } else {
                    ui.label(RichText::new("就绪").color(SUBTLE));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let label = format!("结果 · {}", app.results.len());
                    if ui.selectable_label(app.results_open, label).clicked() {
                        action = Some(Action::ToggleResults);
                    }
                    if let Some(job) = &app.processing {
                        ui.spinner();
                        ui.label(RichText::new(format!("正在计算 {}", job.label)).color(ACCENT));
                    }
                    if !app.status.is_empty() {
                        ui.add(
                            egui::Label::new(RichText::new(&app.status).color(SUBTLE)).truncate(),
                        );
                    }
                });
            });
        });

    if app.results_open {
        egui::TopBottomPanel::bottom("results")
            .resizable(true)
            .default_height(163.0)
            .height_range(105.0..=260.0)
            .frame(panel_frame(PANEL))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.heading("测量结果");
                    ui.label(RichText::new(format!("{} 行", app.results.len())).color(SUBTLE));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("隐藏").clicked() {
                            action = Some(Action::ToggleResults);
                        }
                        if ui
                            .add_enabled(!app.results.is_empty(), Button::new("导出 CSV"))
                            .clicked()
                        {
                            action = Some(Action::ExportResults);
                        }
                        if ui
                            .add_enabled(!app.results.is_empty(), Button::new("清空"))
                            .clicked()
                        {
                            action = Some(Action::ClearResults);
                        }
                    });
                });
                ui.separator();
                results::table(ui, &app.results);
            });
    }

    if app.particle_summary_open {
        egui::Window::new("颗粒汇总")
            .open(&mut app.particle_summary_open)
            .default_width(700.0)
            .default_height(180.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!app.particle_summaries.is_empty(), Button::new("导出 CSV"))
                        .clicked()
                    {
                        action = Some(Action::ExportParticleSummary);
                    }
                    if ui
                        .add_enabled(!app.particle_summaries.is_empty(), Button::new("清空"))
                        .clicked()
                    {
                        action = Some(Action::ClearParticleSummary);
                    }
                });
                results::summary_table(ui, &app.particle_summaries);
            });
    }

    if is_open {
        egui::SidePanel::right("inspector")
            .resizable(true)
            .default_width(285.0)
            .width_range(250.0..=370.0)
            .frame(panel_frame(PANEL).inner_margin(Margin::symmetric(14, 11)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (value, label) in
                        [(Inspector::Adjust, "调整"), (Inspector::Analyze, "分析")]
                    {
                        if ui.selectable_label(app.inspector == value, label).clicked() {
                            app.inspector = value;
                        }
                    }
                });
                ui.separator();
                ScrollArea::vertical()
                    .id_salt("inspector_body")
                    .auto_shrink([false, false])
                    .show(ui, |ui| match app.inspector {
                        Inspector::Adjust => inspector::adjust(
                            ui,
                            &mut app.docs[app.active],
                            &mut app.auto_dark_foreground,
                            &mut action,
                        ),
                        Inspector::Analyze => inspector::analyze(ui, app, &mut action),
                    });
            });
    }

    egui::CentralPanel::default()
        .frame(Frame::new().fill(workspace::CANVAS))
        .show(ctx, |ui| {
            let tool = app.tool;
            if let Some(doc) = app.doc_mut() {
                let slices = doc.state.stack.frames().len();
                if slices > 1 {
                    egui::TopBottomPanel::bottom("slices")
                        .frame(panel_frame(PANEL))
                        .show_inside(ui, |ui| {
                            let axes = doc.state.stack.axes();
                            if axes.is_hyperstack() {
                                let mut coords =
                                    axes.coordinates(doc.state.page).expect("valid page");
                                let limits = [axes.channels, axes.slices, axes.frames];
                                for (index, label) in
                                    ["通道 C", "切片 Z", "时间 T"].into_iter().enumerate()
                                {
                                    if limits[index] <= 1 {
                                        continue;
                                    }
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(label).strong());
                                        let mut value = coords[index] + 1;
                                        let len = (ui.available_width() - 110.0).clamp(75.0, 280.0);
                                        ui.scope(|ui| {
                                            ui.spacing_mut().slider_width = len;
                                            ui.add(
                                                egui::Slider::new(&mut value, 1..=limits[index])
                                                    .show_value(false),
                                            );
                                        });
                                        ui.label(
                                            RichText::new(format!("{value} / {}", limits[index]))
                                                .monospace()
                                                .color(SUBTLE),
                                        );
                                        coords[index] = value - 1;
                                    });
                                }
                                doc.change_page(
                                    axes.page(coords[0], coords[1], coords[2])
                                        .expect("valid coordinates"),
                                );
                            } else {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("切片").strong());
                                    let mut page = doc.state.page + 1;
                                    if ui
                                        .add_enabled(page > 1, Button::new("‹"))
                                        .on_hover_text("上一张切片")
                                        .clicked()
                                    {
                                        page -= 1;
                                    }
                                    let len = (ui.available_width() - 137.0).clamp(75.0, 280.0);
                                    ui.scope(|ui| {
                                        ui.spacing_mut().slider_width = len;
                                        ui.add(
                                            egui::Slider::new(&mut page, 1..=slices)
                                                .show_value(false),
                                        );
                                    });
                                    if ui
                                        .add_enabled(page < slices, Button::new("›"))
                                        .on_hover_text("下一张切片")
                                        .clicked()
                                    {
                                        page += 1;
                                    }
                                    ui.label(
                                        RichText::new(format!("{page} / {slices}"))
                                            .monospace()
                                            .color(SUBTLE),
                                    );
                                    doc.change_page(page - 1);
                                });
                            }
                        });
                }
                let new_readout = workspace::show_canvas(ui, doc, tool);
                let hover =
                    |readout: &CanvasReadout| readout.pixel.map(|(xy, p)| (xy, p.to_bits()));
                if new_readout.zoom != app.canvas.zoom || hover(&new_readout) != hover(&app.canvas)
                {
                    ctx.request_repaint();
                }
                app.canvas = new_readout;
            } else {
                app.canvas = CanvasReadout::default();
                welcome(ui, &mut action);
            }
        });
    if app.roi_open {
        let mut open = true;
        egui::Window::new("选区管理器")
            .open(&mut open)
            .default_size([460.0, 300.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            app.doc().is_some_and(|d| d.state.roi.is_some()),
                            Button::new("添加当前选区"),
                        )
                        .clicked()
                    {
                        action = Some(Action::RoiAdd);
                    }
                    if ui.button("导入 CSV").clicked() {
                        action = Some(Action::RoiLoad);
                    }
                    if ui.button("导入 ROI").clicked() {
                        action = Some(Action::RoiImportImageJ);
                    }
                    if ui
                        .add_enabled(
                            !app.roi_entries.is_empty() || app.roi_dirty,
                            Button::new("保存 CSV"),
                        )
                        .clicked()
                    {
                        action = Some(Action::RoiSave);
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button("导入 ROI 集").clicked() {
                        action = Some(Action::RoiImportSet);
                    }
                    if ui
                        .add_enabled(!app.roi_entries.is_empty(), Button::new("保存 ROI 集"))
                        .clicked()
                    {
                        action = Some(Action::RoiExportSet);
                    }
                });
                if ui
                    .add_enabled(
                        app.doc().is_some() && !app.roi_entries.is_empty(),
                        Button::new("测量全部选区"),
                    )
                    .clicked()
                {
                    action = Some(Action::RoiMeasureAll);
                }
                if ui
                    .add_enabled(
                        app.doc().is_some_and(|d| d.state.stack.frames().len() > 1)
                            && !app.roi_entries.is_empty(),
                        Button::new("逐切片测量全部选区"),
                    )
                    .clicked()
                {
                    action = Some(Action::RoiMeasureStack);
                }
                if ui.add_enabled(app.doc().is_some() && !app.roi_entries.is_empty(), Button::new("按绑定位置测量")).clicked() {
                    action = Some(Action::RoiMeasureBound);
                }
                ui.label(RichText::new("选择列表项将其应用到当前图像。").color(SUBTLE));
                if app
                    .roi_entries
                    .iter()
                    .any(|entry| entry.slice.is_some() || entry.czt.is_some())
                {
                    ui.label(
                        RichText::new("“按绑定位置测量”遵循切片和 C/Z/T 位置；未绑定的选区用于所有图像页，结果 Slice 显示图像页序号。")
                            .color(SUBTLE),
                    );
                }
                ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                    for (index, entry) in app.roi_entries.iter().enumerate() {
                        ui.horizontal(|ui| {
                            if ui.selectable_label(false, &entry.name).clicked() {
                                action = Some(Action::RoiSelect(index));
                            }
                            let kind = match entry.selection {
                                Selection::Rectangle(_) => "矩形",
                                Selection::Ellipse(_) => "椭圆",
                                Selection::Polygon { .. } => "多边形",
                                Selection::Line { .. } => "直线",
                            };
                            ui.label(RichText::new(kind).color(SUBTLE));
                            if let Some(slice) = entry.slice {
                                ui.label(RichText::new(format!("切片 {slice}")).color(SUBTLE));
                            }
                            if let Some([c, z, t]) = entry.czt {
                                ui.label(RichText::new(format!("C{c} Z{z} T{t}")).color(SUBTLE));
                            }
                            if ui.small_button("重命名").clicked() {
                                action = Some(Action::RoiRename(index));
                            }
                            if ui.small_button("导出 ROI").clicked() {
                                action = Some(Action::RoiExportImageJ(index));
                            }
                            if ui.small_button("移除").clicked() {
                                action = Some(Action::RoiRemove(index));
                            }
                        });
                    }
                });
                if app.roi_dirty {
                    ui.label(RichText::new("选区列表有未保存的更改").color(SUBTLE));
                }
                ui.separator();
                if let Some(doc) = app.doc_mut() {
                    ui.heading("图像叠加层");
                    ui.horizontal(|ui| {
                        if ui.add_enabled(doc.state.roi.is_some(), Button::new("将当前选区加入叠加层")).clicked() { action = Some(Action::OverlayAdd); }
                        ui.checkbox(&mut doc.overlay_visible, "显示");
                        if ui.add_enabled(!doc.state.overlay.is_empty(), Button::new("清空")).clicked() { action = Some(Action::OverlayClear); }
                    });
                    ui.label(RichText::new("选择叠加项后重画选区，再点“更新”可修改；叠加层不改变原始像素。").color(SUBTLE));
                    let can_update = doc.state.roi.is_some();
                    ScrollArea::vertical().id_salt("image_overlay_items").max_height(160.0).show(ui, |ui| {
                        for (index, entry) in doc.state.overlay.iter().enumerate() {
                            ui.horizontal(|ui| {
                                if ui.selectable_label(false, &entry.name).clicked() { action = Some(Action::OverlaySelect(index)); }
                                if let Some(slice) = entry.slice { ui.label(format!("页 {slice}")); }
                                if let Some([c,z,t]) = entry.czt { ui.label(format!("C{c} Z{z} T{t}")); }
                                if ui.add_enabled(can_update, Button::new("更新")).clicked() { action = Some(Action::OverlayReplace(index)); }
                                if ui.small_button("样式").clicked() { action = Some(Action::OverlayStyle(index)); }
                                if ui.small_button("移除").clicked() { action = Some(Action::OverlayRemove(index)); }
                            });
                        }
                    });
                }
            });
        app.roi_open = open;
    }
    if let Some(profile) = &app.profile {
        let mut open = true;
        egui::Window::new("灰度剖面")
            .open(&mut open)
            .default_size([500.0, 290.0])
            .show(ctx, |ui| {
                ui.label(&profile.title);
                ui.label(format!(
                    "{}（{}） · {}",
                    profile.axis_label, profile.unit, profile.description
                ));
                let (response, painter) =
                    ui.allocate_painter(vec2(ui.available_width(), 170.0), egui::Sense::hover());
                let rect = response.rect.shrink2(vec2(12.0, 10.0));
                painter.rect_filled(rect, 3.0, workspace::CANVAS);
                let extrema = profile
                    .samples
                    .iter()
                    .map(|p| p.1)
                    .filter(|v| v.is_finite())
                    .fold(None, |range: Option<(f64, f64)>, value| {
                        Some(range.map_or((value, value), |(min, max)| {
                            (min.min(value), max.max(value))
                        }))
                    });
                if let Some((min, max)) = extrema {
                    let span = (max - min).max(f64::EPSILON);
                    let divisor = (profile.samples.len().saturating_sub(1)).max(1) as f32;
                    let mut previous = None;
                    for (i, (_, value)) in profile.samples.iter().enumerate() {
                        if value.is_finite() {
                            let point = pos2(
                                rect.left() + rect.width() * i as f32 / divisor,
                                rect.bottom() - rect.height() * ((value - min) / span) as f32,
                            );
                            if let Some(last) = previous {
                                painter.line_segment([last, point], Stroke::new(1.5_f32, ACCENT));
                            }
                            previous = Some(point);
                        } else {
                            previous = None;
                        }
                    }
                    ui.label(format!(
                        "最小值 {}     最大值 {}     采样点 {}",
                        short_number(min),
                        short_number(max),
                        profile.samples.len()
                    ));
                } else {
                    ui.label("剖面中没有有限像素值。");
                }
                if ui.button("导出 CSV").clicked() {
                    action = Some(Action::ExportProfile);
                }
            });
        if !open {
            app.profile = None;
            app.profile_revision += 1;
        }
    }
    action
}

fn welcome(ui: &mut Ui, action: &mut Option<Action>) {
    let area = ui.available_rect_before_wrap();
    workspace::draw_grid(&ui.painter_at(area), area);
    let center = area.center();
    let icon = Rect::from_center_size(pos2(center.x, center.y - 113.0), vec2(60.0, 60.0));
    let painter = ui.painter_at(area);
    painter.rect(
        icon,
        13.0,
        SURFACE,
        Stroke::new(1.0_f32, STROKE),
        StrokeKind::Inside,
    );
    let rect = icon.shrink(14.0);
    let points = [
        rect.left_bottom(),
        pos2(rect.left() + 10.0, rect.top() + 12.0),
        pos2(rect.center().x + 1.0, rect.bottom() - 9.0),
        pos2(rect.right() - 5.0, rect.top() + 3.0),
    ];
    for pair in points.windows(2) {
        painter.line_segment([pair[0], pair[1]], Stroke::new(2.0_f32, ACCENT));
    }
    for point in points {
        painter.circle_filled(point, 2.8, ACCENT);
    }
    painter.text(
        pos2(center.x, center.y - 57.0),
        Align2::CENTER_CENTER,
        "ImageJ Rust",
        FontId::proportional(35.0),
        TEXT,
    );
    painter.text(
        pos2(center.x, center.y - 18.0),
        Align2::CENTER_CENTER,
        "打开图像，即可查看、处理和测量。",
        FontId::proportional(15.5),
        SUBTLE,
    );
    let buttons_y = center.y + 30.0;
    if ui
        .put(
            Rect::from_center_size(pos2(center.x - 70.0, buttons_y), vec2(129.0, 34.0)),
            accent_button("打开图像…"),
        )
        .clicked()
    {
        *action = Some(Action::Open);
    }
    if ui
        .put(
            Rect::from_center_size(pos2(center.x + 74.0, buttons_y), vec2(139.0, 34.0)),
            Button::new("打开示例图像栈"),
        )
        .clicked()
    {
        *action = Some(Action::Demo);
    }
    painter.text(
        pos2(center.x, center.y + 77.0),
        Align2::CENTER_CENTER,
        "支持拖入 TIFF、GIF 图像栈、PNG、JPEG 或 BMP 文件",
        FontId::proportional(13.0),
        SUBTLE,
    );
}
