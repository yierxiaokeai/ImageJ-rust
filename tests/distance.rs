use imagej_rust::{
    distance::{self, Depth},
    model::{Frame, Pixels},
};

#[test]
fn distance_map_matches_imagej_edges_and_foreground_polarities() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let bytes = std::fs::read(std::path::Path::new(&dir).join("java-edm.bin")).unwrap();
    let mut pos = 0;
    for (w, h) in [(1, 1), (1, 8), (8, 1), (9, 7), (80, 63)] {
        for pattern in 0..4 {
            let pixels: Vec<u8> = (0..w * h)
                .map(|i| {
                    let x = i % w;
                    let y = i / w;
                    let white = pattern == 0
                        || pattern == 1 && (x + y) % 3 == 0
                        || pattern == 2 && (x < 2 || y < 2 || x + 4 > w || y + 4 > h)
                        || pattern == 3 && (x * 19 + y * 47 + x * y * 7) % 101 < 13;
                    if white { 255 } else { 0 }
                })
                .collect();
            let input = Frame::new(w, h, Pixels::Gray8(pixels)).unwrap();
            for background in [0, 255] {
                for edge in [false, true] {
                    let output = distance::map(&input, background, edge, Depth::Float).unwrap();
                    let Pixels::Gray32(values) = output.pixels() else {
                        unreachable!()
                    };
                    for (i, &v) in values.iter().enumerate() {
                        let expected = f32::from_be_bytes(bytes[pos..pos + 4].try_into().unwrap());
                        pos += 4;
                        assert_eq!(
                            v, expected,
                            "{w}x{h} pattern {pattern} bg {background} edge {edge} sample {i}"
                        );
                    }
                }
            }
        }
    }
    assert_eq!(pos, bytes.len());
}

#[test]
fn distance_map_depth_and_input_validation() {
    let input = Frame::new(3, 3, Pixels::Gray8(vec![0, 0, 0, 0, 255, 255, 0, 255, 255])).unwrap();
    let byte = distance::map(&input, 0, false, Depth::Byte).unwrap();
    let short = distance::map(&input, 0, false, Depth::Short).unwrap();
    assert_eq!(
        byte.pixels(),
        &Pixels::Gray8(vec![0, 0, 0, 0, 1, 1, 0, 1, 2])
    );
    assert_eq!(
        short.pixels(),
        &Pixels::Gray16(vec![0, 0, 0, 0, 1, 1, 0, 1, 2])
    );
    let invalid = Frame::new(1, 1, Pixels::Gray8(vec![1])).unwrap();
    assert!(distance::map(&invalid, 0, false, Depth::Float).is_err());
}

