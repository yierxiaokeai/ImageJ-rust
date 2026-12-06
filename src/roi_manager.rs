use crate::{
    image_file::{self, FileResult},
    model::{Bounds, Selection, StackAxes},
};
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub selection: Selection,
    /// Offset of normalized geometry, used when an overlay extends above or left of the image.
    pub offset: [i32; 2],
    /// One-based stack position, or None for an unbound selection.
    pub slice: Option<usize>,
    /// ImageJ C/Z/T positions; zero leaves that axis unrestricted.
    pub czt: Option<[usize; 3]>,
    pub style: Style,
}

/// ImageJ colors are RGBA; absent values retain ImageJ's default appearance.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Style {
    pub stroke: Option<[u8; 4]>,
    pub fill: Option<[u8; 4]>,
    pub width: Option<f32>,
    pub scale_width: bool,
}

impl Style {
    pub fn validate(self) -> FileResult<()> {
        if self.stroke == Some([0, 0, 0, 0]) || self.fill == Some([0, 0, 0, 0]) {
            return Err("完全透明的黑色不能表示为 ImageJ ROI 颜色。".into());
        }
        if self
            .width
            .is_some_and(|w| !w.is_finite() || w <= 0.0 || w > 65535.0)
        {
            return Err("选区线宽必须大于 0 且不超过 65535。".into());
        }
        Ok(())
    }
}

impl Entry {
    pub fn fits(&self, width: usize, height: usize) -> bool {
        self.offset == [0, 0] && fits(&self.selection, width, height)
    }
    pub fn target_page(&self, axes: StackAxes, current: usize) -> Option<usize> {
        let mut coordinates = axes.coordinates(current)?;
        if let Some(slice) = self.slice {
            return slice
                .checked_sub(1)
                .filter(|&page| axes.coordinates(page).is_some());
        }
        if let Some(czt) = self.czt {
            for i in 0..3 {
                if czt[i] > 0 {
                    coordinates[i] = czt[i] - 1;
                }
            }
        }
        axes.page(coordinates[0], coordinates[1], coordinates[2])
    }
    pub fn applies_to(&self, axes: StackAxes, page: usize) -> bool {
        let Some(coordinates) = axes.coordinates(page) else {
            return false;
        };
        if let Some(slice) = self.slice {
            return slice == page + 1;
        }
        if let Some(czt) = self.czt {
            return czt
                .into_iter()
                .zip(coordinates)
                .all(|(bound, current)| bound == 0 || bound == current + 1);
        }
        true
    }
}

pub fn valid_name(name: &str) -> bool {
    !name.chars().any(char::is_control)
        && !name.trim().is_empty()
        && !name.trim_start().starts_with(['=', '+', '-', '@'])
}

pub fn next_name(entries: &[Entry]) -> String {
    let mut index = 1;
    loop {
        let name = format!("选区 {index}");
        if entries.iter().all(|entry| entry.name != name) {
            return name;
        }
        index += 1;
    }
}

pub fn fits(selection: &Selection, width: usize, height: usize) -> bool {
    match selection {
        Selection::Rectangle(b) | Selection::Ellipse(b) => {
            b.x.start < b.x.end && b.y.start < b.y.end && b.x.end <= width && b.y.end <= height
        }
        Selection::Polygon { points, bounds } => {
            bounds.x.end <= width
                && bounds.y.end <= height
                && points.iter().all(|p| p[0] <= width && p[1] <= height)
        }
        Selection::Line { from, to } => [from, to].iter().all(|p| p[0] < width && p[1] < height),
    }
}

