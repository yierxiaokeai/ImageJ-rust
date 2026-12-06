use imagej_rust::{
    analysis::{self, BinaryOperation, Filter, Projection, Threshold},
    image_file,
    model::{Bounds, Calibration, Frame, Pixels, Selection, Stack},
    pixel_math::{self, Operation},
    roi_manager::{self, Entry},
};

#[test]
fn gaussian_blur_matches_imagej_for_small_and_large_sigma() {
    let byte = Frame::new(
        5,
        2,
        Pixels::Gray8(vec![0, 10, 30, 90, 255, 20, 40, 60, 80, 100]),
    )
    .unwrap();
    let float = Frame::new(
        5,
        2,
        Pixels::Gray32(vec![0.0, 0.5, 1.0, 2.0, 5.0, 2.0, 1.0, 3.0, 4.0, 6.0]),
    )
    .unwrap();
    for (sigma, expected_byte, expected_float) in [
        (
            1.0,
            vec![11, 24, 54, 108, 169, 20, 34, 57, 91, 126],
            vec![
                0.6764549, 0.9921043, 1.7710402, 3.0558963, 4.426353, 1.329487, 1.5494343,
                2.400765, 3.7015786, 4.942537,
            ],
        ),
        (
            12.0,
            vec![79, 85, 91, 96, 102, 78, 83, 89, 94, 99],
            vec![
                2.7965062, 2.9434922, 3.0924082, 3.242229, 3.39193, 2.8485384, 2.9944472,
                3.1422794, 3.2910159, 3.43964,
            ],
        ),
    ] {
        let actual = imagej_rust::gaussian::blur(&byte, None, sigma).unwrap();
        assert_eq!(actual.pixels(), &Pixels::Gray8(expected_byte));
        let actual = imagej_rust::gaussian::blur(&float, None, sigma).unwrap();
        let Pixels::Gray32(values) = actual.pixels() else {
            panic!("expected float")
        };
        for (&actual, expected) in values.iter().zip(expected_float) {
            assert!(
                (actual - expected).abs() < 0.00002,
                "{sigma}: {actual} != {expected}"
            );
        }
    }
    let selection = Selection::Rectangle(Bounds::between([2, 0], [2, 0]));
    let masked = imagej_rust::gaussian::blur(&byte, Some(&selection), 1.0).unwrap();
    assert_eq!(
        masked.pixels(),
        &Pixels::Gray8(vec![0, 10, 54, 90, 255, 20, 40, 60, 80, 100])
    );
}

#[test]
fn gaussian_handles_single_axis_and_preserves_alpha() {
    for sigma in [1.0, 8.5, 8.5001, 12.0, 10000.0] {
        let values = vec![0, 10, 30, 90, 255];
        let row = Frame::new(5, 1, Pixels::Gray8(values.clone())).unwrap();
        let column = Frame::new(1, 5, Pixels::Gray8(values)).unwrap();
        let row_result = imagej_rust::gaussian::blur(&row, None, sigma).unwrap();
        let column_result = imagej_rust::gaussian::blur(&column, None, sigma).unwrap();
        assert_eq!(row_result.pixels(), column_result.pixels());
        let rgba = Frame::new(2, 1, Pixels::Rgba(vec![10, 20, 30, 4, 200, 100, 50, 250])).unwrap();
        let result = imagej_rust::gaussian::blur(&rgba, None, sigma).unwrap();
        let Pixels::Rgba(pixels) = result.pixels() else {
            panic!("expected RGBA")
        };
        assert_eq!((pixels[3], pixels[7]), (4, 250));
    }
}

#[test]
fn new_image_values_match_imagej_fill_conventions() {
    use imagej_rust::new_image::{self, Fill, Kind, Options};
    let mut options = Options {
        width: 4,
        height: 1,
        slices: 2,
        ..Default::default()
    };
    for (kind, expected) in [
        (Kind::Gray8, Pixels::Gray8(vec![0, 64, 128, 192])),
        (Kind::Gray16, Pixels::Gray16(vec![0, 16384, 32768, 49152])),
        (Kind::Float32, Pixels::Gray32(vec![0.0, 0.25, 0.5, 0.75])),
        (
            Kind::Rgb,
            Pixels::Rgb(vec![0, 0, 0, 64, 64, 64, 128, 128, 128, 192, 192, 192]),
        ),
    ] {
        options.kind = kind;
        options.fill = Fill::Ramp;
        let stack = new_image::create(&options).unwrap();
        assert_eq!(stack.frames().len(), 2);
        assert_eq!(stack.frame(1).pixels(), &expected);
    }
    options.kind = Kind::Gray16;
    options.fill = Fill::White;
    assert!(options.inverted_lut());
    assert_eq!(
        new_image::create(&options).unwrap().frame(0).pixels(),
        &Pixels::Gray16(vec![0; 4])
    );
    options.width = usize::MAX;
    assert!(new_image::create(&options).is_err());
}

#[test]
fn new_noise_images_have_imagej_scale_and_distinct_slices() {
    use imagej_rust::new_image::{self, Fill, Kind, Options};
    for (kind, mean, deviation, mean_tolerance, deviation_tolerance) in [
        (Kind::Gray8, 127.0, 31.0, 1.0, 1.0),
        (Kind::Gray16, 32767.0, 7940.0, 300.0, 300.0),
        (Kind::Float32, 0.0, 1.0, 0.03, 0.03),
    ] {
        let options = Options {
            width: 256,
            height: 256,
            slices: 2,
            kind,
            fill: Fill::Noise,
            ..Default::default()
        };
        let stack = new_image::create(&options).unwrap();
        let stats = analysis::measure(stack.frame(0), None).unwrap();
        assert!(
            (stats.mean - mean).abs() < mean_tolerance,
            "{kind:?}: mean {}",
            stats.mean
        );
        assert!(
            (stats.std_dev - deviation).abs() < deviation_tolerance,
            "{kind:?}: deviation {}",
            stats.std_dev
        );
        assert_ne!(stack.frame(0), stack.frame(1));
    }
    let rgb = Options {
        width: 8,
        height: 8,
        slices: 1,
        kind: Kind::Rgb,
        fill: Fill::Noise,
        ..Default::default()
    };
    let stack = new_image::create(&rgb).unwrap();
    let Pixels::Rgb(values) = stack.frame(0).pixels() else {
        panic!("expected RGB")
    };
    assert!(values.chunks_exact(3).any(|p| p[0] != p[1] || p[1] != p[2]));
}

#[test]
fn open_pnm_preserves_imagej_gray_and_color_scaling() {
    let temp = tempfile::tempdir().unwrap();
    let cases: [(&str, &[u8], Pixels); 5] = [
        (
            "gray.pgm",
            b"P2\n3 1\n15\n0 7 15\n",
            Pixels::Gray8(vec![0, 119, 255]),
        ),
        (
            "short.pgm",
            b"P2\n3 1\n4095\n0 1024 4095\n",
            Pixels::Gray16(vec![0, 1024, 4095]),
        ),
        ("bitmap.pbm", b"P1\n2 1\n0 1\n", Pixels::Gray8(vec![255, 0])),
        (
            "colors.ppm",
            b"P3\n1 1\n6\n1 3 6\n",
            Pixels::Rgb(vec![42, 127, 255]),
        ),
        (
            "binary.pgm",
            b"P5\n3 1\n255\n\x00\x7f\xff",
            Pixels::Gray8(vec![0, 127, 255]),
        ),
    ];
    for (name, bytes, expected) in cases {
        let path = temp.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(
            image_file::open(&path).unwrap().frame(0).pixels(),
            &expected,
            "{name}"
        );
    }
}

#[test]
fn pnm_16_bit_normalization_is_reversed_exactly_at_high_max_values() {
    use std::fmt::Write;
    let temp = tempfile::tempdir().unwrap();
    for max in [65533u32, 65534] {
        let mut content = format!("P2\n{} 1\n{}\n", max + 1, max);
        for value in 0..=max {
            write!(content, "{value} ").unwrap();
        }
        let path = temp.path().join(format!("{max}.pgm"));
        std::fs::write(&path, content).unwrap();
        let stack = image_file::open(&path).unwrap();
        let Pixels::Gray16(values) = stack.frame(0).pixels() else {
            panic!("expected 16-bit samples")
        };
        assert!(values.iter().copied().eq((0..=max).map(|v| v as u16)));
    }
}

#[test]
fn open_16_bit_ppm_as_separate_lossless_channels() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("color.ppm");
    std::fs::write(&path, b"P3\n2 1\n4095\n1 1024 4095  2048 500 2\n").unwrap();
    let images = image_file::open_documents(&path).unwrap();
    assert_eq!(images.len(), 3);
    for (stack, values) in images
        .iter()
        .zip([vec![1, 2048], vec![1024, 500], vec![4095, 2]])
    {
        assert_eq!(stack.frame(0).pixels(), &Pixels::Gray16(values));
    }
}

#[test]
fn histogram_equalization_matches_imagej_reference() {
    let byte = Frame::new(8, 1, Pixels::Gray8(vec![0, 10, 10, 10, 20, 30, 30, 255])).unwrap();
    let short = Frame::new(
        8,
        1,
        Pixels::Gray16(vec![0, 100, 100, 100, 1000, 40000, 40000, 65535]),
    )
    .unwrap();
    assert_eq!(
        imagej_rust::contrast::equalize(&byte, false)
            .unwrap()
            .pixels(),
        &Pixels::Gray8(vec![0, 68, 68, 68, 135, 195, 195, 255])
    );
    assert_eq!(
        imagej_rust::contrast::equalize(&short, false)
            .unwrap()
            .pixels(),
        &Pixels::Gray16(vec![0, 17396, 17396, 17396, 34791, 50163, 50163, 65535])
    );
    assert_eq!(
        imagej_rust::contrast::equalize(&byte, true)
            .unwrap()
            .pixels(),
        &Pixels::Gray8(vec![0, 73, 73, 73, 146, 200, 200, 255])
    );
    let float = Frame::new(1, 1, Pixels::Gray32(vec![0.0])).unwrap();
    assert!(imagej_rust::contrast::equalize(&float, false).is_err());
}

#[test]
fn grayscale_depth_conversion_matches_imagej_scaling() {
    use imagej_rust::convert::{self, Depth};
    let short = Frame::new(5, 1, Pixels::Gray16(vec![0, 100, 500, 1000, 65535])).unwrap();
    let float = Frame::new(5, 1, Pixels::Gray32(vec![f32::NAN, -1.0, 0.0, 1.0, 2.0])).unwrap();
    assert_eq!(
        convert::frame(&short, Depth::Eight, [100.0, 1000.0])
            .unwrap()
            .pixels(),
        &Pixels::Gray8(vec![0, 0, 114, 255, 255])
    );
    assert_eq!(
        convert::frame(&float, Depth::Eight, [0.0, 1.0])
            .unwrap()
            .pixels(),
        &Pixels::Gray8(vec![0, 0, 0, 255, 255])
    );
    assert_eq!(
        convert::frame(&float, Depth::Sixteen, [0.0, 1.0])
            .unwrap()
            .pixels(),
        &Pixels::Gray16(vec![0, 0, 0, 65535, 65535])
    );
    assert_eq!(
        convert::frame(&short, Depth::Float, [100.0, 1000.0])
            .unwrap()
            .pixels(),
        &Pixels::Gray32(vec![0.0, 100.0, 500.0, 1000.0, 65535.0])
    );
    let byte = Frame::new(2, 1, Pixels::Gray8(vec![0, 255])).unwrap();
    assert_eq!(
        convert::frame(&byte, Depth::Sixteen, [0.0, 255.0])
            .unwrap()
            .pixels(),
        &Pixels::Gray16(vec![0, 255])
    );
}

#[test]
fn unscaled_depth_conversion_matches_imagej_clamping() {
    use imagej_rust::convert::{self, Depth};
    let short = Frame::new(4, 1, Pixels::Gray16(vec![0, 100, 256, 65535])).unwrap();
    let float = Frame::new(
        7,
        1,
        Pixels::Gray32(vec![f32::NAN, -1.0, 0.49, 1.5, 255.49, 255.5, 65536.0]),
    )
    .unwrap();
    assert_eq!(
        convert::frame(&short, Depth::EightRaw, [0.0, 1.0])
            .unwrap()
            .pixels(),
        &Pixels::Gray8(vec![0, 100, 255, 255])
    );
    assert_eq!(
        convert::frame(&float, Depth::EightRaw, [0.0, 1.0])
            .unwrap()
            .pixels(),
        &Pixels::Gray8(vec![0, 0, 0, 2, 255, 255, 255])
    );
    assert_eq!(
        convert::frame(&float, Depth::SixteenRaw, [0.0, 1.0])
            .unwrap()
            .pixels(),
        &Pixels::Gray16(vec![0, 0, 0, 2, 255, 256, 65535])
    );
}

#[test]
fn logarithmic_exponential_and_gamma_match_imagej_display_range() {
    use imagej_rust::pixel_math::{self, Operation};
    let byte = Frame::new(5, 1, Pixels::Gray8(vec![0, 1, 10, 100, 255])).unwrap();
    let short = Frame::new(5, 1, Pixels::Gray16(vec![0, 1, 10, 100, 1000])).unwrap();
    let float = Frame::new(5, 1, Pixels::Gray32(vec![-1.0, 0.0, 1.0, 2.0, f32::NAN])).unwrap();
    let cases = [
        (
            Operation::Log,
            vec![0, 0, 106, 212, 255],
            vec![0, 0, 333, 667, 1000],
            [f32::NAN, f32::NEG_INFINITY, 0.0, 2.0f32.ln()],
        ),
        (
            Operation::Exp,
            vec![1, 1, 1, 9, 255],
            vec![1, 1, 1, 2, 1000],
            [(-1.0f32).exp(), 1.0, 1.0f32.exp(), 2.0f32.exp()],
        ),
        (
            Operation::Gamma,
            vec![0, 0, 0, 39, 255],
            vec![0, 0, 10, 18, 1000],
            [0.0, 0.0, 1.0, 4.0],
        ),
    ];
    for (op, expected8, expected16, expected32) in cases {
        let a = pixel_math::apply(&byte, None, op, 2.0).unwrap();
        let b = pixel_math::apply_with_display(&short, None, op, 2.0, [10.0, 1000.0]).unwrap();
        let c = pixel_math::apply(&float, None, op, 2.0).unwrap();
        assert_eq!(a.pixels(), &Pixels::Gray8(expected8));
        assert_eq!(b.pixels(), &Pixels::Gray16(expected16));
        let Pixels::Gray32(values) = c.pixels() else {
            panic!("expected float")
        };
        for (actual, expected) in values.iter().zip(expected32) {
            if expected.is_nan() {
                assert!(actual.is_nan());
            } else {
                assert_eq!(*actual, expected);
            }
        }
        assert!(values[4].is_nan());
    }
}

#[test]
fn unary_math_matches_imagej_and_respects_roi() {
    use imagej_rust::pixel_math::{self, Operation};
    let float = Frame::new(5, 1, Pixels::Gray32(vec![-4.0, 0.0, 2.0, 300.0, f32::NAN])).unwrap();
    let short = Frame::new(5, 1, Pixels::Gray16(vec![0, 1, 2, 300, 65535])).unwrap();
    for (op, expected_float, expected_short) in [
        (
            Operation::Square,
            [16.0, 0.0, 4.0, 90000.0],
            [0, 1, 4, 65535, 65535],
        ),
        (
            Operation::SquareRoot,
            [0.0, 0.0, 2.0f32.sqrt(), 300.0f32.sqrt()],
            [0, 1, 1, 17, 256],
        ),
        (
            Operation::Absolute,
            [4.0, 0.0, 2.0, 300.0],
            [0, 1, 2, 300, 65535],
        ),
    ] {
        let result = pixel_math::apply(&float, None, op, 0.0).unwrap();
        let Pixels::Gray32(values) = result.pixels() else {
            panic!("expected float")
        };
        assert_eq!(&values[..4], &expected_float);
        assert!(values[4].is_nan());
        let result = pixel_math::apply(&short, None, op, 0.0).unwrap();
        assert_eq!(result.pixels(), &Pixels::Gray16(expected_short.to_vec()));
    }
    let selection = Selection::Rectangle(Bounds::between([2, 0], [2, 0]));
    let result = pixel_math::apply(&short, Some(&selection), Operation::Square, 0.0).unwrap();
    assert_eq!(result.pixels(), &Pixels::Gray16(vec![0, 1, 4, 300, 65535]));
}

#[test]
fn calculator_float_arithmetic_and_stack_broadcast_match_imagej() {
    use imagej_rust::calculator::{self, Operation};
    let scale = Calibration::default();
    let first = Frame::new(4, 1, Pixels::Gray32(vec![10.0, -2.0, 0.0, f32::NAN])).unwrap();
    let second = Frame::new(4, 1, Pixels::Gray8(vec![4, 0, 0, 3])).unwrap();
    let left = Stack::new(vec![first.clone(), first], scale.clone()).unwrap();
    let right = Stack::single(second, scale);
    let expected = [
        [14.0, -2.0, 0.0],
        [6.0, -2.0, 0.0],
        [40.0, 0.0, 0.0],
        [2.5, f32::NEG_INFINITY, f32::NAN],
        [7.0, -1.0, 0.0],
        [6.0, 2.0, 0.0],
        [4.0, -2.0, 0.0],
        [10.0, 0.0, 0.0],
        [0.0, 0.0, 0.0],
        [14.0, -2.0, 0.0],
        [14.0, -2.0, 0.0],
    ];
    for (operation, expected) in Operation::ALL.into_iter().zip(expected) {
        let result = calculator::calculate(&left, &right, operation).unwrap();
        assert_eq!(result.frames().len(), 2);
        for page in result.frames() {
            let Pixels::Gray32(values) = page.pixels() else {
                panic!("expected floating-point output")
            };
            for (&actual, wanted) in values.iter().take(3).zip(expected) {
                if wanted.is_nan() {
                    assert!(actual.is_nan());
                } else {
                    assert_eq!(actual, wanted);
                }
            }
            match operation {
                Operation::And => assert_eq!(values[3], 0.0),
                Operation::Or | Operation::Xor => assert_eq!(values[3], 3.0),
                _ => assert!(values[3].is_nan()),
            }
        }
    }
    let wrong_size = Stack::single(
        Frame::new(1, 1, Pixels::Gray8(vec![1])).unwrap(),
        Calibration::default(),
    );
    assert!(calculator::calculate(&left, &wrong_size, Operation::Add).is_err());
}

#[test]
fn imagej_hyperstack_axes_round_trip() {
    use imagej_rust::model::StackAxes;
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let dir = std::path::Path::new(&dir);
    let expected = StackAxes {
        channels: 2,
        slices: 3,
        frames: 2,
    };
    let stack = imagej_rust::image_file::open(&dir.join("java-hyperstack.tif")).unwrap();
    assert_eq!(stack.axes(), expected);
    for t in 0..2 {
        for z in 0..3 {
            for c in 0..2 {
                let page = expected.page(c, z, t).unwrap();
                assert_eq!(expected.coordinates(page), Some([c, z, t]));
                assert_eq!(stack.frame(page).value_at(0, 0), page as f64);
            }
        }
    }
    assert!(expected.page(2, 0, 0).is_none());
    imagej_rust::image_file::save_tiff(&dir.join("rust-hyperstack.tif"), &stack).unwrap();
    let reopened = imagej_rust::image_file::open(&dir.join("rust-hyperstack.tif")).unwrap();
    assert_eq!(reopened.axes(), expected);
    for i in 0..12 {
        assert_eq!(reopened.frame(i), stack.frame(i));
    }
}