#[test]
fn ultimate_eroded_points_match_imagej() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-uep.bin")).unwrap();
    let mut pos = 0;
    for (w, h) in [(1, 1), (1, 8), (9, 7), (30, 25), (80, 63)] {
        for pattern in 0..6 {
            for background in [0, 255u8] {
                let pixels = (0..w * h)
                    .map(|i| {
                        let x = i % w;
                        let y = i / w;
                        let dx = x as isize - (w / 3) as isize;
                        let dx2 = x as isize - (2 * w / 3) as isize;
                        let dy = y as isize - (h / 2) as isize;
                        let r = (w.min(h) / 4) as isize;
                        let foreground = pattern == 0
                            || pattern == 1 && (x + y) % 3 == 0
                            || pattern == 2 && (x < 2 || y < 2 || x + 4 > w || y + 4 > h)
                            || pattern == 3 && (x * 19 + y * 47 + x * y * 7) % 101 < 13
                            || pattern == 4
                                && (dx * dx + dy * dy < r * r || dx2 * dx2 + dy * dy < r * r)
                            || pattern == 5 && x > 1 && y > 1 && x + 2 < w && y + 2 < h;
                        if foreground {
                            255 - background
                        } else {
                            background
                        }
                    })
                    .collect();
                let src = Frame::new(w, h, Pixels::Gray8(pixels)).unwrap();
                let out = distance::ultimate(&src, background, Depth::Float).unwrap();
                let Pixels::Gray32(values) = out.pixels() else {
                    unreachable!()
                };
                for (i, &value) in values.iter().enumerate() {
                    let expected = f32::from_be_bytes(data[pos..pos + 4].try_into().unwrap());
                    pos += 4;
                    assert_eq!(
                        value, expected,
                        "{w}x{h} pattern {pattern} background {background} pixel {i}"
                    );
                }
            }
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn watershed_matches_imagej_for_touching_and_irregular_particles() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-watershed.bin")).unwrap();
    let mut pos = 0;
    for (w, h) in [(1, 1), (1, 8), (9, 7), (30, 25), (80, 63)] {
        for pattern in 0..8 {
            for background in [0, 255u8] {
                let pixels = (0..w * h)
                    .map(|i| {
                        let x = i % w;
                        let y = i / w;
                        let dx = x as isize - (w / 3) as isize;
                        let dx2 = x as isize - (2 * w / 3) as isize;
                        let dy = y as isize - (h / 2) as isize;
                        let r = (w.min(h) / 4) as isize;
                        let foreground = pattern == 0
                            || pattern == 1 && (x + y) % 3 == 0
                            || pattern == 2 && (x < 2 || y < 2 || x + 4 > w || y + 4 > h)
                            || pattern == 3 && (x * 19 + y * 47 + x * y * 7) % 101 < 13
                            || pattern == 4
                                && (dx * dx + dy * dy < r * r || dx2 * dx2 + dy * dy < r * r)
                            || pattern == 5 && x > 1 && y > 1 && x + 2 < w && y + 2 < h
                            || pattern == 6
                                && (dx * dx + dy * dy < r * r
                                    || dx2 * dx2 + dy * dy < (r * 3 / 4) * (r * 3 / 4))
                            || pattern == 7 && (x * 7 + y * 13 + x * y * 3) % 19 < 12;
                        if foreground {
                            255 - background
                        } else {
                            background
                        }
                    })
                    .collect();
                let frame = Frame::new(w, h, Pixels::Gray8(pixels)).unwrap();
                let result = distance::watershed(&frame, background).unwrap();
                let Pixels::Gray8(actual) = result.pixels() else {
                    unreachable!()
                };
                for (i, &value) in actual.iter().enumerate() {
                    let expected = data[pos];
                    pos += 1;
                    assert_eq!(
                        value, expected,
                        "{w}x{h} pattern {pattern} background {background} pixel {i}"
                    );
                }
            }
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn watershed_matches_imagej_on_overlapping_shapes_with_holes() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-watershed-shapes.bin")).unwrap();
    let mut pos = 0;
    for sample in 0..80 {
        let w = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
        let h = u32::from_be_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
        pos += 8;
        let count = w * h;
        let src = Frame::new(w, h, Pixels::Gray8(data[pos..pos + count].to_vec())).unwrap();
        pos += count;
        let out = distance::watershed(&src, 0).unwrap();
        let Pixels::Gray8(values) = out.pixels() else {
            unreachable!()
        };
        for (i, &v) in values.iter().enumerate() {
            assert_eq!(v, data[pos + i], "sample {sample}, {w}x{h}, pixel {i}");
        }
        pos += count;
    }
    assert_eq!(pos, data.len());
}

#[test]
fn voronoi_matches_imagej_across_shapes_and_polarities() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-voronoi.bin")).unwrap();
    let mut pos = 0;
    for sample in 0..60 {
        let w = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
        let h = u32::from_be_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let background = u32::from_be_bytes(data[pos + 8..pos + 12].try_into().unwrap()) as u8;
        pos += 12;
        let count = w * h;
        let input = Frame::new(w, h, Pixels::Gray8(data[pos..pos + count].to_vec())).unwrap();
        pos += count;
        let output = distance::voronoi(&input, background, Depth::Float).unwrap();
        let Pixels::Gray32(values) = output.pixels() else {
            unreachable!()
        };
        for (i, &value) in values.iter().enumerate() {
            let expected = f32::from_be_bytes(data[pos..pos + 4].try_into().unwrap());
            pos += 4;
            assert_eq!(value, expected, "sample {sample}, {w}x{h}, pixel {i}");
        }
    }
    assert_eq!(pos, data.len());
}
