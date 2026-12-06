use super::*;
use imagej_rust::model::Bounds;

#[test]
fn hyperstack_duplicate_keeps_axes_channel_display_and_repositions_overlays() {
    use imagej_rust::{lut::Lut, model::StackAxes, roi_manager::Entry};
    let axes = StackAxes {
        channels: 3,
        slices: 3,
        frames: 2,
    };
    let frames = (0..18)
        .map(|i| Frame::new(2, 2, Pixels::Gray8(vec![i; 4])).unwrap())
        .collect();
    let mut stack = Stack::new(frames, Calibration::default()).unwrap();
    stack.set_axes(axes).unwrap();
    let mut doc = Document::new("超栈".into(), None, stack, false);
    doc.set_composite(true);
    doc.composite_channels[1].lut = Lut::Green;
    doc.composite_channels[1].display = [2.0, 70.0];
    let selection = Selection::Rectangle(Bounds { x: 0..1, y: 0..1 });
    for (name, slice, czt) in [
        ("global", None, None),
        ("wildcard", None, Some([0, 2, 2])),
        ("outside", None, Some([1, 0, 0])),
        ("page", Some(axes.page(2, 2, 1).unwrap() + 1), None),
    ] {
        doc.state.overlay.push(Entry {
            name: name.into(),
            selection: selection.clone(),
            slice,
            czt,
            offset: [0, 0],
            style: Default::default(),
        });
    }
    let mut app = App::new(Vec::new());
    app.add(doc);
    app.act(Action::Duplicate, &Context::default());
    assert!(matches!(app.prompt, Some(Prompt::DuplicateHyper { .. })));
    app.prompt = None;
    app.duplicate_hyper([[2, 3], [2, 3], [2, 2]], false);
    assert!(app.error.is_none());
    assert_eq!(app.docs.len(), 2);
    let result = &app.docs[1];
    assert_eq!(
        result.state.stack.axes(),
        StackAxes {
            channels: 2,
            slices: 2,
            frames: 1
        }
    );
    let values: Vec<_> = result
        .state
        .stack
        .frames()
        .iter()
        .map(|f| f.value_at(0, 0))
        .collect();
    assert_eq!(values, vec![13.0, 14.0, 16.0, 17.0]);
    assert!(result.composite);
    assert_eq!(result.composite_channels[0].lut, Lut::Green);
    assert_eq!(result.composite_channels[0].display, [2.0, 70.0]);
    assert_eq!(
        result
            .state
            .overlay
            .iter()
            .map(|e| e.name.as_str())
            .collect::<Vec<_>>(),
        vec!["global", "wildcard", "page"]
    );
    assert_eq!(result.state.overlay[1].czt, Some([0, 1, 1]));
    assert_eq!(result.state.overlay[2].slice, Some(4));
    assert_eq!(app.docs[0].state.overlay.len(), 4);
    app.active = 0;
    app.duplicate_hyper([[2, 2], [1, 3], [1, 2]], false);
    let single = &app.docs[2];
    assert!(!single.composite);
    assert_eq!(single.state.lut, Lut::Green);
    assert_eq!(single.display, [2.0, 70.0]);
}

#[test]
fn hyperstack_duplicate_crops_pixels_and_translates_overlays() {
    use imagej_rust::model::StackAxes;
    let mut stack = Stack::new(
        vec![Frame::new(2, 2, Pixels::Gray8(vec![1, 2, 3, 4])).unwrap(); 4],
        Calibration::default(),
    )
    .unwrap();
    stack
        .set_axes(StackAxes {
            channels: 2,
            slices: 1,
            frames: 2,
        })
        .unwrap();
    let mut app = App::new(Vec::new());
    app.add(Document::new("超栈".into(), None, stack, false));
    app.docs[0].set_roi(Some(Selection::Rectangle(Bounds { x: 1..2, y: 0..2 })));
    app.duplicate_hyper([[1, 2], [1, 1], [1, 2]], true);
    assert!(app.error.is_none());
    assert_eq!(app.docs[1].frame().dimensions(), (1, 2));
    assert_eq!(app.docs[1].frame().value_at(0, 1), 4.0);
    app.active = 0;
    app.docs[0].state.overlay.push(roi_manager::Entry {
        name: "标注".into(),
        selection: Selection::Rectangle(Bounds { x: 0..1, y: 0..1 }),
        slice: None,
        czt: None,
        offset: [0, 0],
        style: Default::default(),
    });
    app.docs[0].state.overlay.push(roi_manager::Entry {
        name: "保留".into(),
        selection: Selection::Rectangle(Bounds { x: 1..2, y: 0..1 }),
        slice: None,
        czt: None,
        offset: [0, 0],
        style: Default::default(),
    });
    app.duplicate_hyper([[1, 2], [1, 1], [1, 2]], true);
    assert!(app.error.is_none());
    assert_eq!(app.docs[2].state.overlay.len(), 1);
    assert_eq!(app.docs[2].state.overlay[0].name, "保留");
    assert_eq!(
        app.docs[2].state.overlay[0].selection,
        Selection::Rectangle(Bounds { x: 0..1, y: 0..1 })
    );
    app.active = 0;
    app.docs[0].state.overlay.push(roi_manager::Entry {
        name: "跨越左边缘".into(),
        selection: Selection::Rectangle(Bounds { x: 0..2, y: 0..1 }),
        slice: None,
        czt: None,
        offset: [0, 0],
        style: Default::default(),
    });
    app.duplicate_hyper([[1, 2], [1, 1], [1, 2]], true);
    assert!(app.error.is_none());
    assert_eq!(app.docs.len(), 4);
    assert_eq!(app.docs[3].state.overlay[1].offset, [-1, 0]);
}

#[test]
fn overlay_editing_preserves_pixels_display_and_supports_undo() {
    let mut app = App::new(Vec::new());
    let frame = Frame::new(3, 2, Pixels::Gray8(vec![10; 6])).unwrap();
    app.add(Document::new(
        "图像".into(),
        None,
        Stack::single(frame.clone(), Calibration::default()),
        false,
    ));
    app.docs[0].display = [2.0, 25.0];
    app.docs[0].threshold = Some(analysis::Threshold {
        low: 4.0,
        high: 11.0,
    });
    app.docs[0].set_roi(Some(Selection::Rectangle(Bounds::between([0, 0], [1, 1]))));
    let ctx = Context::default();
    app.act(Action::OverlayAdd, &ctx);
    assert_eq!(app.docs[0].state.overlay.len(), 1);
    assert_eq!(app.docs[0].display, [2.0, 25.0]);
    assert!(app.docs[0].threshold.is_some());
    assert_eq!(app.docs[0].frame(), &frame);
    app.act(Action::Undo, &ctx);
    assert!(app.docs[0].state.overlay.is_empty());
    assert_eq!(app.docs[0].display, [2.0, 25.0]);
    assert!(app.docs[0].threshold.is_some());
    app.act(Action::Redo, &ctx);
    assert_eq!(app.docs[0].state.overlay.len(), 1);
    let changed = Selection::Rectangle(Bounds::between([1, 0], [2, 1]));
    app.docs[0].set_roi(Some(changed.clone()));
    app.act(Action::OverlayReplace(0), &ctx);
    assert_eq!(app.docs[0].state.overlay[0].selection, changed);
    app.act(Action::Crop, &ctx);
    assert!(app.error.is_some());
    assert_eq!(app.docs[0].frame(), &frame);
    app.error = None;
    app.act(Action::OverlayRemove(0), &ctx);
    assert!(app.docs[0].state.overlay.is_empty());
}

#[test]
fn spatial_transform_updates_overlay_and_undoes_together() {
    use imagej_rust::roi_manager::Entry;
    let mut app = App::new(Vec::new());
    let original = Frame::new(4, 3, Pixels::Gray8((0..12).collect())).unwrap();
    let selection = Selection::Rectangle(Bounds { x: 1..3, y: 0..2 });
    let mut doc = Document::new(
        "图像".into(),
        None,
        Stack::single(original.clone(), Calibration::default()),
        false,
    );
    doc.state.overlay.push(Entry {
        name: "标注".into(),
        selection: selection.clone(),
        slice: None,
        czt: None,
        offset: [0, 0],
        style: Default::default(),
    });
    app.add(doc);
    let ctx = Context::default();
    app.act(Action::FlipX, &ctx);
    assert_eq!(app.docs[0].frame(), &original.flip_x());
    assert_eq!(
        app.docs[0].state.overlay[0].selection,
        Selection::Rectangle(Bounds { x: 1..3, y: 0..2 })
    );
    app.act(Action::Undo, &ctx);
    assert_eq!(app.docs[0].frame(), &original);
    assert_eq!(app.docs[0].state.overlay[0].selection, selection);
    app.act(Action::Rotate, &ctx);
    assert_eq!(app.docs[0].frame(), &original.rotate_cw());
    assert_eq!(
        app.docs[0].state.overlay[0].selection,
        Selection::Rectangle(Bounds { x: 1..3, y: 1..3 })
    );
    app.act(Action::Undo, &ctx);
    assert_eq!(app.docs[0].frame(), &original);
    assert_eq!(app.docs[0].state.overlay[0].selection, selection);
}

#[test]
fn spatial_transform_preserves_partially_outside_overlay_and_undo() {
    let frame = Frame::new(4, 3, Pixels::Gray8((0..12).collect())).unwrap();
    let mut doc = Document::new(
        "边界".into(),
        None,
        Stack::single(frame.clone(), Calibration::default()),
        false,
    );
    let entry = roi_manager::Entry {
        name: "边缘".into(),
        selection: Selection::Rectangle(Bounds { x: 0..3, y: 0..2 }),
        offset: [-1, 0],
        slice: None,
        czt: None,
        style: Default::default(),
    };
    doc.state.overlay.push(entry.clone());
    let mut app = App::new(Vec::new());
    app.add(doc);
    let ctx = Context::default();
    app.act(Action::FlipX, &ctx);
    assert!(app.error.is_none());
    assert_eq!(app.docs[0].state.overlay[0].offset, [0, 0]);
    assert_eq!(
        app.docs[0].state.overlay[0].selection,
        Selection::Rectangle(Bounds { x: 2..5, y: 0..2 })
    );
    app.act(Action::Undo, &ctx);
    assert_eq!(app.docs[0].state.overlay[0], entry);
    app.act(Action::Rotate, &ctx);
    assert!(app.error.is_none());
    assert_eq!(app.docs[0].state.overlay[0].offset, [0, -1]);
    assert_eq!(
        app.docs[0].state.overlay[0].selection,
        Selection::Rectangle(Bounds { x: 1..3, y: 0..3 })
    );
    app.act(Action::Undo, &ctx);
    assert_eq!(app.docs[0].state.overlay[0], entry);
    assert_eq!(app.docs[0].frame(), &frame);
}

#[test]
fn tiff_overlay_opens_and_survives_app_save() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let mut app = App::new(Vec::new());
    app.open(vec![std::path::Path::new(&dir).join("java-overlay.tif")]);
    assert!(app.error.is_none());
    assert_eq!(app.docs[0].state.overlay.len(), 2);
    let axes = app.docs[0].state.stack.axes();
    assert!(app.docs[0].state.overlay[0].applies_to(axes, 0));
    assert!(!app.docs[0].state.overlay[1].applies_to(axes, 0));
    assert!(app.docs[0].state.overlay[1].applies_to(axes, 3));
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("saved.tif");
    app.save_tiff_to(path.clone());
    assert!(app.error.is_none());
    let mut reopened = App::new(Vec::new());
    reopened.open(vec![path]);
    assert_eq!(reopened.docs[0].state.overlay, app.docs[0].state.overlay);
}