#[test]
fn composite_combines_channels_without_changing_samples() {
    use imagej_rust::{
        composite::{self, Channel},
        lut::Lut,
        model::StackAxes,
    };
    let frames = vec![
        Frame::new(2, 1, Pixels::Gray8(vec![100, 255])).unwrap(),
        Frame::new(2, 1, Pixels::Gray8(vec![200, 80])).unwrap(),
        Frame::new(2, 1, Pixels::Gray8(vec![10, 20])).unwrap(),
        Frame::new(2, 1, Pixels::Gray8(vec![30, 40])).unwrap(),
    ];
    let mut stack = Stack::new(frames.clone(), Calibration::default()).unwrap();
    stack
        .set_axes(StackAxes {
            channels: 2,
            slices: 1,
            frames: 2,
        })
        .unwrap();
    let mut channels = [
        Channel {
            enabled: true,
            lut: Lut::Red,
            display: [0.0, 255.0],
        },
        Channel {
            enabled: true,
            lut: Lut::Green,
            display: [0.0, 255.0],
        },
    ];
    assert_eq!(
        composite::render(&stack, 0, 0, &channels, [2, 1]).unwrap(),
        vec![100, 200, 0, 255, 80, 0]
    );
    if let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") {
        let preview = composite::render(&stack, 0, 0, &channels, [200, 100]).unwrap();
        image::save_buffer(
            std::path::Path::new(&dir).join("composite-preview.png"),
            &preview,
            200,
            100,
            image::ColorType::Rgb8,
        )
        .unwrap();
        let reference =
            std::fs::read(std::path::Path::new(&dir).join("java-composite.bin")).unwrap();
        for time in 0..2 {
            let actual = composite::render(&stack, 0, time, &channels, [2, 1]).unwrap();
            for pixel in 0..2 {
                let i = (time * 2 + pixel) * 4;
                assert_eq!(&actual[pixel * 3..pixel * 3 + 3], &reference[i + 1..i + 4]);
            }
        }
    }
    assert_eq!(
        composite::render(&stack, 0, 1, &channels, [2, 1]).unwrap(),
        vec![10, 30, 0, 20, 40, 0]
    );
    channels[1].enabled = false;
    assert_eq!(
        composite::render(&stack, 0, 0, &channels, [2, 1]).unwrap(),
        vec![100, 0, 0, 255, 0, 0]
    );
    channels[1].enabled = true;
    channels[1].lut = Lut::Red;
    assert_eq!(
        composite::render(&stack, 0, 0, &channels, [2, 1]).unwrap(),
        vec![255, 0, 0, 255, 0, 0]
    );
    channels[1].display = [5.0, 5.0];
    assert!(composite::render(&stack, 0, 0, &channels, [2, 1]).is_err());
    for (i, frame) in frames.iter().enumerate() {
        assert_eq!(stack.frame(i), frame);
    }
}

#[test]
fn imagej_composite_tiff_preserves_channel_luts_and_ranges() {
    use imagej_rust::{image_file, lut::Lut};
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let dir = std::path::Path::new(&dir);
    let mut images = image_file::open_detailed(&dir.join("java-composite-metadata.tif")).unwrap();
    let mut image = images.remove(0);
    let mut display = image.composite.take().expect("ImageJ composite settings");
    assert!(display.enabled);
    assert_eq!(display.channels.len(), 2);
    assert_eq!(display.channels[0].lut, Lut::Magenta);
    assert_eq!(display.channels[1].lut, Lut::Cyan);
    assert_eq!(display.channels[0].display, [100.0, 2000.0]);
    assert_eq!(display.channels[1].display, [500.0, 3000.0]);
    display.channels[1].enabled = false;
    let path = dir.join("rust-composite-metadata.tif");
    let roi = imagej_rust::roi_manager::Entry {
        name: "bound".into(),
        selection: Selection::Rectangle(Bounds { x: 0..1, y: 0..1 }),
        slice: None,
        czt: Some([2, 2, 1]),
        offset: [0, 0],
        style: Default::default(),
    };
    image_file::save_tiff_with_metadata(&path, &image.stack, image.lut, Some(&display), Some(&roi))
        .unwrap();
    let reopened = image_file::open_detailed(&path).unwrap();
    let restored = reopened[0].composite.as_ref().unwrap();
    assert!(restored.enabled);
    assert!(!restored.channels[1].enabled);
    assert_eq!(restored.channels[0].display, [100.0, 2000.0]);
    assert_eq!(restored.channels[1].display, [500.0, 3000.0]);
    assert_eq!(restored.channels[0].lut, Lut::Magenta);
    assert_eq!(restored.channels[1].lut, Lut::Cyan);
    assert_eq!(reopened[0].roi.as_ref(), Some(&roi));
}

#[test]
fn tiff_embedded_roi_round_trips_with_imagej() {
    use imagej_rust::image_file;
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let dir = std::path::Path::new(&dir);
    let mut images = image_file::open_detailed(&dir.join("java-roi-metadata.tif")).unwrap();
    let image = images.remove(0);
    let roi = image.roi.as_ref().expect("embedded ROI");
    assert_eq!(
        roi.selection,
        Selection::Rectangle(Bounds { x: 1..3, y: 1..3 })
    );
    let output = dir.join("rust-roi-metadata.tif");
    image_file::save_tiff_with_metadata(&output, &image.stack, image.lut, None, Some(roi)).unwrap();
    let reopened = image_file::open_detailed(&output).unwrap();
    assert_eq!(reopened[0].roi.as_ref().unwrap(), roi);
    assert!(reopened[0].roi_warning.is_none());
}

#[test]
fn tiff_overlays_round_trip_with_imagej() {
    use imagej_rust::image_file;
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let dir = std::path::Path::new(&dir);
    let images = image_file::open_detailed(&dir.join("java-overlay.tif")).unwrap();
    let image = &images[0];
    assert_eq!(image.overlay.len(), 2);
    assert_eq!(
        image.overlay[0].selection,
        Selection::Rectangle(Bounds { x: 0..2, y: 0..2 })
    );
    assert_eq!(image.overlay[1].czt, Some([2, 2, 1]));
    assert_eq!(
        image.overlay[0].style,
        imagej_rust::roi_manager::Style {
            stroke: Some([20, 80, 200, 180]),
            fill: Some([30, 200, 100, 90]),
            width: Some(2.5),
            scale_width: true,
        }
    );
    assert_eq!(
        image.overlay[1].style,
        imagej_rust::roi_manager::Style {
            stroke: Some([255, 0, 0, 255]),
            fill: Some([0, 0, 255, 255]),
            width: Some(0.5),
            scale_width: false,
        }
    );
    let csv = dir.join("rust-overlay-styles.csv");
    imagej_rust::roi_manager::save(&csv, &image.overlay).unwrap();
    assert_eq!(imagej_rust::roi_manager::load(&csv).unwrap(), image.overlay);
    let zip = dir.join("rust-overlay-styles.zip");
    imagej_rust::imagej_roi::save_set(&zip, &image.overlay).unwrap();
    assert_eq!(
        imagej_rust::imagej_roi::load_set(&zip).unwrap(),
        image.overlay
    );
    let path = dir.join("rust-overlay.tif");
    image_file::save_tiff_with_annotations(
        &path,
        &image.stack,
        image.lut,
        None,
        None,
        &image.overlay,
    )
    .unwrap();
    let reopened = image_file::open_detailed(&path).unwrap();
    assert_eq!(reopened[0].overlay, image.overlay);
}

#[test]
fn hyperstack_subset_matches_imagej_duplicator() {
    use imagej_rust::{image_file, model::StackAxes};
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let dir = std::path::Path::new(&dir);
    let frames = (0..18)
        .map(|i| Frame::new(2, 2, Pixels::Gray8((i..i + 4).collect())).unwrap())
        .collect();
    let mut stack = Stack::new(frames, Calibration::default()).unwrap();
    stack
        .set_axes(StackAxes {
            channels: 3,
            slices: 3,
            frames: 2,
        })
        .unwrap();
    let subset = stack.duplicate_axes([1..3, 1..3, 1..2], None).unwrap();
    let reference = image_file::open_detailed(&dir.join("java-hyper-subset.tif")).unwrap();
    assert_eq!(subset.axes(), reference[0].stack.axes());
    for (actual, expected) in subset.frames().iter().zip(reference[0].stack.frames()) {
        assert_eq!(actual, expected);
    }
    image_file::save_tiff(&dir.join("rust-hyper-subset.tif"), &subset).unwrap();
}

#[test]
fn overlay_crop_translation_matches_imagej_for_representable_coordinates() {
    use imagej_rust::{image_file, roi_manager};
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let dir = std::path::Path::new(&dir);
    let source = image_file::open_detailed(&dir.join("java-crop-source.tif")).unwrap();
    let expected = image_file::open_detailed(&dir.join("java-crop-overlay.tif")).unwrap();
    let bounds = Bounds { x: 2..6, y: 2..6 };
    let mut actual = Vec::new();
    for entry in &source[0].overlay {
        if let Some(entry) = roi_manager::crop_translation(entry, &bounds).unwrap() {
            actual.push(entry);
        }
    }
    assert_eq!(actual, expected[0].overlay);
    for entry in &actual {
        let bytes = imagej_rust::imagej_roi::encode(entry).unwrap();
        assert_eq!(
            imagej_rust::imagej_roi::decode(&bytes, "fallback").unwrap(),
            *entry
        );
    }
    let temp = tempfile::tempdir().unwrap();
    let csv = temp.path().join("negative.csv");
    roi_manager::save(&csv, &actual).unwrap();
    assert_eq!(roi_manager::load(&csv).unwrap(), actual);
    let zip = temp.path().join("negative.zip");
    imagej_rust::imagej_roi::save_set(&zip, &actual).unwrap();
    assert_eq!(imagej_rust::imagej_roi::load_set(&zip).unwrap(), actual);
    let out = dir.join("rust-crop-overlay.tif");
    image_file::save_tiff_with_annotations(
        &out,
        &expected[0].stack,
        expected[0].lut,
        None,
        None,
        &actual,
    )
    .unwrap();
    assert_eq!(
        actual.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
        vec![
            "inside",
            "partial",
            "oval",
            "polygon",
            "line",
            "crossleft",
            "crosstop",
            "crosspoly",
            "crossline"
        ]
    );
}

#[test]
fn roi_style_csv_reads_previous_format_and_preserves_polygon_fill() {
    use imagej_rust::roi_manager::{self, Entry, Style};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("roi.csv");
    std::fs::write(&path, "name,type,x1,y1,x2,y2,slice,channel,z,time,stroke_rgba,stroke_width,scale_width\nold,rectangle,0,0,2,2,,,,,FF0000FF,2.5,1\n").unwrap();
    let old = roi_manager::load(&path).unwrap();
    assert_eq!(old[0].style.fill, None);
    assert_eq!(old[0].style.stroke, Some([255, 0, 0, 255]));
    let entry = Entry {
        name: "凹多边形".into(),
        selection: Selection::polygon(vec![[0, 0], [6, 0], [6, 6], [3, 3], [0, 6]]).unwrap(),
        slice: None,
        czt: None,
        offset: [0, 0],
        style: Style {
            stroke: None,
            fill: Some([1, 2, 3, 150]),
            width: None,
            scale_width: false,
        },
    };
    roi_manager::save(&path, &[entry.clone()]).unwrap();
    assert_eq!(roi_manager::load(&path).unwrap(), vec![entry.clone()]);
    assert_eq!(
        imagej_rust::imagej_roi::decode(
            &imagej_rust::imagej_roi::encode(&entry).unwrap(),
            "fallback"
        )
        .unwrap(),
        entry
    );
}

#[test]
fn tiff_stacks_with_roi_preserve_all_supported_pixel_types() {
    use imagej_rust::{image_file, lut::Lut, roi_manager::Entry};
    let types = vec![
        Pixels::Gray8(vec![3, 7]),
        Pixels::Gray16(vec![123, 60000]),
        Pixels::Gray32(vec![1.5, -3.25]),
        Pixels::Rgb(vec![1, 2, 3, 4, 5, 6]),
        Pixels::Rgba(vec![1, 2, 3, 4, 5, 6, 7, 8]),
    ];
    let dir = tempfile::tempdir().unwrap();
    let roi = Entry {
        name: "ROI".into(),
        selection: Selection::Rectangle(Bounds { x: 0..1, y: 0..1 }),
        slice: Some(2),
        czt: None,
        offset: [0, 0],
        style: Default::default(),
    };
    for (index, pixels) in types.into_iter().enumerate() {
        let first = Frame::new(2, 1, pixels).unwrap();
        let stack = Stack::new(vec![first.clone(), first], Calibration::default()).unwrap();
        let path = dir.path().join(format!("metadata-{index}.tif"));
        image_file::save_tiff_with_metadata(&path, &stack, Lut::Gray, None, Some(&roi)).unwrap();
        let opened = image_file::open_detailed(&path).unwrap();
        assert_eq!(opened.len(), 1);
        assert_eq!(opened[0].roi.as_ref(), Some(&roi));
        assert_eq!(opened[0].stack.frames().len(), 2);
        assert_eq!(opened[0].stack.frame(0), stack.frame(0));
        assert_eq!(opened[0].stack.frame(1), stack.frame(1));
    }
}

#[test]
fn hyperstack_projection_matches_imagej_for_each_channel_and_time() {
    use imagej_rust::{
        analysis::{self, Projection},
        model::StackAxes,
    };
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let dir = std::path::Path::new(&dir);
    let stack = imagej_rust::image_file::open(&dir.join("java-hyperstack.tif")).unwrap();
    let bytes = std::fs::read(dir.join("java-hyper-projection.bin")).unwrap();
    let mut position = 0;
    let read = |pos: &mut usize| {
        let v = u32::from_be_bytes(bytes[*pos..*pos + 4].try_into().unwrap());
        *pos += 4;
        v
    };
    for method in [
        Projection::Maximum,
        Projection::Minimum,
        Projection::Mean,
        Projection::Sum,
        Projection::StdDev,
        Projection::Median,
    ] {
        for all_times in [false, true] {
            let axes = StackAxes {
                channels: read(&mut position) as usize,
                slices: read(&mut position) as usize,
                frames: read(&mut position) as usize,
            };
            let result = analysis::project_hyperstack(&stack, method, 0..3, 1, all_times).unwrap();
            assert_eq!(result.axes(), axes);
            for frame in result.frames() {
                for i in 0..4 {
                    let expected = f32::from_bits(read(&mut position)) as f64;
                    assert!((frame.pixels().value(i) - expected).abs() < 1e-5);
                }
            }
        }
    }
    assert_eq!(position, bytes.len());
    let mut time_stack = stack.clone();
    time_stack
        .set_axes(StackAxes {
            channels: 2,
            slices: 1,
            frames: 6,
        })
        .unwrap();
    let result =
        analysis::project_hyperstack(&time_stack, Projection::Maximum, 1..5, 3, true).unwrap();
    assert_eq!(
        result.axes(),
        StackAxes {
            channels: 2,
            slices: 1,
            frames: 1
        }
    );
    assert_eq!(result.frame(0).value_at(0, 0), 8.0);
    assert_eq!(result.frame(1).value_at(0, 0), 9.0);
}

#[test]
fn calculator_rgb_operations_match_imagej_and_preserve_alpha() {
    use imagej_rust::calculator::{self, Operation};
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let reference =
        std::fs::read(std::path::Path::new(&dir).join("java-color-calculator.bin")).unwrap();
    let left = Stack::single(
        Frame::new(
            4,
            1,
            Pixels::Rgba(vec![
                10, 128, 255, 10, 0, 127, 0, 20, 255, 255, 255, 30, 1, 2, 3, 40,
            ]),
        )
        .unwrap(),
        Calibration::default(),
    );
    let right = Stack::single(
        Frame::new(
            4,
            1,
            Pixels::Rgb(vec![4, 16, 0, 0, 0, 255, 2, 2, 2, 0, 0, 0]),
        )
        .unwrap(),
        Calibration::default(),
    );
    for (operation, reference) in Operation::ALL.into_iter().zip(reference.chunks_exact(16)) {
        let result = calculator::calculate(&left, &right, operation).unwrap();
        let Pixels::Rgba(pixels) = result.frame(0).pixels() else {
            panic!("expected RGBA output")
        };
        for (i, (actual, expected)) in pixels
            .chunks_exact(4)
            .zip(reference.chunks_exact(4))
            .enumerate()
        {
            assert_eq!(&actual[..3], &expected[1..], "{operation:?} pixel {i}");
            assert_eq!(actual[3], (i as u8 + 1) * 10);
        }
    }
}

#[test]
fn calculator_mixed_types_and_copy_nonzero() {
    use imagej_rust::{
        calculator::{self, Operation},
        lut::Lut,
    };
    let color = Stack::single(
        Frame::new(2, 1, Pixels::Rgb(vec![100, 90, 80, 30, 20, 10])).unwrap(),
        Calibration::default(),
    );
    let gray = Stack::single(
        Frame::new(2, 1, Pixels::Gray8(vec![0, 20])).unwrap(),
        Calibration::default(),
    );
    let result =
        calculator::calculate_with_lut(&color, &gray, Operation::CopyNonzero, Lut::Red).unwrap();
    assert_eq!(
        result.frame(0).pixels(),
        &Pixels::Rgb(vec![100, 90, 80, 20, 0, 0])
    );
    let result =
        calculator::calculate_with_lut(&color, &gray, Operation::Add, Lut::GrayInverted).unwrap();
    assert_eq!(
        result.frame(0).pixels(),
        &Pixels::Rgb(vec![100, 90, 80, 50, 40, 30])
    );
    let result = calculator::calculate(&gray, &color, Operation::Copy).unwrap();
    let Pixels::Gray32(values) = result.frame(0).pixels() else {
        panic!("expected float")
    };
    assert_eq!(values, &[90.0, 20.0]);
    let source = Stack::single(
        Frame::new(2, 1, Pixels::Gray32(vec![0.0, f32::NAN])).unwrap(),
        Calibration::default(),
    );
    let result = calculator::calculate(&gray, &source, Operation::CopyNonzero).unwrap();
    let Pixels::Gray32(values) = result.frame(0).pixels() else {
        panic!("expected float")
    };
    assert_eq!(values[0], 0.0);
    assert!(values[1].is_nan());
}

#[test]
fn blank_slice_retains_pixel_type_and_order() {
    for (input, blank) in [
        (Pixels::Gray8(vec![5]), Pixels::Gray8(vec![0])),
        (Pixels::Gray16(vec![1000]), Pixels::Gray16(vec![0])),
        (Pixels::Gray32(vec![1.5]), Pixels::Gray32(vec![0.0])),
        (Pixels::Rgb(vec![1, 2, 3]), Pixels::Rgb(vec![0, 0, 0])),
        (
            Pixels::Rgba(vec![1, 2, 3, 4]),
            Pixels::Rgba(vec![0, 0, 0, 0]),
        ),
    ] {
        let frame = Frame::new(1, 1, input.clone()).unwrap();
        let mut stack = Stack::single(frame, Calibration::default());
        assert!(stack.insert_blank_slice(1, false).is_err());
        stack.insert_blank_slice(0, false).unwrap();
        assert_eq!(stack.frame(0).pixels(), &input);
        assert_eq!(stack.frame(1).pixels(), &blank);
        stack.insert_blank_slice(0, true).unwrap();
        assert_eq!(stack.frame(0).pixels(), &blank);
        assert_eq!(stack.frame(1).pixels(), &input);
    }
}

#[test]
fn automatic_threshold_methods_match_imagej_histograms() {
    use imagej_rust::auto_threshold::{Method, threshold};
    let mut histograms = [[0u64; 256]; 5];
    for i in 0..256 {
        histograms[0][i] = (70i32 - (i as i32 - 35).abs() * 3).max(0) as u64
            + (50i32 - (i as i32 - 170).abs() * 2).max(0) as u64;
        histograms[1][i] =
            (100i32 - i as i32).max(0) as u64 + (30i32 - (i as i32 - 180).abs()).max(0) as u64;
        histograms[2][i] = if i % 7 == 0 {
            (i * 17 % 31 + 1) as u64
        } else {
            0
        };
    }
    histograms[3][0] = 1000;
    histograms[3][10] = 3;
    histograms[3][50] = 2;
    histograms[3][255] = 1;
    histograms[4][20] = 3;
    histograms[4][200] = 2;
    let expected = [
        [
            103, 103, 103, 47, 60, 53, 57, 51, 85, 102, 59, 58, 149, 100, 52,
        ],
        [
            107, 107, 107, 35, 101, 71, 74, 69, 78, 90, 101, 99, 69, 4, 69,
        ],
        [
            123, 123, 122, 126, 173, 126, 133, 126, 106, 161, 154, 105, 126, 121, 126,
        ],
        [30, 30, 128, 0, 2, 0, 50, 0, 0, 30, 1, 0, 50, 0, 0],
        [
            199, 199, 199, 199, 199, 199, 199, 199, 199, 199, 199, 199, 199, 199, 199,
        ],
    ];
    for (bins, result) in histograms.iter().zip(expected) {
        for (method, value) in Method::ALL.into_iter().zip(result) {
            assert_eq!(threshold(bins, method), Some(value), "{method:?}");
        }
    }
    assert_eq!(threshold(&[0; 256], Method::Triangle), None);
}

