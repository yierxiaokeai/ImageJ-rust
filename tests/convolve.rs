use imagej_rust::{
    convolve::{self, Kernel},
    model::{Bounds, Frame, Pixels, Selection},
};

#[test]
fn imagej_convolution_types_and_kernels() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let bytes = std::fs::read(std::path::Path::new(&dir).join("java-convolve.bin")).unwrap();
    let (w, h) = (9, 7);
    let mut pos = 0;
    for kind in [8, 16, 32, 24] {
        let pixels = match kind {
            8 => Pixels::Gray8(
                (0..w * h)
                    .map(|i| ((i * 37 + (i / w) * 13) % 256) as u8)
                    .collect(),
            ),
            16 => Pixels::Gray16(
                (0..w * h)
                    .map(|i| (((i * 37 + (i / w) * 13) % 256) * 201) as u16)
                    .collect(),
            ),
            32 => Pixels::Gray32(
                (0..w * h)
                    .map(|i| ((i * 37 + (i / w) * 13) % 256) as f32 / 13.0 - 3.0)
                    .collect(),
            ),
            24 => Pixels::Rgb(
                (0..w * h)
                    .flat_map(|i| {
                        (0..3).map(move |c| ((i * 37 + (i / w) * 13 + c * 61) % 256) as u8)
                    })
                    .collect(),
            ),
            _ => unreachable!(),
        };
        let frame = Frame::new(w, h, pixels).unwrap();
        for text in ["1 2 1\n2 4 2\n1 2 1", "-1 0 1", "0.2\n-0.3\n0.7\n1.2\n0.3"] {
            for normalize in [false, true] {
                let result =
                    convolve::apply(&frame, None, &Kernel::parse(text, normalize).unwrap())
                        .unwrap();
                let actual: Vec<f32> = match result.pixels() {
                    Pixels::Gray8(p) | Pixels::Rgb(p) => p.iter().map(|&v| v as f32).collect(),
                    Pixels::Gray16(p) => p.iter().map(|&v| v as f32).collect(),
                    Pixels::Gray32(p) => p.clone(),
                    _ => unreachable!(),
                };
                for (i, v) in actual.into_iter().enumerate() {
                    let expected = f32::from_be_bytes(bytes[pos..pos + 4].try_into().unwrap());
                    pos += 4;
                    assert!(
                        (v - expected).abs()
                            <= if kind == 32 {
                                0.0001 * expected.abs().max(1.0)
                            } else {
                                0.0
                            },
                        "type {kind}, kernel {text:?}, normalize {normalize}, pixel {i}: {v} != {expected}"
                    );
                }
            }
        }
    }
    assert_eq!(pos, bytes.len());
}

#[test]
fn kernel_validation_and_selected_rgba_preserves_alpha() {
    assert!(Kernel::parse("1 1\n1 1", true).is_err());
    assert!(Kernel::parse("1 2 3\n4", true).is_err());
    assert!(Kernel::parse("NaN", true).is_err());
    let pixels: Vec<u8> = (0..25).flat_map(|i| [i * 5, 20, 30, i + 50]).collect();
    let frame = Frame::new(5, 5, Pixels::Rgba(pixels.clone())).unwrap();
    let roi = Selection::Ellipse(Bounds::between([1, 1], [3, 3]));
    let output = convolve::apply(
        &frame,
        Some(&roi),
        &Kernel::parse("1 1 1\n1 1 1\n1 1 1", true).unwrap(),
    )
    .unwrap();
    let Pixels::Rgba(output) = output.pixels() else {
        unreachable!()
    };
    for i in 0..25 {
        assert_eq!(output[i * 4 + 3], pixels[i * 4 + 3]);
        if !roi.contains(i % 5, i / 5) {
            assert_eq!(&output[i * 4..i * 4 + 4], &pixels[i * 4..i * 4 + 4]);
        }
    }
}
