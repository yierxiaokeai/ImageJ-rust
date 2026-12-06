use imagej_rust::{
    fourier::Spectrum,
    model::{Bounds, Frame, Pixels, Selection},
};

fn sample(kind: i32, w: usize, h: usize) -> Frame {
    let v: Vec<u8> = (0..w * h)
        .map(|i| ((i * 37 + (i / w) * 13 + 17) % 256) as u8)
        .collect();
    let pixels = match kind {
        8 => Pixels::Gray8(v),
        16 => Pixels::Gray16(v.into_iter().map(|x| u16::from(x) * 201).collect()),
        32 => Pixels::Gray32(v.into_iter().map(|x| x as f32 / 13.0 - 3.0).collect()),
        24 => {
            let mut p = Vec::new();
            for x in v {
                p.extend_from_slice(&[
                    x,
                    ((u32::from(x) * 3 + 5) % 256) as u8,
                    (255 - u32::from(x) * 7 % 256) as u8,
                ]);
            }
            Pixels::Rgb(p)
        }
        _ => unreachable!(),
    };
    Frame::new(w, h, pixels).unwrap()
}
fn equal(actual: f32, expected: f32) -> bool {
    if expected.is_nan() {
        actual.is_nan()
    } else if expected.is_infinite() {
        actual == expected
    } else {
        (actual - expected).abs() <= 0.0001 * expected.abs().max(1.0)
    }
}
fn as_floats(frame: &Frame) -> Vec<f32> {
    match frame.pixels() {
        Pixels::Gray8(p) => p.iter().map(|&x| x as f32).collect(),
        Pixels::Gray16(p) => p.iter().map(|&x| x as f32).collect(),
        Pixels::Gray32(p) => p.clone(),
        Pixels::Rgb(p) => p.iter().map(|&x| x as f32).collect(),
        _ => unreachable!(),
    }
}
fn compare(data: &[u8], pos: &mut usize, actual: &[f32], label: &str) {
    for (i, &value) in actual.iter().enumerate() {
        let expected = f32::from_be_bytes(data[*pos..*pos + 4].try_into().unwrap());
        *pos += 4;
        assert!(
            equal(value, expected),
            "{label} sample {i}: {value} != {expected}"
        );
    }
}