/// Keep intersecting ROI geometry, translating it into cropped image coordinates.
pub fn crop_translation(entry: &Entry, crop: &Bounds) -> Result<Option<Entry>, &'static str> {
    let (min_x, min_y, max_x, max_y) = match &entry.selection {
        Selection::Line { from, to } => (
            from[0].min(to[0]),
            from[1].min(to[1]),
            from[0].max(to[0]).max(from[0].min(to[0]).saturating_add(1)),
            from[1].max(to[1]).max(from[1].min(to[1]).saturating_add(1)),
        ),
        _ => {
            let b = entry.selection.bounds().expect("area selection has bounds");
            (b.x.start, b.y.start, b.x.end, b.y.end)
        }
    };
    let [ox, oy] = entry.offset.map(i64::from);
    let (min_x, min_y, max_x, max_y) = (
        min_x as i64 + ox,
        min_y as i64 + oy,
        max_x as i64 + ox,
        max_y as i64 + oy,
    );
    if max_x <= crop.x.start as i64
        || min_x >= crop.x.end as i64
        || max_y <= crop.y.start as i64
        || min_y >= crop.y.end as i64
    {
        return Ok(None);
    }
    let shifted_min = [min_x - crop.x.start as i64, min_y - crop.y.start as i64];
    let new_offset = [shifted_min[0].min(0), shifted_min[1].min(0)];
    let delta = [
        ox - crop.x.start as i64 - new_offset[0],
        oy - crop.y.start as i64 - new_offset[1],
    ];
    let offset = |p: [usize; 2]| -> [usize; 2] {
        [
            (p[0] as i64 + delta[0]) as usize,
            (p[1] as i64 + delta[1]) as usize,
        ]
    };
    let selection = match &entry.selection {
        Selection::Rectangle(b) | Selection::Ellipse(b) => {
            let a = offset([b.x.start, b.y.start]);
            let z = offset([b.x.end, b.y.end]);
            let translated = Bounds {
                x: a[0]..z[0],
                y: a[1]..z[1],
            };
            if matches!(entry.selection, Selection::Rectangle(_)) {
                Selection::Rectangle(translated)
            } else {
                Selection::Ellipse(translated)
            }
        }
        Selection::Polygon { points, .. } => {
            Selection::polygon(points.iter().copied().map(offset).collect())?
        }
        Selection::Line { from, to } => Selection::Line {
            from: offset(*from),
            to: offset(*to),
        },
    };
    let mut result = entry.clone();
    result.selection = selection;
    result.offset = [
        i32::try_from(new_offset[0]).map_err(|_| "选区坐标超出范围。")?,
        i32::try_from(new_offset[1]).map_err(|_| "选区坐标超出范围。")?,
    ];
    Ok(Some(result))
}

#[derive(Clone, Copy)]
pub enum SpatialTransform {
    FlipX,
    FlipY,
    RotateCw,
}

/// Transform an overlay in image coordinates, including geometry outside the image.
pub fn transform_entry(
    entry: &Entry,
    width: usize,
    height: usize,
    operation: SpatialTransform,
) -> Result<Entry, &'static str> {
    let width = i128::try_from(width).map_err(|_| "图像尺寸超出范围。")?;
    let height = i128::try_from(height).map_err(|_| "图像尺寸超出范围。")?;
    if width == 0 || height == 0 {
        return Err("图像尺寸无效。");
    }
    let line = matches!(entry.selection, Selection::Line { .. });
    let transform_point = |p: [usize; 2]| -> Result<[i128; 2], &'static str> {
        let x =
            i128::try_from(p[0]).map_err(|_| "选区坐标超出范围。")? + i128::from(entry.offset[0]);
        let y =
            i128::try_from(p[1]).map_err(|_| "选区坐标超出范围。")? + i128::from(entry.offset[1]);
        let inset = i128::from(line);
        Ok(match operation {
            SpatialTransform::FlipX => [width - inset - x, y],
            SpatialTransform::FlipY => [x, height - inset - y],
            SpatialTransform::RotateCw => [height - inset - y, x],
        })
    };
    let points = match &entry.selection {
        Selection::Rectangle(b) | Selection::Ellipse(b) => {
            vec![[b.x.start, b.y.start], [b.x.end, b.y.end]]
        }
        Selection::Polygon { points, .. } => points.clone(),
        Selection::Line { from, to } => vec![*from, *to],
    };
    let transformed = points
        .into_iter()
        .map(transform_point)
        .collect::<Result<Vec<_>, _>>()?;
    let min_x = transformed.iter().map(|p| p[0]).min().ok_or("选区为空。")?;
    let min_y = transformed.iter().map(|p| p[1]).min().ok_or("选区为空。")?;
    let origin = [min_x.min(0), min_y.min(0)];
    let offset = [
        i32::try_from(origin[0]).map_err(|_| "选区坐标超出范围。")?,
        i32::try_from(origin[1]).map_err(|_| "选区坐标超出范围。")?,
    ];
    let points = transformed
        .into_iter()
        .map(|p| -> Result<[usize; 2], &'static str> {
            Ok([
                usize::try_from(p[0] - origin[0]).map_err(|_| "选区坐标超出范围。")?,
                usize::try_from(p[1] - origin[1]).map_err(|_| "选区坐标超出范围。")?,
            ])
        })
        .collect::<Result<Vec<_>, _>>()?;
    let selection = match &entry.selection {
        Selection::Rectangle(_) | Selection::Ellipse(_) => {
            let a = points[0];
            let b = points[1];
            let bounds = Bounds {
                x: a[0].min(b[0])..a[0].max(b[0]),
                y: a[1].min(b[1])..a[1].max(b[1]),
            };
            if matches!(entry.selection, Selection::Rectangle(_)) {
                Selection::Rectangle(bounds)
            } else {
                Selection::Ellipse(bounds)
            }
        }
        Selection::Polygon { .. } => Selection::polygon(points)?,
        Selection::Line { .. } => Selection::Line {
            from: points[0],
            to: points[1],
        },
    };
    let mut result = entry.clone();
    result.selection = selection;
    result.offset = offset;
    Ok(result)
}

