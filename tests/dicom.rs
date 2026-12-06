use imagej_rust::{image_file, lut::Lut, model::Pixels};

#[derive(Clone, Copy)]
struct Syntax {
    explicit: bool,
    little: bool,
}
const LE: Syntax = Syntax {
    explicit: true,
    little: true,
};
const BE: Syntax = Syntax {
    explicit: true,
    little: false,
};
const IMPLICIT: Syntax = Syntax {
    explicit: false,
    little: true,
};

fn u16_bytes(v: u16, syntax: Syntax) -> [u8; 2] {
    if syntax.little {
        v.to_le_bytes()
    } else {
        v.to_be_bytes()
    }
}
fn u32_bytes(v: u32, syntax: Syntax) -> [u8; 4] {
    if syntax.little {
        v.to_le_bytes()
    } else {
        v.to_be_bytes()
    }
}
fn element(out: &mut Vec<u8>, syntax: Syntax, tag: (u16, u16), vr: &[u8; 2], data: &[u8]) {
    out.extend_from_slice(&u16_bytes(tag.0, syntax));
    out.extend_from_slice(&u16_bytes(tag.1, syntax));
    if syntax.explicit {
        out.extend_from_slice(vr);
        if [b"OB", b"OW", b"SQ", b"OF"].contains(&vr) {
            out.extend_from_slice(&[0, 0]);
            out.extend_from_slice(&u32_bytes(data.len() as u32, syntax));
        } else {
            out.extend_from_slice(&u16_bytes(data.len() as u16, syntax));
        }
    } else {
        out.extend_from_slice(&u32_bytes(data.len() as u32, syntax));
    }
    out.extend_from_slice(data);
}
fn us(out: &mut Vec<u8>, syntax: Syntax, tag: (u16, u16), value: u16) {
    element(out, syntax, tag, b"US", &u16_bytes(value, syntax));
}
fn string(out: &mut Vec<u8>, syntax: Syntax, tag: (u16, u16), vr: &[u8; 2], value: &str) {
    let mut data = value.as_bytes().to_vec();
    if data.len() % 2 != 0 {
        data.push(if vr == b"UI" { 0 } else { b' ' });
    }
    element(out, syntax, tag, vr, &data);
}

fn fixture(syntax: Syntax, signed12: bool, color: bool, mono1: bool) -> Vec<u8> {
    let mut out = vec![0; 128];
    out.extend_from_slice(b"DICM");
    let uid = if !syntax.explicit {
        "1.2.840.10008.1.2"
    } else if syntax.little {
        "1.2.840.10008.1.2.1"
    } else {
        "1.2.840.10008.1.2.2"
    };
    string(&mut out, LE, (2, 0x10), b"UI", uid);
    string(&mut out, syntax, (8, 0x60), b"CS", "OT");
    string(&mut out, syntax, (0x18, 0x50), b"DS", "2");
    us(&mut out, syntax, (0x28, 2), if color { 3 } else { 1 });
    string(
        &mut out,
        syntax,
        (0x28, 4),
        b"CS",
        if color {
            "RGB"
        } else if mono1 {
            "MONOCHROME1"
        } else {
            "MONOCHROME2"
        },
    );
    if color {
        us(&mut out, syntax, (0x28, 6), 1);
    }
    string(&mut out, syntax, (0x28, 8), b"IS", "2");
    us(&mut out, syntax, (0x28, 0x10), 2);
    us(&mut out, syntax, (0x28, 0x11), 3);
    string(&mut out, syntax, (0x28, 0x30), b"DS", "0.5\\0.25");
    let bits = if signed12 || (!syntax.little && !color) {
        16
    } else {
        8
    };
    us(&mut out, syntax, (0x28, 0x100), bits);
    us(
        &mut out,
        syntax,
        (0x28, 0x101),
        if signed12 { 12 } else { bits },
    );
    us(
        &mut out,
        syntax,
        (0x28, 0x102),
        if signed12 { 11 } else { bits - 1 },
    );
    us(&mut out, syntax, (0x28, 0x103), u16::from(signed12));
    if signed12 {
        string(&mut out, syntax, (0x28, 0x1052), b"DS", "-100");
        string(&mut out, syntax, (0x28, 0x1053), b"DS", "2");
    } else if !color {
        string(&mut out, syntax, (0x28, 0x1050), b"DS", "100");
        string(&mut out, syntax, (0x28, 0x1051), b"DS", "200");
    }
    let mut data = Vec::new();
    for _ in 0..2 {
        if signed12 {
            for value in [0xf800u16, 0xffff, 0x0000, 0x0001, 0x07ff, 0x0002] {
                data.extend_from_slice(&u16_bytes(value, syntax));
            }
        } else if color {
            data.extend_from_slice(&[
                1, 2, 3, 4, 5, 6, 11, 12, 13, 14, 15, 16, 21, 22, 23, 24, 25, 26,
            ]);
        } else if bits == 16 {
            for value in [0u16, 1, 65535, 3, 30000, 40000] {
                data.extend_from_slice(&u16_bytes(value, syntax));
            }
        } else {
            data.extend_from_slice(&[0, 1, 255, 3, 100, 200]);
        }
    }
    element(
        &mut out,
        syntax,
        (0x7fe0, 0x10),
        if bits == 8 { b"OB" } else { b"OW" },
        &data,
    );
    out
}