#[test]
fn splitting_hyperstack_keeps_only_overlays_matching_each_page() {
    use imagej_rust::model::StackAxes;
    let mut app = App::new(Vec::new());
    let frames = vec![Frame::new(2, 2, Pixels::Gray8(vec![0; 4])).unwrap(); 4];
    let mut stack = Stack::new(frames, Calibration::default()).unwrap();
    stack
        .set_axes(StackAxes {
            channels: 2,
            slices: 1,
            frames: 2,
        })
        .unwrap();
    let mut doc = Document::new("超栈".into(), None, stack, false);
    let selection = Selection::Rectangle(Bounds::between([0, 0], [1, 1]));
    doc.state.overlay.push(roi_manager::Entry {
        name: "全局".into(),
        selection: selection.clone(),
        slice: None,
        czt: None,
        offset: [0, 0],
        style: Default::default(),
    });
    doc.state.overlay.push(roi_manager::Entry {
        name: "指定".into(),
        selection,
        slice: None,
        czt: Some([2, 0, 2]),
        offset: [0, 0],
        style: Default::default(),
    });
    app.add(doc);
    app.split_stack(1, 4);
    assert_eq!(app.docs.len(), 5);
    assert!(
        app.docs[1..4]
            .iter()
            .all(|doc| doc.state.overlay.len() == 1)
    );
    assert_eq!(app.docs[4].state.overlay.len(), 2);
    assert!(
        app.docs[4]
            .state
            .overlay
            .iter()
            .all(|entry| entry.slice.is_none() && entry.czt.is_none())
    );
    app.active = 0;
    app.combine_images(&[true, true, false, false, false], false);
    assert!(app.error.is_some());
}

#[test]
fn tiff_open_restores_embedded_selection_and_saves_it() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let mut app = App::new(Vec::new());
    app.open(vec![
        std::path::Path::new(&dir).join("java-roi-metadata.tif"),
    ]);
    assert!(app.error.is_none());
    assert_eq!(
        app.docs[0].state.roi,
        Some(Selection::Rectangle(Bounds { x: 1..3, y: 1..3 }))
    );
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("saved.tif");
    app.save_tiff_to(path.clone());
    assert!(app.error.is_none());
    let mut restored = App::new(Vec::new());
    restored.open(vec![path]);
    assert_eq!(restored.docs[0].state.roi, app.docs[0].state.roi);
}

#[test]
fn hyperstack_roi_restores_bound_axes_and_keeps_wildcards() {
    use imagej_rust::model::StackAxes;
    let mut app = App::new(Vec::new());
    let mut stack = Stack::new(
        vec![Frame::new(2, 2, Pixels::Gray8(vec![0; 4])).unwrap(); 12],
        Calibration::default(),
    )
    .unwrap();
    let axes = StackAxes {
        channels: 2,
        slices: 3,
        frames: 2,
    };
    stack.set_axes(axes).unwrap();
    app.add(Document::new("超栈".into(), None, stack, false));
    app.docs[0].change_page(axes.page(1, 2, 1).unwrap());
    app.docs[0].set_roi(Some(Selection::Rectangle(Bounds::between([0, 0], [1, 1]))));
    app.act(Action::RoiAdd, &Context::default());
    assert_eq!(app.roi_entries[0].czt, Some([2, 3, 2]));
    app.docs[0].change_page(0);
    app.act(Action::RoiSelect(0), &Context::default());
    assert_eq!(app.docs[0].state.page, 11);
    app.roi_entries[0].czt = Some([0, 2, 0]);
    app.act(Action::RoiSelect(0), &Context::default());
    assert_eq!(axes.coordinates(app.docs[0].state.page), Some([1, 1, 1]));
    app.roi_entries[0].czt = Some([3, 2, 1]);
    app.act(Action::RoiSelect(0), &Context::default());
    assert!(app.error.is_some());
    assert_eq!(axes.coordinates(app.docs[0].state.page), Some([1, 1, 1]));
}

#[test]
fn roi_measure_bound_matches_czt_wildcards_and_legacy_page_positions() {
    use imagej_rust::model::StackAxes;
    let mut app = App::new(Vec::new());
    let frames: Vec<_> = (0..12)
        .map(|v| Frame::new(1, 1, Pixels::Gray8(vec![v])).unwrap())
        .collect();
    let mut stack = Stack::new(frames, Calibration::default()).unwrap();
    stack
        .set_axes(StackAxes {
            channels: 2,
            slices: 3,
            frames: 2,
        })
        .unwrap();
    app.add(Document::new("超栈".into(), None, stack, false));
    let selection = Selection::Rectangle(Bounds::between([0, 0], [0, 0]));
    app.roi_entries.push(roi_manager::Entry {
        name: "指定通道切片".into(),
        selection: selection.clone(),
        slice: None,
        czt: Some([2, 2, 0]),
        offset: [0, 0],
        style: Default::default(),
    });
    app.roi_entries.push(roi_manager::Entry {
        name: "旧页号".into(),
        selection: selection.clone(),
        slice: Some(5),
        czt: None,
        offset: [0, 0],
        style: Default::default(),
    });
    app.roi_entries.push(roi_manager::Entry {
        name: "所有页".into(),
        selection,
        slice: None,
        czt: None,
        offset: [0, 0],
        style: Default::default(),
    });
    app.act(Action::RoiMeasureBound, &Context::default());
    assert_eq!(app.results.len(), 15);
    let by_name = |name: &str| {
        app.results
            .iter()
            .filter(|row| row.selection_name.as_deref() == Some(name))
            .map(|row| row.slice)
            .collect::<Vec<_>>()
    };
    assert_eq!(by_name("指定通道切片"), [4, 10]);
    assert_eq!(by_name("旧页号"), [5]);
    assert_eq!(by_name("所有页"), (1..=12).collect::<Vec<_>>());
}

#[test]
fn composite_display_settings_are_view_only_and_follow_hyperstack() {
    use imagej_rust::{lut::Lut, model::StackAxes};
    let frames: Vec<_> = (0..4)
        .map(|v| Frame::new(1, 1, Pixels::Gray8(vec![v])).unwrap())
        .collect();
    let mut stack = Stack::new(frames.clone(), Calibration::default()).unwrap();
    stack
        .set_axes(StackAxes {
            channels: 2,
            slices: 1,
            frames: 2,
        })
        .unwrap();
    let mut doc = Document::new("超栈".into(), None, stack, false);
    doc.set_composite(true);
    assert!(doc.composite);
    assert_eq!(doc.composite_channels.len(), 2);
    assert_eq!(doc.composite_channels[0].lut, Lut::Red);
    assert_eq!(doc.composite_channels[1].lut, Lut::Green);
    doc.composite_channels[1].enabled = false;
    doc.change_page(3);
    assert!(!doc.composite_channels[1].enabled);
    assert_eq!(doc.frame(), &frames[3]);
    assert!(!doc.is_dirty());
    doc.set_composite(false);
    assert!(!doc.composite);
}

#[test]
fn composite_tiff_opens_and_saves_channel_display_settings() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let mut app = App::new(Vec::new());
    app.open(vec![
        std::path::Path::new(&dir).join("java-composite-metadata.tif"),
    ]);
    assert!(app.error.is_none());
    assert_eq!(app.docs.len(), 1);
    assert!(app.docs[0].composite);
    assert_eq!(app.docs[0].composite_channels[0].display, [100.0, 2000.0]);
    app.docs[0].composite_channels[1].enabled = false;
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("saved.tif");
    app.save_tiff_to(path.clone());
    assert!(app.error.is_none());
    let mut reopened = App::new(Vec::new());
    reopened.open(vec![path]);
    assert!(reopened.error.is_none());
    assert!(reopened.docs[0].composite);
    assert!(!reopened.docs[0].composite_channels[1].enabled);
    assert_eq!(
        reopened.docs[0].composite_channels[1].display,
        [500.0, 3000.0]
    );
}

#[test]
fn hyperstack_page_navigation_and_structural_edit_protection() {
    use imagej_rust::model::StackAxes;
    let mut app = App::new(Vec::new());
    let frames: Vec<_> = (0..12)
        .map(|i| Frame::new(1, 1, Pixels::Gray8(vec![i])).unwrap())
        .collect();
    let mut stack = Stack::new(frames, Calibration::default()).unwrap();
    let axes = StackAxes {
        channels: 2,
        slices: 3,
        frames: 2,
    };
    stack.set_axes(axes).unwrap();
    app.add(Document::new("超栈".into(), None, stack, false));
    app.docs[0].change_page(axes.page(1, 2, 1).unwrap());
    assert_eq!(app.docs[0].frame().value_at(0, 0), 11.0);
    let ctx = Context::default();
    app.act(Action::InsertBlankSlice(false), &ctx);
    assert!(app.error.is_some());
    assert_eq!(app.docs[0].state.stack.axes(), axes);
    assert_eq!(app.docs[0].state.stack.frames().len(), 12);
    app.error = None;
    app.act(Action::ReverseSlices, &ctx);
    assert!(app.error.is_some());
    assert_eq!(app.docs[0].state.stack.frame(0).value_at(0, 0), 0.0);
}

#[test]
fn concatenating_stacks_keeps_slice_order_and_sources() {
    let mut app = App::new(Vec::new());
    let make = |values: &[u8]| {
        Stack::new(
            values
                .iter()
                .map(|&v| Frame::new(1, 1, Pixels::Gray8(vec![v])).unwrap())
                .collect(),
            Calibration::default(),
        )
        .unwrap()
    };
    app.add(Document::new("栈 A".into(), None, make(&[1, 2]), false));
    app.add(Document::new("栈 B".into(), None, make(&[3, 4, 5]), false));
    app.docs[0].change_page(1);
    app.combine_images(&[true, true], true);
    assert_eq!(app.docs.len(), 3);
    let values: Vec<_> = app.docs[2]
        .state
        .stack
        .frames()
        .iter()
        .map(|f| f.value_at(0, 0))
        .collect();
    assert_eq!(values, [1.0, 2.0, 3.0, 4.0, 5.0]);
    assert_eq!(app.docs[0].state.stack.frames().len(), 2);
    assert_eq!(app.docs[1].state.stack.frames().len(), 3);
}

#[test]
fn images_to_stack_centers_smaller_images_and_keeps_sources() {
    use imagej_rust::lut::Lut;
    let mut app = App::new(Vec::new());
    let scale = Calibration {
        pixel_width: 0.5,
        pixel_height: 0.5,
        pixel_depth: 1.0,
        unit: "µm".into(),
    };
    let a = Frame::new(3, 3, Pixels::Gray8(vec![9; 9])).unwrap();
    let b = Frame::new(1, 1, Pixels::Gray8(vec![7])).unwrap();
    app.add(Document::new(
        "大图".into(),
        None,
        Stack::single(a.clone(), scale.clone()),
        false,
    ));
    app.add(Document::new(
        "小图".into(),
        None,
        Stack::single(b.clone(), scale.clone()),
        false,
    ));
    app.docs[0].state.lut = Lut::Red;
    app.docs[1].state.lut = Lut::Red;
    app.combine_images(&[true, true], false);
    assert_eq!(app.docs.len(), 3);
    assert_eq!(app.docs[0].frame(), &a);
    assert_eq!(app.docs[1].frame(), &b);
    let result = &app.docs[2];
    assert_eq!(result.state.stack.scale, scale);
    assert_eq!(result.state.lut, Lut::Red);
    assert_eq!(result.state.stack.frame(0), &a);
    assert_eq!(
        result.state.stack.frame(1).pixels(),
        &Pixels::Gray8(vec![0, 0, 0, 0, 7, 0, 0, 0, 0])
    );
    app.docs[1].state.lut = Lut::Gray;
    app.combine_images(&[true, true, false], false);
    assert_eq!(app.docs.len(), 3);
    assert!(app.error.is_some());
}

