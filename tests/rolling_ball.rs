use imagej_rust::{
    model::{Bounds, Frame, Pixels, Selection},
    rolling_ball::{self, Options},
};

fn sample(kind: i32, width: usize, height: usize) -> Frame {
    let values: Vec<u8> = (0..width * height)
        .map(|i| ((i * 37 + (i / width) * 13 + (i % width) * (i / width) % 67) % 256) as u8)
        .collect();
    let pixels = match kind {
        8 => Pixels::Gray8(values),
        16 => Pixels::Gray16(values.into_iter().map(|v| u16::from(v) * 201).collect()),
        32 => {
            let mut p: Vec<f32> = values.into_iter().map(|v| v as f32 / 13.0 - 3.0).collect();
            p[70] = f32::NAN;
            Pixels::Gray32(p)
        }
        24 => {
            let mut p = Vec::new();
            for v in values {
                p.extend_from_slice(&[
                    v,
                    ((v as u32 * 3 + 5) % 256) as u8,
                    (255 - (v as u32 * 7 % 256)) as u8,
                ]);
            }
            Pixels::Rgb(p)
        }
        _ => unreachable!(),
    };
    Frame::new(width, height, pixels).unwrap()
}

#[test]
fn rolling_ball_matches_imagej_1x() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let bytes =
        std::fs::read(std::path::Path::new(&dir).join("java-rolling-background.bin")).unwrap();
    let mut pos = 0;
    for paraboloid in [false, true] {
        for kind in [8, 16, 32, 24] {
            for radius in [3.0, 12.0, 50.0, 120.0] {
                for smooth in [false, true] {
                    for light_background in [false, true] {
                        for inverted in [false, true] {
                            for create_background in [false, true] {
                                for separate_colors in [false, true] {
                                    if kind != 24 && separate_colors || kind == 24 && inverted {
                                        continue;
                                    }
                                    let frame = sample(kind, 37, 25);
                                    let options = Options {
                                        radius,
                                        light_background,
                                        smooth,
                                        create_background,
                                        separate_colors,
                                        paraboloid,
                                    };
                                    let result =
                                        rolling_ball::apply(&frame, None, options, inverted)
                                            .unwrap();
                                    let values: Vec<f32> = match result.pixels() {
                                        Pixels::Gray8(p) => p.iter().map(|&v| v as f32).collect(),
                                        Pixels::Gray16(p) => p.iter().map(|&v| v as f32).collect(),
                                        Pixels::Gray32(p) => p.clone(),
                                        Pixels::Rgb(p) => p.iter().map(|&v| v as f32).collect(),
                                        _ => unreachable!(),
                                    };
                                    for (i, actual) in values.iter().enumerate() {
                                        let expected = f32::from_be_bytes(
                                            bytes[pos..pos + 4].try_into().unwrap(),
                                        );
                                        pos += 4;
                                        let equal = if expected.is_nan() {
                                            actual.is_nan()
                                        } else if expected.is_infinite() {
                                            *actual == expected
                                        } else if kind == 32 {
                                            (*actual - expected).abs()
                                                <= 0.0002 * expected.abs().max(1.0)
                                        } else {
                                            *actual == expected
                                        };
                                        assert!(
                                            equal,
                                            "paraboloid {paraboloid}, type {kind}, radius {radius}, smooth {smooth}, light {light_background}, inverted {inverted}, background {create_background}, separate {separate_colors}, sample {i}: {actual} != {expected}"
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(pos, bytes.len());
}

#[test]
fn rolling_ball_preserves_selection_and_alpha() {
    let frame = Frame::new(
        3,
        2,
        Pixels::Rgba(vec![
            10, 20, 30, 7, 20, 30, 40, 8, 30, 40, 50, 9, 40, 50, 60, 10, 50, 60, 70, 11, 60, 70,
            80, 12,
        ]),
    )
    .unwrap();
    let options = Options {
        radius: 50.0,
        ..Default::default()
    };
    let selection = Selection::Rectangle(Bounds::between([1, 0], [1, 1]));
    let result = rolling_ball::apply(&frame, Some(&selection), options, false).unwrap();
    let full = rolling_ball::apply(&frame, None, options, false).unwrap();
    let Pixels::Rgba(original) = frame.pixels() else {
        unreachable!()
    };
    let Pixels::Rgba(output) = result.pixels() else {
        unreachable!()
    };
    let Pixels::Rgba(all) = full.pixels() else {
        unreachable!()
    };
    for i in 0..6 {
        assert_eq!(output[i * 4 + 3], original[i * 4 + 3]);
        if i % 3 != 1 {
            assert_eq!(&output[i * 4..i * 4 + 4], &original[i * 4..i * 4 + 4]);
        } else {
            assert_eq!(&output[i * 4..i * 4 + 4], &all[i * 4..i * 4 + 4]);
        }
    }
    assert!(
        rolling_ball::apply(
            &frame,
            None,
            Options {
                radius: 0.0,
                ..options
            },
            false
        )
        .is_err()
    );
}

#[test]
fn background_processing_handles_single_row_and_column() {
    for (w, h) in [(1, 1), (1, 7), (7, 1), (2, 2)] {
        let frame = Frame::new(w, h, Pixels::Gray8(vec![42; w * h])).unwrap();
        for paraboloid in [false, true] {
            let result = rolling_ball::apply(
                &frame,
                None,
                Options {
                    radius: 50.0,
                    paraboloid,
                    ..Default::default()
                },
                false,
            )
            .unwrap();
            assert_eq!(
                result.pixels(),
                &Pixels::Gray8(vec![0; w * h]),
                "{w}x{h}, paraboloid={paraboloid}"
            );
        }
    }
}
