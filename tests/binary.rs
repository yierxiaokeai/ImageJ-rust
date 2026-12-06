use imagej_rust::{
    binary,
    model::{Bounds, Frame, Pixels, Selection},
};

#[test]
fn outline_matches_imagej_masks_edges_and_rectangular_rois() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-outline.bin")).unwrap();
    let mut pos = 0;
    for (w, h) in [(1, 1), (1, 7), (2, 2), (5, 5), (12, 9)] {
        for pattern in 0..4 {
            for background in [0, 255u8] {
                for selected in [false, true] {
                    let pixels = (0..w * h)
                        .map(|i| {
                            let x = i % w;
                            let y = i / w;
                            let fg = pattern == 0
                                || pattern == 1 && (x + y) % 3 == 0
                                || pattern == 2 && x > 0 && y > 0 && x + 1 < w && y + 1 < h
                                || pattern == 3 && (x * 3 + y * 5 + x * y) % 11 < 7;
                            if fg { 255 - background } else { background }
                        })
                        .collect();
                    let src = Frame::new(w, h, Pixels::Gray8(pixels)).unwrap();
                    let roi = selected.then(|| {
                        Selection::Rectangle(Bounds {
                            x: w / 4..w / 4 + (w / 2).max(1),
                            y: h / 4..h / 4 + (h / 2).max(1),
                        })
                    });
                    let output = binary::outline(&src, roi.as_ref(), background).unwrap();
                    let Pixels::Gray8(values) = output.pixels() else {
                        unreachable!()
                    };
                    assert_eq!(
                        values.as_slice(),
                        &data[pos..pos + w * h],
                        "{w}x{h} pattern {pattern} background {background} selection {selected}"
                    );
                    pos += w * h;
                }
            }
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn outline_preserves_nonrectangular_roi_exterior_and_rejects_nonbinary() {
    let src = Frame::new(5, 5, Pixels::Gray8(vec![255; 25])).unwrap();
    let roi = Selection::Ellipse(Bounds::between([1, 1], [3, 3]));
    let result = binary::outline(&src, Some(&roi), 0).unwrap();
    let Pixels::Gray8(p) = result.pixels() else {
        unreachable!()
    };
    for i in 0..25 {
        if !roi.contains(i % 5, i / 5) {
            assert_eq!(p[i], 255);
        }
    }
    let bad = Frame::new(1, 1, Pixels::Gray8(vec![42])).unwrap();
    assert!(binary::outline(&bad, None, 0).is_err());
}