#[test]
fn splitting_stack_preserves_slices_scale_lut_display_and_source() {
    use imagej_rust::lut::Lut;
    let mut app = App::new(Vec::new());
    let scale = Calibration {
        pixel_width: 0.25,
        pixel_height: 0.5,
        pixel_depth: 2.0,
        unit: "µm".into(),
    };
    let frames = vec![
        Frame::new(2, 1, Pixels::Gray16(vec![1, 2])).unwrap(),
        Frame::new(2, 1, Pixels::Gray16(vec![3, 4])).unwrap(),
        Frame::new(2, 1, Pixels::Gray16(vec![5, 6])).unwrap(),
    ];
    app.add(Document::new(
        "细胞.tif".into(),
        None,
        Stack::new(frames.clone(), scale.clone()).unwrap(),
        false,
    ));
    app.docs[0].state.lut = Lut::Fire;
    app.docs[0].display = [2.0, 9.0];
    app.split_stack(2, 3);
    assert_eq!(app.docs.len(), 3);
    assert_eq!(app.docs[0].state.stack.frames().len(), 3);
    for (doc, expected) in app.docs[1..].iter().zip(&frames[1..]) {
        assert_eq!(doc.frame(), expected);
        assert_eq!(doc.state.stack.frames().len(), 1);
        assert_eq!(doc.state.stack.scale, scale);
        assert_eq!(doc.state.lut, Lut::Fire);
        assert_eq!(doc.display, [2.0, 9.0]);
        assert!(doc.is_dirty());
    }
    app.active = 0;
    app.split_stack(0, 3);
    assert_eq!(app.docs.len(), 3);
    assert!(app.error.is_some());
}

#[test]
fn insert_blank_slices_before_and_after_can_be_undone() {
    let mut app = App::new(Vec::new());
    let scale = Calibration {
        pixel_width: 0.5,
        pixel_height: 0.5,
        pixel_depth: 2.0,
        unit: "µm".into(),
    };
    let frame = Frame::new(2, 1, Pixels::Gray16(vec![123, 456])).unwrap();
    app.add(Document::new(
        "图像".into(),
        None,
        Stack::single(frame.clone(), scale.clone()),
        false,
    ));
    let ctx = Context::default();
    app.act(Action::InsertBlankSlice(true), &ctx);
    assert_eq!(app.docs[0].state.page, 0);
    assert_eq!(app.docs[0].frame().pixels(), &Pixels::Gray16(vec![0, 0]));
    assert_eq!(app.docs[0].state.stack.frame(1), &frame);
    assert_eq!(app.docs[0].state.stack.scale, scale);
    app.act(Action::Undo, &ctx);
    assert_eq!(app.docs[0].state.stack.frames().len(), 1);
    app.act(Action::InsertBlankSlice(false), &ctx);
    assert_eq!(app.docs[0].state.page, 1);
    assert_eq!(app.docs[0].state.stack.frame(0), &frame);
    assert_eq!(app.docs[0].frame().pixels(), &Pixels::Gray16(vec![0, 0]));
}

#[test]
fn line_calibration_updates_measurement_and_undo() {
    let mut app = App::new(Vec::new());
    let frame = Frame::new(8, 8, Pixels::Gray8(vec![0; 64])).unwrap();
    app.add(Document::new(
        "图像".into(),
        None,
        Stack::single(frame, Calibration::default()),
        false,
    ));
    app.docs[0].set_roi(Some(Selection::Line {
        from: [0, 0],
        to: [3, 4],
    }));
    app.act(Action::SetScaleFromLine, &Context::default());
    assert!(matches!(
        app.prompt,
        Some(Prompt::ScaleFromLine {
            from: [0, 0],
            to: [3, 4],
            ..
        })
    ));
    app.apply_line_calibration([0, 0], [3, 4], 50.0, 1.0, "µm");
    assert_eq!(app.docs[0].state.stack.scale.length([0, 0], [3, 4]), 50.0);
    assert_eq!(app.docs[0].state.stack.scale.unit, "µm");
    app.act(Action::Undo, &Context::default());
    assert_eq!(app.docs[0].state.stack.scale, Calibration::default());
}

#[test]
fn scale_bar_creates_separate_calibrated_output() {
    let mut app = App::new(Vec::new());
    let frame = Frame::new(200, 100, Pixels::Gray16(vec![1000; 20000])).unwrap();
    let scale = Calibration {
        pixel_width: 0.25,
        pixel_height: 0.5,
        pixel_depth: 1.0,
        unit: "µm".into(),
    };
    app.add(Document::new(
        "原图".into(),
        None,
        Stack::single(frame.clone(), scale.clone()),
        false,
    ));
    let options = imagej_rust::scale_bar::Options {
        length: 20.0,
        orientation: imagej_rust::scale_bar::Orientation::Horizontal,
        thickness: 3,
        font_size: 12.0,
        corner: imagej_rust::scale_bar::Corner::LowerRight,
        foreground: [255; 3],
        background: Some([0; 3]),
        show_label: true,
    };
    app.add_scale_bar(options);
    assert_eq!(app.docs.len(), 2);
    assert_eq!(app.docs[0].frame(), &frame);
    assert_eq!(app.docs[1].state.stack.scale, scale);
    assert!(matches!(app.docs[1].frame().pixels(), Pixels::Rgba(_)));
    assert!(app.status.contains("80 像素"));
}

#[test]
fn undo_and_redo_report_the_current_edit_state() {
    let mut app = App::new(Vec::new());
    let frame = Frame::new(1, 1, Pixels::Gray8(vec![255])).unwrap();
    app.add(Document::new(
        "test".into(),
        None,
        Stack::single(frame, Calibration::default()),
        false,
    ));
    app.docs[0].edit(|state| {
        state
            .stack
            .replace_page(0, Frame::new(1, 1, Pixels::Gray8(vec![0])).unwrap());
    });
    let ctx = Context::default();
    app.act(Action::Undo, &ctx);
    assert_eq!(app.docs[0].frame().pixels(), &Pixels::Gray8(vec![255]));
    assert!(app.status.contains("撤销"));
    app.act(Action::Redo, &ctx);
    assert_eq!(app.docs[0].frame().pixels(), &Pixels::Gray8(vec![0]));
    assert!(app.status.contains("重做"));
}

#[test]
fn dicom_window_survives_switching_slices() {
    let frame = Frame::new(1, 1, Pixels::Gray16(vec![42])).unwrap();
    let stack = Stack::new(vec![frame.clone(), frame], Calibration::default()).unwrap();
    let mut doc = Document::new("DICOM".into(), None, stack, false);
    doc.display = [10.0, 70.0];
    doc.preserve_display_on_page = true;
    doc.change_page(1);
    assert_eq!(doc.display, [10.0, 70.0]);
}

#[test]
fn background_subtraction_processes_stack_and_undo_restores_it() {
    let frames = vec![
        Frame::new(2, 2, Pixels::Gray8(vec![40; 4])).unwrap(),
        Frame::new(2, 2, Pixels::Gray8(vec![80; 4])).unwrap(),
    ];
    let mut app = App::new(Vec::new());
    app.add(Document::new(
        "stack".into(),
        None,
        Stack::new(frames, Calibration::default()).unwrap(),
        false,
    ));
    app.docs[0].change_page(1);
    let selection = Selection::Rectangle(Bounds::between([0, 0], [0, 1]));
    app.docs[0].set_roi(Some(selection.clone()));
    let options = imagej_rust::rolling_ball::Options {
        radius: 3.0,
        ..Default::default()
    };
    app.subtract_background(options, true, &Context::default());
    let mut job = app.processing.take().unwrap();
    let output = job
        .receiver
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    let (sender, receiver) = std::sync::mpsc::channel();
    assert!(sender.send(output).is_ok());
    job.receiver = receiver;
    app.processing = Some(job);
    app.poll_filter();
    assert_eq!(app.doc().unwrap().state.page, 1);
    assert_eq!(app.doc().unwrap().state.roi, Some(selection));
    assert_eq!(
        app.doc().unwrap().state.stack.frame(0).pixels(),
        &Pixels::Gray8(vec![0, 40, 0, 40])
    );
    assert_eq!(
        app.doc().unwrap().state.stack.frame(1).pixels(),
        &Pixels::Gray8(vec![0, 80, 0, 80])
    );
    app.act(Action::Undo, &Context::default());
    assert_eq!(
        app.doc().unwrap().state.stack.frame(0).pixels(),
        &Pixels::Gray8(vec![40; 4])
    );
    assert_eq!(
        app.doc().unwrap().state.stack.frame(1).pixels(),
        &Pixels::Gray8(vec![80; 4])
    );
}

fn finish_background(app: &mut App) {
    let mut job = app.processing.take().unwrap();
    let output = job
        .receiver
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    let (sender, receiver) = std::sync::mpsc::channel();
    assert!(sender.send(output).is_ok());
    job.receiver = receiver;
    app.processing = Some(job);
    app.poll_filter();
}

#[test]
fn hyperstack_projection_runs_in_background_and_keeps_source() {
    use imagej_rust::model::StackAxes;
    let mut app = App::new(Vec::new());
    let frames: Vec<_> = (0..12)
        .map(|i| Frame::new(1, 1, Pixels::Gray8(vec![i])).unwrap())
        .collect();
    let mut stack = Stack::new(frames, Calibration::default()).unwrap();
    stack
        .set_axes(StackAxes {
            channels: 2,
            slices: 3,
            frames: 2,
        })
        .unwrap();
    app.add(Document::new("超栈".into(), None, stack, false));
    app.docs[0].change_page(6);
    app.project(Projection::Maximum, 1, 3, false, &Context::default());
    finish_background(&mut app);
    assert_eq!(app.docs.len(), 2);
    assert_eq!(app.docs[0].state.stack.frames().len(), 12);
    let output = &app.docs[1].state.stack;
    assert_eq!(
        output.axes(),
        StackAxes {
            channels: 2,
            slices: 1,
            frames: 1
        }
    );
    assert_eq!(output.frame(0).value_at(0, 0), 10.0);
    assert_eq!(output.frame(1).value_at(0, 0), 11.0);
}

#[test]
fn gaussian_and_rank_filters_process_each_slice_with_roi_and_undo() {
    use imagej_rust::rank_filter::Method;
    let mut app = App::new(Vec::new());
    let first = Frame::new(3, 3, Pixels::Gray8(vec![0, 0, 0, 0, 255, 0, 0, 0, 0])).unwrap();
    let second = Frame::new(
        3,
        3,
        Pixels::Gray8(vec![10, 10, 10, 10, 200, 10, 10, 10, 10]),
    )
    .unwrap();
    app.add(Document::new(
        "栈".into(),
        None,
        Stack::new(vec![first.clone(), second.clone()], Calibration::default()).unwrap(),
        false,
    ));
    let roi = Selection::Rectangle(Bounds::between([1, 1], [1, 1]));
    app.docs[0].set_roi(Some(roi.clone()));
    let ctx = Context::default();
    app.apply_gaussian(1.0, true, &ctx);
    finish_background(&mut app);
    for (index, source) in [&first, &second].into_iter().enumerate() {
        let expected = imagej_rust::gaussian::blur(source, Some(&roi), 1.0).unwrap();
        assert_eq!(app.docs[0].state.stack.frame(index), &expected);
    }
    app.act(Action::Undo, &ctx);
    assert_eq!(app.docs[0].state.stack.frame(0), &first);
    assert_eq!(app.docs[0].state.stack.frame(1), &second);
    app.apply_rank_filter(Method::Median, 1.0, 50.0, true, &ctx);
    finish_background(&mut app);
    for (index, source) in [&first, &second].into_iter().enumerate() {
        let expected = imagej_rust::rank_filter::apply_with_options(
            source,
            Some(&roi),
            Method::Median,
            1.0,
            50.0,
            false,
        )
        .unwrap();
        assert_eq!(app.docs[0].state.stack.frame(index), &expected);
    }
    app.act(Action::Undo, &ctx);
    assert_eq!(app.docs[0].state.stack.frame(0), &first);
    assert_eq!(app.docs[0].state.stack.frame(1), &second);
}

