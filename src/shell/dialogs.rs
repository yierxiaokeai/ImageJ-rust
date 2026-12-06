use super::accent_button;
use crate::{
    app::{App, Prompt},
    workspace::SUBTLE,
};
use eframe::egui::{self, Context, Id, Key, RichText, ScrollArea};

pub fn dialogs(app: &mut App, ctx: &Context) {
    if let Some(error) = &app.error {
        let dialog = egui::Modal::new(Id::new("error")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.heading("操作未完成");
            ui.add_space(5.0);
            ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                ui.label(error);
            });
            ui.add_space(9.0);
            ui.button("确定").clicked() || ui.input(|i| i.key_pressed(Key::Escape))
        });
        if dialog.inner {
            app.error = None;
        }
        return;
    }
    let Some(mut prompt) = app.prompt.take() else {
        return;
    };
    let dialog = egui::Modal::new(Id::new("prompt")).show(ctx, |ui| {
        ui.set_width(340.0);
        let export_png16 = matches!(&prompt, Prompt::ExportRgb16Png(_));
        let export_rgb16 = matches!(&prompt, Prompt::ExportRgb16(_) | Prompt::ExportRgb16Png(_));
        match &mut prompt {
            Prompt::OverlayStyle { style, .. } => {
                ui.heading("叠加选区样式");
                let mut custom_color = style.stroke.is_some();
                if ui.checkbox(&mut custom_color, "自定义轮廓颜色").changed() {
                    style.stroke = custom_color.then_some([255, 184, 0, 255]);
                }
                if let Some(rgba) = &mut style.stroke {
                    let mut color = egui::Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], rgba[3]);
                    if ui.color_edit_button_srgba(&mut color).changed() {
                        *rgba = color.to_srgba_unmultiplied();
                    }
                }
                let mut custom_fill = style.fill.is_some();
                if ui.checkbox(&mut custom_fill, "填充颜色（仅面选区）").changed() {
                    style.fill = custom_fill.then_some([0, 120, 255, 96]);
                }
                if let Some(rgba) = &mut style.fill {
                    let mut color = egui::Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], rgba[3]);
                    if ui.color_edit_button_srgba(&mut color).changed() {
                        *rgba = color.to_srgba_unmultiplied();
                    }
                }
                let mut custom_width = style.width.is_some();
                if ui.checkbox(&mut custom_width, "自定义线宽").changed() {
                    style.width = custom_width.then_some(1.0);
                }
                if let Some(width) = &mut style.width {
                    ui.horizontal(|ui| { ui.label("线宽"); ui.add(egui::DragValue::new(width).range(0.1..=65535.0).speed(0.1)); });
                    ui.checkbox(&mut style.scale_width, "随图像缩放线宽");
                }
                let valid = style.validate().is_ok();
                if !valid { ui.label("颜色或线宽无法保存到 ImageJ ROI。 "); }
                ui.horizontal(|ui| {
                    if ui.add_enabled(valid, accent_button("保存")).clicked() { Some(true) }
                    else if ui.button("取消").clicked() { Some(false) } else { None }
                }).inner
            }
            Prompt::Bin {options,max} => {
                ui.heading("图像分箱");
                ui.label("合并相邻像素和切片；边缘不足一组的部分将舍弃。");
                egui::Grid::new("bin_options").num_columns(2).show(ui,|ui| {
                    ui.label("X 系数");ui.add(egui::DragValue::new(&mut options.x).range(1..=max[0]));ui.end_row();
                    ui.label("Y 系数");ui.add(egui::DragValue::new(&mut options.y).range(1..=max[1]));ui.end_row();
                    ui.label("Z 系数");ui.add(egui::DragValue::new(&mut options.z).range(1..=max[2]));ui.end_row();
                    ui.label("统计方法");egui::ComboBox::from_id_salt("bin_method").selected_text(options.method.label()).show_ui(ui,|ui|for method in imagej_rust::binning::Method::ALL {ui.selectable_value(&mut options.method,method,method.label());});ui.end_row();
                });
                if options.method==imagej_rust::binning::Method::Median {
                    ui.label("沿用 ImageJ 1.x 算法：例如 2 × 2 的 1、2、3、4 得到 1；Z 方向使用平均值。");
                    if options.x==1 && options.y==1 {ui.label("注意：1 × 1 的中位数结果为 0。");}
                }
                if options.method==imagej_rust::binning::Method::Sum {ui.label("灰度整数总和会截断；RGB 总和按 8 位回绕且首片会缩放，不宜用于定量。");}
                ui.horizontal(|ui| {if ui.add(accent_button("应用")).clicked(){Some(true)}else if ui.button("取消").clicked(){Some(false)}else{None}}).inner
            }
            Prompt::Resize(options) => {
                ui.heading("调整图像尺寸");
                ui.label("生成新图像栈；面选区按外接矩形裁切。");
                egui::Grid::new("resize_options").num_columns(2).show(ui,|ui| {
                    ui.label("宽度");ui.add(egui::DragValue::new(&mut options.width).range(1..=100000));ui.end_row();
                    ui.label("高度");ui.add(egui::DragValue::new(&mut options.height).range(1..=100000));ui.end_row();
                    ui.label("插值");egui::ComboBox::from_id_salt("resize_method").selected_text(options.interpolation.label()).show_ui(ui,|ui|for method in imagej_rust::resize::Interpolation::ALL {ui.selectable_value(&mut options.interpolation,method,method.label());});ui.end_row();
                });
                ui.checkbox(&mut options.average,"缩小时平均以减少混叠");
                ui.horizontal(|ui| {if ui.add(accent_button("创建")).clicked(){Some(true)}else if ui.button("取消").clicked(){Some(false)}else{None}}).inner
            }
            Prompt::Gaussian { sigma, all_slices } => {
                ui.heading("高斯模糊");
                ui.label("半径为高斯标准差，单位为像素；面选区外像素参与滤波但不会被修改。");
                ui.add(egui::DragValue::new(sigma).range(0.0..=10000.0).speed(0.1));
                if app.doc().is_some_and(|doc| doc.state.stack.frames().len() > 1) { ui.checkbox(all_slices, "处理整个图像栈"); }
                ui.horizontal(|ui| {
                    if ui.add_enabled(sigma.is_finite(), accent_button("应用")).clicked() { Some(true) }
                    else if ui.button("取消").clicked() { Some(false) } else { None }
                }).inner
            }
            Prompt::SubtractBackground { options, all_slices } => {
                ui.heading("背景处理");
                ui.label("估计并扣除平缓背景；面选区外像素保持不变。");
                ui.horizontal(|ui| { ui.label("半径（像素）"); ui.add(egui::DragValue::new(&mut options.radius).range(0.0002..=10000.0).speed(0.5)); });
                ui.checkbox(&mut options.light_background,"亮背景");
                ui.checkbox(&mut options.smooth,"平滑后估计背景");
                ui.checkbox(&mut options.paraboloid,"使用滑动抛物面");
                ui.checkbox(&mut options.create_background,"只生成背景，不相减");
                if app.doc().is_some_and(|d| d.state.stack.frames().len()>1) {
                    ui.checkbox(all_slices,"处理整个图像栈");
                }
                if app.doc().is_some_and(|d| d.frame().pixels().is_color()) {
                    ui.checkbox(&mut options.separate_colors,"RGB 分通道处理（关闭时处理亮度）");
                }
                let valid=options.radius.is_finite() && options.radius>0.0001 && options.radius<=10000.0;
                ui.horizontal(|ui| {
                    if ui.add_enabled(valid,accent_button("应用")).clicked() { Some(true) }
                    else if ui.button("取消").clicked() { Some(false) } else { None }
                }).inner
            }
            Prompt::Outline {background, all_slices} => {
                ui.heading("提取二值轮廓");
                ui.label("保留前景的单像素边界；需要 8 位二值图像。");
                ui.horizontal(|ui| {
                    ui.label("背景像素值");
                    egui::ComboBox::from_id_salt("outline_background").selected_text(background.to_string())
                        .show_ui(ui, |ui| {ui.selectable_value(&mut *background,0,"0");ui.selectable_value(&mut *background,255,"255");});
                });
                if app.doc().is_some_and(|d|d.state.stack.frames().len()>1) {ui.checkbox(all_slices,"处理整个图像栈");}
                ui.label("面选区外像素保持不变，图像最外侧像素沿用原值；结果可撤销。");
                ui.horizontal(|ui| {
                    if ui.add(accent_button("应用")).clicked() {Some(true)}
                    else if ui.button("取消").clicked() {Some(false)} else {None}
                }).inner
            }
            Prompt::Watershed { background, all_slices } => {
                ui.heading("分水岭分割");
                ui.label("按距离图分开相互接触的目标；需要 8 位二值图像。");
                ui.horizontal(|ui| {
                    ui.label("背景像素值");
                    egui::ComboBox::from_id_salt("watershed_background").selected_text(background.to_string())
                        .show_ui(ui, |ui| {ui.selectable_value(&mut *background,0,"0");ui.selectable_value(&mut *background,255,"255");});
                });
                if app.doc().is_some_and(|d|d.state.stack.frames().len()>1) {ui.checkbox(all_slices,"处理整个图像栈");}
                ui.label("忽略选区，结果可撤销；分割线可能需要人工检查。");
                ui.horizontal(|ui| {
                    if ui.add(accent_button("应用")).clicked() {Some(true)}
                    else if ui.button("取消").clicked() {Some(false)} else {None}
                }).inner
            }
            Prompt::DistanceMap { depth, background, edge_background, all_slices, mode } => {
                use imagej_rust::distance::Mode;
                ui.heading(mode.label());
                ui.label(match mode {
                    Mode::Ultimate => "保留距离图的显著极大值点，点的数值表示到背景的距离。",
                    Mode::Voronoi => "按距离划分目标之间的区域，保留分界线上的距离值。",
                    Mode::Map => "每个前景像素记录它到最近背景像素的距离，单位为像素。",
                });
                egui::Grid::new("distance_options").num_columns(2).show(ui, |ui| {
                    ui.label("背景像素值");
                    egui::ComboBox::from_id_salt("distance_background").selected_text(background.to_string())
                        .show_ui(ui, |ui| { ui.selectable_value(&mut *background,0,"0");ui.selectable_value(&mut *background,255,"255"); });
                    ui.end_row();
                    ui.label("输出位深");
                    egui::ComboBox::from_id_salt("distance_depth").selected_text(depth.label())
                        .show_ui(ui, |ui| for d in imagej_rust::distance::Depth::ALL {ui.selectable_value(&mut *depth,d,d.label());});
                    ui.end_row();
                });
                if *mode == Mode::Map {ui.checkbox(edge_background,"把图像外侧视为背景");}
                if app.doc().is_some_and(|d|d.state.stack.frames().len()>1) {ui.checkbox(all_slices,"处理整个图像栈");}
                ui.label(if *mode == Mode::Map {"忽略选区；将生成新图像。图中没有背景时请启用图像外侧背景。"} else {"忽略选区；结果为新图像，容差采用 ImageJ 默认值 0.5 像素。"});
                ui.horizontal(|ui| {
                    if ui.add(accent_button("生成")).clicked() { Some(true) }
                    else if ui.button("取消").clicked() { Some(false) } else { None }
                }).inner
            }
            Prompt::RotateArbitrary { options, all_slices, enlarge, use_background, background } => {
                ui.heading("任意角度旋转");
                ui.label("顺时针为正；默认用零值填充空白区域。");
                egui::Grid::new("rotation_options").num_columns(2).show(ui, |ui| {
                    ui.label("角度（°）");
                    ui.add(egui::DragValue::new(&mut options.degrees).speed(0.1)); ui.end_row();
                    ui.label("插值");
                    egui::ComboBox::from_id_salt("rotation_interpolation").selected_text(options.interpolation.label())
                        .show_ui(ui, |ui| for method in imagej_rust::resize::Interpolation::ALL {
                            ui.selectable_value(&mut options.interpolation, method, method.label());
                        }); ui.end_row();
                });
                ui.horizontal(|ui| {
                    ui.checkbox(&mut *use_background, "使用背景颜色");
                    ui.add_enabled_ui(*use_background, |ui| { ui.color_edit_button_srgb(background); });
                });
                if *use_background && app.doc().is_some_and(|d| !d.frame().pixels().is_color()) {
                    ui.label("灰度图按当前颜色表和显示范围匹配最近的背景颜色。");
                }
                if app.doc().is_some_and(|d| d.state.stack.frames().len()>1) { ui.checkbox(all_slices, "处理整个图像栈"); }
                let can_enlarge = app.doc().is_some_and(|d| {
                    let (w,h)=d.frame().dimensions();
                    d.state.roi.as_ref().and_then(|s|s.bounds()).is_none_or(|b| b.x==(0..w) && b.y==(0..h))
                });
                if !can_enlarge { *enlarge=false; }
                ui.add_enabled(can_enlarge, egui::Checkbox::new(&mut *enlarge, "扩大画布以保留旋转内容"));
                if *enlarge && app.doc().is_some_and(|d|d.state.stack.frames().len()>1) && !*all_slices {
                    ui.label("整个图像栈都会扩展画布，只有当前切片旋转。");
                }
                if !can_enlarge { ui.label("扩大画布需要选中整张图像或取消面选区。"); }
                if !*enlarge { ui.label("输出尺寸不变，超出图像的内容将被裁切。"); }
                if app.doc().is_some_and(|d| d.state.stack.scale.pixel_width != d.state.stack.scale.pixel_height) {
                    ui.label("像素宽高不等：旋转后标定值保持不变，定量测量前请核对。");
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(options.degrees.is_finite(), accent_button("应用")).clicked() { Some(true) }
                    else if ui.button("取消").clicked() { Some(false) } else { None }
                }).inner
            }
            Prompt::FindEdges { all_slices, sharpen } => {
                ui.heading(if *sharpen { "锐化" } else { "查找边缘" });
                ui.label(if *sharpen { "使用 3 × 3 锐化核；面选区外像素保持不变。" } else { "使用 Sobel 算子；面选区外像素保持不变。" });
                ui.checkbox(all_slices, "处理整个图像栈");
                ui.horizontal(|ui| {
                    if ui.add(accent_button("应用")).clicked() { Some(true) }
                    else if ui.button("取消").clicked() { Some(false) } else { None }
                }).inner
            }
            Prompt::Convolve { text, normalize, all_slices } => {
                ui.heading("自定义卷积");
                ui.label("输入奇数行、奇数列的卷积核；每行用空格分隔。");
                ui.add(egui::TextEdit::multiline(text).desired_rows(6).desired_width(310.0).font(egui::TextStyle::Monospace));
                ui.checkbox(normalize, "按卷积核系数之和归一化");
                if app.doc().is_some_and(|d| d.state.stack.frames().len() > 1) { ui.checkbox(all_slices, "处理整个图像栈"); }
                ui.label("面选区外像素保持不变，邻域可使用选区外像素；RGB 逐通道处理。");
                let parsed = imagej_rust::convolve::Kernel::parse(text, *normalize);
                if let Err(error) = &parsed { ui.label(*error); }
                ui.horizontal(|ui| {
                    if ui.add_enabled(parsed.is_ok(), accent_button("应用")).clicked() { Some(true) }
                    else if ui.button("取消").clicked() { Some(false) } else { None }
                }).inner
            }
            Prompt::Bandpass { options, all_slices, show_filter } => {
                use imagej_rust::fourier::StripeDirection;
                ui.heading("FFT 带通滤波");
                ui.label("按结构大小过滤当前切片；面选区外保持不变。");
                egui::Grid::new("bandpass_options").num_columns(2).show(ui, |ui| {
                    ui.label("滤除大于（像素）");
                    ui.add(egui::DragValue::new(&mut options.large).range(0.0..=100000.0)); ui.end_row();
                    ui.label("滤除小于（像素）");
                    ui.add(egui::DragValue::new(&mut options.small).range(0.0..=100000.0)); ui.end_row();
                    ui.label("抑制条纹");
                    egui::ComboBox::from_id_salt("bandpass_direction").selected_text(options.stripes.label())
                        .show_ui(ui, |ui| for direction in StripeDirection::ALL {
                            ui.selectable_value(&mut options.stripes, direction, direction.label());
                        }); ui.end_row();
                    ui.label("方向容差（%）");
                    ui.add(egui::DragValue::new(&mut options.tolerance).range(0.0..=100.0)); ui.end_row();
                });
                ui.checkbox(&mut options.autoscale, "滤波后自动缩放灰度");
                ui.add_enabled_ui(options.autoscale, |ui| { ui.checkbox(&mut options.saturate, "缩放时允许 1% 饱和"); });
                ui.checkbox(show_filter, "显示滤波器");
                if app.doc().is_some_and(|d| d.state.stack.frames().len()>1) { ui.checkbox(all_slices, "处理整个图像栈"); }
                let valid = [options.large, options.small, options.tolerance].iter().all(|v| v.is_finite());
                ui.horizontal(|ui| {
                    if ui.add_enabled(valid, accent_button("应用")).clicked() { Some(true) }
                    else if ui.button("取消").clicked() { Some(false) } else { None }
                }).inner
            }
            Prompt::RankFilter { method, radius, threshold, all_slices } => {
                ui.heading(method.label());
                ui.label("半径（像素）；仅修改面选区，邻域包含选区外像素。");
                ui.add(egui::DragValue::new(radius).range(0.0..=method.max_radius()).speed(0.1));
                if app.doc().is_some_and(|doc| doc.state.stack.frames().len() > 1) { ui.checkbox(all_slices, "处理整个图像栈"); }
                if matches!(method, imagej_rust::rank_filter::Method::BrightOutliers | imagej_rust::rank_filter::Method::DarkOutliers) {
                    ui.horizontal(|ui| { ui.label("异常值阈值"); ui.add(egui::DragValue::new(threshold).range(0.0..=f32::MAX).speed(1.0)); });
                    ui.label("亮或暗方向按当前查找表判断。");
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(radius.is_finite() && threshold.is_finite(), accent_button("应用")).clicked() { Some(true) }
                    else if ui.button("取消").clicked() { Some(false) } else { None }
                }).inner
            }
            Prompt::NewImage(options) => {
                ui.heading("新建图像");
                egui::Grid::new("new_image_options").num_columns(2).show(ui, |ui| {
                    ui.label("名称"); ui.text_edit_singleline(&mut options.title); ui.end_row();
                    ui.label("宽度"); ui.add(egui::DragValue::new(&mut options.width).range(1..=100000)); ui.end_row();
                    ui.label("高度"); ui.add(egui::DragValue::new(&mut options.height).range(1..=100000)); ui.end_row();
                    ui.label("切片数"); ui.add(egui::DragValue::new(&mut options.slices).range(1..=100000)); ui.end_row();
                    ui.label("类型"); egui::ComboBox::from_id_salt("new_kind").selected_text(options.kind.label()).show_ui(ui, |ui| {
                        for kind in imagej_rust::new_image::Kind::ALL { ui.selectable_value(&mut options.kind, kind, kind.label()); }
                    }); ui.end_row();
                    ui.label("填充"); egui::ComboBox::from_id_salt("new_fill").selected_text(options.fill.label()).show_ui(ui, |ui| {
                        for fill in imagej_rust::new_image::Fill::ALL { ui.selectable_value(&mut options.fill, fill, fill.label()); }
                    }); ui.end_row();
                });
                if options.inverted_lut() { ui.label("16 位及浮点白色图像像素为零，使用反相灰度显示。"); }
                if !options.valid() { ui.label("请填写名称，图像数据不得超过 768 MiB。"); }
                ui.horizontal(|ui| {
                    if ui.add_enabled(options.valid(), accent_button("创建")).clicked() { Some(true) }
                    else if ui.button("取消").clicked() { Some(false) } else { None }
                }).inner
            }
            Prompt::RenameRoi { index, name } => {
                ui.heading("重命名选区");
                ui.add(egui::TextEdit::singleline(name).desired_width(260.0));
                let valid = imagej_rust::roi_manager::valid_name(name)
                    && app.roi_entries.iter().enumerate().all(|(i, entry)| i == *index || entry.name != name.trim());
                if !valid { ui.label("请输入不重复的名称，且不能以公式字符开头。"); }
                ui.horizontal(|ui| {
                    if ui.add_enabled(valid, accent_button("保存名称")).clicked() { Some(true) }
                    else if ui.button("取消").clicked() { Some(false) }
                    else { None }
                }).inner
            }
            Prompt::PixelMath { operation, value, all_slices } => {
                ui.heading(format!("像素运算：{}", operation.label()));
                ui.label("有面选区时只处理选区；整栈使用当前显示范围。");
                let unary = matches!(operation, imagej_rust::pixel_math::Operation::Square | imagej_rust::pixel_math::Operation::SquareRoot | imagej_rust::pixel_math::Operation::Absolute | imagej_rust::pixel_math::Operation::Log | imagej_rust::pixel_math::Operation::Exp);
                if !unary { ui.add(egui::DragValue::new(value).speed(0.1)); }
                if app.doc().is_some_and(|doc| doc.state.stack.frames().len() > 1) { ui.checkbox(all_slices, "处理整个图像栈"); }
                let valid = value.is_finite() && (!matches!(operation, imagej_rust::pixel_math::Operation::Divide) || *value != 0.0);
                ui.horizontal(|ui| {
                    if ui.add_enabled(valid, accent_button("应用")).clicked() { Some(true) }
                    else if ui.button("取消").clicked() { Some(false) }
                    else { None }
                }).inner
            }
            Prompt::Duplicate { start, end, slices, crop, can_crop } => {
                ui.heading("复制图像");
                ui.label(format!("选择切片范围（共 {} 张）", slices));
                ui.horizontal(|ui| {
                    ui.label("起始");
                    ui.add(egui::DragValue::new(start).range(1..=*slices));
                    ui.label("结束");
                    ui.add(egui::DragValue::new(end).range(1..=*slices));
                });
                ui.add_enabled(*can_crop, egui::Checkbox::new(crop, "仅复制矩形选区"));
                ui.horizontal(|ui| {
                    if ui.add_enabled(*start <= *end, accent_button("创建副本")).clicked() { Some(true) }
                    else if ui.button("取消").clicked() { Some(false) }
                    else { None }
                }).inner
            }
            Prompt::DuplicateHyper { ranges, limits, crop, can_crop } => {
                ui.heading("复制多维图像");
                ui.label("选择保留的通道、Z 切片和时间帧范围。");
                egui::Grid::new("duplicate_hyper_ranges").num_columns(4).show(ui, |ui| {
                    for (i, label) in ["通道 C", "切片 Z", "时间 T"].into_iter().enumerate() {
                        ui.label(label);
                        ui.add(egui::DragValue::new(&mut ranges[i][0]).range(1..=limits[i]));
                        ui.label("至");
                        ui.add(egui::DragValue::new(&mut ranges[i][1]).range(1..=limits[i]));
                        ui.end_row();
                    }
                });
                ui.add_enabled(*can_crop, egui::Checkbox::new(crop, "仅复制矩形选区"));
                let valid = ranges.iter().all(|r| r[0] <= r[1]);
                ui.horizontal(|ui| {
                    if ui.add_enabled(valid, accent_button("创建副本")).clicked() { Some(true) }
                    else if ui.button("取消").clicked() { Some(false) } else { None }
                }).inner
            }
            Prompt::SplitStack { start, end, slices } => {
                ui.heading("将切片拆分为单图");
                ui.label(format!("选择切片范围（共 {slices} 张）；原图像栈保持打开。"));
                ui.horizontal(|ui| {
                    ui.label("起始");
                    ui.add(egui::DragValue::new(start).range(1..=*slices));
                    ui.label("结束");
                    ui.add(egui::DragValue::new(end).range(1..=*slices));
                });
                if *start <= *end { ui.label(format!("将创建 {} 个图像标签。", *end - *start + 1)); }
                ui.horizontal(|ui| {
                    if ui.add_enabled(*start <= *end, accent_button("拆分")).clicked() { Some(true) }
                    else if ui.button("取消").clicked() { Some(false) } else { None }
                }).inner
            }
            Prompt::ImagesToStack { selected, concatenate } => {
                ui.heading(if *concatenate { "连接图像栈" } else { "将图像合成为图像栈" });
                ui.label(if *concatenate { "按列表顺序连接所选图像的全部切片；较小图像居中，空白填零。源图像保持打开。" } else { "按列表顺序使用所选图像的当前切片；较小图像居中，空白填零。源图像保持打开。" });
                ui.label("所选图像须使用相同像素类型、空间标定和查找表。");
                ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                    for (doc, selected) in app.docs.iter().zip(selected.iter_mut()) {
                        let detail = if *concatenate { format!("{} 张切片", doc.state.stack.frames().len()) } else { format!("切片 {}", doc.state.page + 1) };
                        ui.checkbox(selected, format!("{}（{}）", doc.title, detail));
                    }
                });
                let valid = selected.iter().filter(|&&v| v).count() >= 2;
                ui.horizontal(|ui| {
                    if ui.add_enabled(valid, accent_button("合成")).clicked() { Some(true) }
                    else if ui.button("取消").clicked() { Some(false) } else { None }
                }).inner
            }
            Prompt::Calculator { first, second, operation } => {
                ui.heading("图像计算器");
                for (label, selected) in [("图像 1", first), ("图像 2", second)] {
                    ui.horizontal(|ui| {
                        ui.label(label);
                        egui::ComboBox::from_id_salt(("calculator", label)).selected_text(&app.docs[*selected].title).width(230.0).show_ui(ui, |ui| {
                            for (i, doc) in app.docs.iter().enumerate() { ui.selectable_value(selected, i, &doc.title); }
                        });
                    });
                }
                egui::ComboBox::from_id_salt("calculator_operation").selected_text(operation.label()).show_ui(ui, |ui| {
                    for candidate in imagej_rust::calculator::Operation::ALL { ui.selectable_value(operation, candidate, candidate.label()); }
                });
                ui.label("结果类型由图像 1 决定：灰度输出 32 位浮点，彩色按 RGB 通道计算并保留图像 1 的透明度。彩色图像 1 可与 8 位灰度图计算；单切片可与图像栈逐层运算。");
                ui.horizontal(|ui| {
                    if ui.add(accent_button("计算")).clicked() { Some(true) }
                    else if ui.button("取消").clicked() { Some(false) } else { None }
                }).inner
            }
            Prompt::MergeChannels(selected) | Prompt::ExportRgb16(selected) | Prompt::ExportRgb16Png(selected) => {
                ui.heading(if export_png16 {"导出 16 位彩色 PNG"} else if export_rgb16 {"导出 16 位彩色 TIFF"} else {"合成颜色通道"});
                ui.label(if export_rgb16 {"选择 16 位灰度图像，未选择的颜色通道将填充为零。"} else {"选择 8 位灰度图像，未选择的颜色通道将填充为零。"});
                for (channel, label) in ["红", "绿", "蓝", "透明度"].iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(*label);
                        let text = selected[channel].map(|i| app.docs[i].title.as_str()).unwrap_or("未选择");
                        egui::ComboBox::from_id_salt(("merge_channel", channel)).selected_text(text).width(230.0).show_ui(ui, |ui| {
                            ui.selectable_value(&mut selected[channel], None, "未选择");
                            for (i, doc) in app.docs.iter().enumerate() {
                                if if export_rgb16 { matches!(doc.frame().pixels(), imagej_rust::model::Pixels::Gray16(_)) } else { matches!(doc.frame().pixels(), imagej_rust::model::Pixels::Gray8(_)) } {
                                    ui.selectable_value(&mut selected[channel], Some(i), &doc.title);
                                }
                            }
                        });
                    });
                }
                ui.label(if export_png16 {"导出各通道当前切片；尺寸与空间标定须一致。PNG 不保存空间标定。"} else {"所选图像的尺寸、切片数量和空间标定须一致。"});
                ui.horizontal(|ui| {
                    if ui.add_enabled(selected.iter().any(Option::is_some), accent_button(if export_rgb16 {"选择保存位置"} else {"合成"})).clicked() { Some(true) }
                    else if ui.button("取消").clicked() { Some(false) }
                    else { None }
                }).inner
            }
            Prompt::Projection { start, end, slices, all_times, is_hyperstack, project_time, .. } => {
                ui.heading("图像栈投影");
                ui.label(format!("{}范围（共 {} 张，包含起止位置）", if *project_time {"时间帧"} else {"Z 切片"}, slices));
                if *is_hyperstack && !*project_time { ui.checkbox(all_times, "处理全部时间帧"); }
                ui.horizontal(|ui| {
                    ui.label("起始");
                    ui.add(egui::DragValue::new(start).range(1..=*slices));
                    ui.label("结束");
                    ui.add(egui::DragValue::new(end).range(1..=*slices));
                });
                ui.horizontal(|ui| {
                    if ui.add_enabled(*start <= *end, accent_button("生成投影")).clicked() { Some(true) }
                    else if ui.button("取消").clicked() { Some(false) }
                    else { None }
                }).inner
            }
            Prompt::Scale(scale) => {
                ui.heading("设置空间标定");
                ui.add_space(5.0);
                egui::Grid::new("scale_input").show(ui, |ui| {
                    ui.label("像素宽度");
                    ui.add(egui::DragValue::new(&mut scale.pixel_width).speed(0.001).max_decimals(10));
                    ui.end_row();
                    ui.label("像素高度");
                    ui.add(egui::DragValue::new(&mut scale.pixel_height).speed(0.001).max_decimals(10));
                    ui.end_row();
                    ui.label("切片间距");
                    ui.add(egui::DragValue::new(&mut scale.pixel_depth).speed(0.001).max_decimals(10));
                    ui.end_row();
                    ui.label("单位");
                    ui.add(egui::TextEdit::singleline(&mut scale.unit).desired_width(120.0).hint_text("um"));
                    ui.end_row();
                });
                ui.label(RichText::new("填写像素宽高、切片间距及单位。").color(SUBTLE));
                ui.add_space(5.0);
                let valid = scale.pixel_width.is_finite() && scale.pixel_width > 0.0
                    && scale.pixel_height.is_finite() && scale.pixel_height > 0.0
                    && scale.pixel_depth.is_finite() && scale.pixel_depth > 0.0
                    && !scale.unit.trim().is_empty() && !scale.unit.chars().any(char::is_control);
                ui.horizontal(|ui| {
                    if ui.add_enabled(valid, accent_button("应用标定")).clicked() { Some(true) }
                    else if ui.button("取消").clicked() { Some(false) }
                    else { None }
                }).inner
            }
            Prompt::ScaleFromLine { from, to, known, aspect, unit } => {
                ui.heading("用直线标定");
                let dx = from[0].abs_diff(to[0]) as f64;
                let dy = from[1].abs_diff(to[1]) as f64;
                ui.label(format!("直线跨度：水平 {} 像素，垂直 {} 像素", dx, dy));
                ui.label("输入这条直线对应的实际长度和单位。");
                egui::Grid::new("line_calibration").num_columns(2).show(ui, |ui| {
                    ui.label("已知长度");
                    ui.add(egui::DragValue::new(known).speed(0.01).max_decimals(10)); ui.end_row();
                    ui.label("像素高宽比");
                    ui.add(egui::DragValue::new(aspect).speed(0.01).max_decimals(10)); ui.end_row();
                    ui.label("长度单位");
                    ui.add(egui::TextEdit::singleline(unit).desired_width(120.0)); ui.end_row();
                });
                ui.label("正方形像素的高宽比为 1；切片间距保持原值。");
                let result = app.doc().map(|doc| doc.state.stack.scale.from_known_line(*from, *to, *known, *aspect, unit));
                let valid = matches!(result, Some(Ok(_)));
                if let Some(Ok(scale)) = result {
                    ui.label(format!("像素尺寸：{} × {} {}", imagej_rust::scale_bar::format_length(scale.pixel_width), imagej_rust::scale_bar::format_length(scale.pixel_height), scale.unit));
                } else if let Some(Err(error)) = result { ui.label(error); }
                ui.horizontal(|ui| {
                    if ui.add_enabled(valid, accent_button("应用标定")).clicked() { Some(true) }
                    else if ui.button("取消").clicked() { Some(false) } else { None }
                }).inner
            }
            Prompt::ScaleBar(options) => {
                use imagej_rust::scale_bar::{bar_length, format_length, Corner, Orientation};
                ui.heading("添加比例尺");
                ui.label("生成当前切片的彩色出图副本，原始测量像素保持不变。");
                if let Some(doc) = app.doc() {
                    let scale = &doc.state.stack.scale;
                    ui.label(format!("当前标定：{} × {} {} / 像素", scale.pixel_width, scale.pixel_height, scale.unit));
                    egui::Grid::new("scale_bar_options").num_columns(2).show(ui, |ui| {
                        ui.label("方向");
                        egui::ComboBox::from_id_salt("scale_bar_orientation").selected_text(options.orientation.label())
                            .show_ui(ui, |ui| for orientation in Orientation::ALL { ui.selectable_value(&mut options.orientation, orientation, orientation.label()); });
                        ui.end_row();
                        ui.label(format!("长度（{}）", scale.unit));
                        let pixel_size = if options.orientation == Orientation::Horizontal {scale.pixel_width} else {scale.pixel_height};
                        ui.add(egui::DragValue::new(&mut options.length).speed(pixel_size));
                        ui.end_row();
                        ui.label("线宽（像素）");
                        ui.add(egui::DragValue::new(&mut options.thickness).range(1..=1000));
                        ui.end_row();
                        ui.label("字体大小（像素）");
                        ui.add(egui::DragValue::new(&mut options.font_size).range(4.0..=512.0));
                        ui.end_row();
                        ui.label("位置");
                        egui::ComboBox::from_id_salt("scale_bar_corner").selected_text(options.corner.label())
                            .show_ui(ui, |ui| for corner in Corner::ALL { ui.selectable_value(&mut options.corner, corner, corner.label()); });
                        ui.end_row();
                    });
                    ui.checkbox(&mut options.show_label, "显示长度和单位");
                    let mut dark = options.foreground == [0; 3];
                    if ui.checkbox(&mut dark, "使用黑色文字和线条").changed() {
                        options.foreground = if dark { [0; 3] } else { [255; 3] };
                    }
                    let mut background = options.background.is_some();
                    if ui.checkbox(&mut background, "添加反差背景").changed() {
                        options.background = background.then_some(if dark { [255; 3] } else { [0; 3] });
                    } else if background {
                        options.background = Some(if dark { [255; 3] } else { [0; 3] });
                    }
                    let dimensions = doc.frame().dimensions();
                    let extent = if options.orientation == Orientation::Horizontal {dimensions.0} else {dimensions.1};
                    match bar_length(scale, options.orientation, options.length, extent) {
                        Ok(length) => { ui.label(format!("实际长度：{} 像素，{} {}", length.pixels, format_length(length.represented), scale.unit)); }
                        Err(error) => { ui.label(error); }
                    }
                }
                ui.horizontal(|ui| {
                    if ui.add(accent_button("创建图片")).clicked() { Some(true) }
                    else if ui.button("取消").clicked() { Some(false) } else { None }
                }).inner
            }
            Prompt::Close(_) | Prompt::Quit => {
                ui.heading("关闭前放弃未保存的更改？");
                ui.label("选择取消可返回工作区保存图像或选区列表。");
                if app.processing.is_some() { ui.label("后台处理仍在进行；关闭图像或程序会放弃尚未应用的结果。"); }
                ui.horizontal(|ui| {
                    if ui.button("放弃并关闭").clicked() { Some(true) }
                    else if ui.button("取消").clicked() { Some(false) }
                    else { None }
                }).inner
            }
            Prompt::SaveMetadata(path) => {
                ui.heading("保存 TIFF");
                ui.label("当前版本保存像素、空间标定、C/Z/T 维度和支持的选区及叠加层；叠加样式和部分原文件元数据尚不能保留。");
                if app.doc().is_some_and(|doc| doc.composite) {
                    ui.label("复合通道的颜色和显示范围会写入 ImageJ 元数据；通道开关仅本程序保留。");
                }
                if app.doc().is_some_and(|doc| doc.frequency.is_some()) {
                    ui.label("频谱的逆变换数据不会写入 TIFF；重新打开后无法逆变换。");
                }
                ui.label(format!("保存到：{}", path.display()));
                ui.label(RichText::new("建议另存为新文件，保留原图。").color(SUBTLE));
                ui.horizontal(|ui| {
                    if ui.button("继续保存").clicked() { Some(true) }
                    else if ui.button("取消").clicked() { Some(false) }
                    else { None }
                }).inner
            }
            Prompt::ExportPngWithoutLut(path) => {
                ui.heading("导出 PNG");
                ui.label("PNG 将保存原始像素，当前颜色查找表不会写入；重新打开时外观可能不同。");
                ui.label(format!("保存到：{}", path.display()));
                ui.horizontal(|ui| {
                    if ui.button("继续导出").clicked() { Some(true) }
                    else if ui.button("取消").clicked() { Some(false) }
                    else { None }
                }).inner
            }
            Prompt::ExportFitsMetadata(path) => {
                ui.heading("导出 FITS 图像栈");
                ui.label("导出像素和统一的空间间距、单位；原文件 FITS 头、世界坐标、选区及查找表不会保留。请保留原始文件。");
                ui.label(format!("保存到：{}", path.display()));
                ui.horizontal(|ui| {
                    if ui.button("继续导出").clicked() { Some(true) }
                    else if ui.button("取消").clicked() { Some(false) }
                    else { None }
                }).inner
            }
            Prompt::About => {
                ui.heading(format!("ImageJ Rust {}", env!("CARGO_PKG_VERSION")));
                ui.label("Windows 科研图像工作台");
                ui.hyperlink_to("ImageJ 1.x 官方参考源码", "https://github.com/imagej/ImageJ/tree/a376e43fad41a7337f7f01433c9673ed376b40e6");
                ui.label("运行无需安装 Java。");
                egui::CollapsingHeader::new("中文字体许可").show(ui, |ui| {
                    ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
                        ui.label(include_str!("../../assets/OFL-Noto-CJK.txt"));
                    });
                });
                ui.button("关闭").clicked().then_some(false)
            }
        }.or_else(|| ui.input(|i| i.key_pressed(Key::Escape)).then_some(false))
    });
    match dialog.inner {
        None => app.prompt = Some(prompt),
        Some(false) => {}
        Some(true) => match prompt {
            Prompt::Gaussian { sigma, all_slices } => app.apply_gaussian(sigma, all_slices, ctx),
            Prompt::SubtractBackground {
                options,
                all_slices,
            } => app.subtract_background(options, all_slices, ctx),
            Prompt::Bandpass {
                options,
                all_slices,
                show_filter,
            } => app.bandpass(options, all_slices, show_filter, ctx),
            Prompt::Outline {
                background,
                all_slices,
            } => app.outline(background, all_slices, ctx),
            Prompt::Watershed {
                background,
                all_slices,
            } => app.watershed(background, all_slices, ctx),
            Prompt::DistanceMap {
                depth,
                background,
                edge_background,
                all_slices,
                mode,
            } => app.distance_map(depth, background, edge_background, all_slices, mode, ctx),
            Prompt::RotateArbitrary {
                options,
                all_slices,
                enlarge,
                use_background,
                background,
            } => app.rotate_arbitrary(
                options,
                all_slices,
                enlarge,
                use_background.then_some(background),
                ctx,
            ),
            Prompt::FindEdges {
                all_slices,
                sharpen,
            } => {
                if sharpen {
                    app.sharpen(all_slices, ctx)
                } else {
                    app.find_edges(all_slices, ctx)
                }
            }
            Prompt::Convolve {
                text,
                normalize,
                all_slices,
            } => match imagej_rust::convolve::Kernel::parse(&text, normalize) {
                Ok(kernel) => app.convolve(kernel, all_slices, ctx),
                Err(error) => app.error = Some(error.to_owned()),
            },
            Prompt::Resize(options) => app.resize_stack(options, ctx),
            Prompt::Bin { options, .. } => app.bin_stack(options, ctx),
            Prompt::RankFilter {
                method,
                radius,
                threshold,
                all_slices,
            } => app.apply_rank_filter(method, radius, threshold, all_slices, ctx),
            Prompt::NewImage(options) => app.create_image(options),
            Prompt::Scale(mut scale) => {
                scale.unit = scale.unit.trim().to_owned();
                if let Some(doc) = app.doc_mut() {
                    doc.edit(|state| state.stack.scale = scale);
                }
                app.status = "已更新空间标定。".into();
            }
            Prompt::ScaleFromLine {
                from,
                to,
                known,
                aspect,
                unit,
            } => app.apply_line_calibration(from, to, known, aspect, &unit),
            Prompt::ScaleBar(options) => app.add_scale_bar(options),
            Prompt::Close(index) => app.close_confirmed(ctx, Some(index)),
            Prompt::Quit => app.close_confirmed(ctx, None),
            Prompt::SaveMetadata(path) => app.save_tiff_to(path),
            Prompt::ExportFitsMetadata(path) => app.export_fits_to(path),
            Prompt::ExportPngWithoutLut(path) => app.export_png_to(path),
            Prompt::PixelMath {
                operation,
                value,
                all_slices,
            } => app.apply_pixel_math_stack(operation, value, all_slices, ctx),
            Prompt::Projection {
                method,
                start,
                end,
                all_times,
                ..
            } => app.project(method, start, end, all_times, ctx),
            Prompt::MergeChannels(channels) => app.merge_channels(channels),
            Prompt::ExportRgb16(channels) => app.export_rgb16(channels),
            Prompt::ExportRgb16Png(channels) => app.export_rgb16_png(channels),
            Prompt::Calculator {
                first,
                second,
                operation,
            } => app.calculate_images(first, second, operation),
            Prompt::RenameRoi { index, name } => {
                app.roi_entries[index].name = name.trim().to_owned();
                app.roi_dirty = true;
            }
            Prompt::OverlayStyle { index, style } => {
                if let Some(doc) = app.doc_mut() {
                    if index < doc.state.overlay.len() && doc.state.overlay[index].style != style {
                        doc.edit_overlay(|overlay| overlay[index].style = style);
                        app.status = "已更新叠加选区样式。".into();
                    }
                }
            }
            Prompt::Duplicate {
                start, end, crop, ..
            } => app.duplicate(start, end, crop),
            Prompt::DuplicateHyper { ranges, crop, .. } => app.duplicate_hyper(ranges, crop),
            Prompt::SplitStack { start, end, .. } => app.split_stack(start, end),
            Prompt::ImagesToStack {
                selected,
                concatenate,
            } => app.combine_images(&selected, concatenate),
            Prompt::About => {}
        },
    }
}