#[test]
fn display_luts_match_imagej_reference_samples() {
    use imagej_rust::lut::Lut;
    // Sampled from ImageJ 1.x LutLoader, including interpolated entries.
    let samples = [0, 1, 7, 8, 127, 128, 255];
    let fire = [
        [0, 0, 0],
        [0, 0, 7],
        [0, 0, 53],
        [0, 0, 61],
        [238, 76, 0],
        [240, 79, 0],
        [255, 255, 255],
    ];
    let ice = [
        [0, 156, 140],
        [0, 157, 140],
        [0, 163, 146],
        [0, 165, 147],
        [215, 91, 245],
        [217, 92, 245],
        [230, 0, 27],
    ];
    for ((value, fire), ice) in samples.into_iter().zip(fire).zip(ice) {
        assert_eq!(Lut::Fire.color(value), fire);
        assert_eq!(Lut::Ice.color(value), ice);
        assert_eq!(Lut::Gray.color(value), [value; 3]);
        assert_eq!(Lut::Cyan.color(value), [0, value, value]);
    }
}

#[test]
fn roi_stack_positions_round_trip_csv_and_imagej() {
    let dir = tempfile::tempdir().unwrap();
    let entries: Vec<_> = [None, Some(1), Some(7)]
        .into_iter()
        .enumerate()
        .map(|(i, slice)| Entry {
            name: format!("position-{i}"),
            selection: Selection::Rectangle(Bounds { x: 2..7, y: 3..9 }),
            slice,
            czt: None,
            offset: [0, 0],
            style: Default::default(),
        })
        .collect();
    let csv = dir.path().join("positions.csv");
    roi_manager::save(&csv, &entries).unwrap();
    assert_eq!(roi_manager::load(&csv).unwrap(), entries);
    let set = dir.path().join("positions.zip");
    imagej_rust::imagej_roi::save_set(&set, &entries).unwrap();
    assert_eq!(imagej_rust::imagej_roi::load_set(&set).unwrap(), entries);
    if let Some(reference) = std::env::var_os("IMAGEJ_REFERENCE_DIR").map(PathBuf::from) {
        for (i, entry) in entries.iter().enumerate() {
            assert_eq!(
                imagej_rust::imagej_roi::load(&reference.join(format!("java-position-{i}.roi")))
                    .unwrap(),
                *entry
            );
            imagej_rust::imagej_roi::save(&reference.join(format!("rust-position-{i}.roi")), entry)
                .unwrap();
        }
        assert_eq!(
            imagej_rust::imagej_roi::load(&reference.join("java-position-z.roi"))
                .unwrap()
                .czt,
            Some([0, 4, 0])
        );
        let hyper =
            imagej_rust::imagej_roi::load(&reference.join("java-position-hyper.roi")).unwrap();
        assert_eq!(hyper.czt, Some([1, 4, 2]));
        imagej_rust::imagej_roi::save(&reference.join("rust-position-hyper.roi"), &hyper).unwrap();
        let z = imagej_rust::imagej_roi::load(&reference.join("java-position-z.roi")).unwrap();
        imagej_rust::imagej_roi::save(&reference.join("rust-position-z.roi"), &z).unwrap();
        let combined = [entries[0].clone(), entries[1].clone(), hyper, z];
        roi_manager::save(&csv, &combined).unwrap();
        assert_eq!(roi_manager::load(&csv).unwrap(), combined);
        imagej_rust::imagej_roi::save_set(&set, &combined).unwrap();
        assert_eq!(imagej_rust::imagej_roi::load_set(&set).unwrap(), combined);
    }
    std::fs::write(
        &csv,
        "name,type,x1,y1,x2,y2,slice\ntest,rectangle,1,1,2,2,0\n",
    )
    .unwrap();
    assert!(roi_manager::load(&csv).is_err());
    let mut bad = entries[0].clone();
    bad.slice = Some(0);
    assert!(imagej_rust::imagej_roi::encode(&bad).is_err());
}

#[test]
fn roi_list_round_trip_and_bounds_validation() {
    let entries = vec![
        Entry {
            name: "叶片，1".into(),
            slice: None,
            czt: None,
            offset: [0, 0],
            style: Default::default(),
            selection: Selection::Ellipse(Bounds::between([1, 2], [3, 4])),
        },
        Entry {
            name: "直线".into(),
            slice: None,
            czt: None,
            offset: [0, 0],
            style: Default::default(),
            selection: Selection::Line {
                from: [0, 0],
                to: [9, 9],
            },
        },
    ];
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("选区.csv");
    roi_manager::save(&path, &entries).unwrap();
    assert_eq!(roi_manager::load(&path).unwrap(), entries);
    assert!(roi_manager::fits(&entries[0].selection, 4, 5));
    assert!(!roi_manager::fits(&entries[1].selection, 9, 10));
    std::fs::write(&path, "name,type,x1,y1,x2,y2\n=SUM(1),rectangle,0,0,1,1\n").unwrap();
    assert!(roi_manager::load(&path).is_err());
    assert!(!roi_manager::valid_name(" =SUM(1)"));
    assert!(!roi_manager::valid_name("line\nname"));
    assert_eq!(roi_manager::next_name(&entries), "选区 1");
}

#[test]
fn roi_spatial_transforms_follow_image_geometry() {
    use imagej_rust::roi_manager::{self, SpatialTransform};
    let shapes = vec![
        Selection::Rectangle(Bounds { x: 1..4, y: 1..3 }),
        Selection::Ellipse(Bounds { x: 1..4, y: 0..3 }),
        Selection::polygon(vec![[1, 0], [5, 1], [4, 3], [1, 3]]).unwrap(),
    ];
    for source in shapes {
        for operation in [
            SpatialTransform::FlipX,
            SpatialTransform::FlipY,
            SpatialTransform::RotateCw,
        ] {
            let result = roi_manager::transform(&source, 6, 4, operation).unwrap();
            for y in 0..4 {
                for x in 0..6 {
                    let [tx, ty] = match operation {
                        SpatialTransform::FlipX => [5 - x, y],
                        SpatialTransform::FlipY => [x, 3 - y],
                        SpatialTransform::RotateCw => [3 - y, x],
                    };
                    assert_eq!(
                        source.contains(x, y),
                        result.contains(tx, ty),
                        "pixel ({x},{y})"
                    );
                }
            }
        }
    }
    let line = Selection::Line {
        from: [0, 0],
        to: [5, 3],
    };
    assert_eq!(
        roi_manager::transform(&line, 6, 4, SpatialTransform::RotateCw).unwrap(),
        Selection::Line {
            from: [3, 0],
            to: [0, 5]
        }
    );
    assert!(roi_manager::transform(&line, 5, 4, SpatialTransform::FlipX).is_err());
}

#[test]
fn outside_overlay_transform_round_trips_all_supported_shapes() {
    use imagej_rust::roi_manager::{self, Entry, SpatialTransform};
    let shapes = [
        Selection::Rectangle(Bounds { x: 0..3, y: 0..3 }),
        Selection::Ellipse(Bounds { x: 0..3, y: 0..3 }),
        Selection::polygon(vec![[0, 0], [3, 0], [2, 3], [0, 2]]).unwrap(),
        Selection::Line {
            from: [0, 0],
            to: [2, 2],
        },
    ];
    for selection in shapes {
        let source = Entry {
            name: "outside".into(),
            selection,
            offset: [-1, -1],
            slice: Some(1),
            czt: None,
            style: Default::default(),
        };
        for operation in [SpatialTransform::FlipX, SpatialTransform::FlipY] {
            let first = roi_manager::transform_entry(&source, 4, 3, operation).unwrap();
            let second = roi_manager::transform_entry(&first, 4, 3, operation).unwrap();
            assert_eq!(source, second);
        }
        let mut rotated = source.clone();
        let (mut width, mut height) = (4, 3);
        for _ in 0..4 {
            rotated =
                roi_manager::transform_entry(&rotated, width, height, SpatialTransform::RotateCw)
                    .unwrap();
            std::mem::swap(&mut width, &mut height);
        }
        assert_eq!(source, rotated);
    }
}

#[test]
fn outside_overlay_area_transform_tracks_image_pixels() {
    use imagej_rust::roi_manager::{self, Entry, SpatialTransform};
    let contains = |entry: &Entry, x: usize, y: usize| {
        let x = x as i64 - i64::from(entry.offset[0]);
        let y = y as i64 - i64::from(entry.offset[1]);
        x >= 0 && y >= 0 && entry.selection.contains(x as usize, y as usize)
    };
    for selection in [
        Selection::Rectangle(Bounds { x: 0..4, y: 0..3 }),
        Selection::Ellipse(Bounds { x: 0..4, y: 0..3 }),
    ] {
        let source = Entry {
            name: "area".into(),
            selection,
            offset: [-2, -1],
            slice: None,
            czt: None,
            style: Default::default(),
        };
        for operation in [
            SpatialTransform::FlipX,
            SpatialTransform::FlipY,
            SpatialTransform::RotateCw,
        ] {
            let result = roi_manager::transform_entry(&source, 5, 4, operation).unwrap();
            for y in 0..4 {
                for x in 0..5 {
                    let (nx, ny) = match operation {
                        SpatialTransform::FlipX => (4 - x, y),
                        SpatialTransform::FlipY => (x, 3 - y),
                        SpatialTransform::RotateCw => (3 - y, x),
                    };
                    assert_eq!(contains(&source, x, y), contains(&result, nx, ny));
                }
            }
        }
    }
}

#[test]
fn pixel_math_respects_roi_bit_depth_and_alpha() {
    let image = Frame::new(2, 1, Pixels::Gray16(vec![10, 65530])).unwrap();
    let roi = Selection::Rectangle(Bounds::between([1, 0], [1, 0]));
    assert_eq!(
        pixel_math::apply(&image, Some(&roi), Operation::Add, 10.0)
            .unwrap()
            .pixels(),
        &Pixels::Gray16(vec![10, 65535])
    );
    assert_eq!(
        pixel_math::apply(&image, None, Operation::Divide, 2.0)
            .unwrap()
            .pixels(),
        &Pixels::Gray16(vec![5, 32765])
    );
    assert!(pixel_math::apply(&image, None, Operation::Divide, 0.0).is_err());
    let rgba = Frame::new(1, 1, Pixels::Rgba(vec![1, 2, 3, 42])).unwrap();
    assert_eq!(
        pixel_math::apply(&rgba, None, Operation::Multiply, 2.0)
            .unwrap()
            .pixels(),
        &Pixels::Rgba(vec![2, 4, 6, 42])
    );
    let float = Frame::new(1, 1, Pixels::Gray32(vec![1.5])).unwrap();
    assert_eq!(
        pixel_math::apply(&float, None, Operation::Add, 0.25)
            .unwrap()
            .pixels(),
        &Pixels::Gray32(vec![1.75])
    );
    let source = Frame::new(3, 1, Pixels::Gray16(vec![1, 5, 65535])).unwrap();
    assert_eq!(
        pixel_math::apply(&source, None, Operation::Add, 1.9)
            .unwrap()
            .pixels(),
        &Pixels::Gray16(vec![2, 6, 65535])
    );
    assert_eq!(
        pixel_math::apply(&source, None, Operation::Divide, 2.0)
            .unwrap()
            .pixels(),
        &Pixels::Gray16(vec![1, 3, 32768])
    );
    let source = Frame::new(1, 1, Pixels::Gray32(vec![0.1])).unwrap();
    assert_eq!(
        pixel_math::apply(&source, None, Operation::Add, 0.2)
            .unwrap()
            .pixels(),
        &Pixels::Gray32(vec![0.30000001192092896_f32])
    );
}
use std::path::PathBuf;

#[test]
fn binning_preserves_imagej_xyz_calibration_through_tiff() {
    use imagej_rust::{
        binning::{self, Method, Options},
        image_file,
    };
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR").map(PathBuf::from) else {
        return;
    };
    let input = image_file::open(&dir.join("java-bin-calibration.tif")).unwrap();
    assert_eq!(
        (
            input.scale.pixel_width,
            input.scale.pixel_height,
            input.scale.pixel_depth
        ),
        (0.5, 1.25, 2.5)
    );
    let output = binning::stack(
        &input,
        Options {
            x: 2,
            y: 2,
            z: 2,
            method: Method::Average,
        },
        false,
        [0.0, 65535.0],
    )
    .unwrap();
    assert_eq!(
        (
            output.scale.pixel_width,
            output.scale.pixel_height,
            output.scale.pixel_depth
        ),
        (1.0, 2.5, 5.0)
    );
    assert_eq!(output.frames().len(), 2);
    image_file::save_tiff(&dir.join("rust-bin-calibration.tif"), &output).unwrap();
    let reopened = image_file::open(&dir.join("rust-bin-calibration.tif")).unwrap();
    assert_eq!(reopened.scale, output.scale);
}