#[test]
fn reads_uncompressed_dicom_images_and_metadata() {
    let dir = tempfile::tempdir().unwrap();
    for (name, syntax, signed, color, mono1) in [
        ("explicit", LE, false, false, false),
        ("big-endian", BE, false, false, false),
        ("signed12", LE, true, false, false),
        ("planar-rgb", IMPLICIT, false, true, false),
        ("inverted", LE, false, false, true),
    ] {
        let bytes = fixture(syntax, signed, color, mono1);
        let path = dir.path().join(format!("{name}.dcm"));
        std::fs::write(&path, &bytes).unwrap();
        let mut images = image_file::open_detailed(&path).unwrap();
        assert_eq!(images.len(), 1);
        let image = images.remove(0);
        assert_eq!(image.stack.frames().len(), 2);
        assert_eq!(
            (
                image.stack.scale.pixel_width,
                image.stack.scale.pixel_height,
                image.stack.scale.pixel_depth
            ),
            (0.25, 0.5, 2.0)
        );
        assert_eq!(image.stack.scale.unit, "mm");
        let expected = if signed {
            Pixels::Gray32(vec![-4196.0, -102.0, -100.0, -98.0, 3994.0, -96.0])
        } else if color {
            Pixels::Rgb(vec![
                1, 11, 21, 2, 12, 22, 3, 13, 23, 4, 14, 24, 5, 15, 25, 6, 16, 26,
            ])
        } else if !syntax.little {
            Pixels::Gray16(vec![0, 1, 65535, 3, 30000, 40000])
        } else {
            Pixels::Gray8(vec![0, 1, 255, 3, 100, 200])
        };
        assert_eq!(image.stack.frame(0).pixels(), &expected, "{name}");
        assert_eq!(image.stack.frame(1).pixels(), &expected, "{name}");
        assert_eq!(image.lut, if mono1 { Lut::GrayInverted } else { Lut::Gray });
        if !signed && !color {
            assert_eq!(image.display, Some([0.0, 200.0]));
        }
        if let Some(reference) = std::env::var_os("IMAGEJ_REFERENCE_DIR") {
            std::fs::write(
                std::path::Path::new(&reference).join(format!("rust-dicom-{name}.dcm")),
                bytes,
            )
            .unwrap();
        }
    }
}

#[test]
fn rejects_compressed_truncated_and_invalid_dicom() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("invalid.dcm");
    let mut bytes = fixture(LE, false, false, false);
    bytes.truncate(bytes.len() - 8);
    std::fs::write(&path, &bytes).unwrap();
    assert!(image_file::open(&path).is_err());
    let mut bytes = fixture(LE, false, false, false);
    let old = b"1.2.840.10008.1.2.1";
    let pos = bytes.windows(old.len()).position(|b| b == old).unwrap();
    bytes[pos..pos + old.len()].copy_from_slice(b"1.2.840.10008.1.2.4");
    std::fs::write(&path, &bytes).unwrap();
    assert!(
        image_file::open(&path)
            .err()
            .unwrap()
            .to_string()
            .contains("传输语法")
    );
}

