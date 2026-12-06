use imagej_rust::{
    edges,
    model::{Bounds, Frame, Pixels, Selection},
};

#[test]
fn sobel_matches_imagej_across_types_and_boundaries() {
    compare_imagej(false);
}

#[test]
fn sharpen_matches_imagej_across_types_and_boundaries() {
    compare_imagej(true);
}

fn compare_imagej(sharpen: bool) {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join(if sharpen {
        "java-sharpen.bin"
    } else {
        "java-edges.bin"
    }))
    .unwrap();
    let mut pos = 0;
    for kind in [8, 16, 32, 24] {
        for (w, h) in [(1, 1), (1, 5), (2, 1), (2, 2), (9, 7)] {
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
            let result = if sharpen {
                edges::sharpen(&frame, None)
            } else {
                edges::find(&frame, None)
            }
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
                assert!(
                    (v - expected).abs()
                        <= if kind == 32 {
                            0.0001 * expected.abs().max(1.0)
                        } else {
                            0.0
                        },
                    "type {kind} {w}x{h}, pixel {i}: {v} != {expected}"
                );
            }
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn sobel_preserves_roi_exterior_and_alpha() {
    let pixels: Vec<u8> = (0..25).flat_map(|i| [i * 5, 20, 30, i + 50]).collect();
    let frame = Frame::new(5, 5, Pixels::Rgba(pixels.clone())).unwrap();
    let roi = Selection::Ellipse(Bounds::between([1, 1], [3, 3]));
    let output = edges::find(&frame, Some(&roi)).unwrap();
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