/// Transform selection edges and line endpoints with the corresponding image.
pub fn transform(
    selection: &Selection,
    width: usize,
    height: usize,
    operation: SpatialTransform,
) -> Result<Selection, &'static str> {
    if !fits(selection, width, height) {
        return Err("叠加选区超出图像范围，无法同步变换。");
    }
    let edge = |[x, y]: [usize; 2]| match operation {
        SpatialTransform::FlipX => [width - x, y],
        SpatialTransform::FlipY => [x, height - y],
        SpatialTransform::RotateCw => [height - y, x],
    };
    let pixel = |[x, y]: [usize; 2]| match operation {
        SpatialTransform::FlipX => [width - 1 - x, y],
        SpatialTransform::FlipY => [x, height - 1 - y],
        SpatialTransform::RotateCw => [height - 1 - y, x],
    };
    match selection {
        Selection::Line { from, to } => Ok(Selection::Line {
            from: pixel(*from),
            to: pixel(*to),
        }),
        Selection::Polygon { points, .. } => {
            Selection::polygon(points.iter().copied().map(edge).collect())
        }
        Selection::Rectangle(bounds) | Selection::Ellipse(bounds) => {
            let a = edge([bounds.x.start, bounds.y.start]);
            let b = edge([bounds.x.end, bounds.y.end]);
            let transformed = Bounds {
                x: a[0].min(b[0])..a[0].max(b[0]),
                y: a[1].min(b[1])..a[1].max(b[1]),
            };
            Ok(if matches!(selection, Selection::Rectangle(_)) {
                Selection::Rectangle(transformed)
            } else {
                Selection::Ellipse(transformed)
            })
        }
    }
}