#[test]
fn bandpass_mirror_and_frequency_response_match_imagej() {
    use imagej_rust::fourier::{bandpass_plane, StripeDirection};
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else { return };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-bandpass.bin")).unwrap();
    let mut pos = 0;
    for (w, h) in [(3, 5), (8, 8), (10, 6), (17, 9)] {
        let source: Vec<f32> = (0..w*h).map(|i| ((i*37+(i/w)*13)%256) as f32 / 13.0 - 3.0).collect();
        for direction in [StripeDirection::None, StripeDirection::Horizontal, StripeDirection::Vertical] {
            for tolerance in [0.0, 5.0, 60.0] {
                let (result, _) = bandpass_plane(&source, w, h, 40.0, 3.0, direction, tolerance).unwrap();
                compare(&data, &mut pos, &result, &format!("bandpass {w}x{h} {direction:?} {tolerance}"));
            }
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn bandpass_image_types_and_scaling_match_imagej() {
    use imagej_rust::fourier::{bandpass, BandpassOptions, StripeDirection};
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else { return };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-bandpass-image.bin")).unwrap();
    let (w, h) = (17, 13);
    let source: Vec<u8> = (0..w*h).map(|i| ((i*37+(i/w)*13)%256) as u8).collect();
    let mut pos=0;
    for kind in [8,16,32,24] {
        let pixels = match kind {
            8 => Pixels::Gray8(source.clone()),
            16 => Pixels::Gray16(source.iter().map(|&v| u16::from(v)*201).collect()),
            32 => Pixels::Gray32(source.iter().map(|&v| v as f32 /13.0-3.0).collect()),
            24 => Pixels::Rgb(source.iter().flat_map(|&v| [v, ((v as u32*3+5)%256) as u8, (255-v as u32*7%256) as u8]).collect()),
            _ => unreachable!(),
        };
        let frame = Frame::new(w,h,pixels).unwrap();
        for stripes in [StripeDirection::None, StripeDirection::Horizontal, StripeDirection::Vertical] {
            for autoscale in [false,true] { for saturate in [false,true] {
                let options = BandpassOptions { stripes, autoscale, saturate, ..Default::default() };
                let (actual, _) = bandpass(&frame,None,options).unwrap();
                for (i,value) in as_floats(&actual).into_iter().enumerate() {
                    let expected = f32::from_be_bytes(data[pos..pos+4].try_into().unwrap());pos+=4;
                    let ok = if kind==32 { equal(value,expected) } else { (value-expected).abs() <= if kind==16 { 1.0 } else { 0.0 } };
                    assert!(ok, "type {kind}, {stripes:?}, autoscale {autoscale}, saturate {saturate}, pixel {i}: {value} != {expected}");
                }
            }}
        }
    }
    assert_eq!(pos,data.len());
}

#[test]
fn imagej_fht_spectrum_complex_and_masked_inverse() {
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-fourier.bin")).unwrap();
    let mut pos = 0usize;
    for kind in [8, 16, 32, 24] {
        for (w, h) in [(1, 1), (2, 2), (3, 5), (8, 8), (10, 6)] {
            let expected_size = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
            pos += 4;
            let frame = sample(kind, w, h);
            let spectrum = Spectrum::forward(&frame, None).unwrap();
            assert_eq!(spectrum.size(), expected_size);
            if expected_size == 2 {
                // ImageJ 1.54u9 omits the two-point butterfly; verify our
                // corrected transform by round-trip instead of copying its error.
                let restored = spectrum.inverse(&spectrum.power_spectrum()).unwrap();
                for (actual, expected) in as_floats(&restored).iter().zip(as_floats(&frame)) {
                    let tolerance = if kind == 32 {
                        0.0001
                    } else if kind == 24 {
                        1.0
                    } else {
                        0.0
                    };
                    assert!((actual - expected).abs() <= tolerance);
                }
                let channels = if kind == 24 { 3 } else { 1 };
                pos += expected_size * expected_size * 17 + 3 * w * h * channels * 4;
                continue;
            }
            compare(
                &data,
                &mut pos,
                spectrum.coefficients(),
                &format!("FHT {kind} {w}x{h}"),
            );
            let pixels = spectrum.power_spectrum();
            let Pixels::Gray8(bytes) = pixels.pixels() else {
                unreachable!()
            };
            assert_eq!(
                bytes.as_slice(),
                &data[pos..pos + bytes.len()],
                "display type {kind} {w}x{h}"
            );
            pos += bytes.len();
            compare(
                &data,
                &mut pos,
                &as_floats(&spectrum.raw_power_spectrum()),
                "power",
            );
            let (real, imag) = spectrum.complex();
            compare(&data, &mut pos, &as_floats(&real), "real");
            compare(&data, &mut pos, &as_floats(&imag), "imag");
            for mode in 0..3 {
                let Pixels::Gray8(mut mask) = spectrum.power_spectrum().pixels().clone() else {
                    unreachable!()
                };
                if mode > 0 {
                    mask[expected_size + 1] = if mode == 1 { 0 } else { 255 };
                }
                let mask = Frame::new(expected_size, expected_size, Pixels::Gray8(mask)).unwrap();
                let inverse = spectrum.inverse(&mask).unwrap();
                let values = as_floats(&inverse);
                for (i, &value) in values.iter().enumerate() {
                    let expected = f32::from_be_bytes(data[pos..pos + 4].try_into().unwrap());
                    pos += 4;
                    let ok = if kind == 32 {
                        equal(value, expected)
                    } else {
                        value == expected
                    };
                    assert!(
                        ok,
                        "inverse {mode} type {kind} {w}x{h} sample {i}: {value} != {expected}"
                    );
                }
            }
        }
    }
    assert_eq!(pos, data.len());
}

#[test]
fn roi_crop_and_invalid_mask_are_checked() {
    let image = sample(8, 5, 4);
    let roi = Selection::Rectangle(Bounds::between([1, 1], [3, 2]));
    let fft = Spectrum::forward(&image, Some(&roi)).unwrap();
    assert_eq!(fft.size(), 4);
    let restored = fft.inverse(&fft.power_spectrum()).unwrap();
    assert_eq!(restored.dimensions(), (3, 2));
    let wrong = Frame::new(1, 1, Pixels::Gray8(vec![0])).unwrap();
    assert!(fft.inverse(&wrong).is_err());
}