#[test]
fn pixel_math_processes_stack_roi_and_undoes() {
    let mut app = App::new(Vec::new());
    let first = Frame::new(3, 1, Pixels::Gray8(vec![1, 2, 3])).unwrap();
    let second = Frame::new(3, 1, Pixels::Gray8(vec![4, 5, 6])).unwrap();
    app.add(Document::new(
        "栈".into(),
        None,
        Stack::new(vec![first.clone(), second.clone()], Calibration::default()).unwrap(),
        false,
    ));
    app.docs[0].set_roi(Some(Selection::Rectangle(Bounds::between([1, 0], [1, 0]))));
    let ctx = Context::default();
    app.apply_pixel_math_stack(imagej_rust::pixel_math::Operation::Add, 10.0, true, &ctx);
    finish_background(&mut app);
    assert_eq!(
        app.docs[0].state.stack.frame(0).pixels(),
        &Pixels::Gray8(vec![1, 12, 3])
    );
    assert_eq!(
        app.docs[0].state.stack.frame(1).pixels(),
        &Pixels::Gray8(vec![4, 15, 6])
    );
    app.act(Action::Undo, &ctx);
    assert_eq!(app.docs[0].state.stack.frame(0), &first);
    assert_eq!(app.docs[0].state.stack.frame(1), &second);
}

#[test]
fn distance_map_creates_float_stack_without_editing_original() {
    let mut app = App::new(Vec::new());
    let frame = Frame::new(3, 3, Pixels::Gray8(vec![0, 0, 0, 0, 255, 255, 0, 255, 255])).unwrap();
    let stack = Stack::new(vec![frame.clone(), frame.clone()], Calibration::default()).unwrap();
    app.add(Document::new("原图".into(), None, stack, false));
    app.distance_map(
        imagej_rust::distance::Depth::Float,
        0,
        false,
        true,
        imagej_rust::distance::Mode::Map,
        &Context::default(),
    );
    finish_background(&mut app);
    assert_eq!(app.docs.len(), 2);
    assert_eq!(app.docs[0].state.stack.frame(0), &frame);
    assert_eq!(app.docs[1].state.stack.frames().len(), 2);
    assert!(matches!(
        app.docs[1].state.stack.frame(0).pixels(),
        Pixels::Gray32(_)
    ));
    assert_eq!(app.docs[1].state.stack.frame(0).value_at(2, 2), 2.0);
}

#[test]
fn ultimate_points_create_a_separate_distance_image() {
    let mut app = App::new(Vec::new());
    let frame = Frame::new(
        5,
        5,
        Pixels::Gray8(vec![
            0, 0, 0, 0, 0, 0, 255, 255, 255, 0, 0, 255, 255, 255, 0, 0, 255, 255, 255, 0, 0, 0, 0,
            0, 0,
        ]),
    )
    .unwrap();
    app.add(Document::new(
        "原图".into(),
        None,
        Stack::single(frame.clone(), Calibration::default()),
        false,
    ));
    app.distance_map(
        imagej_rust::distance::Depth::Float,
        0,
        false,
        false,
        imagej_rust::distance::Mode::Ultimate,
        &Context::default(),
    );
    finish_background(&mut app);
    assert_eq!(app.docs.len(), 2);
    assert_eq!(app.docs[0].frame(), &frame);
    assert_eq!(app.docs[1].frame().value_at(2, 2), 2.0);
    assert!(app.docs[1].title.contains("最终腐蚀点"));
}