#[test]
fn imagej_binning_methods_xy_z_and_inverted_lut() {
    use imagej_rust::binning::{self, Method, Options};
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR").map(PathBuf::from) else {
        return;
    };
    let bytes = std::fs::read(dir.join("java-binning.bin")).unwrap();
    let mut offset = 0;
    for depth in [8, 16, 32, 24] {
        for method in Method::ALL {
            for zbin in [1, 2] {
                for inverted in [false, true] {
                    if depth == 24 && inverted {
                        continue;
                    }
                    let mut frames = Vec::new();
                    for z in 0..5 {
                        let base: Vec<u8> =
                            (0..25).map(|i| ((z * 39 + i * 17) % 256) as u8).collect();
                        let pixels = match depth {
                            8 => Pixels::Gray8(base),
                            16 => {
                                Pixels::Gray16(base.iter().map(|&v| u16::from(v) * 200).collect())
                            }
                            32 => {
                                let mut v: Vec<f32> =
                                    base.iter().map(|&v| v as f32 / 7.0 - 3.0).collect();
                                v[6] = f32::NAN;
                                Pixels::Gray32(v)
                            }
                            _ => Pixels::Rgb(
                                base.iter().flat_map(|&v| [v, 255 - v, v / 2]).collect(),
                            ),
                        };
                        frames.push(Frame::new(5, 5, pixels).unwrap());
                    }
                    let stack = Stack::new(frames, Calibration::default()).unwrap();
                    let display = if depth == 32 {
                        let Pixels::Gray32(p) = stack.frame(0).pixels() else {
                            unreachable!()
                        };
                        let min = p
                            .iter()
                            .filter(|v| v.is_finite())
                            .copied()
                            .fold(f32::INFINITY, f32::min);
                        let max = p
                            .iter()
                            .filter(|v| v.is_finite())
                            .copied()
                            .fold(f32::NEG_INFINITY, f32::max);
                        [min as f64, max as f64]
                    } else {
                        [0.0, 255.0]
                    };
                    let result = binning::stack(
                        &stack,
                        Options {
                            x: 2,
                            y: 2,
                            z: zbin,
                            method,
                        },
                        inverted,
                        display,
                    )
                    .unwrap();
                    for z in 0..5 / zbin {
                        for i in 0..4 {
                            for c in 0..if depth == 24 { 3 } else { 1 } {
                                let expected = f32::from_be_bytes(
                                    bytes[offset..offset + 4].try_into().unwrap(),
                                );
                                offset += 4;
                                let actual = if depth == 24 {
                                    result.frame(z).pixels().color(i).unwrap()[c] as f32
                                } else {
                                    result.frame(z).pixels().value(i) as f32
                                };
                                assert!(
                                    actual == expected
                                        || actual.is_nan() && expected.is_nan()
                                        || depth == 32 && (actual - expected).abs() < 0.0001,
                                    "depth={depth} {method:?} zbin={zbin} inverted={inverted} z={z} i={i} c={c}: {actual} != {expected}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(offset, bytes.len());
}

#[test]
fn resize_interpolation_and_averaging_match_imagej() {
    use imagej_rust::resize::{self, Interpolation, Options};
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR").map(PathBuf::from) else {
        return;
    };
    let reference = std::fs::read(dir.join("java-resize.bin")).unwrap();
    let mut offset = 0;
    let base: Vec<u8> = (0..5)
        .flat_map(|y| (0..6).map(move |x| ((x * 31 + y * 17 + x * y * 3) % 256) as u8))
        .collect();
    for (width, height) in [(9, 8), (3, 2), (3, 8), (1, 4), (6, 5)] {
        for method in [
            Interpolation::Nearest,
            Interpolation::Bilinear,
            Interpolation::Bicubic,
        ] {
            for average in [false, true] {
                for depth in [8, 16, 32, 24] {
                    let pixels = match depth {
                        8 => Pixels::Gray8(base.clone()),
                        16 => Pixels::Gray16(base.iter().map(|&v| u16::from(v) * 200).collect()),
                        32 => {
                            let mut f: Vec<_> = base.iter().map(|&v| v as f32 / 7.0).collect();
                            f[14] = f32::NAN;
                            Pixels::Gray32(f)
                        }
                        _ => Pixels::Rgb(base.iter().flat_map(|&v| [v, 255 - v, v / 2]).collect()),
                    };
                    let stack =
                        Stack::single(Frame::new(6, 5, pixels).unwrap(), Calibration::default());
                    let resized = resize::stack(
                        &stack,
                        None,
                        Options {
                            width,
                            height,
                            interpolation: method,
                            average,
                        },
                    )
                    .unwrap();
                    let pixels = resized.frame(0).pixels();
                    for i in 0..width * height {
                        for c in 0..if depth == 24 { 3 } else { 1 } {
                            let expected = f32::from_be_bytes(
                                reference[offset..offset + 4].try_into().unwrap(),
                            );
                            offset += 4;
                            let actual = if depth == 24 {
                                pixels.color(i).unwrap()[c] as f32
                            } else {
                                pixels.value(i) as f32
                            };
                            assert!(
                                actual == expected
                                    || actual.is_nan() && expected.is_nan()
                                    || (depth == 32 && (actual - expected).abs() < 0.0001),
                                "{width}x{height} {method:?} average={average} depth={depth} pixel={i} channel={c}: {actual} != {expected}"
                            );
                        }
                    }
                }
            }
        }
    }
    assert_eq!(offset, reference.len());
}

#[test]
fn resize_stack_applies_roi_and_preserves_physical_size_and_alpha() {
    use imagej_rust::resize::{self, Interpolation, Options};
    let pixels = Pixels::Rgba(
        (0..3 * 2)
            .flat_map(|i| [i as u8, 10 + i as u8, 20 + i as u8, 30 + i as u8])
            .collect(),
    );
    let source = Frame::new(3, 2, pixels).unwrap();
    let scale = Calibration {
        pixel_width: 2.0,
        pixel_height: 3.0,
        pixel_depth: 1.0,
        unit: "um".into(),
    };
    let stack = Stack::new(vec![source.clone(), source], scale).unwrap();
    let roi = Selection::Rectangle(Bounds { x: 1..3, y: 0..2 });
    let output = resize::stack(
        &stack,
        Some(&roi),
        Options {
            width: 4,
            height: 1,
            interpolation: Interpolation::Nearest,
            average: false,
        },
    )
    .unwrap();
    assert_eq!(output.frames().len(), 2);
    assert_eq!(output.scale.pixel_width, 1.0);
    assert_eq!(output.scale.pixel_height, 6.0);
    assert_eq!(
        output.frame(0).pixels(),
        &Pixels::Rgba(vec![
            1, 11, 21, 31, 1, 11, 21, 31, 2, 12, 22, 32, 2, 12, 22, 32
        ])
    );
    assert!(
        resize::stack(
            &stack,
            None,
            Options {
                width: 100000,
                height: 100000,
                interpolation: Interpolation::Nearest,
                average: false
            }
        )
        .is_err()
    );
}

#[test]
fn resize_single_row_and_column_match_imagej() {
    use imagej_rust::resize::{self, Interpolation, Options};
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR").map(PathBuf::from) else {
        return;
    };
    let bytes = std::fs::read(dir.join("java-resize-line.bin")).unwrap();
    let mut offset = 0;
    for vertical in [false, true] {
        for target in [1, 3, 9] {
            for method in [
                Interpolation::Nearest,
                Interpolation::Bilinear,
                Interpolation::Bicubic,
            ] {
                for average in [false, true] {
                    for depth in [8, 16, 32] {
                        let (w, h, dw, dh) = if vertical {
                            (1, 5, 3, target)
                        } else {
                            (5, 1, target, 3)
                        };
                        let pixels = match depth {
                            8 => Pixels::Gray8(vec![3, 10, 60, 180, 250]),
                            16 => Pixels::Gray16(vec![3, 1000, 12000, 30000, 60000]),
                            _ => Pixels::Gray32(vec![0.5, 1.5, 3.0, 6.0, 12.0]),
                        };
                        let stack = Stack::single(
                            Frame::new(w, h, pixels).unwrap(),
                            Calibration::default(),
                        );
                        let output = resize::stack(
                            &stack,
                            None,
                            Options {
                                width: dw,
                                height: dh,
                                interpolation: method,
                                average,
                            },
                        )
                        .unwrap();
                        for i in 0..dw * dh {
                            let expected =
                                f32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap());
                            offset += 4;
                            let actual = output.frame(0).pixels().value(i) as f32;
                            assert!(
                                actual == expected
                                    || actual.is_nan() && expected.is_nan()
                                    || depth == 32 && (actual - expected).abs() < 0.0001,
                                "vertical={vertical} target={target} {method:?} avg={average} depth={depth} i={i}: {actual} != {expected}"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn png16_color_and_grayscale_alpha_round_trip_without_quantization() {
    use image::ImageEncoder;
    use imagej_rust::image_file;
    let folder = tempfile::tempdir().unwrap();
    for (count, kind) in [
        (2, image::ExtendedColorType::La16),
        (3, image::ExtendedColorType::Rgb16),
        (4, image::ExtendedColorType::Rgba16),
    ] {
        let input = folder.path().join(format!("{count}.png"));
        let samples: Vec<u16> = (0..2)
            .flat_map(|i| (0..count).map(move |c| ((i + 1) * 1000 + c * 10000) as u16))
            .collect();
        image::codecs::png::PngEncoder::new(std::fs::File::create(&input).unwrap())
            .write_image(bytemuck::cast_slice(&samples), 2, 1, kind)
            .unwrap();
        let channels = image_file::open_documents(&input).unwrap();
        assert_eq!(channels.len(), count);
        for c in 0..count {
            assert_eq!(
                channels[c].frame(0).pixels(),
                &Pixels::Gray16(vec![1000 + c as u16 * 10000, 2000 + c as u16 * 10000])
            );
        }
        assert!(image_file::open(&input).is_err());
        if count >= 3 {
            let target = folder.path().join(format!("export-{count}.png"));
            let selected = [
                Some((&channels[0], 0)),
                Some((&channels[1], 0)),
                Some((&channels[2], 0)),
                if count == 4 {
                    Some((&channels[3], 0))
                } else {
                    None
                },
            ];
            image_file::save_rgb16_png(&target, selected).unwrap();
            let decoded = image_file::open_documents(&target).unwrap();
            for c in 0..count {
                assert_eq!(decoded[c].frame(0).pixels(), channels[c].frame(0).pixels());
            }
            if let Some(reference) = std::env::var_os("IMAGEJ_REFERENCE_DIR").map(PathBuf::from) {
                image_file::save_rgb16_png(
                    &reference.join(format!("rust-{count}channel16.png")),
                    selected,
                )
                .unwrap();
            }
        }
    }
}

#[test]
fn png16_export_uses_selected_channel_pages() {
    use imagej_rust::image_file;
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("selected.png");
    let frames = vec![
        Frame::new(1, 1, Pixels::Gray16(vec![10])).unwrap(),
        Frame::new(1, 1, Pixels::Gray16(vec![20])).unwrap(),
    ];
    let stack = Stack::new(frames, Calibration::default()).unwrap();
    image_file::save_rgb16_png(&path, [Some((&stack, 1)), Some((&stack, 0)), None, None]).unwrap();
    let channels = image_file::open_documents(&path).unwrap();
    assert_eq!(channels[0].frame(0).pixels(), &Pixels::Gray16(vec![20]));
    assert_eq!(channels[1].frame(0).pixels(), &Pixels::Gray16(vec![10]));
    assert_eq!(channels[2].frame(0).pixels(), &Pixels::Gray16(vec![0]));
}

#[test]
fn open_rgb48_imagej_files_without_reducing_bit_depth() {
    use imagej_rust::image_file;
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR").map(PathBuf::from) else {
        return;
    };
    for little in [false, true] {
        let path = dir.join(format!("java-rgb48-{little}.tif"));
        let channels = image_file::open_documents(&path).unwrap();
        assert_eq!(channels.len(), 3);
        for (channel, expected) in channels.iter().zip([
            vec![0, 1, 2, 300, 400, 500],
            vec![1000, 1001, 1002, 1300, 1400, 1500],
            vec![60000, 60001, 60002, 60300, 60400, 60500],
        ]) {
            assert_eq!(channel.frame(0).pixels(), &Pixels::Gray16(expected));
        }
        assert!(image_file::open(&path).is_err());
        let contiguous = dir.join(format!("java-rgb48-contiguous-{little}.tif"));
        let channels = image_file::open_documents(&contiguous).unwrap();
        assert_eq!(channels.len(), 3);
        for (c, channel) in channels.iter().enumerate() {
            assert_eq!(channel.frames().len(), 2);
            assert_eq!(
                channel.frame(1).pixels(),
                &Pixels::Gray16((0..6).map(|i| 2000 + c as u16 * 10000 + i).collect())
            );
        }
    }
}

#[test]
fn sixteen_bit_rgba_tiff_stack_opens_as_four_channels() {
    use imagej_rust::image_file;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rgba16.tif");
    {
        let mut encoder =
            tiff::encoder::TiffEncoder::new(std::fs::File::create(&path).unwrap()).unwrap();
        for page in 0..2u16 {
            let mut image = encoder
                .new_image::<tiff::encoder::colortype::RGBA16>(2, 1)
                .unwrap();
            image
                .encoder()
                .write_tag(tiff::tags::Tag::ExtraSamples, &[2u16][..])
                .unwrap();
            image
                .write_data(&[
                    1 + page,
                    100 + page,
                    1000 + page,
                    10000 + page,
                    2 + page,
                    200 + page,
                    2000 + page,
                    20000 + page,
                ])
                .unwrap();
        }
    }
    let channels = image_file::open_documents(&path).unwrap();
    assert_eq!(channels.len(), 4);
    for (i, channel) in channels.iter().enumerate() {
        assert_eq!(channel.frames().len(), 2);
        let expected = [[1, 2], [100, 200], [1000, 2000], [10000, 20000]][i];
        assert_eq!(
            channel.frame(0).pixels(),
            &Pixels::Gray16(expected.to_vec())
        );
        assert_eq!(
            channel.frame(1).pixels(),
            &Pixels::Gray16(expected.into_iter().map(|v| v + 1).collect())
        );
    }
}

#[test]
fn export_rgb16_preserves_channels_pages_calibration_and_alpha() {
    use imagej_rust::image_file;
    let scale = Calibration {
        pixel_width: 0.5,
        pixel_height: 0.25,
        pixel_depth: 1.0,
        unit: "um".into(),
    };
    let channels: Vec<Stack> = (0..4)
        .map(|c| {
            let frames = (0..2)
                .map(|z| {
                    Frame::new(
                        2,
                        1,
                        Pixels::Gray16(vec![10000 * c + 100 * z + 1, 10000 * c + 100 * z + 2]),
                    )
                    .unwrap()
                })
                .collect();
            Stack::new(frames, scale.clone()).unwrap()
        })
        .collect();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rgba16.tif");
    image_file::save_rgb16_tiff(
        &path,
        [
            Some(&channels[0]),
            Some(&channels[1]),
            Some(&channels[2]),
            Some(&channels[3]),
        ],
    )
    .unwrap();
    let restored = image_file::open_documents(&path).unwrap();
    assert_eq!(restored.len(), 4);
    for i in 0..4 {
        assert_eq!(restored[i].scale, scale);
        for z in 0..2 {
            assert_eq!(restored[i].frame(z).pixels(), channels[i].frame(z).pixels());
        }
    }
    let missing = dir.path().join("missing.tif");
    image_file::save_rgb16_tiff(
        &missing,
        [Some(&channels[0]), None, Some(&channels[2]), None],
    )
    .unwrap();
    let restored = image_file::open_documents(&missing).unwrap();
    assert_eq!(restored[1].frame(1).pixels(), &Pixels::Gray16(vec![0, 0]));
    let invalid = Stack::single(
        Frame::new(1, 1, Pixels::Gray8(vec![1])).unwrap(),
        scale.clone(),
    );
    std::fs::write(&path, b"keep").unwrap();
    assert!(
        image_file::save_rgb16_tiff(&path, [Some(&channels[0]), Some(&invalid), None, None])
            .is_err()
    );
    assert_eq!(std::fs::read(&path).unwrap(), b"keep");
    if let Some(reference) = std::env::var_os("IMAGEJ_REFERENCE_DIR").map(PathBuf::from) {
        image_file::save_rgb16_tiff(
            &reference.join("rust-rgb16-stack.tif"),
            [
                Some(&channels[0]),
                Some(&channels[1]),
                Some(&channels[2]),
                None,
            ],
        )
        .unwrap();
        let singles: Vec<_> = channels[..3]
            .iter()
            .map(|c| Stack::single(c.frame(0).clone(), scale.clone()))
            .collect();
        image_file::save_rgb16_tiff(
            &reference.join("rust-rgb16-single.tif"),
            [
                Some(&singles[0]),
                Some(&singles[1]),
                Some(&singles[2]),
                None,
            ],
        )
        .unwrap();
    }
}

#[test]
fn open_imagej_unindexed_contiguous_stack_in_both_byte_orders() {
    use imagej_rust::image_file;
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR").map(PathBuf::from) else {
        return;
    };
    for depth in [8, 16, 32, 24] {
        for little in [false, true] {
            let path = dir.join(format!("java-contiguous-{depth}-{little}.tif"));
            let stack = image_file::open(&path).unwrap();
            assert_eq!(stack.frames().len(), 3);
            for z in 0..3 {
                for i in 0..6 {
                    let expected = match depth {
                        8 => (z * 50 + i * 3) as f64,
                        16 => (z * 10000 + i * 1000) as f64,
                        32 => z as f64 * 10.0 + i as f64 * 0.25 - 2.5,
                        _ => 0.0,
                    };
                    if depth == 24 {
                        let Pixels::Rgb(p) = stack.frame(z).pixels() else {
                            panic!("RGB expected")
                        };
                        assert_eq!(
                            &p[i * 3..i * 3 + 3],
                            &[
                                (z * 50 + i) as u8,
                                (z * 30 + i * 2) as u8,
                                (z * 20 + i * 3) as u8
                            ]
                        );
                    } else {
                        assert_eq!(
                            stack.frame(z).pixels().value(i),
                            expected,
                            "depth={depth}, little={little}, z={z}, i={i}"
                        );
                    }
                }
            }
        }
    }
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("truncated.tif");
    std::fs::copy(dir.join("java-contiguous-16-true.tif"), &path).unwrap();
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .unwrap();
    let mut decoder =
        tiff::decoder::Decoder::new(std::io::BufReader::new(file.try_clone().unwrap())).unwrap();
    let start = decoder
        .get_tag_u64_vec(tiff::tags::Tag::StripOffsets)
        .unwrap()[0];
    file.set_len(start + 12 * 2 + 1).unwrap();
    assert!(image_file::open(&path).is_err());
}

#[test]
fn imagej_lut_formats_and_inversion_match_reference() {
    use imagej_rust::{lut::Lut, lut_file};
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR").map(PathBuf::from) else {
        return;
    };
    for filename in ["java-table.lut", "java-nih.lut", "java-table.txt"] {
        let lut = lut_file::load(&dir.join(filename)).unwrap();
        let expected = std::fs::read(dir.join(format!("{filename}.reference"))).unwrap();
        for i in 0..256 {
            assert_eq!(
                lut.color(i as u8),
                [expected[i], expected[256 + i], expected[512 + i]],
                "{filename} {i}"
            );
        }
    }
    let lut = lut_file::load(&dir.join("java-table.lut")).unwrap();
    lut_file::save(&dir.join("rust-table.lut"), &lut).unwrap();
    assert_eq!(lut_file::load(&dir.join("rust-table.lut")).unwrap(), lut);
    assert_eq!(Lut::Gray.inverted(), Lut::GrayInverted);
    assert!(Lut::GrayInverted.is_inverted());
    assert!(!Lut::Gray.is_inverted());
    assert!(lut_file::decode(b"ICOL").is_err());
}

#[test]
fn tiff_lut_round_trip_with_imagej() {
    use imagej_rust::{image_file, lut::Lut};
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR").map(PathBuf::from) else {
        return;
    };
    let colors = std::array::from_fn(|i| [i as u8, 255 - i as u8, (i / 2) as u8]);
    let expected = Lut::from_colors(colors);
    for depth in [8, 16, 32] {
        let mut docs =
            image_file::open_documents_with_lut(&dir.join(format!("java-lut-{depth}.tif")))
                .unwrap();
        let (stack, lut) = docs.pop().unwrap();
        assert_eq!(lut, expected);
        assert_eq!(
            stack.frame(0).pixels().value(5),
            if depth == 8 { 255.0 } else { 4095.0 }
        );
        let path = dir.join(format!("rust-lut-{depth}.tif"));
        image_file::save_tiff_with_lut(&path, &stack, lut).unwrap();
        let restored = image_file::open_documents_with_lut(&path).unwrap();
        assert_eq!(restored[0].1, expected);
        assert_eq!(restored[0].0.frame(0).pixels(), stack.frame(0).pixels());
    }
}

#[test]
fn white_is_zero_big_tiff_retains_raw_samples_and_inverted_lut() {
    use imagej_rust::{image_file, lut::Lut};
    use tiff::{
        encoder::{TiffEncoder, colortype},
        tags::{PhotometricInterpretation, SampleFormat},
    };
    struct White8;
    impl colortype::ColorType for White8 {
        type Inner = u8;
        const TIFF_VALUE: PhotometricInterpretation = PhotometricInterpretation::WhiteIsZero;
        const BITS_PER_SAMPLE: &'static [u16] = &[8];
        const SAMPLE_FORMAT: &'static [SampleFormat] = &[SampleFormat::Uint];
        fn horizontal_predict(row: &[u8], result: &mut Vec<u8>) {
            <colortype::Gray8 as colortype::ColorType>::horizontal_predict(row, result);
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("white-big.tif");
    {
        let file = std::fs::File::create(&path).unwrap();
        let mut encoder = TiffEncoder::new_big(file).unwrap();
        encoder
            .new_image::<White8>(2, 1)
            .unwrap()
            .write_data(&[0, 255])
            .unwrap();
        encoder
            .new_image::<White8>(2, 1)
            .unwrap()
            .write_data(&[12, 200])
            .unwrap();
    }
    let docs = image_file::open_documents_with_lut(&path).unwrap();
    assert_eq!(docs[0].1, Lut::GrayInverted);
    assert_eq!(docs[0].0.frame(0).pixels(), &Pixels::Gray8(vec![0, 255]));
    assert_eq!(docs[0].0.frame(1).pixels(), &Pixels::Gray8(vec![12, 200]));
}

#[test]
fn rank_filters_match_imagej_circular_kernels_and_depths() {
    use imagej_rust::rank_filter::{self, Method};
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR").map(PathBuf::from) else {
        return;
    };
    let reference = std::fs::read(dir.join("java-rank.bin")).unwrap();
    let mut offset = 0;
    let data = [0u16, 10, 30, 90, 255, 20, 40, 60, 80, 100, 3, 7, 200, 5, 2];
    for radius in [0.0, 1.0, 1.6, 2.7] {
        for method in [
            Method::Mean,
            Method::Minimum,
            Method::Maximum,
            Method::Variance,
            Method::Median,
        ] {
            for depth in [8, 16, 32] {
                let pixels = match depth {
                    8 => Pixels::Gray8(data.iter().map(|&v| v as u8).collect()),
                    16 => Pixels::Gray16(data.iter().map(|&v| v * 200).collect()),
                    _ => {
                        let mut p: Vec<f32> = data.iter().map(|&v| v as f32 / 7.0).collect();
                        p[2] = f32::NAN;
                        Pixels::Gray32(p)
                    }
                };
                let frame = Frame::new(5, 3, pixels).unwrap();
                let out = rank_filter::apply(&frame, None, method, radius).unwrap();
                for i in 0..15 {
                    let expected =
                        f32::from_be_bytes(reference[offset..offset + 4].try_into().unwrap());
                    offset += 4;
                    let actual = out.pixels().value(i) as f32;
                    assert!(
                        actual == expected
                            || actual.is_nan() && expected.is_nan()
                            || (actual - expected).abs() < 0.001,
                        "{method:?} r={radius} depth={depth} i={i}: {actual} != {expected}"
                    );
                }
            }
        }
    }
}

#[test]
fn rank_filter_preserves_pixels_outside_roi_and_alpha() {
    use imagej_rust::rank_filter::{self, Method};
    let source = Frame::new(
        3,
        1,
        Pixels::Rgba(vec![0, 20, 40, 1, 90, 100, 110, 2, 240, 220, 200, 3]),
    )
    .unwrap();
    let roi = Selection::Rectangle(Bounds::between([1, 0], [1, 0]));
    let result = rank_filter::apply(&source, Some(&roi), Method::Maximum, 1.0).unwrap();
    assert_eq!(
        result.pixels(),
        &Pixels::Rgba(vec![0, 20, 40, 1, 240, 220, 200, 2, 240, 220, 200, 3])
    );
    assert!(rank_filter::apply(&source, None, Method::Median, 101.0).is_err());
}

#[test]
fn sliding_rank_matches_imagej_with_large_kernels_and_special_values() {
    use imagej_rust::rank_filter::{self, Method};
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR").map(PathBuf::from) else {
        return;
    };
    let bytes = std::fs::read(dir.join("java-rank-extended.bin")).unwrap();
    let values = vec![
        f32::NAN,
        f32::INFINITY,
        -10.0,
        2.0,
        2.0,
        8.0,
        0.0,
        0.0,
        3.0,
        4.0,
        9.0,
        -3.0,
        f32::NEG_INFINITY,
        3.0,
        4.0,
        f32::NAN,
        7.0,
        2.0,
        1.0,
        1.0,
        1.0,
        5.0,
        6.0,
        8.0,
    ];
    let frame = Frame::new(6, 4, Pixels::Gray32(values)).unwrap();
    let mut offset = 0;
    for radius in [8.0, 12.0] {
        for method in [Method::Minimum, Method::Maximum, Method::Median] {
            let result = rank_filter::apply(&frame, None, method, radius).unwrap();
            for i in 0..24 {
                let expected = f32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap());
                offset += 4;
                let actual = result.pixels().value(i) as f32;
                assert!(
                    actual == expected || actual.is_nan() && expected.is_nan(),
                    "{method:?} radius {radius} pixel {i}: {actual} != {expected}"
                );
            }
        }
    }
}

#[test]
fn rank_outliers_nan_and_morphology_match_imagej_with_roi() {
    use imagej_rust::rank_filter::{self, Method};
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR").map(PathBuf::from) else {
        return;
    };
    let bytes = std::fs::read(dir.join("java-rank-advanced.bin")).unwrap();
    let data = [
        5u8, 5, 5, 5, 5, 5, 5, 5, 250, 5, 0, 5, 5, 5, 5, 5, 5, 5, 5, 180, 5, 0, 5, 5,
    ];
    let roi = Selection::Rectangle(Bounds { x: 1..5, y: 1..3 });
    let mut offset = 0;
    for method in [
        Method::BrightOutliers,
        Method::DarkOutliers,
        Method::RemoveNaN,
        Method::Open,
        Method::Close,
    ] {
        for depth in [8, 16, 32] {
            if method == Method::RemoveNaN && depth != 32 {
                continue;
            }
            for inverted in [false, true] {
                let pixels = if depth == 8 {
                    Pixels::Gray8(data.to_vec())
                } else if depth == 16 {
                    Pixels::Gray16(data.iter().map(|&v| u16::from(v) * 200).collect())
                } else {
                    let mut f: Vec<f32> = data.iter().map(|&v| v as f32).collect();
                    f[8] = f32::NAN;
                    Pixels::Gray32(f)
                };
                let frame = Frame::new(6, 4, pixels).unwrap();
                let output = rank_filter::apply_with_options(
                    &frame,
                    Some(&roi),
                    method,
                    2.0,
                    25.0,
                    inverted,
                )
                .unwrap();
                for i in 0..24 {
                    let expected =
                        f32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap());
                    offset += 4;
                    let actual = output.pixels().value(i) as f32;
                    assert!(
                        actual == expected || actual.is_nan() && expected.is_nan(),
                        "{method:?} depth {depth} inverted {inverted} pixel {i}: {actual} != {expected}"
                    );
                }
            }
        }
    }
}

#[test]
fn top_hat_matches_imagej_background_polarity_depth_and_roi() {
    use imagej_rust::rank_filter::{self, Method};
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR").map(PathBuf::from) else {
        return;
    };
    let bytes = std::fs::read(dir.join("java-tophat.bin")).unwrap();
    let data = [
        10u8, 15, 60, 20, 9, 5, 7, 6, 220, 80, 0, 9, 30, 20, 30, 40, 20, 10, 11, 180, 5, 0, 70, 45,
    ];
    let region = Selection::Rectangle(Bounds { x: 1..5, y: 1..3 });
    let mut offset = 0;
    for method in [Method::TopHatDark, Method::TopHatLight] {
        for depth in [8, 16, 32] {
            for inverted in [false, true] {
                for use_roi in [false, true] {
                    let pixels = if depth == 8 {
                        Pixels::Gray8(data.to_vec())
                    } else if depth == 16 {
                        Pixels::Gray16(data.iter().map(|&v| u16::from(v) * 200).collect())
                    } else {
                        let mut f: Vec<f32> = data.iter().map(|&v| v as f32 / 7.0).collect();
                        f[8] = f32::NAN;
                        Pixels::Gray32(f)
                    };
                    let frame = Frame::new(6, 4, pixels).unwrap();
                    let output = rank_filter::apply_with_options(
                        &frame,
                        if use_roi { Some(&region) } else { None },
                        method,
                        2.0,
                        50.0,
                        inverted,
                    )
                    .unwrap();
                    for i in 0..24 {
                        let expected =
                            f32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap());
                        offset += 4;
                        let actual = output.pixels().value(i) as f32;
                        assert!(
                            actual == expected
                                || actual.is_nan() && expected.is_nan()
                                || (actual - expected).abs() < 0.0001,
                            "{method:?}, {depth}, inverted={inverted}, roi={use_roi}, i={i}: {actual} != {expected}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn polygon_matches_imagej_mask_and_roi_files() {
    use imagej_rust::{
        imagej_roi,
        roi_manager::{self, Entry},
    };
    let selection =
        Selection::polygon(vec![[2, 1], [10, 2], [8, 9], [6, 5], [4, 10], [1, 7]]).unwrap();
    let entry = Entry {
        name: "多边形".into(),
        slice: None,
        czt: None,
        offset: [0, 0],
        style: Default::default(),
        selection: selection.clone(),
    };
    let dir = tempfile::tempdir().unwrap();
    let csv = dir.path().join("polygon.csv");
    roi_manager::save(&csv, &[entry.clone()]).unwrap();
    assert_eq!(roi_manager::load(&csv).unwrap(), vec![entry.clone()]);
    let set = dir.path().join("polygon.zip");
    imagej_roi::save_set(&set, &[entry.clone()]).unwrap();
    assert_eq!(imagej_roi::load_set(&set).unwrap(), vec![entry.clone()]);
    if let Some(reference) = std::env::var_os("IMAGEJ_REFERENCE_DIR").map(PathBuf::from) {
        assert_eq!(
            imagej_roi::load(&reference.join("java-polygon.roi")).unwrap(),
            entry
        );
        let mask = std::fs::read(reference.join("java-polygon.mask")).unwrap();
        let b = selection.bounds().unwrap();
        let actual: Vec<u8> =
            b.y.clone()
                .flat_map(|y| b.x.clone().map(move |x| (x, y)))
                .map(|(x, y)| if selection.contains(x, y) { 255 } else { 0 })
                .collect();
        assert_eq!(actual, mask);
        imagej_roi::save(&reference.join("rust-polygon.roi"), &entry).unwrap();
    }
}

#[test]
fn imagej_roi_round_trip_and_reject_unrepresentable_shapes() {
    use imagej_rust::{imagej_roi, roi_manager::Entry};
    let entries = [
        Entry {
            name: "选区😀0".into(),
            slice: None,
            czt: None,
            offset: [0, 0],
            style: Default::default(),
            selection: Selection::Rectangle(Bounds { x: 4..13, y: 6..17 }),
        },
        Entry {
            name: "选区😀1".into(),
            slice: None,
            czt: None,
            offset: [0, 0],
            style: Default::default(),
            selection: Selection::Ellipse(Bounds {
                x: 15..22,
                y: 19..24,
            }),
        },
        Entry {
            name: "选区😀2".into(),
            slice: None,
            czt: None,
            offset: [0, 0],
            style: Default::default(),
            selection: Selection::Line {
                from: [30, 12],
                to: [3, 40],
            },
        },
    ];
    for (i, entry) in entries.iter().enumerate() {
        let encoded = imagej_roi::encode(entry).unwrap();
        assert_eq!(imagej_roi::decode(&encoded, "fallback").unwrap(), *entry);
        if let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR").map(PathBuf::from) {
            assert_eq!(
                imagej_roi::load(&dir.join(format!("java-{i}.roi"))).unwrap(),
                *entry
            );
            imagej_roi::save(&dir.join(format!("rust-{i}.roi")), entry).unwrap();
        }
    }
    let folder = tempfile::tempdir().unwrap();
    let set = folder.path().join("set.zip");
    imagej_roi::save_set(&set, &entries).unwrap();
    assert_eq!(imagej_roi::load_set(&set).unwrap(), entries);
    let mut duplicate = entries[0].clone();
    duplicate.name = "../unsafe".into();
    imagej_roi::save_set(&set, &[duplicate.clone(), duplicate.clone()]).unwrap();
    assert_eq!(
        imagej_roi::load_set(&set).unwrap(),
        vec![duplicate.clone(), duplicate]
    );
    if let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR").map(PathBuf::from) {
        assert_eq!(
            imagej_roi::load_set(&dir.join("java-roiset.zip")).unwrap(),
            entries
        );
        imagej_roi::save_set(&dir.join("rust-roiset.zip"), &entries).unwrap();
    }
    let mut data = imagej_roi::encode(&entries[0]).unwrap();
    data[51] |= 128;
    assert!(imagej_roi::decode(&data, "fallback").is_err());
    assert!(imagej_roi::decode(&data[..12], "fallback").is_err());
    data[51] = 0;
    data[83] = 255;
    assert!(imagej_roi::decode(&data, "fallback").is_err());
}

fn frame16(values: Vec<u16>) -> Frame {
    Frame::new(4, 3, Pixels::Gray16(values)).unwrap()
}

#[test]
fn binary_morphology_preserves_mask_and_rejects_nonbinary_images() {
    let image = Frame::new(3, 3, Pixels::Gray8(vec![0, 0, 0, 0, 255, 0, 0, 0, 0])).unwrap();
    assert_eq!(
        analysis::binary_operation(&image, BinaryOperation::Dilate)
            .unwrap()
            .pixels(),
        &Pixels::Gray8(vec![255; 9])
    );
    assert_eq!(
        analysis::binary_operation(&image, BinaryOperation::Erode)
            .unwrap()
            .pixels(),
        &Pixels::Gray8(vec![0; 9])
    );
    assert_eq!(
        analysis::binary_operation(&image, BinaryOperation::Open)
            .unwrap()
            .pixels(),
        &Pixels::Gray8(vec![0; 9])
    );
    let nonbinary = Frame::new(1, 1, Pixels::Gray8(vec![42])).unwrap();
    assert!(analysis::binary_operation(&nonbinary, BinaryOperation::Close).is_err());
}

#[test]
fn binary_close_matches_imagej_without_edge_padding() {
    let bits = "1111010110011110";
    let frame = Frame::new(
        4,
        4,
        Pixels::Gray8(
            bits.bytes()
                .map(|b| if b == b'1' { 255 } else { 0 })
                .collect(),
        ),
    )
    .unwrap();
    let expected = "0000011001100000"
        .bytes()
        .map(|b| if b == b'1' { 255 } else { 0 })
        .collect();
    assert_eq!(
        analysis::binary_operation(&frame, BinaryOperation::Close)
            .unwrap()
            .pixels(),
        &Pixels::Gray8(expected)
    );
}

#[test]
fn fill_holes_uses_four_connected_background() {
    let pixels = vec![
        0, 255, 255, 255, 255, 255, 0, 0, 255, 255, 255, 0, 255, 0, 255, 255, 255, 0, 0, 255, 255,
        255, 255, 255, 255,
    ];
    let image = Frame::new(5, 5, Pixels::Gray8(pixels)).unwrap();
    let mut expected = vec![255; 25];
    expected[0] = 0;
    assert_eq!(
        analysis::binary_operation(&image, BinaryOperation::FillHoles)
            .unwrap()
            .pixels(),
        &Pixels::Gray8(expected)
    );
}

#[test]
fn skeletonization_matches_imagej_and_validates_binary_pixels() {
    let frame = Frame::new(1, 1, Pixels::Gray8(vec![255])).unwrap();
    assert_eq!(
        analysis::binary_operation(&frame, BinaryOperation::Skeletonize).unwrap(),
        frame
    );
    let nonbinary = Frame::new(1, 1, Pixels::Gray8(vec![12])).unwrap();
    assert!(analysis::binary_operation(&nonbinary, BinaryOperation::Skeletonize).is_err());
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-skeleton.bin")).unwrap();
    let mut pos = 0;
    while pos < data.len() {
        let width = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
        let height = u32::from_be_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
        pos += 8;
        let len = width * height;
        let frame =
            Frame::new(width, height, Pixels::Gray8(data[pos..pos + len].to_vec())).unwrap();
        pos += len;
        let result = analysis::binary_operation(&frame, BinaryOperation::Skeletonize).unwrap();
        assert_eq!(
            result.pixels(),
            &Pixels::Gray8(data[pos..pos + len].to_vec()),
            "{width} × {height}"
        );
        pos += len;
    }
}

#[test]
fn fits_round_trip_and_imagej_interoperability() {
    let frames = [
        Pixels::Gray8(vec![0, 1, 255, 3, 100, 200]),
        Pixels::Gray16(vec![0, 1, 65535, 3, 30000, 40000]),
        Pixels::Gray32(vec![-2.5, 1.25, 1000.0, 0.0, -1.0, 5.5]),
    ];
    let dir = tempfile::tempdir().unwrap();
    let scale = Calibration {
        pixel_width: 0.5,
        pixel_height: 1.25,
        pixel_depth: 2.5,
        unit: "um".into(),
    };
    for (bits, pixels) in [8, 16, 32].into_iter().zip(frames) {
        let frame = Frame::new(3, 2, pixels.clone()).unwrap();
        let stack = Stack::new(vec![frame.clone(), frame.clone()], scale.clone()).unwrap();
        for suffix in ["fits", "fits.gz"] {
            let path = dir.path().join(format!("test-{bits}.{suffix}"));
            image_file::export_fits(&path, &stack).unwrap();
            let loaded = image_file::open(&path).unwrap();
            assert_eq!(loaded.frames().len(), 2);
            assert_eq!(loaded.scale, scale);
            assert_eq!(loaded.frame(0), &frame);
            assert_eq!(loaded.frame(1), &frame);
        }
        if let Some(reference) = std::env::var_os("IMAGEJ_REFERENCE_DIR") {
            let path = std::path::Path::new(&reference).join(format!("java-fits-{bits}.fits"));
            assert_eq!(image_file::open(&path).unwrap().frame(0), &frame);
            let path = std::path::Path::new(&reference).join(format!("rust-fits-{bits}.fits"));
            image_file::export_fits(&path, &stack).unwrap();
        }
    }
    let rgb = Stack::single(Frame::new(1, 1, Pixels::Rgb(vec![0, 1, 2])).unwrap(), scale);
    let color_path = dir.path().join("color.fits");
    std::fs::write(&color_path, b"existing").unwrap();
    assert!(image_file::export_fits(&color_path, &rgb).is_err());
    assert_eq!(std::fs::read(&color_path).unwrap(), b"existing");
}

#[test]
fn fits_applies_scaling_and_missing_values_and_rejects_bad_dimensions() {
    use std::io::Write;
    fn card(out: &mut Vec<u8>, name: &str, value: &str) {
        let field = format!("{name:<8}= {value:>20}");
        out.extend_from_slice(field.as_bytes());
        out.resize(out.len() + 80 - field.len(), b' ');
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scaled.fits");
    let mut header = Vec::new();
    for (k, v) in [
        ("SIMPLE", "T"),
        ("BITPIX", "16"),
        ("NAXIS", "2"),
        ("NAXIS1", "3"),
        ("NAXIS2", "2"),
        ("BSCALE", "2.5"),
        ("BZERO", "-10"),
        ("BLANK", "-32768"),
    ] {
        card(&mut header, k, v);
    }
    header.extend_from_slice(b"END");
    header.resize(2880, b' ');
    let mut file = std::fs::File::create(&path).unwrap();
    file.write_all(&header).unwrap();
    for v in [1i16, 2, 3, -32768, -1, 0] {
        file.write_all(&v.to_be_bytes()).unwrap();
    }
    drop(file);
    let stack = image_file::open(&path).unwrap();
    let Pixels::Gray32(v) = stack.frame(0).pixels() else {
        panic!("expected calibrated float pixels")
    };
    assert!(v[0].is_nan());
    assert_eq!(&v[1..], &[-12.5, -10.0, -7.5, -5.0, -2.5]);
    // A third dimension is supported; fourth or higher dimensions are rejected,
    // rather than silently dropping data.
    let card_start = 2 * 80 + 10;
    header[card_start..card_start + 20].copy_from_slice(format!("{:>20}", "4").as_bytes());
    std::fs::write(&path, &header).unwrap();
    assert!(image_file::open(&path).is_err());
}

#[test]
fn stack_projections_preserve_range_and_fractional_means() {
    let a = Frame::new(2, 1, Pixels::Gray16(vec![1, 65535])).unwrap();
    let b = Frame::new(2, 1, Pixels::Gray16(vec![2, 50000])).unwrap();
    let stack = Stack::new(vec![a, b], reference_scale()).unwrap();
    assert_eq!(
        analysis::project(&stack, Projection::Maximum)
            .unwrap()
            .pixels(),
        &Pixels::Gray16(vec![2, 65535])
    );
    assert_eq!(
        analysis::project(&stack, Projection::Minimum)
            .unwrap()
            .pixels(),
        &Pixels::Gray16(vec![1, 50000])
    );
    assert_eq!(
        analysis::project(&stack, Projection::Mean)
            .unwrap()
            .pixels(),
        &Pixels::Gray16(vec![2, 57768])
    );
    assert_eq!(
        analysis::project(&stack, Projection::Sum).unwrap().pixels(),
        &Pixels::Gray32(vec![3.0, 115535.0])
    );
    assert_eq!(
        analysis::project(&stack, Projection::Median)
            .unwrap()
            .pixels(),
        &Pixels::Gray32(vec![1.5, 57767.5])
    );
    let sd = analysis::project(&stack, Projection::StdDev).unwrap();
    let Pixels::Gray32(sd) = sd.pixels() else {
        panic!("expected float standard deviation")
    };
    assert!((sd[0] - 0.707107).abs() < 1e-6);
    assert!((sd[1] - 10984.904297).abs() < 0.001);
    let color = Stack::single(
        Frame::new(1, 1, Pixels::Rgb(vec![1, 2, 3])).unwrap(),
        reference_scale(),
    );
    assert_eq!(
        analysis::project(&color, Projection::Mean)
            .unwrap()
            .pixels(),
        &Pixels::Rgb(vec![1, 2, 3])
    );
}

#[test]
fn rgb_projection_matches_imagej_channel_values() {
    let first = Frame::new(2, 1, Pixels::Rgb(vec![1, 2, 10, 100, 200, 250])).unwrap();
    let second = Frame::new(2, 1, Pixels::Rgb(vec![2, 9, 11, 50, 30, 10])).unwrap();
    let stack = Stack::new(vec![first, second], reference_scale()).unwrap();
    for (method, expected) in [
        (Projection::Mean, vec![2, 6, 11, 75, 115, 130]),
        (Projection::Maximum, vec![2, 9, 11, 100, 200, 250]),
        (Projection::Minimum, vec![1, 2, 10, 50, 30, 10]),
        (Projection::Median, vec![2, 6, 11, 75, 115, 130]),
    ] {
        assert_eq!(
            analysis::project(&stack, method).unwrap().pixels(),
            &Pixels::Rgb(expected)
        );
    }
    assert_eq!(
        analysis::project(&stack, Projection::Sum).unwrap().pixels(),
        &Pixels::Rgb(vec![0, 0, 0, 255, 255, 255])
    );
}

#[test]
fn rgb_sum_and_stddev_projection_match_imagej_scaling() {
    let a = Frame::new(3, 1, Pixels::Rgb(vec![10, 20, 32, 40, 80, 60, 70, 100, 42])).unwrap();
    let b = Frame::new(3, 1, Pixels::Rgb(vec![20, 40, 20, 20, 50, 80, 50, 110, 10])).unwrap();
    let stack = Stack::new(vec![a, b], reference_scale()).unwrap();
    assert_eq!(
        analysis::project(&stack, Projection::Sum).unwrap().pixels(),
        &Pixels::Rgb(vec![0, 0, 0, 85, 119, 255, 255, 255, 0])
    );
    assert_eq!(
        analysis::project(&stack, Projection::StdDev)
            .unwrap()
            .pixels(),
        &Pixels::Rgb(vec![0, 128, 0, 255, 255, 102, 255, 0, 255])
    );
}

#[test]
fn sum_stddev_and_median_projections() {
    let frames = [
        vec![1.0, f32::NAN, 9.0],
        vec![2.0, 8.0, 1.0],
        vec![6.0, 4.0, 5.0],
    ]
    .into_iter()
    .map(|p| Frame::new(3, 1, Pixels::Gray32(p)).unwrap())
    .collect();
    let stack = Stack::new(frames, reference_scale()).unwrap();
    assert_eq!(
        analysis::project_range(&stack, Projection::Sum, 1..3)
            .unwrap()
            .pixels(),
        &Pixels::Gray32(vec![8.0, 12.0, 6.0])
    );
    assert!(analysis::project_range(&stack, Projection::Mean, 0..0).is_err());
    assert!(analysis::project_range(&stack, Projection::Mean, 1..4).is_err());
    let sum = analysis::project(&stack, Projection::Sum).unwrap();
    let Pixels::Gray32(sum) = sum.pixels() else {
        panic!("expected float sum")
    };
    assert_eq!((sum[0], sum[2]), (9.0, 15.0));
    assert!(sum[1].is_nan());
    assert_eq!(
        analysis::project(&stack, Projection::Median)
            .unwrap()
            .pixels(),
        &Pixels::Gray32(vec![2.0, 8.0, 5.0])
    );
    let result = analysis::project(&stack, Projection::StdDev).unwrap();
    let Pixels::Gray32(values) = result.pixels() else {
        panic!("expected floating point projection")
    };
    assert!((values[0] - (7.0_f32).sqrt()).abs() < 1e-6);
    assert_eq!(values[1], 0.0);
    assert_eq!(values[2], 4.0);
}

#[test]
fn float_projection_special_values_match_imagej() {
    let frames = [
        vec![f32::NAN, f32::INFINITY, f32::NAN, 1.0],
        vec![2.0, 4.0, f32::NAN, 3.0],
        vec![4.0, 8.0, f32::NAN, 5.0],
    ]
    .into_iter()
    .map(|p| Frame::new(4, 1, Pixels::Gray32(p)).unwrap())
    .collect();
    let stack = Stack::new(frames, reference_scale()).unwrap();
    for (method, expected) in [
        (Projection::Mean, vec![3.0, f32::INFINITY, f32::NAN, 3.0]),
        (
            Projection::Maximum,
            vec![4.0, f32::INFINITY, -f32::MAX, 5.0],
        ),
        (Projection::Minimum, vec![2.0, 4.0, f32::MAX, 1.0]),
        (
            Projection::Sum,
            vec![f32::NAN, f32::INFINITY, f32::NAN, 9.0],
        ),
        (Projection::StdDev, vec![0.0, 0.0, 0.0, 2.0]),
        (Projection::Median, vec![4.0, 8.0, f32::NAN, 3.0]),
    ] {
        let result = analysis::project(&stack, method).unwrap();
        let Pixels::Gray32(actual) = result.pixels() else {
            panic!("expected float image")
        };
        for (&a, &b) in actual.iter().zip(&expected) {
            assert!(a == b || a.is_nan() && b.is_nan(), "{a:?} != {b:?}");
        }
    }
}

#[test]
fn split_color_stack_preserves_slices_alpha_and_calibration() {
    let a = Frame::new(2, 1, Pixels::Rgba(vec![1, 2, 3, 4, 5, 6, 7, 8])).unwrap();
    let b = Frame::new(2, 1, Pixels::Rgba(vec![9, 10, 11, 12, 13, 14, 15, 16])).unwrap();
    let scale = reference_scale();
    let stack = Stack::new(vec![a, b], scale.clone()).unwrap();
    let channels = stack.split_channels().unwrap();
    assert_eq!(channels.len(), 4);
    assert!(
        channels
            .iter()
            .all(|c| c.frames().len() == 2 && c.scale == scale)
    );
    assert_eq!(channels[0].frame(0).pixels(), &Pixels::Gray8(vec![1, 5]));
    assert_eq!(channels[2].frame(1).pixels(), &Pixels::Gray8(vec![11, 15]));
    assert_eq!(channels[3].frame(1).pixels(), &Pixels::Gray8(vec![12, 16]));
    assert!(channels[0].split_channels().is_err());
    let merged = Stack::merge_channels([
        Some(&channels[0]),
        Some(&channels[1]),
        Some(&channels[2]),
        Some(&channels[3]),
    ])
    .unwrap();
    assert_eq!(merged.frame(0), stack.frame(0));
    assert_eq!(merged.frame(1), stack.frame(1));
    assert_eq!(merged.scale, scale);
    let only_red = Stack::merge_channels([Some(&channels[0]), None, None, None]).unwrap();
    assert_eq!(
        only_red.frame(0).pixels(),
        &Pixels::Rgb(vec![1, 0, 0, 5, 0, 0])
    );
    assert!(Stack::merge_channels([None, None, None, None]).is_err());
    let wrong_size = Stack::single(Frame::new(1, 1, Pixels::Gray8(vec![1])).unwrap(), scale);
    assert!(Stack::merge_channels([Some(&channels[0]), Some(&wrong_size), None, None]).is_err());
}

#[test]
fn duplicate_stack_range_and_rectangle_without_changing_source() {
    let a = Frame::new(3, 2, Pixels::Gray16(vec![1, 2, 3, 4, 5, 6])).unwrap();
    let b = Frame::new(3, 2, Pixels::Gray16(vec![10, 20, 30, 40, 50, 60])).unwrap();
    let mut source = Stack::new(vec![a, b], reference_scale()).unwrap();
    let rect = Bounds::between([1, 0], [2, 1]);
    let copy = source.duplicate_range(1..2, Some(&rect)).unwrap();
    assert_eq!(copy.frame(0).dimensions(), (2, 2));
    assert_eq!(
        copy.frame(0).pixels(),
        &Pixels::Gray16(vec![20, 30, 50, 60])
    );
    assert_eq!(copy.scale, reference_scale());
    source.replace_page(1, Frame::new(3, 2, Pixels::Gray16(vec![0; 6])).unwrap());
    assert_eq!(
        copy.frame(0).pixels(),
        &Pixels::Gray16(vec![20, 30, 50, 60])
    );
    assert!(source.duplicate_range(1..3, None).is_err());
}

#[test]
fn edit_stack_slice_order_and_keep_shared_snapshot() {
    let f = |n| Frame::new(1, 1, Pixels::Gray8(vec![n])).unwrap();
    let mut stack = Stack::new(vec![f(1), f(2), f(3)], reference_scale()).unwrap();
    let original = stack.clone();
    stack.duplicate_slice_after(1).unwrap();
    assert_eq!(stack.frames().len(), 4);
    assert_eq!(stack.frame(2).pixels(), &Pixels::Gray8(vec![2]));
    stack.remove_slice(0).unwrap();
    stack.reverse_slices().unwrap();
    let actual: Vec<_> = stack
        .frames()
        .iter()
        .map(|frame| frame.value_at(0, 0))
        .collect();
    assert_eq!(actual, vec![3.0, 2.0, 2.0]);
    assert_eq!(original.frame(0).pixels(), &Pixels::Gray8(vec![1]));
    assert!(stack.remove_slice(4).is_err());
    let mut single = Stack::single(f(9), reference_scale());
    assert!(single.remove_slice(0).is_err());
}

fn reference_scale() -> Calibration {
    Calibration {
        pixel_width: 0.25,
        pixel_height: 0.5,
        pixel_depth: 1.0,
        unit: "um".into(),
    }
}

fn java_pixels() -> [Vec<u16>; 2] {
    [
        vec![
            0, 100, 700, 65535, 900, 1000, 40000, 50000, 1000, 2200, 4500, 32768,
        ],
        vec![
            65535, 33000, 0, 12, 500, 3000, 5, 6, 12345, 43210, 65520, 20,
        ],
    ]
}

#[test]
fn roi_stats_and_anisotropic_length_match_java_imagej() {
    let frame = frame16(java_pixels()[0].clone());
    let selection = Selection::Rectangle(Bounds::between([1, 0], [2, 1]));
    let stats = analysis::measure(&frame, Some(&selection)).unwrap();
    assert_eq!(stats.count, 4);
    assert_eq!(stats.mean, 10450.0);
    assert_eq!(stats.min, 100.0);
    assert_eq!(stats.max, 40000.0);
    assert_eq!(stats.sum, 41800.0);
    assert!((stats.std_dev - 19_703.552_979_094_9).abs() < 1e-7);
    assert_eq!(reference_scale().area(stats.count), 0.5);
    assert_eq!(reference_scale().length([0, 0], [3, 2]), 1.25);
}

#[test]
fn calibrating_a_known_line_handles_pixel_aspect_ratio() {
    let initial = reference_scale();
    let square = initial
        .from_known_line([0, 0], [3, 4], 50.0, 1.0, " μm ")
        .unwrap();
    assert_eq!(square.pixel_width, 10.0);
    assert_eq!(square.pixel_height, 10.0);
    assert_eq!(square.unit, "μm");
    assert_eq!(square.pixel_depth, initial.pixel_depth);
    assert_eq!(square.length([0, 0], [3, 4]), 50.0);
    let anisotropic = initial
        .from_known_line([0, 0], [3, 4], 100.0, 2.0, "mm")
        .unwrap();
    assert!((anisotropic.length([0, 0], [3, 4]) - 100.0).abs() < 1e-12);
    assert_eq!(anisotropic.pixel_height, 2.0 * anisotropic.pixel_width);
    assert!(
        initial
            .from_known_line([1, 1], [1, 1], 10.0, 1.0, "μm")
            .is_err()
    );
    assert!(
        initial
            .from_known_line([0, 0], [1, 0], f64::NAN, 1.0, "μm")
            .is_err()
    );
    assert!(
        initial
            .from_known_line([0, 0], [1, 0], 10.0, 0.0, "μm")
            .is_err()
    );
}

#[test]
fn opens_upstream_gifs_like_imagej() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-gif-reference.bin")).unwrap();
    let mut pos = 0;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for path in [
        "upstream/tests/data/blobs.gif",
        "upstream/images/microscope.gif",
    ] {
        let read_u32 = |pos: &mut usize| {
            let v = u32::from_be_bytes(data[*pos..*pos + 4].try_into().unwrap());
            *pos += 4;
            v
        };
        let w = read_u32(&mut pos) as usize;
        let h = read_u32(&mut pos) as usize;
        let pages = read_u32(&mut pos) as usize;
        let depth = read_u32(&mut pos);
        let images = imagej_rust::image_file::open_detailed(&root.join(path)).unwrap();
        let mut decoder = gif::DecodeOptions::new()
            .read_info(std::fs::File::open(root.join(path)).unwrap())
            .unwrap();
        let source = decoder.read_next_frame().unwrap().unwrap();
        let transparent = source.transparent;
        let source_indices = source.buffer.to_vec();
        assert_eq!(images.len(), 1);
        let image = &images[0];
        assert_eq!(image.stack.frames().len(), pages);
        assert_eq!(image.stack.frame(0).dimensions(), (w, h));
        for page in 0..pages {
            let frame = image.stack.frame(page);
            let expected: Vec<_> = (0..w * h).map(|_| read_u32(&mut pos)).collect();
            let indexed = data[pos] != 0;
            pos += 1;
            let palette: Vec<u32> = if indexed {
                (0..256).map(|_| read_u32(&mut pos)).collect()
            } else {
                Vec::new()
            };
            for i in 0..w * h {
                // AWT flattens the single-image transparent palette to white.
                // The Rust importer retains transparency for these source pixels.
                if transparent == Some(source_indices[i]) {
                    assert!(matches!(frame.pixels(), Pixels::Rgba(p) if p[i * 4 + 3] == 0));
                    continue;
                }
                let expected = if indexed && !matches!(frame.pixels(), Pixels::Gray8(_)) {
                    palette[expected[i] as usize]
                } else {
                    expected[i]
                };
                let actual = match frame.pixels() {
                    Pixels::Gray8(p) => p[i] as u32,
                    Pixels::Rgb(p) => {
                        let q = &p[i * 3..i * 3 + 3];
                        0xff000000u32 | (q[0] as u32) << 16 | (q[1] as u32) << 8 | q[2] as u32
                    }
                    Pixels::Rgba(p) => {
                        let q = &p[i * 4..i * 4 + 4];
                        (q[3] as u32) << 24 | (q[0] as u32) << 16 | (q[1] as u32) << 8 | q[2] as u32
                    }
                    _ => panic!("unexpected GIF type"),
                };
                assert!(
                    actual == expected || actual >> 24 == 0 && expected >> 24 == 0,
                    "{path}, depth={depth}, page={page}, pixel={i}: {actual:x} != {expected:x}"
                );
            }
            if indexed && matches!(frame.pixels(), Pixels::Gray8(_)) {
                for (i, &rgb) in palette.iter().enumerate() {
                    let actual = image.lut.color(i as u8);
                    assert_eq!(
                        actual,
                        [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8],
                        "{path} LUT {i}"
                    );
                }
            }
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn gif_animation_composites_transparency_and_disposal() {
    use std::borrow::Cow;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("animation.gif");
    let palette = [0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255];
    let mut file = std::fs::File::create(&path).unwrap();
    {
        let mut encoder = gif::Encoder::new(&mut file, 3, 1, &palette).unwrap();
        let mut write = |left, width, indices: Vec<u8>, transparent, dispose| {
            let frame = gif::Frame {
                left,
                width,
                height: 1,
                buffer: Cow::Owned(indices),
                transparent,
                dispose,
                ..gif::Frame::default()
            };
            encoder.write_frame(&frame).unwrap();
        };
        write(0, 3, vec![1, 1, 1], None, gif::DisposalMethod::Keep);
        write(0, 2, vec![2, 0], Some(0), gif::DisposalMethod::Background);
        write(1, 1, vec![3], None, gif::DisposalMethod::Previous);
        write(2, 1, vec![2], None, gif::DisposalMethod::Keep);
    }
    drop(file);
    let images = imagej_rust::image_file::open_detailed(&path).unwrap();
    let frames = images[0].stack.frames();
    assert_eq!(frames.len(), 4);
    let red = [255, 0, 0, 255];
    let green = [0, 255, 0, 255];
    let blue = [0, 0, 255, 255];
    let clear = [0, 0, 0, 0];
    for (frame, expected) in frames.iter().zip([
        [red, red, red],
        [green, red, red],
        [clear, blue, red],
        [clear, clear, green],
    ]) {
        assert_eq!(frame.pixels(), &Pixels::Rgba(expected.concat()));
    }
}

#[test]
fn gif_opaque_partial_frames_restore_background_color() {
    use std::borrow::Cow;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("partial.gif");
    let mut file = std::fs::File::create(&path).unwrap();
    {
        let mut encoder = gif::Encoder::new(&mut file, 3, 1, &[10, 20, 30, 255, 0, 0]).unwrap();
        for (left, dispose) in [
            (1, gif::DisposalMethod::Background),
            (2, gif::DisposalMethod::Keep),
        ] {
            encoder
                .write_frame(&gif::Frame {
                    left,
                    width: 1,
                    height: 1,
                    buffer: Cow::Owned(vec![1]),
                    dispose,
                    ..gif::Frame::default()
                })
                .unwrap();
        }
    }
    drop(file);
    let image = imagej_rust::image_file::open_detailed(&path).unwrap();
    let frames = image[0].stack.frames();
    assert_eq!(
        frames[0].pixels(),
        &Pixels::Rgb(vec![10, 20, 30, 255, 0, 0, 10, 20, 30])
    );
    assert_eq!(
        frames[1].pixels(),
        &Pixels::Rgb(vec![10, 20, 30, 10, 20, 30, 255, 0, 0])
    );
}

#[test]
fn z_profiles_match_imagej() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-z-profile.bin")).unwrap();
    let mut pos = 0;
    let (w, h) = (5, 4);
    for depth in 0..3 {
        for region in 0..5 {
            for calibrated in [false, true] {
                for limit in [false, true] {
                    for interpolate in [false, true] {
                        let mut frames = Vec::new();
                        for page in 0..4 {
                            let pixels = match depth {
                                0 => Pixels::Gray8(
                                    (0..w * h)
                                        .map(|i| ((i * 17 + page * 33) % 256) as u8)
                                        .collect(),
                                ),
                                1 => Pixels::Gray32(
                                    (0..w * h)
                                        .map(|i| {
                                            if i % 7 == 3 {
                                                f32::NAN
                                            } else {
                                                i as f32 * 3.25 + page as f32 * 2.0
                                            }
                                        })
                                        .collect(),
                                ),
                                _ => Pixels::Rgb(
                                    (0..w * h)
                                        .flat_map(|i| {
                                            [
                                                ((i * 37 + page) % 256) as u8,
                                                ((i * 11 + 2) % 256) as u8,
                                                ((i * 19 + 3) % 256) as u8,
                                            ]
                                        })
                                        .collect(),
                                ),
                            };
                            frames.push(Frame::new(w, h, pixels).unwrap());
                        }
                        let scale = if calibrated {
                            Calibration {
                                pixel_width: 0.5,
                                pixel_height: 0.25,
                                pixel_depth: 1.25,
                                unit: "um".into(),
                            }
                        } else {
                            Calibration::default()
                        };
                        let stack = Stack::new(frames, scale).unwrap();
                        let roi = match region {
                            1 => Some(Selection::Rectangle(Bounds { x: 1..4, y: 1..3 })),
                            2 => Some(Selection::Ellipse(Bounds { x: 1..4, y: 0..4 })),
                            3 => Some(
                                Selection::polygon(vec![[0, 0], [4, 1], [3, 4], [1, 3]]).unwrap(),
                            ),
                            4 => Some(Selection::Line {
                                from: [0, 1],
                                to: [4, 3],
                            }),
                            _ => None,
                        };
                        let threshold = (limit && depth < 2).then_some(Threshold {
                            low: 20.0,
                            high: 120.0,
                        });
                        let (_, result) =
                            analysis::z_profile(&stack, roi.as_ref(), threshold, interpolate)
                                .unwrap();
                        let n = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
                        pos += 4;
                        assert_eq!(result.len(), n);
                        for (page, (x, y)) in result.iter().enumerate() {
                            let expected_x =
                                f32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as f64;
                            let expected_y =
                                f32::from_be_bytes(data[pos + 4..pos + 8].try_into().unwrap())
                                    as f64;
                            pos += 8;
                            assert_eq!(*x, expected_x);
                            assert!(
                                y.is_nan() && expected_y.is_nan() || (y - expected_y).abs() < 1e-5,
                                "depth={depth} region={region} calibrated={calibrated} limit={limit} interp={interpolate} page={page}: {y} != {expected_y}"
                            );
                        }
                    }
                }
            }
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn interpolated_line_profiles_match_imagej_intensities() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data =
        std::fs::read(std::path::Path::new(&dir).join("java-line-interpolation.bin")).unwrap();
    let mut pos = 0;
    for (w, h) in [(8, 7), (1, 7), (8, 1), (1, 1)] {
        for depth in 0..4 {
            for line in 0..4 {
                let pixels = match depth {
                    0 => Pixels::Gray8((0..w * h).map(|i| ((i * 37 + 11) % 256) as u8).collect()),
                    1 => Pixels::Gray16(
                        (0..w * h)
                            .map(|i| ((i * 1301 + 511) % 65536) as u16)
                            .collect(),
                    ),
                    2 => Pixels::Gray32(
                        (0..w * h)
                            .map(|i| {
                                if i % 7 == 3 {
                                    f32::NAN
                                } else {
                                    i as f32 * 0.125 - 2.5
                                }
                            })
                            .collect(),
                    ),
                    _ => Pixels::Rgb(
                        (0..w * h)
                            .flat_map(|i| {
                                [
                                    ((i * 37 + 1) % 256) as u8,
                                    ((i * 11 + 2) % 256) as u8,
                                    ((i * 19 + 3) % 256) as u8,
                                ]
                            })
                            .collect(),
                    ),
                };
                let frame = Frame::new(w, h, pixels).unwrap();
                let (from, to) = match line {
                    1 => ([w - 1, 0], [0, h - 1]),
                    2 => ([0, h - 1], [w - 1, 0]),
                    3 => ([w / 2, h / 2], [w / 2, h / 2]),
                    _ => ([0, 0], [w - 1, h - 1]),
                };
                let result =
                    analysis::line_profile_interpolated(&frame, &reference_scale(), from, to)
                        .unwrap();
                let n = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
                pos += 4;
                assert_eq!(result.len(), n);
                for (i, (_, value)) in result.iter().enumerate() {
                    let expected = f64::from_be_bytes(data[pos..pos + 8].try_into().unwrap());
                    pos += 8;
                    assert!(
                        value.is_nan() && expected.is_nan() || (value - expected).abs() < 1e-7,
                        "{w}x{h}, depth={depth},line={line},i={i}: {value} != {expected}"
                    );
                }
            }
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn rectangle_profiles_match_imagej() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data =
        std::fs::read(std::path::Path::new(&dir).join("java-rectangle-profile.bin")).unwrap();
    let mut pos = 0;
    let (w, h) = (8, 7);
    let scale = reference_scale();
    for depth in 0..4 {
        for region in 0..3 {
            for direction in [
                analysis::ProfileDirection::Horizontal,
                analysis::ProfileDirection::Vertical,
            ] {
                let pixels = match depth {
                    0 => Pixels::Gray8((0..w * h).map(|i| ((i * 37 + 11) % 256) as u8).collect()),
                    1 => Pixels::Gray16(
                        (0..w * h)
                            .map(|i| ((i * 1301 + 511) % 65536) as u16)
                            .collect(),
                    ),
                    2 => Pixels::Gray32(
                        (0..w * h)
                            .map(|i| {
                                if i % w == 5 {
                                    f32::NAN
                                } else {
                                    i as f32 * 0.125 - 2.5
                                }
                            })
                            .collect(),
                    ),
                    _ => Pixels::Rgb(
                        (0..w * h)
                            .flat_map(|i| {
                                [
                                    ((i * 37 + 1) % 256) as u8,
                                    ((i * 11 + 2) % 256) as u8,
                                    ((i * 19 + 3) % 256) as u8,
                                ]
                            })
                            .collect(),
                    ),
                };
                let frame = Frame::new(w, h, pixels).unwrap();
                let bounds = match region {
                    0 => Bounds { x: 1..7, y: 1..6 },
                    1 => Bounds { x: 5..6, y: 1..6 },
                    _ => Bounds { x: 1..7, y: 2..3 },
                };
                let result =
                    analysis::rectangle_profile(&frame, &scale, &bounds, direction).unwrap();
                let n = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
                pos += 4;
                assert_eq!(result.len(), n);
                for (i, (distance, value)) in result.iter().enumerate() {
                    let expected = f64::from_be_bytes(data[pos..pos + 8].try_into().unwrap());
                    pos += 8;
                    assert!(
                        value.is_nan() && expected.is_nan() || (value - expected).abs() < 1e-7,
                        "depth={depth} region={region} direction={direction:?} i={i}: {value} != {expected}"
                    );
                    let spacing = if direction == analysis::ProfileDirection::Horizontal {
                        scale.pixel_width
                    } else {
                        scale.pixel_height
                    };
                    assert_eq!(*distance, i as f64 * spacing);
                }
            }
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn line_profile_samples_endpoints_and_calibrated_distance() {
    let frame = Frame::new(4, 3, Pixels::Gray8((0..12).collect())).unwrap();
    let profile = analysis::line_profile(&frame, &reference_scale(), [0, 0], [3, 2]).unwrap();
    assert_eq!(
        profile,
        vec![
            (0.0, 0.0),
            (1.25 / 4.0, 5.0),
            (1.25 / 2.0, 6.0),
            (1.25 * 0.75, 10.0),
            (1.25, 11.0)
        ]
    );
    assert_eq!(
        analysis::line_profile(&frame, &reference_scale(), [1, 1], [1, 1]).unwrap(),
        vec![(0.0, 5.0)]
    );
    assert!(analysis::line_profile(&frame, &reference_scale(), [0, 0], [4, 0]).is_err());
    let rgb = Frame::new(2, 1, Pixels::Rgb(vec![0, 0, 0, 1, 0, 0])).unwrap();
    let profile = analysis::line_profile(&rgb, &reference_scale(), [0, 0], [1, 0]).unwrap();
    assert_eq!(profile[1].1, f64::from(1.0_f32 / 3.0));
}

#[test]
fn otsu_boundary_and_mask_match_java_imagej() {
    let frame = Frame::new(4, 2, Pixels::Gray8(vec![0, 4, 4, 49, 99, 100, 101, 250])).unwrap();
    let stats = analysis::measure(&frame, None).unwrap();
    let hist = analysis::histogram(&frame, None, stats);
    let boundary = hist.otsu_boundary().unwrap();
    assert_eq!(boundary, 102.0);
    let dark = hist
        .threshold_for_split(boundary, [0.0, 255.0], true)
        .unwrap();
    assert_eq!((dark.low, dark.high), (0.0, 101.0));
    assert!(dark.includes(101.0));
    assert!(!dark.includes(102.0));
    let bright = hist
        .threshold_for_split(boundary, [0.0, 255.0], false)
        .unwrap();
    assert!(bright.includes(102.0));
    assert!(!bright.includes(101.0));
    let mask = analysis::mask(
        &frame,
        Threshold {
            low: boundary,
            high: 255.0,
        },
    );
    assert_eq!(
        mask.pixels(),
        &Pixels::Gray8(vec![0, 0, 0, 0, 0, 0, 0, 255])
    );
}

#[test]
fn mean_threshold_uses_histogram_mean_and_bilevel_rule() {
    let frame = Frame::new(4, 2, Pixels::Gray8(vec![0, 4, 4, 49, 99, 100, 101, 250])).unwrap();
    let stats = analysis::measure(&frame, None).unwrap();
    assert_eq!(
        analysis::histogram(&frame, None, stats).mean_boundary(),
        Some(76.0)
    );
    let binary = Frame::new(3, 1, Pixels::Gray8(vec![10, 10, 200])).unwrap();
    let stats = analysis::measure(&binary, None).unwrap();
    assert_eq!(
        analysis::histogram(&binary, None, stats).mean_boundary(),
        Some(200.0)
    );
}

#[test]
fn floating_point_statistics_ignore_nonfinite_values() {
    let frame = Frame::new(
        2,
        2,
        Pixels::Gray32(vec![-2.0, f32::NAN, f32::INFINITY, 8.0]),
    )
    .unwrap();
    let stats = analysis::measure(&frame, None).unwrap();
    assert_eq!(
        (stats.count, stats.min, stats.max, stats.mean),
        (2, -2.0, 8.0, 3.0)
    );
    let hist = analysis::histogram(&frame, None, stats);
    assert_eq!(hist.bins.iter().sum::<u64>(), 2);
    assert_eq!(
        analysis::mask(
            &frame,
            Threshold {
                low: 0.0,
                high: 8.0
            }
        )
        .pixels(),
        &Pixels::Gray8(vec![0, 0, 0, 255])
    );
}

#[test]
fn threshold_measurement_intersects_roi_and_includes_endpoints() {
    let frame = Frame::new(3, 2, Pixels::Gray16(vec![0, 10, 20, 30, 40, 50])).unwrap();
    let roi = Selection::Rectangle(Bounds::between([1, 0], [2, 1]));
    let threshold = Threshold {
        low: 20.0,
        high: 40.0,
    };
    let stats = analysis::measure_with_threshold(&frame, Some(&roi), Some(threshold)).unwrap();
    assert_eq!(stats.centroid, [2.0, 1.0]);
    assert!((stats.center_of_mass[0] - 11.0 / 6.0).abs() < 1e-12);
    assert!((stats.center_of_mass[1] - 7.0 / 6.0).abs() < 1e-12);
    assert_eq!(stats.skewness, 0.0);
    assert_eq!(stats.kurtosis, -2.0);
    assert_eq!(
        (stats.count, stats.sum, stats.mean, stats.min, stats.max),
        (2, 60.0, 30.0, 20.0, 40.0)
    );
    assert!(
        analysis::measure_with_threshold(
            &frame,
            Some(&roi),
            Some(Threshold {
                low: 60.0,
                high: 80.0
            })
        )
        .is_none()
    );
}

#[test]
fn area_fraction_uses_full_roi_even_when_statistics_are_limited() {
    let frame = Frame::new(3, 2, Pixels::Gray16(vec![0, 10, 20, 30, 40, 50])).unwrap();
    let roi = Selection::Rectangle(Bounds::between([1, 0], [2, 1]));
    let threshold = Threshold {
        low: 20.0,
        high: 40.0,
    };
    let all =
        analysis::measure_with_active_threshold(&frame, Some(&roi), None, Some(threshold)).unwrap();
    let limited = analysis::measure_with_active_threshold(
        &frame,
        Some(&roi),
        Some(threshold),
        Some(threshold),
    )
    .unwrap();
    assert_eq!((all.count, all.area_fraction), (4, Some(50.0)));
    assert_eq!((limited.count, limited.area_fraction), (2, Some(50.0)));
    assert_eq!(limited.fraction_threshold, Some(threshold));
    assert_eq!(
        analysis::measure_with_active_threshold(&frame, Some(&roi), None, None)
            .unwrap()
            .area_fraction,
        Some(100.0)
    );
    let float = Frame::new(
        4,
        1,
        Pixels::Gray32(vec![f32::NAN, 0.0, 1.0, f32::INFINITY]),
    )
    .unwrap();
    assert_eq!(
        analysis::measure_with_active_threshold(&float, None, None, None)
            .unwrap()
            .area_fraction,
        Some(75.0)
    );
}

#[test]
fn zero_image_mass_follows_imagej_bit_depth_rules() {
    for pixels in [Pixels::Gray8(vec![0, 0]), Pixels::Gray32(vec![0.0, 0.0])] {
        let stats = analysis::measure(&Frame::new(2, 1, pixels).unwrap(), None).unwrap();
        assert_eq!(stats.center_of_mass, [1.0, 0.5]);
    }
    let short = Frame::new(2, 1, Pixels::Gray16(vec![0, 0])).unwrap();
    let stats = analysis::measure(&short, None).unwrap();
    assert!(stats.center_of_mass.iter().all(|value| value.is_nan()));
    let rgb = Frame::new(2, 1, Pixels::Rgb(vec![0; 6])).unwrap();
    assert!(
        analysis::measure(&rgb, None)
            .unwrap()
            .center_of_mass
            .iter()
            .all(|value| value.is_nan())
    );
}

#[test]
fn rgb_moments_use_unrounded_grayscale_like_imagej() {
    let rgb = Frame::new(2, 1, Pixels::Rgb(vec![1, 0, 0, 2, 0, 0])).unwrap();
    let stats = analysis::measure_with_threshold(&rgb, None, None).unwrap();
    assert_eq!(stats.mean, 0.5);
    assert!((stats.center_of_mass[0] - 7.0 / 6.0).abs() < 1e-9);
    assert!((stats.skewness - -0.000002146).abs() < 1e-9);
    assert!((stats.kurtosis - -1.999991417).abs() < 1e-9);
}

#[test]
fn measurement_median_matches_imagej_for_integer_and_float_images() {
    for (pixels, expected) in [
        (Pixels::Gray8(vec![1, 2, 3, 4]), 3.0),
        (Pixels::Gray16(vec![1, 2, 3, 4]), 3.0),
        (Pixels::Gray32(vec![1.0, 2.0, 3.0, 4.0]), 2.5),
    ] {
        let frame = Frame::new(4, 1, pixels).unwrap();
        let stats = analysis::measure_with_threshold(&frame, None, None).unwrap();
        assert_eq!(stats.median, Some(expected));
        let mode = if matches!(frame.pixels(), Pixels::Gray32(_)) {
            1.0 + 3.0 / 512.0
        } else {
            1.0
        };
        assert_eq!(stats.mode, Some(mode));
        let limit = Threshold {
            low: 2.0,
            high: 4.0,
        };
        let stats = analysis::measure_with_threshold(&frame, None, Some(limit)).unwrap();
        assert_eq!(stats.median, Some(3.0));
    }
}

#[test]
fn consistent_threshold_and_region_across_stack_planes() {
    let frames = vec![
        Frame::new(2, 2, Pixels::Gray8(vec![1, 10, 15, 100])).unwrap(),
        Frame::new(2, 2, Pixels::Gray8(vec![2, 11, 25, 101])).unwrap(),
        Frame::new(2, 2, Pixels::Gray8(vec![3, 1, 2, 102])).unwrap(),
    ];
    let stack = Stack::new(frames, reference_scale()).unwrap();
    let roi = Selection::Rectangle(Bounds::between([0, 0], [1, 1]));
    let threshold = Threshold {
        low: 10.0,
        high: 25.0,
    };
    let stats: Vec<_> = stack
        .frames()
        .iter()
        .map(|frame| analysis::measure_with_threshold(frame, Some(&roi), Some(threshold)))
        .collect();
    assert_eq!(stats[0].unwrap().sum, 25.0);
    assert_eq!(stats[1].unwrap().sum, 36.0);
    assert!(stats[2].is_none());
}

#[test]
fn crop_rotate_and_roi_filter_preserve_unsigned_precision() {
    let frame = frame16(java_pixels()[0].clone());
    let cropped = frame.crop(Bounds::between([1, 0], [2, 1]));
    let rotated = cropped.rotate_cw();
    assert_eq!(
        rotated.pixels(),
        &Pixels::Gray16(vec![1000, 100, 40000, 700])
    );
    let roi = Selection::Rectangle(Bounds::between([0, 0], [0, 0]));
    let inverted = analysis::filter(&frame, Filter::Invert, Some(&roi));
    let mut expected = java_pixels()[0].clone();
    expected[0] = 65535;
    assert_eq!(inverted.pixels(), &Pixels::Gray16(expected));
    let narrow = Frame::new(3, 1, Pixels::Gray16(vec![900, 1000, 1200])).unwrap();
    assert_eq!(
        analysis::filter(&narrow, Filter::Invert, None).pixels(),
        &Pixels::Gray16(vec![1200, 1100, 900])
    );
}

#[test]
fn particles_join_diagonal_pixels_and_can_exclude_region_edges() {
    let mut pixels = vec![0; 25];
    for i in [0, 6, 13, 18] {
        pixels[i] = 200;
    }
    let frame = Frame::new(5, 5, Pixels::Gray8(pixels)).unwrap();
    let threshold = Threshold {
        low: 200.0,
        high: 255.0,
    };
    let found = analysis::particles(&frame, None, threshold, 2, false);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].count, 2);
    assert_eq!(found[0].centroid, [1.0, 1.0]);
    let interior = analysis::particles(&frame, None, threshold, 2, true);
    assert_eq!(interior.len(), 1);
    assert_eq!(interior[0].centroid, [3.5, 3.0]);
}

#[test]
fn particle_area_ranges_match_imagej_in_pixel_and_calibrated_units() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-particle-area.bin")).unwrap();
    let (w, h) = (12, 8);
    let mut pixels = vec![0; w * h];
    pixels[1 + w] = 255;
    for x in 4..=5 {
        pixels[x + w] = 255;
    }
    for y in 1..=2 {
        for x in 8..=9 {
            pixels[x + y * w] = 255;
        }
    }
    for y in 5..=6 {
        for x in 4..=6 {
            pixels[x + y * w] = 255;
        }
    }
    let frame = Frame::new(w, h, Pixels::Gray8(pixels)).unwrap();
    let threshold = Threshold {
        low: 255.0,
        high: 255.0,
    };
    let mut pos = 0;
    for (min, max) in [
        (0.0, None),
        (2.0, Some(4.0)),
        (4.0, Some(6.0)),
        (2.5, Some(5.5)),
        (6.0, Some(6.0)),
        (0.5, Some(1.5)),
    ] {
        let n = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
        pos += 4;
        let expected: Vec<f64> = (0..n)
            .map(|_| {
                let v = f64::from_be_bytes(data[pos..pos + 8].try_into().unwrap());
                pos += 8;
                v
            })
            .collect();
        for area_per_pixel in [1.0, 0.125] {
            let found = analysis::particles_in_area_range(
                &frame,
                None,
                threshold,
                min * area_per_pixel,
                max.map(|v| v * area_per_pixel),
                area_per_pixel,
                false,
            )
            .unwrap();
            let area: Vec<f64> = found.iter().map(|p| p.count as f64 * 0.125).collect();
            assert_eq!(area, expected, "{min}..{max:?}, scale {area_per_pixel}");
        }
    }
    assert_eq!(pos, data.len());
    assert!(
        analysis::particles_in_area_range(&frame, None, threshold, 4.0, Some(3.0), 1.0, false)
            .is_err()
    );
}

#[test]
fn oval_feret_and_solidity_match_imagej() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-oval-feret.bin")).unwrap();
    let mut pos = 0;
    let frame = Frame::new(45, 45, Pixels::Gray8(vec![0; 45 * 45])).unwrap();
    for sample in 0..120 {
        let mut coords = [0usize; 4];
        for value in &mut coords {
            *value = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
            pos += 4;
        }
        let [x, y, w, h] = coords;
        let roi = Selection::Ellipse(Bounds {
            x: x..x + w,
            y: y..y + h,
        });
        let stats = analysis::measure_with_threshold(&frame, Some(&roi), None).unwrap();
        for cal in 0..3 {
            let (pw, ph) = match cal {
                1 => (0.3, 0.3),
                2 => (0.3, 0.8),
                _ => (1.0, 1.0),
            };
            let scale = Calibration {
                pixel_width: pw,
                pixel_height: ph,
                pixel_depth: 1.0,
                unit: "um".into(),
            };
            let shape = analysis::region_geometry(&frame, Some(&roi), &scale, None, stats.count)
                .unwrap()
                .shape;
            for (col, value) in [
                shape.feret,
                shape.feret_x,
                shape.feret_y,
                shape.feret_angle,
                shape.min_feret,
                shape.solidity,
            ]
            .into_iter()
            .enumerate()
            {
                let expected = f64::from_be_bytes(data[pos..pos + 8].try_into().unwrap());
                pos += 8;
                assert!(
                    value == expected || (value - expected).abs() < 1e-6,
                    "sample={sample} rect={coords:?} cal={cal} col={col}: {value} != {expected}"
                );
            }
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn oval_float_outline_matches_imagej() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-oval-outline.bin")).unwrap();
    let mut pos = 0;
    for w in 1..=30 {
        for h in 1..=30 {
            for x in [0, 3, 150] {
                let n = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
                pos += 4;
                let points = imagej_rust::particle_shape::oval_float_outline(x, 2, w, h);
                assert_eq!(points.len(), n, "{w}x{h}, x={x}");
                for (i, p) in points.iter().enumerate() {
                    let ex = f32::from_be_bytes(data[pos..pos + 4].try_into().unwrap());
                    let ey = f32::from_be_bytes(data[pos + 4..pos + 8].try_into().unwrap());
                    pos += 8;
                    assert!(
                        (p[0] - ex).abs() < 0.00002 && (p[1] - ey).abs() < 0.00002,
                        "{w}x{h}, x={x} point {i} {:?} != [{ex},{ey}]",
                        p
                    );
                }
            }
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn particle_ellipse_fit_matches_imagej() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-particle-ellipse.bin")).unwrap();
    let mut pos = 0;
    for sample in 0..60 {
        let w = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
        let h = u32::from_be_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
        pos += 8;
        let frame = Frame::new(w, h, Pixels::Gray8(data[pos..pos + w * h].to_vec())).unwrap();
        pos += w * h;
        for holes in [false, true] {
            for cal in 0..3 {
                let n = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
                pos += 4;
                let found = analysis::particles_in_area_range_with_options(
                    &frame,
                    None,
                    Threshold {
                        low: 255.0,
                        high: 255.0,
                    },
                    0.0,
                    None,
                    1.0,
                    false,
                    false,
                    holes,
                )
                .unwrap();
                assert_eq!(found.len(), n, "sample={sample} holes={holes} cal={cal}");
                let (pw, ph): (f64, f64) = match cal {
                    1 => (0.5, 0.5),
                    2 => (0.5, 0.25),
                    _ => (1.0, 1.0),
                };
                let psize = if ((pw - ph).abs() / pw) < 0.01 {
                    pw
                } else {
                    0.0
                };
                for (i, p) in found.iter().enumerate() {
                    let major = p.ellipse.major * psize;
                    let minor = p.ellipse.minor * psize;
                    let actual = [
                        major,
                        minor,
                        p.ellipse.angle,
                        major / minor,
                        4.0 * (p.count as f64 * pw * ph) / (std::f64::consts::PI * major * major),
                        p.ellipse.center[0] * pw,
                        p.ellipse.center[1] * ph,
                    ];
                    for (col, value) in actual.into_iter().enumerate() {
                        let expected = f64::from_be_bytes(data[pos..pos + 8].try_into().unwrap());
                        pos += 8;
                        assert!(
                            value == expected
                                || value.is_nan() && expected.is_nan()
                                || (value - expected).abs() < 1e-6,
                            "sample={sample} holes={holes} cal={cal} particle={i} column={col}: {value} != {expected}"
                        );
                    }
                }
            }
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn particle_feret_and_solidity_match_imagej() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-particle-feret.bin")).unwrap();
    let mut pos = 0;
    for sample in 0..75 {
        let w = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
        let h = u32::from_be_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
        pos += 8;
        let frame = Frame::new(w, h, Pixels::Gray8(data[pos..pos + w * h].to_vec())).unwrap();
        pos += w * h;
        let found = analysis::particles(
            &frame,
            None,
            Threshold {
                low: 255.0,
                high: 255.0,
            },
            1,
            false,
        );
        for calibrated in [false, true] {
            let n = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
            pos += 4;
            assert_eq!(found.len(), n, "sample={sample}, calibrated={calibrated}");
            let (pw, ph) = if calibrated { (0.7, 0.4) } else { (1.0, 1.0) };
            for (i, p) in found.iter().enumerate() {
                let shape =
                    imagej_rust::particle_shape::shape_measurements(&p.outline, p.count, pw, ph);
                for (column, actual) in [
                    shape.feret,
                    shape.feret_x,
                    shape.feret_y,
                    shape.feret_angle,
                    shape.min_feret,
                    shape.solidity,
                    p.outline.iter().map(|point| point[0]).min().unwrap() as f64 * pw,
                    p.outline.iter().map(|point| point[1]).min().unwrap() as f64 * ph,
                    (p.outline.iter().map(|point| point[0]).max().unwrap()
                        - p.outline.iter().map(|point| point[0]).min().unwrap())
                        as f64
                        * pw,
                    (p.outline.iter().map(|point| point[1]).max().unwrap()
                        - p.outline.iter().map(|point| point[1]).min().unwrap())
                        as f64
                        * ph,
                ]
                .into_iter()
                .enumerate()
                {
                    let expected = f64::from_be_bytes(data[pos..pos + 8].try_into().unwrap());
                    pos += 8;
                    assert!(
                        (actual - expected).abs() < 1e-7,
                        "sample={sample}, calibrated={calibrated}, particle={i}, column={column}: {actual} != {expected}"
                    );
                }
            }
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn four_connected_particles_match_imagej() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-particle-four.bin")).unwrap();
    let mut pos = 0;
    for sample in 0..65 {
        let w = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
        let h = u32::from_be_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
        pos += 8;
        let frame = Frame::new(w, h, Pixels::Gray8(data[pos..pos + w * h].to_vec())).unwrap();
        pos += w * h;
        let n = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
        pos += 4;
        let found = analysis::particles_in_area_range_with_connectivity(
            &frame,
            None,
            Threshold {
                low: 255.0,
                high: 255.0,
            },
            0.0,
            None,
            1.0,
            false,
            true,
            false,
            true,
        )
        .unwrap();
        assert_eq!(found.len(), n, "sample={sample}");
        for (i, p) in found.iter().enumerate() {
            let area = f64::from_be_bytes(data[pos..pos + 8].try_into().unwrap());
            pos += 8;
            assert_eq!(p.count as f64, area, "sample={sample}, particle={i}");
            let npoints = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
            pos += 4;
            let mut points = Vec::new();
            for _ in 0..npoints {
                let x = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
                let y = u32::from_be_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
                pos += 8;
                points.push([x, y]);
            }
            assert_eq!(p.outline, points, "sample={sample} particle={i}");
        }
        let result = analysis::particle_mask(w, h, &found, true);
        for i in 0..w * h {
            let expected = u16::from_be_bytes(data[pos..pos + 2].try_into().unwrap());
            pos += 2;
            assert_eq!(
                result.pixels().value(i),
                expected as f64,
                "sample={sample} pixel={i}"
            );
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn particle_outer_rois_match_imagej() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-particle-rois.bin")).unwrap();
    let mut pos = 0;
    for sample in 0..60 {
        let w = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
        let h = u32::from_be_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
        pos += 8;
        let frame = Frame::new(w, h, Pixels::Gray8(data[pos..pos + w * h].to_vec())).unwrap();
        pos += w * h;
        for holes in [false, true] {
            let n = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
            pos += 4;
            let found = analysis::particles_in_area_range_with_options(
                &frame,
                None,
                Threshold {
                    low: 255.0,
                    high: 255.0,
                },
                0.0,
                None,
                1.0,
                false,
                false,
                holes,
            )
            .unwrap();
            assert_eq!(found.len(), n, "sample={sample} holes={holes}");
            for (i, particle) in found.iter().enumerate() {
                let points = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
                pos += 4;
                let mut outline = Vec::new();
                for _ in 0..points {
                    let x = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
                    let y = u32::from_be_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
                    pos += 8;
                    outline.push([x, y]);
                }
                assert_eq!(
                    particle.outline, outline,
                    "sample={sample} holes={holes} particle={i}"
                );
                let selection = Selection::polygon(outline).unwrap();
                assert!(selection.bounds().is_some());
            }
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn particle_extended_statistics_match_imagej() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data =
        std::fs::read(std::path::Path::new(&dir).join("java-particle-more-stats.bin")).unwrap();
    let mut pos = 0;
    let (w, h) = (22, 12);
    for depth in 0..3 {
        for holes in [false, true] {
            let mut samples = vec![if depth == 2 { 1000.0f32 } else { 5.0 }; w * h];
            for y in 2..=8 {
                for x in 2..=8 {
                    if x == 2 || x == 8 || y == 2 || y == 8 {
                        samples[x + y * w] = if depth == 2 {
                            ((x + 2 * y) % 9) as f32 * 1.5 - 6.0
                        } else {
                            (120 + (x + 2 * y) % 9) as f32
                        };
                    }
                }
            }
            for y in 3..=6 {
                for x in 14..=18 {
                    samples[x + y * w] = if depth == 2 {
                        ((x + 3 * y) % 11) as f32 * 0.75 - 3.75
                    } else {
                        (140 + (x + 3 * y) % 11) as f32
                    };
                }
            }
            let pixels = match depth {
                0 => Pixels::Gray8(samples.iter().map(|v| *v as u8).collect()),
                1 => Pixels::Gray16(samples.iter().map(|v| *v as u16).collect()),
                _ => Pixels::Gray32(samples),
            };
            let frame = Frame::new(w, h, pixels).unwrap();
            let threshold = if depth == 2 {
                Threshold {
                    low: -100.0,
                    high: 100.0,
                }
            } else {
                Threshold {
                    low: 100.0,
                    high: 65535.0,
                }
            };
            let n = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
            pos += 4;
            let found = analysis::particles_in_area_range_with_options(
                &frame, None, threshold, 0.0, None, 1.0, false, false, holes,
            )
            .unwrap();
            assert_eq!(found.len(), n, "depth={depth} holes={holes}");
            for (i, p) in found.iter().enumerate() {
                let actual = [
                    p.count as f64 * 0.7 * 0.4,
                    p.mean,
                    p.center_of_mass[0] * 0.7,
                    p.center_of_mass[1] * 0.4,
                    p.median,
                    p.mode,
                    p.skewness,
                    p.kurtosis,
                ];
                for (col, value) in actual.into_iter().enumerate() {
                    let expected = f64::from_be_bytes(data[pos..pos + 8].try_into().unwrap());
                    pos += 8;
                    assert!(
                        (value - expected).abs() < 1e-6 || value.is_nan() && expected.is_nan(),
                        "depth={depth} holes={holes} particle={i} col={col}: {value} != {expected}"
                    );
                }
            }
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn particle_holes_match_imagej_for_16bit_and_float() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data =
        std::fs::read(std::path::Path::new(&dir).join("java-particle-holes-depth.bin")).unwrap();
    let mut pos = 0;
    for mode in 0..4 {
        let mut pixels = vec![if mode == 1 { 200.0f32 } else { 7.0 }; 81];
        for y in 2..7 {
            for x in 2..7 {
                if x == 2 || x == 6 || y == 2 || y == 6 {
                    pixels[x + y * 9] = if mode == 0 {
                        300.0
                    } else if mode == 1 {
                        0.0
                    } else {
                        200.0
                    };
                }
            }
        }
        if mode == 3 {
            pixels[4 + 4 * 9] = f32::NAN;
        }
        let values = if mode < 2 {
            Pixels::Gray16(pixels.iter().map(|x| *x as u16).collect())
        } else {
            Pixels::Gray32(pixels)
        };
        let frame = Frame::new(9, 9, values).unwrap();
        let threshold = if mode == 1 {
            Threshold {
                low: 0.0,
                high: 100.0,
            }
        } else {
            Threshold {
                low: 100.0,
                high: 65535.0,
            }
        };
        let n = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
        pos += 4;
        let found = analysis::particles_in_area_range_with_options(
            &frame, None, threshold, 0.0, None, 1.0, false, true, true,
        )
        .unwrap();
        assert_eq!(found.len(), n, "mode {mode}");
        for p in &found {
            for (col, actual) in [
                p.count as f64,
                p.mean,
                p.std_dev,
                p.centroid[0],
                p.centroid[1],
                p.perimeter.length(1.0, 1.0),
            ]
            .into_iter()
            .enumerate()
            {
                let expected = f64::from_be_bytes(data[pos..pos + 8].try_into().unwrap());
                pos += 8;
                assert!(
                    (actual - expected).abs() < 1e-7,
                    "mode {mode} col {col}: {actual} != {expected}"
                );
            }
        }
        let mask = analysis::particle_mask(9, 9, &found, true);
        for i in 0..81 {
            let expected = u16::from_be_bytes(data[pos..pos + 2].try_into().unwrap());
            pos += 2;
            assert_eq!(
                mask.pixels().value(i),
                expected as f64,
                "mode {mode}, pixel {i}"
            );
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn particle_holes_match_imagej_with_roi_and_numbered_mask() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-particle-holes.bin")).unwrap();
    let mut pos = 0;
    for sample in 0..60 {
        let w = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
        let h = u32::from_be_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
        pos += 8;
        let frame = Frame::new(w, h, Pixels::Gray8(data[pos..pos + w * h].to_vec())).unwrap();
        pos += w * h;
        for roi_type in 0..3 {
            let bounds = Bounds {
                x: 2..w - 2,
                y: 2..h - 2,
            };
            let roi = match roi_type {
                1 => Some(Selection::Rectangle(bounds)),
                2 => Some(Selection::Ellipse(bounds)),
                _ => None,
            };
            let n = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
            pos += 4;
            let found = analysis::particles_in_area_range_with_options(
                &frame,
                roi.as_ref(),
                Threshold {
                    low: 100.0,
                    high: 255.0,
                },
                0.0,
                None,
                1.0,
                false,
                true,
                true,
            )
            .unwrap();
            assert_eq!(found.len(), n, "sample={sample} roi={roi_type}");
            for (i, p) in found.iter().enumerate() {
                for (column, actual) in [p.count as f64, p.mean, p.perimeter.length(1.0, 1.0)]
                    .into_iter()
                    .enumerate()
                {
                    let expected = f64::from_be_bytes(data[pos..pos + 8].try_into().unwrap());
                    pos += 8;
                    assert!(
                        (actual - expected).abs() < 1e-8,
                        "sample={sample} roi={roi_type} particle={i} column={column}: {actual} != {expected}"
                    );
                }
            }
            let mask = analysis::particle_mask(w, h, &found, true);
            for i in 0..w * h {
                let expected = u16::from_be_bytes(data[pos..pos + 2].try_into().unwrap());
                pos += 2;
                assert_eq!(
                    mask.pixels().value(i),
                    expected as f64,
                    "sample={sample} roi={roi_type} pixel={i}"
                );
            }
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn ellipse_masks_match_imagej_for_small_dimensions() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-oval-masks.bin")).unwrap();
    let mut pos = 0;
    for w in 1..=30 {
        for h in 1..=30 {
            let roi = Selection::Ellipse(Bounds { x: 0..w, y: 0..h });
            for y in 0..h {
                for x in 0..w {
                    assert_eq!(roi.contains(x, y), data[pos] != 0, "{w}x{h} at {x},{y}");
                    pos += 1;
                }
            }
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn particle_masks_match_imagej() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-particle-mask.bin")).unwrap();
    let mut pos = 0;
    for sample in 0..36 {
        let w = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
        let h = u32::from_be_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
        pos += 8;
        let frame = Frame::new(w, h, Pixels::Gray8(data[pos..pos + w * h].to_vec())).unwrap();
        pos += w * h;
        let mut particles = analysis::particles_in_area_range_with_pixels(
            &frame,
            None,
            Threshold {
                low: 255.0,
                high: 255.0,
            },
            3.0,
            Some(120.0),
            1.0,
            false,
            true,
        )
        .unwrap();
        analysis::filter_particle_circularity(&mut particles, 0.2, 1.0).unwrap();
        for numbered in [false, true] {
            let result = analysis::particle_mask(w, h, &particles, numbered);
            for i in 0..w * h {
                let expected = u16::from_be_bytes(data[pos..pos + 2].try_into().unwrap());
                pos += 2;
                assert_eq!(
                    result.pixels().value(i),
                    expected as f64,
                    "sample {sample}, pixel {i}, numbered={numbered}"
                );
            }
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn particle_circularity_filter_matches_imagej() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data =
        std::fs::read(std::path::Path::new(&dir).join("java-particle-circularity.bin")).unwrap();
    let (w, h) = (50, 28);
    let mut pixels = vec![0; w * h];
    pixels[2 + 2 * w] = 255;
    for x in 7..15 {
        pixels[x + 2 * w] = 255;
    }
    for y in 2..7 {
        for x in 19..24 {
            pixels[x + y * w] = 255;
        }
    }
    for y in 2..5 {
        for x in 28..40 {
            pixels[x + y * w] = 255;
        }
    }
    for y in 12..25 {
        for x in 4..19 {
            if ((x as f64 - 11.0).powi(2) / 49.0 + (y as f64 - 18.0).powi(2) / 36.0) <= 1.0 {
                pixels[x + y * w] = 255;
            }
        }
    }
    let frame = Frame::new(w, h, Pixels::Gray8(pixels)).unwrap();
    let all = analysis::particles(
        &frame,
        None,
        Threshold {
            low: 255.0,
            high: 255.0,
        },
        1,
        false,
    );
    let ranges = [
        (0.0, 1.0),
        (0.0, 0.5),
        (0.5, 0.8),
        (0.8, 1.0),
        (1.0, 1.0),
        (1.0, 2.0),
        (0.0, 2.0),
    ];
    let mut pos = 0;
    for calibrated in [false, true] {
        for (min, max) in ranges {
            let n = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
            pos += 4;
            let mut found = all.clone();
            analysis::filter_particle_circularity(&mut found, min, max).unwrap();
            assert_eq!(
                found.len(),
                n,
                "calibrated={calibrated}, range={min}..{max}"
            );
            let (pw, ph) = if calibrated { (0.5, 0.25) } else { (1.0, 1.0) };
            for p in &found {
                let area = f64::from_be_bytes(data[pos..pos + 8].try_into().unwrap());
                let circ = f64::from_be_bytes(data[pos + 8..pos + 16].try_into().unwrap());
                pos += 16;
                let perimeter = p.perimeter.length(pw, ph);
                let actual_area = p.count as f64 * pw * ph;
                let mut actual_circ =
                    (4.0 * std::f64::consts::PI * actual_area / perimeter.powi(2)).min(1.0);
                if max > 1.0 && actual_circ == 1.0 {
                    actual_circ = 4.0 * std::f64::consts::PI * p.count as f64 / perimeter.powi(2);
                }
                assert_eq!(actual_area, area);
                assert!(
                    (actual_circ - circ).abs() < 1e-8,
                    "calibrated={calibrated}, range={min}..{max}, {actual_circ} != {circ}"
                );
            }
        }
    }
    assert_eq!(pos, data.len());
    assert!(analysis::filter_particle_circularity(&mut Vec::new(), 0.8, 0.5).is_err());
}

#[test]
fn particle_traced_perimeter_and_circularity_match_imagej() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-particle-shape.bin")).unwrap();
    let mut pos = 0;
    for sample in 0..80 {
        let w = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
        let h = u32::from_be_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
        pos += 8;
        let count = w * h;
        let frame = Frame::new(w, h, Pixels::Gray8(data[pos..pos + count].to_vec())).unwrap();
        pos += count;
        let particles = analysis::particles(
            &frame,
            None,
            Threshold {
                low: 255.0,
                high: 255.0,
            },
            1,
            false,
        );
        for calibrated in [false, true] {
            let n = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
            pos += 4;
            assert_eq!(
                particles.len(),
                n,
                "sample {sample}, {w}x{h}, calibrated {calibrated}"
            );
            let (pw, ph) = if calibrated { (0.5, 0.25) } else { (1.0, 1.0) };
            for (j, p) in particles.iter().enumerate() {
                let read = |pos: &mut usize| {
                    let v = f64::from_be_bytes(data[*pos..*pos + 8].try_into().unwrap());
                    *pos += 8;
                    v
                };
                let area = read(&mut pos);
                let perimeter = read(&mut pos);
                let circularity = read(&mut pos);
                let actual_area = p.count as f64 * pw * ph;
                let actual_perimeter = p.perimeter.length(pw, ph);
                let actual_circularity = if actual_perimeter == 0.0 {
                    0.0
                } else {
                    (4.0 * std::f64::consts::PI * actual_area
                        / (actual_perimeter * actual_perimeter))
                        .min(1.0)
                };
                assert_eq!(actual_area, area, "sample {sample} particle {j} area");
                assert!(
                    (actual_perimeter - perimeter).abs() < 1e-8,
                    "sample {sample} particle {j} perimeter: {actual_perimeter} != {perimeter}"
                );
                assert!(
                    (actual_circularity - circularity).abs() < 1e-8,
                    "sample {sample} particle {j} circ: {actual_circularity} != {circularity}"
                );
            }
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn particle_statistics_match_imagej_for_connected_region() {
    let frame = Frame::new(3, 1, Pixels::Gray8(vec![100, 150, 200])).unwrap();
    let found = analysis::particles(
        &frame,
        None,
        Threshold {
            low: 100.0,
            high: 200.0,
        },
        1,
        false,
    );
    assert_eq!(found.len(), 1);
    let particle = &found[0];
    assert_eq!(
        (
            particle.count,
            particle.mean,
            particle.std_dev,
            particle.min,
            particle.max,
            particle.sum
        ),
        (3, 150.0, 50.0, 100.0, 200.0, 450.0)
    );
    assert_eq!(particle.centroid, [1.5, 0.5]);
}

#[test]
fn tiff_and_png_save_preserve_samples_and_tiff_preserves_calibration() {
    let temp = tempfile::tempdir().unwrap();
    let cases = [
        frame16(java_pixels()[0].clone()),
        Frame::new(2, 2, Pixels::Gray32(vec![1.5, -0.375, 12345.5, -0.0])).unwrap(),
        Frame::new(2, 1, Pixels::Rgba(vec![255, 0, 1, 255, 2, 125, 230, 128])).unwrap(),
    ];
    for (n, frame) in cases.into_iter().enumerate() {
        let stack = Stack::new(vec![frame.clone(), frame.clone()], reference_scale()).unwrap();
        let path = temp.path().join(format!("{n}.tif"));
        image_file::save_tiff(&path, &stack).unwrap();
        let read = image_file::open(&path).unwrap();
        assert_eq!(read.frames().len(), 2);
        assert_eq!(read.scale, reference_scale());
        assert_eq!(read.frame(0), &frame);
        assert_eq!(read.frame(1), &frame);
        let path = temp.path().join(format!("{n}.png"));
        if matches!(frame.pixels(), Pixels::Gray32(_)) {
            assert!(image_file::export_png(&path, &frame).is_err());
            assert!(!path.exists());
        } else {
            image_file::export_png(&path, &frame).unwrap();
            assert_eq!(image_file::open(&path).unwrap().frame(0), &frame);
        }
    }
}

#[test]
fn read_java_tiff_and_write_for_java_reopen() {
    let Some(directory) = std::env::var_os("IMAGEJ_REFERENCE_DIR").map(PathBuf::from) else {
        eprintln!("Set IMAGEJ_REFERENCE_DIR to enable the external Java TIFF fixture.");
        return;
    };
    let source = image_file::open(&directory.join("java-stack.tif")).unwrap();
    assert_eq!(source.frames().len(), 2);
    assert_eq!(source.scale, reference_scale());
    for (i, expected) in java_pixels().into_iter().enumerate() {
        assert_eq!(source.frame(i), &frame16(expected));
    }
    image_file::save_tiff(&directory.join("rust-stack.tif"), &source).unwrap();
}
