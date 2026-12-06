use imagej_rust::{
    model::{Bounds, Frame, Pixels, Selection},
    resize::Interpolation,
    rotate::{self, Options},
};

#[test]
fn rotation_matches_imagej() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-rotate.bin")).unwrap();
    let mut pos = 0;
    for kind in [8, 16, 32, 24] {
        for (w, h) in [(5, 7), (8, 6)] {
            let v: Vec<u8> = (0..w * h)
                .map(|i| ((i * 37 + (i / w) * 13) % 256) as u8)
                .collect();
            let pixels = match kind {
                8 => Pixels::Gray8(v),
                16 => Pixels::Gray16(v.into_iter().map(|v| u16::from(v) * 201).collect()),
                32 => Pixels::Gray32(v.into_iter().map(|v| v as f32 / 13.0 - 3.0).collect()),
                24 => Pixels::Rgb(
                    v.into_iter()
                        .flat_map(|v| {
                            [
                                v,
                                ((u32::from(v) * 3 + 5) % 256) as u8,
                                (255 - u32::from(v) * 7 % 256) as u8,
                            ]
                        })
                        .collect(),
                ),
                _ => unreachable!(),
            };
            let frame = Frame::new(w, h, pixels).unwrap();
            for method in [
                Interpolation::Nearest,
                Interpolation::Bilinear,
                Interpolation::Bicubic,
            ] {
                for degrees in [-37.0, 0.0, 15.0, 90.0] {
                    let result = rotate::frame(
                        &frame,
                        None,
                        Options {
                            degrees,
                            interpolation: method,
                        },
                    )
                    .unwrap();
                    let values: Vec<f32> = match result.pixels() {
                        Pixels::Gray8(p) | Pixels::Rgb(p) => p.iter().map(|&v| v as f32).collect(),
                        Pixels::Gray16(p) => p.iter().map(|&v| v as f32).collect(),
                        Pixels::Gray32(p) => p.clone(),
                        _ => unreachable!(),
                    };
                    for (i, v) in values.into_iter().enumerate() {
                        let expected = f32::from_be_bytes(data[pos..pos + 4].try_into().unwrap());
                        pos += 4;
                        let ok = if kind == 32 {
                            (v - expected).abs() <= 0.0001 * expected.abs().max(1.0)
                        } else {
                            v == expected
                        };
                        assert!(
                            ok,
                            "type {kind} {w}x{h} {method:?} {degrees} sample {i}: {v} != {expected}"
                        );
                    }
                }
            }
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn rotation_respects_area_selection_and_rejects_invalid_angle() {
    let pixels: Vec<u8> = (0..25).flat_map(|i| [i * 5, 50, 100, 200]).collect();
    let source = Frame::new(5, 5, Pixels::Rgba(pixels.clone())).unwrap();
    let roi = Selection::Ellipse(Bounds::between([1, 1], [3, 3]));
    let options = Options {
        degrees: 45.0,
        interpolation: Interpolation::Bilinear,
    };
    let result = rotate::frame(&source, Some(&roi), options).unwrap();
    let Pixels::Rgba(p) = result.pixels() else {
        unreachable!()
    };
    for i in 0..25 {
        if !roi.contains(i % 5, i / 5) {
            assert_eq!(&p[i * 4..i * 4 + 4], &pixels[i * 4..i * 4 + 4]);
        }
    }
    assert!(
        rotate::frame(
            &source,
            None,
            Options {
                degrees: f64::NAN,
                ..options
            }
        )
        .is_err()
    );
}

#[test]
fn expanded_canvas_and_rotation_match_imagej() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-rotate-enlarge.bin")).unwrap();
    let mut pos = 0;
    for (w, h) in [(5, 7), (8, 6), (11, 13), (20, 20)] {
        for degrees in [-37.0, 0.0, 15.0, 45.0, 90.0, 135.0] {
            let ew = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
            let eh = u32::from_be_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
            pos += 8;
            assert_eq!(
                rotate::enlarged_dimensions(w, h, degrees).unwrap(),
                (ew, eh),
                "canvas {w}x{h} {degrees}"
            );
            let pixels = (0..w * h)
                .map(|i| ((i * 37 + (i / w) * 13) % 256) as u8)
                .collect();
            let input = Frame::new(w, h, Pixels::Gray8(pixels)).unwrap();
            let padded = rotate::pad_center(&input, ew, eh).unwrap();
            let output = rotate::frame(
                &padded,
                None,
                Options {
                    degrees,
                    interpolation: Interpolation::Nearest,
                },
            )
            .unwrap();
            let Pixels::Gray8(actual) = output.pixels() else {
                unreachable!()
            };
            assert_eq!(
                actual.as_slice(),
                &data[pos..pos + ew * eh],
                "{w}x{h} {degrees}"
            );
            pos += ew * eh;
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn background_fill_matches_imagej() {
    use imagej_rust::lut::Lut;
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-rotate-fill.bin")).unwrap();
    let (w, h) = (8, 6);
    let mut pos = 0;
    for kind in [8, 16, 32, 24] {
        let v: Vec<u8> = (0..w * h)
            .map(|i| ((i * 37 + (i / w) * 13) % 256) as u8)
            .collect();
        let pixels = match kind {
            8 => Pixels::Gray8(v),
            16 => Pixels::Gray16(v.into_iter().map(|v| u16::from(v) * 201).collect()),
            32 => Pixels::Gray32(v.into_iter().map(|v| v as f32 / 13.0 - 3.0).collect()),
            24 => Pixels::Rgb(
                v.into_iter()
                    .flat_map(|v| {
                        [
                            v,
                            ((u32::from(v) * 3 + 5) % 256) as u8,
                            (255 - u32::from(v) * 7 % 256) as u8,
                        ]
                    })
                    .collect(),
            ),
            _ => unreachable!(),
        };
        let source = Frame::new(w, h, pixels).unwrap();
        let fill = match kind {
            8 => [90.0, 0.0, 0.0, 0.0],
            16 => [12345.0, 0.0, 0.0, 0.0],
            32 => [12.5, 0.0, 0.0, 0.0],
            _ => [10.0, 20.0, 30.0, 255.0],
        };
        for method in [
            Interpolation::Nearest,
            Interpolation::Bilinear,
            Interpolation::Bicubic,
        ] {
            for degrees in [-37.0, 15.0, 90.0] {
                let result = rotate::frame_with_fill(
                    &source,
                    None,
                    Options {
                        degrees,
                        interpolation: method,
                    },
                    fill,
                )
                .unwrap();
                let values: Vec<f32> = match result.pixels() {
                    Pixels::Gray8(p) | Pixels::Rgb(p) => p.iter().map(|&v| v as f32).collect(),
                    Pixels::Gray16(p) => p.iter().map(|&v| v as f32).collect(),
                    Pixels::Gray32(p) => p.clone(),
                    _ => unreachable!(),
                };
                for (i, value) in values.into_iter().enumerate() {
                    let expected = f32::from_be_bytes(data[pos..pos + 4].try_into().unwrap());
                    pos += 4;
                    let tolerance = if kind == 32 {
                        0.0001 * expected.abs().max(1.0)
                    } else {
                        0.0
                    };
                    // ImageJ's 16-bit bicubic rotation loses the requested background
                    // outside the image. Keep the chosen background for those pixels.
                    let fixed_short_background = kind == 16
                        && method == Interpolation::Bicubic
                        && expected == 0.0
                        && value == 12345.0;
                    assert!(
                        (value - expected).abs() <= tolerance || fixed_short_background,
                        "type {kind} {method:?} {degrees}, sample {i}: {value} != {expected}"
                    );
                }
            }
        }
    }
    assert_eq!(pos, data.len());
    let frame = Frame::new(1, 1, Pixels::Gray16(vec![0])).unwrap();
    assert_eq!(
        rotate::color_to_fill(&frame, Lut::GrayInverted, [100.0, 1100.0], [255; 3]).unwrap()[0],
        100.0
    );
    assert_eq!(
        rotate::color_to_fill(&frame, Lut::Gray, [100.0, 1100.0], [255; 3]).unwrap()[0],
        1100.0
    );
}