#[test]
fn image_format_detection_does_not_trust_dicom_extension() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("misnamed.dcm");
    let frame = imagej_rust::model::Frame::new(1, 1, Pixels::Gray8(vec![42])).unwrap();
    image_file::export_png(&path, &frame).unwrap();
    assert_eq!(image_file::open(&path).unwrap().frame(0), &frame);
}

#[test]
fn skips_nested_undefined_dicom_sequences_and_rejects_per_frame_calibration() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sequence.dcm");
    let bytes = fixture(LE, false, false, false);
    let pixel = bytes
        .windows(4)
        .rposition(|v| v == [0xe0, 0x7f, 0x10, 0x00])
        .unwrap();
    let mut seq = Vec::new();
    seq.extend_from_slice(&[0x08, 0x00, 0x11, 0x11, b'S', b'Q', 0, 0, 255, 255, 255, 255]);
    seq.extend_from_slice(&[0xfe, 0xff, 0x00, 0xe0, 255, 255, 255, 255]);
    string(&mut seq, LE, (8, 0x1150), b"UI", "1.2.3");
    seq.extend_from_slice(&[0xfe, 0xff, 0x0d, 0xe0, 0, 0, 0, 0]);
    seq.extend_from_slice(&[0xfe, 0xff, 0xdd, 0xe0, 0, 0, 0, 0]);
    let mut with_sequence = bytes.clone();
    with_sequence.splice(pixel..pixel, seq.iter().copied());
    std::fs::write(&path, &with_sequence).unwrap();
    let image = image_file::open(&path).unwrap();
    assert_eq!(image.frames().len(), 2);
    with_sequence[pixel..pixel + 4].copy_from_slice(&[0x00, 0x52, 0x30, 0x92]);
    std::fs::write(&path, &with_sequence).unwrap();
    assert!(
        image_file::open(&path)
            .err()
            .unwrap()
            .to_string()
            .contains("逐帧")
    );
}

#[test]
fn reads_imagej_upstream_dicom_fixture() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("upstream/tests/data/01.dcm");
    let image = image_file::open_detailed(&path).unwrap().remove(0);
    assert_eq!(image.stack.frame(0).dimensions(), (426, 640));
    let Some(dir) = std::env::var_os("IMAGEJ_REFERENCE_DIR") else {
        return;
    };
    let data = std::fs::read(std::path::Path::new(&dir).join("java-dicom-sample.bin")).unwrap();
    let mut pos = 0;
    let mut take = |count: usize| {
        let start = pos;
        pos += count;
        &data[start..pos]
    };
    let width = u32::from_be_bytes(take(4).try_into().unwrap()) as usize;
    let height = u32::from_be_bytes(take(4).try_into().unwrap()) as usize;
    let pages = u32::from_be_bytes(take(4).try_into().unwrap()) as usize;
    let width_scale = f64::from_be_bytes(take(8).try_into().unwrap());
    let height_scale = f64::from_be_bytes(take(8).try_into().unwrap());
    let depth_scale = f64::from_be_bytes(take(8).try_into().unwrap());
    let inverted = take(1)[0] != 0;
    assert_eq!(
        (width, height, pages),
        (426, 640, image.stack.frames().len())
    );
    assert_eq!(
        (width_scale, height_scale, depth_scale),
        (
            image.stack.scale.pixel_width,
            image.stack.scale.pixel_height,
            image.stack.scale.pixel_depth
        )
    );
    assert_eq!(inverted, image.lut == Lut::GrayInverted);
    for frame in image.stack.frames() {
        for i in 0..width * height {
            let expected = f32::from_be_bytes(take(4).try_into().unwrap());
            let actual = match frame.pixels() {
                Pixels::Rgb(p) => {
                    i32::from_be_bytes([255, p[i * 3], p[i * 3 + 1], p[i * 3 + 2]]) as f32
                }
                p => p.value(i) as f32,
            };
            assert_eq!(actual, expected, "pixel {i}");
        }
    }
    assert_eq!(pos, data.len());
}