pub fn save(path: &Path, entries: &[Entry]) -> FileResult<()> {
    image_file::write_file(path, |file| {
        let mut writer = csv::Writer::from_writer(file);
        let has_offset = entries.iter().any(|entry| entry.offset != [0, 0]);
        let has_style = has_offset || entries.iter().any(|entry| entry.style != Style::default());
        let has_czt = has_style || entries.iter().any(|entry| entry.czt.is_some());
        let has_positions = has_czt || entries.iter().any(|entry| entry.slice.is_some());
        if has_offset {
            writer.write_record([
                "name",
                "type",
                "x1",
                "y1",
                "x2",
                "y2",
                "slice",
                "channel",
                "z",
                "time",
                "stroke_rgba",
                "stroke_width",
                "scale_width",
                "fill_rgba",
                "offset_x",
                "offset_y",
            ])?;
        } else if has_style {
            writer.write_record([
                "name",
                "type",
                "x1",
                "y1",
                "x2",
                "y2",
                "slice",
                "channel",
                "z",
                "time",
                "stroke_rgba",
                "stroke_width",
                "scale_width",
                "fill_rgba",
            ])?;
        } else if has_czt {
            writer.write_record([
                "name", "type", "x1", "y1", "x2", "y2", "slice", "channel", "z", "time",
            ])?;
        } else if has_positions {
            writer.write_record(["name", "type", "x1", "y1", "x2", "y2", "slice"])?;
        } else {
            writer.write_record(["name", "type", "x1", "y1", "x2", "y2"])?;
        }
        for entry in entries {
            entry.style.validate()?;
            if entry.slice == Some(0) {
                return Err("选区切片位置必须从 1 开始。".into());
            }
            if entry.slice.is_some() && entry.czt.is_some() {
                return Err("选区不能同时指定单页位置和 C/Z/T 位置。".into());
            }
            if entry
                .czt
                .is_some_and(|v| v == [0, 0, 0] || v.iter().any(|&x| x > i32::MAX as usize))
            {
                return Err("选区 C/Z/T 位置无效。".into());
            }
            let czt = entry
                .czt
                .map(|v| v.map(|n| n.to_string()))
                .unwrap_or_default();
            let slice = entry
                .slice
                .map(|slice| slice.to_string())
                .unwrap_or_default();
            let stroke = entry
                .style
                .stroke
                .map(|[r, g, b, a]| format!("{r:02X}{g:02X}{b:02X}{a:02X}"))
                .unwrap_or_default();
            let width = entry.style.width.map(|v| v.to_string()).unwrap_or_default();
            let fill = entry
                .style
                .fill
                .map(|[r, g, b, a]| format!("{r:02X}{g:02X}{b:02X}{a:02X}"))
                .unwrap_or_default();
            let scale = if entry.style.scale_width { "1" } else { "0" };
            let xy = entry.offset.map(|v| v.to_string());
            if let Selection::Polygon { points, .. } = &entry.selection {
                let coordinates = points
                    .iter()
                    .map(|p| format!("{}:{}", p[0], p[1]))
                    .collect::<Vec<_>>()
                    .join(";");
                let mut row = vec![entry.name.as_str(), "polygon", &coordinates, "", "", ""];
                if has_positions {
                    row.push(&slice);
                }
                if has_czt {
                    row.extend(czt.iter().map(String::as_str));
                }
                if has_style {
                    row.extend([stroke.as_str(), width.as_str(), scale, fill.as_str()]);
                }
                if has_offset {
                    row.extend(xy.iter().map(String::as_str));
                }
                writer.write_record(row)?;
                continue;
            }
            let (kind, from, to) = match &entry.selection {
                Selection::Rectangle(b) => (
                    "rectangle",
                    [b.x.start, b.y.start],
                    [b.x.end - 1, b.y.end - 1],
                ),
                Selection::Ellipse(b) => (
                    "ellipse",
                    [b.x.start, b.y.start],
                    [b.x.end - 1, b.y.end - 1],
                ),
                Selection::Line { from, to } => ("line", *from, *to),
                Selection::Polygon { .. } => unreachable!(),
            };
            let mut row = vec![
                entry.name.clone(),
                kind.to_owned(),
                from[0].to_string(),
                from[1].to_string(),
                to[0].to_string(),
                to[1].to_string(),
            ];
            if has_positions {
                row.push(slice);
            }
            if has_czt {
                row.extend(czt);
            }
            if has_style {
                row.extend([stroke, width, scale.to_owned(), fill]);
            }
            if has_offset {
                row.extend(xy);
            }
            writer.write_record(row)?;
        }
        writer.flush()?;
        Ok(())
    })
}