#[test]
fn region_shape_measurements_match_imagej() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-region-shape.bin")).unwrap();
    let mut pos = 0;
    for region in 0..5 {
        for cal in 0..3 {
            for limit in [false, true] {
                let mut p = vec![0u8; 300];
                for y in 0..15 {
                    for x in 0..20 {
                        p[x + y * 20] = ((x * 11 + y * 17 + x * y * 3) % 256) as u8;
                    }
                }
                let frame = Frame::new(20, 15, Pixels::Gray8(p)).unwrap();
                let (pw, ph) = match cal {
                    1 => (0.5, 0.5),
                    2 => (0.5, 0.25),
                    _ => (1.0, 1.0),
                };
                let scale = Calibration {
                    pixel_width: pw,
                    pixel_height: ph,
                    pixel_depth: 1.0,
                    unit: "um".into(),
                };
                let mut app = App::new(Vec::new());
                app.add(Document::new(
                    "shape".into(),
                    None,
                    Stack::single(frame, scale),
                    false,
                ));
                let roi = match region {
                    1 => Some(Selection::Rectangle(Bounds { x: 2..9, y: 3..8 })),
                    2 => Some(Selection::Ellipse(Bounds { x: 2..9, y: 3..8 })),
                    3 => Some(Selection::polygon(vec![[1, 1], [9, 2], [12, 9], [4, 11]]).unwrap()),
                    4 => Some(
                        Selection::polygon(vec![[2, 2], [9, 2], [9, 8], [7, 8], [7, 5], [2, 5]])
                            .unwrap(),
                    ),
                    _ => None,
                };
                app.docs[0].set_roi(roi);
                app.docs[0].threshold = Some(imagej_rust::analysis::Threshold {
                    low: 80.0,
                    high: 180.0,
                });
                app.limit_measurement_to_threshold = limit;
                app.act(Action::Measure, &Context::default());
                let row = &app.results[0];
                assert_eq!(
                    row.perimeter_unit.as_deref(),
                    Some(if region == 0 { "px" } else { "um" })
                );
                assert_eq!(
                    row.feret_unit.as_deref(),
                    Some(if region == 0 { "px" } else { "um" })
                );
                assert_eq!(
                    row.feret_coordinate_unit.as_deref(),
                    Some(if region == 2 { "um" } else { "px" })
                );
                let actual = [
                    row.area,
                    row.perimeter,
                    row.circularity,
                    row.major,
                    row.minor,
                    row.ellipse_angle,
                    row.aspect_ratio,
                    row.roundness,
                    row.x,
                    row.y,
                    row.feret,
                    row.feret_x,
                    row.feret_y,
                    row.feret_angle,
                    row.min_feret,
                    row.solidity,
                ];
                for (col, value) in actual.into_iter().enumerate() {
                    let value = value.unwrap();
                    let expected = f64::from_be_bytes(data[pos..pos + 8].try_into().unwrap());
                    pos += 8;
                    assert!(
                        value == expected
                            || value.is_nan() && expected.is_nan()
                            || (value - expected).abs() < 1e-6,
                        "region={region} cal={cal} limit={limit} col={col} {value} != {expected}"
                    );
                }
            }
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn z_profile_action_generates_calibrated_csv_without_editing_stack() {
    let frames = vec![
        Frame::new(2, 2, Pixels::Gray8(vec![0, 10, 20, 30])).unwrap(),
        Frame::new(2, 2, Pixels::Gray8(vec![10, 20, 30, 40])).unwrap(),
    ];
    let scale = Calibration {
        pixel_width: 0.5,
        pixel_height: 0.5,
        pixel_depth: 2.0,
        unit: "um".into(),
    };
    let mut app = App::new(Vec::new());
    app.add(Document::new(
        "栈".into(),
        None,
        Stack::new(frames.clone(), scale).unwrap(),
        false,
    ));
    app.docs[0].set_roi(Some(Selection::Rectangle(Bounds { x: 0..1, y: 0..2 })));
    app.act(Action::StackProfile, &Context::default());
    finish_background(&mut app);
    let profile = app.profile.as_ref().unwrap();
    assert_eq!(profile.samples, vec![(0.0, 10.0), (2.0, 20.0)]);
    assert_eq!(profile.axis_column, "Z");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("z.csv");
    results::save_profile(&path, profile).unwrap();
    let mut csv = csv::Reader::from_path(path).unwrap();
    assert_eq!(csv.headers().unwrap().get(0), Some("Z"));
    let rows = csv.records().collect::<Result<Vec<_>, _>>().unwrap();
    assert_eq!(&rows[1][0], "2");
    assert_eq!(&rows[1][1], "20");
    for (i, frame) in frames.iter().enumerate() {
        assert_eq!(app.docs[0].state.stack.frame(i), frame);
    }
}

#[test]
fn finished_z_profile_does_not_overwrite_a_newer_profile() {
    let frame = Frame::new(3, 2, Pixels::Gray8(vec![1, 2, 3, 4, 5, 6])).unwrap();
    let mut app = App::new(Vec::new());
    app.add(Document::new(
        "栈".into(),
        None,
        Stack::new(vec![frame.clone(), frame], Calibration::default()).unwrap(),
        false,
    ));
    app.act(Action::StackProfile, &Context::default());
    app.docs[0].set_roi(Some(Selection::Line {
        from: [0, 0],
        to: [2, 1],
    }));
    app.act(Action::Profile, &Context::default());
    finish_background(&mut app);
    assert_eq!(app.profile.as_ref().unwrap().description, "直线最近邻采样");
    assert!(app.status.contains("未覆盖"));
}

#[test]
fn line_profile_can_switch_between_nearest_and_bilinear_sampling() {
    let frame = Frame::new(4, 3, Pixels::Gray8((0..12).collect())).unwrap();
    let mut app = App::new(Vec::new());
    app.add(Document::new(
        "图像".into(),
        None,
        Stack::single(frame, Calibration::default()),
        false,
    ));
    app.docs[0].set_roi(Some(Selection::Line {
        from: [0, 0],
        to: [3, 2],
    }));
    app.act(Action::Profile, &Context::default());
    assert_eq!(app.profile.as_ref().unwrap().samples[1].1, 5.0);
    app.profile_interpolate = true;
    app.act(Action::Profile, &Context::default());
    assert_eq!(app.profile.as_ref().unwrap().samples[1].1, 2.75);
    assert_eq!(
        app.profile.as_ref().unwrap().description,
        "直线双线性插值采样"
    );
}

#[test]
fn rectangular_profile_actions_and_csv_keep_calibrated_distances() {
    let frame = Frame::new(3, 2, Pixels::Gray8(vec![0, 10, 20, 30, 40, 50])).unwrap();
    let scale = Calibration {
        pixel_width: 0.5,
        pixel_height: 0.25,
        pixel_depth: 1.0,
        unit: "um".into(),
    };
    let mut app = App::new(Vec::new());
    app.add(Document::new(
        "图像".into(),
        None,
        Stack::single(frame, scale),
        false,
    ));
    app.docs[0].set_roi(Some(Selection::Rectangle(Bounds { x: 0..3, y: 0..2 })));
    app.act(
        Action::RectangleProfile(analysis::ProfileDirection::Horizontal),
        &Context::default(),
    );
    assert_eq!(
        app.profile.as_ref().unwrap().samples,
        vec![(0.0, 15.0), (0.5, 25.0), (1.0, 35.0)]
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profile.csv");
    results::save_profile(&path, app.profile.as_ref().unwrap()).unwrap();
    let mut csv = csv::Reader::from_path(path).unwrap();
    let rows = csv.records().collect::<Result<Vec<_>, _>>().unwrap();
    assert_eq!(&rows[2][0], "1");
    assert_eq!(&rows[2][1], "35");
    assert_eq!(&rows[2][2], "um");
    app.act(
        Action::RectangleProfile(analysis::ProfileDirection::Vertical),
        &Context::default(),
    );
    assert_eq!(
        app.profile.as_ref().unwrap().samples,
        vec![(0.0, 10.0), (0.25, 40.0)]
    );
}

#[test]
fn particle_stack_results_match_imagej_slices_and_numbering() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-particle-stack.bin")).unwrap();
    let mut pos = 0;
    let mut pixels = vec![vec![0u8; 48]; 3];
    pixels[0][9] = 200;
    pixels[0][10] = 210;
    pixels[0][38] = 220;
    pixels[2][18] = 230;
    pixels[2][19] = 240;
    pixels[2][27] = 250;
    let frames = pixels
        .into_iter()
        .map(|p| Frame::new(8, 6, Pixels::Gray8(p)).unwrap())
        .collect();
    let scale = Calibration {
        pixel_width: 0.5,
        pixel_height: 0.5,
        pixel_depth: 1.0,
        unit: "um".into(),
    };
    let mut app = App::new(Vec::new());
    app.add(Document::new(
        "stack".into(),
        None,
        Stack::new(frames, scale).unwrap(),
        false,
    ));
    app.docs[0].threshold = Some(imagej_rust::analysis::Threshold {
        low: 100.0,
        high: 255.0,
    });
    app.summarize_particles = true;
    app.particle_output = ParticleOutput::NumberedMask;
    app.act(Action::ParticlesStack, &Context::default());
    finish_background(&mut app);
    for page in 0..3 {
        let n = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
        pos += 4;
        let rows: Vec<_> = app.results.iter().filter(|r| r.slice == page + 1).collect();
        assert_eq!(rows.len(), n);
        for row in rows {
            for value in [
                row.area.unwrap(),
                row.mean.unwrap(),
                row.perimeter.unwrap(),
                row.circularity.unwrap(),
            ] {
                let expected = f64::from_be_bytes(data[pos..pos + 8].try_into().unwrap());
                pos += 8;
                assert!(
                    (value - expected).abs() < 1e-8,
                    "page {page}: {value} != {expected}"
                );
            }
        }
        let summary = &app.particle_summaries[page];
        for value in [
            summary.count as f64,
            summary.total_area,
            summary.average_size.unwrap_or(f64::NAN),
            summary.area_percent,
        ] {
            let expected = f64::from_be_bytes(data[pos..pos + 8].try_into().unwrap());
            pos += 8;
            assert!(
                value.is_nan() && expected.is_nan() || (value - expected).abs() < 1e-8,
                "page {page}: {value} != {expected}"
            );
        }
        let frame = app.docs[1].state.stack.frame(page);
        for i in 0..48 {
            let expected = u16::from_be_bytes(data[pos..pos + 2].try_into().unwrap());
            pos += 2;
            assert_eq!(
                frame.pixels().value(i),
                expected as f64,
                "page {page} pixel {i}"
            );
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn particle_stack_analysis_creates_rows_summaries_numbered_masks_and_rois() {
    let mut a = vec![0u8; 36];
    a[7] = 255;
    a[10] = 255;
    let b = vec![0u8; 36];
    let mut c = vec![0u8; 36];
    c[14] = 255;
    c[15] = 255;
    let frames = vec![
        Frame::new(6, 6, Pixels::Gray8(a)).unwrap(),
        Frame::new(6, 6, Pixels::Gray8(b)).unwrap(),
        Frame::new(6, 6, Pixels::Gray8(c)).unwrap(),
    ];
    let scale = Calibration {
        pixel_width: 0.5,
        pixel_height: 0.5,
        pixel_depth: 2.0,
        unit: "um".into(),
    };
    let mut app = App::new(Vec::new());
    app.add(Document::new(
        "样本".into(),
        None,
        Stack::new(frames.clone(), scale.clone()).unwrap(),
        false,
    ));
    app.docs[0].threshold = Some(imagej_rust::analysis::Threshold {
        low: 255.0,
        high: 255.0,
    });
    app.particle_output = ParticleOutput::NumberedMask;
    app.summarize_particles = true;
    app.particle_add_rois = true;
    app.act(Action::ParticlesStack, &Context::default());
    assert!(app.processing.is_some());
    finish_background(&mut app);
    assert_eq!(app.results.len(), 3);
    assert_eq!(
        app.results.iter().map(|r| r.slice).collect::<Vec<_>>(),
        vec![1, 1, 3]
    );
    assert_eq!(
        app.particle_summaries
            .iter()
            .map(|s| s.count)
            .collect::<Vec<_>>(),
        vec![2, 0, 1]
    );
    assert_eq!(
        app.roi_entries.iter().map(|e| e.slice).collect::<Vec<_>>(),
        vec![Some(1), Some(1), Some(3)]
    );
    assert_eq!(app.docs.len(), 2);
    for (page, frame) in frames.iter().enumerate() {
        assert_eq!(app.docs[0].state.stack.frame(page), frame);
    }
    assert_eq!(app.docs[1].state.stack.scale, scale);
    assert_eq!(app.docs[1].state.stack.frame(0).value_at(1, 1), 1.0);
    assert_eq!(app.docs[1].state.stack.frame(0).value_at(4, 1), 2.0);
    assert_eq!(app.docs[1].state.stack.frame(1).value_at(1, 1), 0.0);
    assert_eq!(app.docs[1].state.stack.frame(2).value_at(2, 2), 3.0);
}

#[test]
fn particle_stack_result_is_discarded_if_source_changes() {
    let frame = Frame::new(4, 4, Pixels::Gray8(vec![255; 16])).unwrap();
    let mut app = App::new(Vec::new());
    app.add(Document::new(
        "栈".into(),
        None,
        Stack::new(vec![frame.clone(), frame], Calibration::default()).unwrap(),
        false,
    ));
    app.docs[0].threshold = Some(imagej_rust::analysis::Threshold {
        low: 255.0,
        high: 255.0,
    });
    app.particle_output = ParticleOutput::Mask;
    app.act(Action::ParticlesStack, &Context::default());
    app.docs[0].edit(|state| {
        state
            .stack
            .replace_page(0, Frame::new(4, 4, Pixels::Gray8(vec![0; 16])).unwrap())
    });
    finish_background(&mut app);
    assert!(app.results.is_empty());
    assert_eq!(app.docs.len(), 1);
    assert!(app.status.contains("原图像已更改"));
}

#[test]
fn particle_rois_keep_the_source_stack_slice() {
    let mut pixels = vec![0u8; 25];
    pixels[12] = 255;
    let frame = Frame::new(5, 5, Pixels::Gray8(pixels)).unwrap();
    let mut app = App::new(Vec::new());
    app.add(Document::new(
        "栈".into(),
        None,
        Stack::new(vec![frame.clone(), frame], Calibration::default()).unwrap(),
        false,
    ));
    app.docs[0].change_page(1);
    app.docs[0].threshold = Some(imagej_rust::analysis::Threshold {
        low: 255.0,
        high: 255.0,
    });
    app.particle_add_rois = true;
    app.act(Action::Particles, &Context::default());
    assert_eq!(app.roi_entries[0].slice, Some(2));
    app.docs[0].change_page(0);
    app.act(Action::RoiSelect(0), &Context::default());
    assert_eq!(app.docs[0].state.page, 1);
}

#[test]
fn selecting_stack_roi_restores_its_slice_and_rejects_missing_slice() {
    let frame = Frame::new(4, 4, Pixels::Gray8(vec![0; 16])).unwrap();
    let mut app = App::new(Vec::new());
    app.add(Document::new(
        "栈".into(),
        None,
        Stack::new(vec![frame.clone(), frame], Calibration::default()).unwrap(),
        false,
    ));
    let selection = Selection::Rectangle(Bounds { x: 1..3, y: 1..3 });
    app.roi_entries.push(roi_manager::Entry {
        name: "切片选区".into(),
        selection: selection.clone(),
        slice: Some(2),
        czt: None,
        offset: [0, 0],
        style: Default::default(),
    });
    app.act(Action::RoiSelect(0), &Context::default());
    assert_eq!(app.doc().unwrap().state.page, 1);
    assert_eq!(app.doc().unwrap().state.roi, Some(selection.clone()));
    app.roi_entries[0].slice = Some(3);
    app.act(Action::RoiSelect(0), &Context::default());
    assert!(app.error.is_some());
    assert_eq!(app.doc().unwrap().state.page, 1);
    assert_eq!(app.doc().unwrap().state.roi, Some(selection));
}

#[test]
fn roi_and_stack_measurements_include_geometry() {
    let frame = Frame::new(8, 8, Pixels::Gray8(vec![100; 64])).unwrap();
    let mut app = App::new(Vec::new());
    app.add(Document::new(
        "栈".into(),
        None,
        Stack::new(vec![frame.clone(), frame], Calibration::default()).unwrap(),
        false,
    ));
    let selection = Selection::Rectangle(Bounds { x: 1..5, y: 2..5 });
    app.docs[0].set_roi(Some(selection.clone()));
    app.act(Action::MeasureStack, &Context::default());
    assert_eq!(app.results.len(), 2);
    assert_eq!(app.results[0].perimeter, Some(14.0));
    assert_eq!(app.results[1].perimeter, Some(14.0));
    app.roi_entries.push(roi_manager::Entry {
        name: "矩形".into(),
        selection,
        slice: None,
        czt: None,
        offset: [0, 0],
        style: Default::default(),
    });
    app.act(Action::RoiMeasureAll, &Context::default());
    assert_eq!(app.results.len(), 3);
    assert_eq!(app.results[2].perimeter, Some(14.0));
    assert!(app.results[2].major.unwrap() > app.results[2].minor.unwrap());
}

#[test]
fn measurement_bounds_match_imagej_for_regions_and_lines() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data =
        std::fs::read(std::path::Path::new(&dir).join("java-measurement-bounds.bin")).unwrap();
    let mut pos = 0;
    for region in 0..7 {
        let scale = Calibration {
            pixel_width: 0.7,
            pixel_height: 0.4,
            pixel_depth: 1.0,
            unit: "um".into(),
        };
        let frame = Frame::new(20, 15, Pixels::Gray8(vec![0; 300])).unwrap();
        let mut app = App::new(Vec::new());
        app.add(Document::new(
            "bounds".into(),
            None,
            Stack::single(frame, scale),
            false,
        ));
        let roi = match region {
            1 => Some(Selection::Rectangle(Bounds { x: 2..9, y: 3..8 })),
            2 => Some(Selection::Ellipse(Bounds { x: 2..9, y: 3..8 })),
            3 => Some(Selection::polygon(vec![[1, 1], [9, 2], [12, 9], [4, 11]]).unwrap()),
            4 => Some(Selection::Line {
                from: [2, 3],
                to: [9, 8],
            }),
            5 => Some(Selection::Line {
                from: [9, 8],
                to: [2, 3],
            }),
            6 => Some(Selection::Line {
                from: [5, 2],
                to: [5, 8],
            }),
            _ => None,
        };
        app.docs[0].set_roi(roi);
        app.act(Action::Measure, &Context::default());
        let row = &app.results[0];
        for (col, value) in [
            row.bounds_x.unwrap(),
            row.bounds_y.unwrap(),
            row.bounds_width.unwrap(),
            row.bounds_height.unwrap(),
        ]
        .into_iter()
        .enumerate()
        {
            let expected = f64::from_be_bytes(data[pos..pos + 8].try_into().unwrap());
            pos += 8;
            assert!(
                (value - expected).abs() < 1e-8,
                "region={region} col={col} {value} != {expected}"
            );
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn particle_analysis_four_connected_separates_diagonal_pixels() {
    let mut data = vec![0; 25];
    data[6] = 255;
    data[12] = 255;
    let frame = Frame::new(5, 5, Pixels::Gray8(data)).unwrap();
    let mut app = App::new(Vec::new());
    app.add(Document::new(
        "颗粒".into(),
        None,
        Stack::single(frame, Calibration::default()),
        false,
    ));
    app.docs[0].threshold = Some(imagej_rust::analysis::Threshold {
        low: 255.0,
        high: 255.0,
    });
    app.particle_four_connected = true;
    app.particle_output = ParticleOutput::NumberedMask;
    app.act(Action::Particles, &Context::default());
    assert_eq!(app.results.len(), 2);
    assert_eq!(app.docs[1].frame().value_at(1, 1), 1.0);
    assert_eq!(app.docs[1].frame().value_at(2, 2), 2.0);
}

#[test]
fn particle_analysis_includes_holes_in_measurement_and_mask() {
    let mut data = vec![0; 9 * 9];
    for y in 2..7 {
        for x in 2..7 {
            if x == 2 || x == 6 || y == 2 || y == 6 {
                data[x + y * 9] = 200;
            }
        }
    }
    let frame = Frame::new(9, 9, Pixels::Gray8(data)).unwrap();
    let mut app = App::new(Vec::new());
    app.add(Document::new(
        "环形颗粒".into(),
        None,
        Stack::single(frame, Calibration::default()),
        false,
    ));
    app.docs[0].threshold = Some(imagej_rust::analysis::Threshold {
        low: 100.0,
        high: 255.0,
    });
    app.particle_include_holes = true;
    app.particle_add_rois = true;
    app.particle_output = ParticleOutput::Mask;
    app.act(Action::Particles, &Context::default());
    assert_eq!(app.results.len(), 1);
    assert_eq!(app.results[0].count, Some(25));
    assert_eq!(app.results[0].mean, Some(128.0));
    assert_eq!(app.results[0].median, Some(200.0));
    assert_eq!(app.results[0].mode, Some(200.0));
    assert_eq!(app.results[0].xm, Some(4.5));
    assert_eq!(app.results[0].ym, Some(4.5));
    assert!(app.results[0].skewness.is_some());
    assert!(app.results[0].kurtosis.is_some());
    assert!((app.results[0].major.unwrap() - app.results[0].minor.unwrap()).abs() < 1e-8);
    assert!((app.results[0].aspect_ratio.unwrap() - 1.0).abs() < 1e-8);
    assert!(app.results[0].roundness.unwrap().is_finite());
    assert_eq!(app.docs[1].frame().value_at(4, 4), 255.0);
    assert!(app.roi_open && app.roi_dirty);
    assert_eq!(app.roi_entries.len(), 1);
    let encoded = imagej_rust::imagej_roi::encode(&app.roi_entries[0]).unwrap();
    let decoded = imagej_rust::imagej_roi::decode(&encoded, "fallback").unwrap();
    assert_eq!(decoded, app.roi_entries[0]);
    app.act(Action::RoiSelect(0), &Context::default());
    assert!(
        app.doc()
            .unwrap()
            .state
            .roi
            .as_ref()
            .unwrap()
            .contains(4, 4)
    );
}

#[test]
fn particle_summary_matches_imagej_with_calibration_and_roi() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-particle-summary.bin")).unwrap();
    let mut pos = 0;
    for region in 0..3 {
        for empty in [false, true] {
            let mut pixels = vec![0u8; 20 * 16];
            if !empty {
                for y in 2..5 {
                    for x in 2..6 {
                        pixels[x + y * 20] = (110 + x + y) as u8;
                    }
                }
                for y in 6..11 {
                    for x in 8..13 {
                        pixels[x + y * 20] = (120 + x + y) as u8;
                    }
                }
                for y in 11..14 {
                    for x in 15..18 {
                        pixels[x + y * 20] = (130 + x + y) as u8;
                    }
                }
            }
            let frame = Frame::new(20, 16, Pixels::Gray8(pixels)).unwrap();
            let scale = Calibration {
                pixel_width: 0.7,
                pixel_height: 0.4,
                pixel_depth: 1.0,
                unit: "um".into(),
            };
            let mut app = App::new(Vec::new());
            app.add(Document::new(
                "summary".into(),
                None,
                Stack::single(frame, scale),
                false,
            ));
            let bounds = Bounds { x: 1..15, y: 1..13 };
            if region == 1 {
                app.docs[0].set_roi(Some(Selection::Rectangle(bounds)));
            } else if region == 2 {
                app.docs[0].set_roi(Some(Selection::Ellipse(bounds)));
            }
            app.docs[0].threshold = Some(imagej_rust::analysis::Threshold {
                low: 100.0,
                high: 255.0,
            });
            app.summarize_particles = true;
            app.act(Action::Particles, &Context::default());
            let s = &app.particle_summaries[0];
            let actual = [
                s.count as f64,
                s.total_area,
                s.average_size.unwrap_or(f64::NAN),
                s.area_percent,
                s.mean.unwrap_or(f64::NAN),
                s.perimeter.unwrap_or(f64::NAN),
                s.circularity.unwrap_or(f64::NAN),
                s.integrated_density.unwrap_or(f64::NAN),
                s.median.unwrap_or(f64::NAN),
                s.mode.unwrap_or(f64::NAN),
                s.skewness.unwrap_or(f64::NAN),
                s.kurtosis.unwrap_or(f64::NAN),
                s.solidity.unwrap_or(f64::NAN),
                s.feret.unwrap_or(f64::NAN),
                s.feret_x.unwrap_or(f64::NAN),
                s.feret_y.unwrap_or(f64::NAN),
                s.feret_angle.unwrap_or(f64::NAN),
                s.min_feret.unwrap_or(f64::NAN),
                s.major.unwrap_or(f64::NAN),
                s.minor.unwrap_or(f64::NAN),
                s.ellipse_angle.unwrap_or(f64::NAN),
            ];
            for (i, value) in actual.into_iter().enumerate() {
                let expected = f64::from_be_bytes(data[pos..pos + 8].try_into().unwrap());
                pos += 8;
                assert!(
                    (value.is_nan() && expected.is_nan()) || (value - expected).abs() < 1e-8,
                    "region={region} empty={empty} column={i} actual={value}, expected={expected}"
                );
            }
            assert!(app.particle_summary_open);
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn particle_analysis_creates_filtered_numbered_mask() {
    let mut data = vec![0; 20 * 10];
    data[21] = 255;
    for y in 2..4 {
        for x in 12..14 {
            data[x + y * 20] = 255;
        }
    }
    let frame = Frame::new(20, 10, Pixels::Gray8(data)).unwrap();
    let scale = Calibration {
        pixel_width: 0.5,
        pixel_height: 0.25,
        pixel_depth: 1.0,
        unit: "µm".into(),
    };
    let mut app = App::new(Vec::new());
    app.add(Document::new(
        "颗粒".into(),
        None,
        Stack::single(frame.clone(), scale.clone()),
        false,
    ));
    app.docs[0].threshold = Some(imagej_rust::analysis::Threshold {
        low: 255.0,
        high: 255.0,
    });
    app.minimum_particle = 2.0;
    app.particle_output = ParticleOutput::NumberedMask;
    app.act(Action::Particles, &Context::default());
    assert_eq!(app.results.len(), 1);
    assert_eq!(app.docs.len(), 2);
    assert_eq!(app.docs[0].frame(), &frame);
    assert_eq!(app.docs[1].state.stack.scale, scale);
    assert_eq!(app.docs[1].frame().value_at(1, 1), 0.0);
    assert_eq!(app.docs[1].frame().value_at(12, 2), 1.0);
    assert!(matches!(app.docs[1].frame().pixels(), Pixels::Gray16(_)));
}

#[test]
fn particle_analysis_filters_circularity_and_reports_shape() {
    let mut data = vec![0; 20 * 10];
    for x in 1..9 {
        data[x + 20] = 255;
    }
    for y in 2..7 {
        for x in 12..17 {
            data[x + y * 20] = 255;
        }
    }
    let frame = Frame::new(20, 10, Pixels::Gray8(data)).unwrap();
    let mut app = App::new(Vec::new());
    app.add(Document::new(
        "颗粒".into(),
        None,
        Stack::single(frame, Calibration::default()),
        false,
    ));
    app.docs[0].threshold = Some(imagej_rust::analysis::Threshold {
        low: 255.0,
        high: 255.0,
    });
    app.maximum_circularity = 0.5;
    app.act(Action::Particles, &Context::default());
    assert_eq!(app.results.len(), 1);
    assert_eq!(app.results[0].count, Some(8));
    assert!(app.results[0].perimeter.unwrap() > 0.0);
    assert!(app.results[0].circularity.unwrap() <= 0.5);
}

#[test]
fn particle_analysis_filters_by_calibrated_area() {
    let mut data = vec![0; 18];
    data[1] = 255;
    data[4] = 255;
    data[10] = 255;
    let frame = Frame::new(6, 3, Pixels::Gray8(data)).unwrap();
    let scale = Calibration {
        pixel_width: 0.5,
        pixel_height: 0.5,
        pixel_depth: 1.0,
        unit: "µm".into(),
    };
    let mut app = App::new(Vec::new());
    app.add(Document::new(
        "颗粒".into(),
        None,
        Stack::single(frame, scale),
        false,
    ));
    app.docs[0].threshold = Some(imagej_rust::analysis::Threshold {
        low: 255.0,
        high: 255.0,
    });
    app.minimum_particle = 0.5;
    app.maximum_particle = 0.5;
    app.maximum_particle_enabled = true;
    app.particle_area_calibrated = true;
    app.act(Action::Particles, &Context::default());
    assert_eq!(app.results.len(), 1);
    assert_eq!(app.results[0].count, Some(2));
    assert_eq!(app.results[0].area, Some(0.5));
}

#[test]
fn voronoi_creates_a_separate_dividing_line_image() {
    let mut pixels = vec![0; 25];
    pixels[11] = 255;
    pixels[13] = 255;
    let frame = Frame::new(5, 5, Pixels::Gray8(pixels)).unwrap();
    let mut app = App::new(Vec::new());
    app.add(Document::new(
        "原图".into(),
        None,
        Stack::single(frame.clone(), Calibration::default()),
        false,
    ));
    app.distance_map(
        imagej_rust::distance::Depth::Float,
        0,
        false,
        false,
        imagej_rust::distance::Mode::Voronoi,
        &Context::default(),
    );
    finish_background(&mut app);
    assert_eq!(app.docs.len(), 2);
    assert_eq!(app.docs[0].frame(), &frame);
    assert_eq!(app.docs[1].frame().value_at(2, 2), 1.0);
    assert!(app.docs[1].title.contains("Voronoi"));
}

#[test]
fn watershed_processes_stack_and_undoes() {
    let (w, h) = (25usize, 15usize);
    let data = (0..w * h)
        .map(|i| {
            let x = (i % w) as i32;
            let y = (i / w) as i32;
            if (x - 8).pow(2) + (y - 7).pow(2) < 36 || (x - 16).pow(2) + (y - 7).pow(2) < 36 {
                255
            } else {
                0
            }
        })
        .collect();
    let frame = Frame::new(w, h, Pixels::Gray8(data)).unwrap();
    let mut app = App::new(Vec::new());
    app.add(Document::new(
        "图像栈".into(),
        None,
        Stack::new(vec![frame.clone(), frame.clone()], Calibration::default()).unwrap(),
        false,
    ));
    app.watershed(0, true, &Context::default());
    finish_background(&mut app);
    assert_ne!(app.docs[0].state.stack.frame(0), &frame);
    assert_eq!(
        app.docs[0].state.stack.frame(0),
        app.docs[0].state.stack.frame(1)
    );
    app.act(Action::Undo, &Context::default());
    assert_eq!(app.docs[0].state.stack.frame(0), &frame);
    assert_eq!(app.docs[0].state.stack.frame(1), &frame);
}

#[test]
fn outline_stack_respects_roi_and_undoes() {
    let frame = Frame::new(5, 5, Pixels::Gray8(vec![255; 25])).unwrap();
    let mut app = App::new(Vec::new());
    app.add(Document::new(
        "图像栈".into(),
        None,
        Stack::new(vec![frame.clone(), frame.clone()], Calibration::default()).unwrap(),
        false,
    ));
    let roi = Selection::Rectangle(Bounds::between([1, 1], [3, 3]));
    app.docs[0].set_roi(Some(roi));
    app.outline(0, true, &Context::default());
    finish_background(&mut app);
    assert_eq!(app.docs[0].state.stack.frame(0).value_at(2, 2), 0.0);
    assert_eq!(app.docs[0].state.stack.frame(0).value_at(0, 0), 255.0);
    assert_eq!(app.docs[0].state.stack.frame(1).value_at(2, 2), 0.0);
    app.act(Action::Undo, &Context::default());
    assert_eq!(app.docs[0].state.stack.frame(0), &frame);
    assert_eq!(app.docs[0].state.stack.frame(1), &frame);
}

#[test]
fn rotate_stack_and_undo() {
    let mut app = App::new(Vec::new());
    let frame = Frame::new(3, 3, Pixels::Gray8((0..9).collect())).unwrap();
    let stack = Stack::new(vec![frame.clone(), frame.clone()], Calibration::default()).unwrap();
    app.add(Document::new("图像栈".into(), None, stack, false));
    let options = imagej_rust::rotate::Options {
        degrees: 90.0,
        interpolation: imagej_rust::resize::Interpolation::Nearest,
    };
    app.rotate_arbitrary(options, true, false, None, &Context::default());
    finish_background(&mut app);
    assert_ne!(app.docs[0].state.stack.frame(0), &frame);
    assert_ne!(app.docs[0].state.stack.frame(1), &frame);
    app.act(Action::Undo, &Context::default());
    assert_eq!(app.docs[0].state.stack.frame(0), &frame);
    assert_eq!(app.docs[0].state.stack.frame(1), &frame);
}

#[test]
fn enlarge_rotation_preserves_stack_page_and_undo() {
    let mut app = App::new(Vec::new());
    let frame = Frame::new(5, 7, Pixels::Gray8((0..35).collect())).unwrap();
    let stack = Stack::new(vec![frame.clone(), frame.clone()], Calibration::default()).unwrap();
    app.add(Document::new("图像栈".into(), None, stack, false));
    app.docs[0].change_page(1);
    let options = imagej_rust::rotate::Options {
        degrees: 45.0,
        interpolation: imagej_rust::resize::Interpolation::Nearest,
    };
    app.rotate_arbitrary(options, false, true, None, &Context::default());
    finish_background(&mut app);
    assert_eq!(app.docs[0].state.page, 1);
    let dims = imagej_rust::rotate::enlarged_dimensions(5, 7, 45.0).unwrap();
    assert_eq!(app.docs[0].state.stack.frame(0).dimensions(), dims);
    assert_eq!(app.docs[0].state.stack.frame(1).dimensions(), dims);
    assert_eq!(
        app.docs[0].state.stack.frame(0),
        &imagej_rust::rotate::pad_center(&frame, dims.0, dims.1).unwrap()
    );
    app.act(Action::Undo, &Context::default());
    assert_eq!(app.docs[0].state.stack.frame(0), &frame);
    assert_eq!(app.docs[0].state.stack.frame(1), &frame);
}

#[test]
fn rotation_uses_chosen_color_in_expanded_canvas() {
    let mut app = App::new(Vec::new());
    let frame = Frame::new(5, 5, Pixels::Rgb(vec![100; 75])).unwrap();
    let stack = Stack::new(vec![frame.clone(), frame], Calibration::default()).unwrap();
    app.add(Document::new("图像栈".into(), None, stack, false));
    let options = imagej_rust::rotate::Options {
        degrees: 45.0,
        interpolation: imagej_rust::resize::Interpolation::Nearest,
    };
    app.rotate_arbitrary(
        options,
        false,
        true,
        Some([10, 20, 30]),
        &Context::default(),
    );
    finish_background(&mut app);
    let frame = app.docs[0].state.stack.frame(1);
    let Pixels::Rgb(p) = frame.pixels() else {
        unreachable!()
    };
    assert_eq!(&p[0..3], &[10, 20, 30]);
    app.act(Action::Undo, &Context::default());
    assert_eq!(app.docs[0].state.stack.frame(1).dimensions(), (5, 5));
}

#[test]
fn edge_detection_stack_and_undo() {
    let mut app = App::new(Vec::new());
    let frame = Frame::new(3, 3, Pixels::Gray8(vec![0, 0, 255, 0, 0, 255, 0, 0, 255])).unwrap();
    let stack = Stack::new(vec![frame.clone(), frame.clone()], Calibration::default()).unwrap();
    app.add(Document::new("图像栈".into(), None, stack, false));
    app.find_edges(true, &Context::default());
    finish_background(&mut app);
    assert_eq!(app.docs[0].state.stack.frame(0).value_at(1, 1), 255.0);
    assert_eq!(app.docs[0].state.stack.frame(1).value_at(1, 1), 255.0);
    app.act(Action::Undo, &Context::default());
    assert_eq!(app.docs[0].state.stack.frame(0), &frame);
    assert_eq!(app.docs[0].state.stack.frame(1), &frame);
}

#[test]
fn sharpen_stack_and_undo() {
    let mut app = App::new(Vec::new());
    let frame = Frame::new(
        3,
        3,
        Pixels::Gray8(vec![10, 10, 10, 10, 80, 10, 10, 10, 10]),
    )
    .unwrap();
    let stack = Stack::new(vec![frame.clone(), frame.clone()], Calibration::default()).unwrap();
    app.add(Document::new("图像栈".into(), None, stack, false));
    app.sharpen(true, &Context::default());
    finish_background(&mut app);
    assert_eq!(app.docs[0].state.stack.frame(0).value_at(1, 1), 220.0);
    assert_eq!(app.docs[0].state.stack.frame(1).value_at(1, 1), 220.0);
    app.act(Action::Undo, &Context::default());
    assert_eq!(app.docs[0].state.stack.frame(0), &frame);
    assert_eq!(app.docs[0].state.stack.frame(1), &frame);
}

#[test]
fn convolution_applies_to_stack_and_undoes() {
    let mut app = App::new(Vec::new());
    let frame = Frame::new(4, 4, Pixels::Gray8((0..16).collect())).unwrap();
    let stack = Stack::new(vec![frame.clone(), frame.clone()], Calibration::default()).unwrap();
    app.add(Document::new("图像栈".into(), None, stack, false));
    let kernel = imagej_rust::convolve::Kernel::parse("0 0 0\n0 2 0\n0 0 0", false).unwrap();
    app.convolve(kernel, true, &Context::default());
    finish_background(&mut app);
    assert_eq!(app.docs[0].state.stack.frame(0).value_at(3, 3), 30.0);
    assert_eq!(app.docs[0].state.stack.frame(1).value_at(3, 3), 30.0);
    app.act(Action::Undo, &Context::default());
    assert_eq!(app.docs[0].state.stack.frame(0), &frame);
    assert_eq!(app.docs[0].state.stack.frame(1), &frame);
}

#[test]
fn bandpass_stack_retains_roi_and_supports_undo_and_filter_view() {
    let mut app = App::new(Vec::new());
    let frame = Frame::new(
        8,
        8,
        Pixels::Gray8((0..64).map(|v| (v * 3) as u8).collect()),
    )
    .unwrap();
    let stack = Stack::new(vec![frame.clone(), frame.clone()], Calibration::default()).unwrap();
    app.add(Document::new("原图".into(), None, stack, false));
    let roi = Selection::Ellipse(Bounds::between([1, 1], [6, 6]));
    app.docs[0].set_roi(Some(roi.clone()));
    app.bandpass(Default::default(), true, true, &Context::default());
    finish_background(&mut app);
    assert_eq!(app.docs.len(), 2);
    assert_eq!(app.docs[0].state.roi, Some(roi.clone()));
    assert!(matches!(app.docs[1].frame().pixels(), Pixels::Gray32(_)));
    for page in 0..2 {
        let output = app.docs[0].state.stack.frame(page);
        for y in 0..8 {
            for x in 0..8 {
                if !roi.contains(x, y) {
                    assert_eq!(output.value_at(x, y), frame.value_at(x, y));
                }
            }
        }
    }
    app.act(Action::Activate(0), &Context::default());
    app.act(Action::Undo, &Context::default());
    assert_eq!(app.docs[0].state.stack.frame(0), &frame);
    assert_eq!(app.docs[0].state.stack.frame(1), &frame);
}

#[test]
fn fft_creates_spectrum_inverse_and_complex_documents() {
    let mut app = App::new(Vec::new());
    let pixels: Vec<u8> = (0..35).map(|x| (x * 7) as u8).collect();
    let frame = Frame::new(7, 5, Pixels::Gray8(pixels.clone())).unwrap();
    app.add(Document::new(
        "sample.tif".into(),
        None,
        Stack::single(frame, Calibration::default()),
        false,
    ));
    app.docs[0].state.lut = imagej_rust::lut::Lut::Fire;
    let ctx = Context::default();
    app.act(Action::FourierForward, &ctx);
    finish_background(&mut app);
    assert_eq!(app.docs.len(), 2);
    assert!(app.doc().unwrap().frequency.is_some());
    assert_eq!(app.doc().unwrap().frame().dimensions(), (8, 8));
    let spectrum_index = app.active;
    app.act(Action::FourierInverse, &ctx);
    finish_background(&mut app);
    assert_eq!(app.doc().unwrap().frame().pixels(), &Pixels::Gray8(pixels));
    assert_eq!(app.doc().unwrap().state.lut, imagej_rust::lut::Lut::Fire);
    app.act(Action::Activate(spectrum_index), &ctx);
    app.act(Action::FourierComplex, &ctx);
    finish_background(&mut app);
    assert_eq!(app.doc().unwrap().state.stack.frames().len(), 2);
    assert!(matches!(
        app.doc().unwrap().frame().pixels(),
        Pixels::Gray32(_)
    ));
}

#[test]
fn fft_edits_are_used_as_inverse_filter_masks() {
    let mut app = App::new(Vec::new());
    let frame = Frame::new(
        8,
        8,
        Pixels::Gray8((0..64).map(|x| (x * 3) as u8).collect()),
    )
    .unwrap();
    app.add(Document::new(
        "test".into(),
        None,
        Stack::single(frame.clone(), Calibration::default()),
        false,
    ));
    let ctx = Context::default();
    app.act(Action::FourierForward, &ctx);
    finish_background(&mut app);
    app.doc_mut()
        .unwrap()
        .set_roi(Some(Selection::Rectangle(Bounds::between([2, 2], [3, 3]))));
    app.apply_pixel_math(imagej_rust::pixel_math::Operation::Set, 0.0);
    let doc = app.doc().unwrap();
    let expected = doc
        .frequency
        .as_ref()
        .unwrap()
        .transform
        .inverse(doc.frame())
        .unwrap();
    assert_ne!(expected.pixels(), frame.pixels());
    app.act(Action::FourierInverse, &ctx);
    finish_background(&mut app);
    assert_eq!(app.doc().unwrap().frame(), &expected);
}

#[test]
fn imported_dicom_warns_before_metadata_losing_save() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("upstream/tests/data/01.dcm");
    let mut app = App::new(Vec::new());
    app.open(vec![path]);
    assert!(app.error.is_none());
    assert!(app.doc().unwrap().source_metadata_unpreserved);
    assert!(app.status.contains("DICOM"));
}

#[test]
fn gaussian_zero_does_not_dirty_document_or_create_undo() {
    let mut app = App::new(Vec::new());
    let frame = Frame::new(1, 1, Pixels::Gray8(vec![42])).unwrap();
    app.add(Document::new(
        "test".into(),
        None,
        Stack::single(frame, Calibration::default()),
        false,
    ));
    app.apply_gaussian(0.0, false, &Context::default());
    assert!(!app.docs[0].is_dirty());
    assert!(!app.docs[0].can_undo());
}

#[test]
fn changing_lut_is_dirty_and_can_be_undone() {
    let frame = Frame::new(1, 1, Pixels::Gray8(vec![42])).unwrap();
    let mut doc = Document::new(
        "test".into(),
        None,
        Stack::single(frame, Calibration::default()),
        false,
    );
    doc.set_lut(imagej_rust::lut::Lut::Fire);
    assert!(doc.is_dirty());
    doc.undo();
    assert!(!doc.is_dirty());
    assert_eq!(doc.state.lut, imagej_rust::lut::Lut::Gray);
    doc.redo();
    assert_eq!(doc.state.lut, imagej_rust::lut::Lut::Fire);
}

#[test]
fn automatic_threshold_interprets_brightness_through_inverted_lut() {
    let mut app = App::new(Vec::new());
    let frame = Frame::new(4, 1, Pixels::Gray8(vec![0, 0, 200, 200])).unwrap();
    app.add(Document::new(
        "test".into(),
        None,
        Stack::single(frame, Calibration::default()),
        false,
    ));
    app.docs[0].set_lut(imagej_rust::lut::Lut::GrayInverted);
    app.auto_threshold(false);
    let bright = app.docs[0].threshold.unwrap();
    assert!(bright.includes(0.0));
    assert!(!bright.includes(200.0));
    app.auto_dark_foreground = true;
    app.auto_threshold(false);
    let dark = app.docs[0].threshold.unwrap();
    assert!(!dark.includes(0.0));
    assert!(dark.includes(200.0));
}

fn completed_filter(app: &App, result: Frame) -> background::Job {
    let doc = app.doc().unwrap();
    let (sender, receiver) = std::sync::mpsc::channel();
    assert!(sender.send(Ok(background::Output::Frame(result))).is_ok());
    background::Job {
        document_id: doc.id,
        revision: doc.revision(),
        page: doc.state.page,
        label: "测试滤波".into(),
        receiver,
    }
}

#[test]
fn background_filter_updates_original_slice_after_switch() {
    let mut app = App::new(Vec::new());
    let frames = vec![
        Frame::new(1, 1, Pixels::Gray8(vec![1])).unwrap(),
        Frame::new(1, 1, Pixels::Gray8(vec![2])).unwrap(),
    ];
    app.add(Document::new(
        "test".into(),
        None,
        Stack::new(frames, Calibration::default()).unwrap(),
        false,
    ));
    app.processing = Some(completed_filter(
        &app,
        Frame::new(1, 1, Pixels::Gray8(vec![9])).unwrap(),
    ));
    app.docs[0].change_page(1);
    app.poll_filter();
    assert_eq!(app.docs[0].state.page, 1);
    assert_eq!(
        app.docs[0].state.stack.frame(0).pixels(),
        &Pixels::Gray8(vec![9])
    );
    assert_eq!(
        app.docs[0].state.stack.frame(1).pixels(),
        &Pixels::Gray8(vec![2])
    );
    assert!(app.docs[0].can_undo());
}

#[test]
fn background_resize_creates_new_document_with_source_lut() {
    let mut app = App::new(Vec::new());
    let frame = Frame::new(1, 1, Pixels::Gray8(vec![4])).unwrap();
    app.add(Document::new(
        "源图.tif".into(),
        None,
        Stack::single(frame, Calibration::default()),
        false,
    ));
    app.docs[0].state.lut = imagej_rust::lut::Lut::Fire;
    let result = Stack::single(
        Frame::new(2, 1, Pixels::Gray8(vec![4, 4])).unwrap(),
        Calibration::default(),
    );
    let (sender, receiver) = std::sync::mpsc::channel();
    assert!(sender.send(Ok(background::Output::Stack(result))).is_ok());
    app.processing = Some(background::Job {
        document_id: app.docs[0].id,
        revision: app.docs[0].revision(),
        page: 0,
        label: "尺寸调整".into(),
        receiver,
    });
    app.poll_filter();
    assert_eq!(app.docs.len(), 2);
    assert_eq!(app.docs[0].frame().dimensions(), (1, 1));
    assert_eq!(app.docs[1].frame().dimensions(), (2, 1));
    assert_eq!(app.docs[1].state.lut, imagej_rust::lut::Lut::Fire);
    assert!(app.docs[1].is_dirty());
}

#[test]
fn background_binning_replaces_stack_and_can_undo() {
    let mut app = App::new(Vec::new());
    let frame = Frame::new(2, 1, Pixels::Gray8(vec![1, 3])).unwrap();
    app.add(Document::new(
        "test".into(),
        None,
        Stack::single(frame, Calibration::default()),
        false,
    ));
    let result = Stack::single(
        Frame::new(1, 1, Pixels::Gray8(vec![2])).unwrap(),
        Calibration::default(),
    );
    let (sender, receiver) = std::sync::mpsc::channel();
    assert!(
        sender
            .send(Ok(background::Output::ReplaceStack(result)))
            .is_ok()
    );
    app.processing = Some(background::Job {
        document_id: app.docs[0].id,
        revision: app.docs[0].revision(),
        page: 0,
        label: "分箱".into(),
        receiver,
    });
    app.poll_filter();
    assert_eq!(app.docs[0].frame().pixels(), &Pixels::Gray8(vec![2]));
    assert!(app.docs[0].is_dirty());
    app.docs[0].undo();
    assert_eq!(app.docs[0].frame().pixels(), &Pixels::Gray8(vec![1, 3]));
    assert!(!app.docs[0].is_dirty());
}

#[test]
fn background_filter_never_overwrites_new_edits_or_reopened_documents() {
    let mut app = App::new(Vec::new());
    let frame = Frame::new(1, 1, Pixels::Gray8(vec![1])).unwrap();
    app.add(Document::new(
        "test".into(),
        None,
        Stack::single(frame.clone(), Calibration::default()),
        false,
    ));
    app.processing = Some(completed_filter(
        &app,
        Frame::new(1, 1, Pixels::Gray8(vec![9])).unwrap(),
    ));
    app.docs[0].edit(|state| {
        state
            .stack
            .replace_page(0, Frame::new(1, 1, Pixels::Gray8(vec![5])).unwrap())
    });
    app.poll_filter();
    assert_eq!(app.docs[0].frame().pixels(), &Pixels::Gray8(vec![5]));
    assert!(app.status.contains("未应用"));
    app.processing = Some(completed_filter(
        &app,
        Frame::new(1, 1, Pixels::Gray8(vec![9])).unwrap(),
    ));
    app.close(0);
    app.add(Document::new(
        "test".into(),
        None,
        Stack::single(frame, Calibration::default()),
        false,
    ));
    app.poll_filter();
    assert_eq!(app.docs[0].frame().pixels(), &Pixels::Gray8(vec![1]));
    assert!(app.status.contains("已关闭"));
}

#[test]
fn area_fraction_uses_active_threshold_without_limiting_other_statistics() {
    let mut app = App::new(Vec::new());
    let frame = Frame::new(4, 1, Pixels::Gray8(vec![0, 10, 20, 30])).unwrap();
    app.add(Document::new(
        "test".into(),
        None,
        Stack::single(frame, Calibration::default()),
        false,
    ));
    app.docs[0].threshold = Some(analysis::Threshold {
        low: 10.0,
        high: 20.0,
    });
    app.append_measurement();
    let row = &app.results[0];
    assert_eq!(row.count, Some(4));
    assert_eq!(row.area_fraction, Some(50.0));
    assert!(row.threshold.is_none());
    assert_eq!(row.fraction_threshold, app.docs[0].threshold);
}

#[test]
fn new_white_short_image_warns_about_inverted_display_lut() {
    let mut app = App::new(Vec::new());
    let options = imagej_rust::new_image::Options {
        width: 2,
        height: 1,
        slices: 1,
        kind: imagej_rust::new_image::Kind::Gray16,
        fill: imagej_rust::new_image::Fill::White,
        ..Default::default()
    };
    app.create_image(options);
    let doc = app.doc().unwrap();
    assert!(doc.is_dirty());
    assert_eq!(doc.state.lut, imagej_rust::lut::Lut::GrayInverted);
}

#[test]
fn reopen_ppm_restores_only_missing_channel_without_losing_edits() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("color.ppm");
    std::fs::write(&path, b"P3\n2 1\n4095\n1 1024 4095  2048 500 2\n").unwrap();
    let mut app = App::new(Vec::new());
    app.open(vec![path.clone()]);
    assert_eq!(app.docs.len(), 3);
    app.docs[0].edit(|state| {
        state
            .stack
            .replace_page(0, Frame::new(2, 1, Pixels::Gray16(vec![7, 8])).unwrap())
    });
    app.close(1);
    app.open(vec![path.clone()]);
    assert_eq!(app.docs.len(), 3);
    assert!(app.docs[0].is_dirty());
    assert_eq!(app.docs[0].frame().pixels(), &Pixels::Gray16(vec![7, 8]));
    let green = app
        .docs
        .iter()
        .find(|doc| doc.source_channel == Some(1))
        .unwrap();
    assert_eq!(green.frame().pixels(), &Pixels::Gray16(vec![1024, 500]));
    app.open(vec![path]);
    assert_eq!(app.docs.len(), 3);
}

#[test]
fn reopen_rgba16_restores_missing_alpha_channel() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("rgba16.tif");
    {
        let mut encoder =
            tiff::encoder::TiffEncoder::new(std::fs::File::create(&path).unwrap()).unwrap();
        let mut image = encoder
            .new_image::<tiff::encoder::colortype::RGBA16>(1, 1)
            .unwrap();
        image
            .encoder()
            .write_tag(tiff::tags::Tag::ExtraSamples, &[2u16][..])
            .unwrap();
        image.write_data(&[10u16, 20, 30, 40]).unwrap();
    }
    let mut app = App::new(Vec::new());
    app.open(vec![path.clone()]);
    assert_eq!(app.docs.len(), 4);
    app.close(3);
    app.open(vec![path]);
    assert_eq!(app.docs.len(), 4);
    assert_eq!(
        app.docs
            .iter()
            .find(|d| d.source_channel == Some(3))
            .unwrap()
            .frame()
            .pixels(),
        &Pixels::Gray16(vec![40])
    );
}

#[test]
fn reopen_gray_alpha16_restores_two_labeled_channels() {
    use image::ImageEncoder;
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("gray-alpha.png");
    image::codecs::png::PngEncoder::new(std::fs::File::create(&path).unwrap())
        .write_image(
            bytemuck::cast_slice(&[400u16, 500]),
            1,
            1,
            image::ExtendedColorType::La16,
        )
        .unwrap();
    let mut app = App::new(Vec::new());
    app.open(vec![path.clone()]);
    assert_eq!(app.docs.len(), 2);
    assert!(app.docs[0].title.contains("灰度通道"));
    assert!(app.docs[1].title.contains("透明度通道"));
    app.close(1);
    app.open(vec![path]);
    assert_eq!(app.docs.len(), 2);
    assert_eq!(app.docs[1].frame().pixels(), &Pixels::Gray16(vec![500]));
}

#[test]
fn roi_stack_measurement_records_page_names_and_threshold() {
    let frames = vec![
        Frame::new(2, 1, Pixels::Gray8(vec![1, 10])).unwrap(),
        Frame::new(2, 1, Pixels::Gray8(vec![2, 20])).unwrap(),
    ];
    let mut app = App::new(Vec::new());
    app.add(Document::new(
        "test".into(),
        None,
        Stack::new(frames, Calibration::default()).unwrap(),
        false,
    ));
    app.roi_entries.push(roi_manager::Entry {
        name: "区一".into(),
        selection: Selection::Rectangle(Bounds::between([0, 0], [1, 0])),
        slice: None,
        czt: None,
        offset: [0, 0],
        style: Default::default(),
    });
    app.roi_entries.push(roi_manager::Entry {
        name: "线".into(),
        slice: None,
        czt: None,
        offset: [0, 0],
        style: Default::default(),
        selection: Selection::Line {
            from: [0, 0],
            to: [1, 0],
        },
    });
    app.limit_measurement_to_threshold = true;
    app.docs[0].threshold = Some(analysis::Threshold {
        low: 5.0,
        high: 15.0,
    });
    app.act(Action::RoiMeasureStack, &Context::default());
    assert_eq!(app.results.len(), 3);
    assert_eq!(app.results[0].selection_name.as_deref(), Some("区一"));
    assert_eq!(app.results[0].raw_int_den, Some(10.0));
    assert_eq!(app.results[1].slice, 1);
    assert_eq!(app.results[2].slice, 2);
    assert_eq!(app.results[2].selection_name.as_deref(), Some("线"));
}

#[test]
fn integrated_density_uses_calibrated_area() {
    let frame = Frame::new(2, 1, Pixels::Gray8(vec![10, 20])).unwrap();
    let stats = analysis::measure_with_threshold(&frame, None, None).unwrap();
    let scale = Calibration {
        pixel_width: 2.0,
        pixel_height: 3.0,
        pixel_depth: 1.0,
        unit: "um".into(),
    };
    let row = Row::region("test", 0, "Image", &scale, stats, None);
    assert_eq!(row.area, Some(12.0));
    assert_eq!(row.raw_int_den, Some(30.0));
    assert_eq!(row.int_den, Some(180.0));
}