pub fn load(path: &Path) -> FileResult<Vec<Entry>> {
    let mut reader = csv::Reader::from_path(path)?;
    let headers = reader.headers()?.clone();
    let has_offset = headers.iter().eq([
        "name",
        "type",
        "x1",
        "y1",
        "x2",
        "y2",
        "slice",
        "channel",
        "z",
        "time",
        "stroke_rgba",
        "stroke_width",
        "scale_width",
        "fill_rgba",
        "offset_x",
        "offset_y",
    ]);
    let has_fill = has_offset
        || headers.iter().eq([
            "name",
            "type",
            "x1",
            "y1",
            "x2",
            "y2",
            "slice",
            "channel",
            "z",
            "time",
            "stroke_rgba",
            "stroke_width",
            "scale_width",
            "fill_rgba",
        ]);
    let has_style = has_fill
        || headers.iter().eq([
            "name",
            "type",
            "x1",
            "y1",
            "x2",
            "y2",
            "slice",
            "channel",
            "z",
            "time",
            "stroke_rgba",
            "stroke_width",
            "scale_width",
        ]);
    let has_czt = has_style
        || headers.iter().eq([
            "name", "type", "x1", "y1", "x2", "y2", "slice", "channel", "z", "time",
        ]);
    let has_positions = has_czt
        || headers
            .iter()
            .eq(["name", "type", "x1", "y1", "x2", "y2", "slice"]);
    if !has_positions && headers.iter().ne(["name", "type", "x1", "y1", "x2", "y2"]) {
        return Err("选区文件表头无效。".into());
    }
    let mut entries = Vec::new();
    for record in reader.records() {
        let row = record?;
        if !valid_name(&row[0]) {
            return Err("选区名称为空、含控制字符或以电子表格公式字符开头。".into());
        }
        let slice = if has_positions && !row[6].is_empty() {
            let value: usize = row[6].parse()?;
            if value == 0 || value > u32::MAX as usize {
                return Err("选区切片位置无效。".into());
            }
            Some(value)
        } else {
            None
        };
        let czt = if has_czt && (7..10).any(|i| !row[i].is_empty()) {
            let mut result = [0usize; 3];
            for (offset, value) in result.iter_mut().enumerate() {
                *value = if row[7 + offset].is_empty() {
                    0
                } else {
                    row[7 + offset].parse()?
                };
                if *value > i32::MAX as usize {
                    return Err("选区 C/Z/T 位置无效。".into());
                }
            }
            if result == [0, 0, 0] || slice.is_some() {
                return Err("选区位置无效或互相冲突。".into());
            }
            Some(result)
        } else {
            None
        };
        let style = if has_style {
            let parse_color = |value: &str| -> FileResult<Option<[u8; 4]>> {
                if value.is_empty() {
                    return Ok(None);
                }
                if value.len() != 8 || !value.is_ascii() {
                    return Err("选区颜色格式无效。".into());
                }
                let mut rgba = [0; 4];
                for (i, component) in rgba.iter_mut().enumerate() {
                    *component = u8::from_str_radix(&value[i * 2..i * 2 + 2], 16)?;
                }
                Ok(Some(rgba))
            };
            let stroke = parse_color(&row[10])?;
            let fill = if has_fill {
                parse_color(&row[13])?
            } else {
                None
            };
            let width = if row[11].is_empty() {
                None
            } else {
                Some(row[11].parse()?)
            };
            let scale_width = match &row[12] {
                "0" => false,
                "1" => true,
                _ => return Err("选区线宽缩放标志无效。".into()),
            };
            Style {
                stroke,
                fill,
                width,
                scale_width,
            }
        } else {
            Style::default()
        };
        style.validate()?;
        let offset = if has_offset {
            [row[14].parse()?, row[15].parse()?]
        } else {
            [0, 0]
        };
        if &row[1] == "polygon" {
            let points = row[2]
                .split(';')
                .map(|p| -> FileResult<[usize; 2]> {
                    let (x, y) = p.split_once(':').ok_or("多边形顶点格式无效。")?;
                    Ok([x.parse()?, y.parse()?])
                })
                .collect::<FileResult<Vec<_>>>()?;
            entries.push(Entry {
                name: row[0].to_owned(),
                selection: Selection::polygon(points)?,
                offset,
                slice,
                czt,
                style,
            });
            continue;
        }
        let parse = |i: usize| -> FileResult<usize> { Ok(row[i].parse()?) };
        let from = [parse(2)?, parse(3)?];
        let to = [parse(4)?, parse(5)?];
        if from.iter().chain(to.iter()).any(|&p| p == usize::MAX) {
            return Err("选区坐标超出范围。".into());
        }
        let selection = match &row[1] {
            "rectangle" => Selection::Rectangle(Bounds::between(from, to)),
            "ellipse" => Selection::Ellipse(Bounds::between(from, to)),
            "line" => Selection::Line { from, to },
            _ => return Err("选区类型无效。".into()),
        };
        entries.push(Entry {
            name: row[0].to_owned(),
            selection,
            offset,
            slice,
            czt,
            style,
        });
    }
    Ok(entries)
}
