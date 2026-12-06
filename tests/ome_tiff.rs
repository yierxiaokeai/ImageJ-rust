use imagej_rust::{image_file, model::StackAxes};
use std::{fs::File, path::Path};
use tiff::{encoder::{colortype, TiffEncoder}, tags::Tag};

fn write_gray(path: &Path, xml: &str, count: usize) {
    let mut tiff = TiffEncoder::new(File::create(path).unwrap()).unwrap();
    for page in 0..count {
        let mut image = tiff.new_image::<colortype::Gray8>(1, 1).unwrap();
        if page == 0 { image.encoder().write_tag(Tag::ImageDescription, xml).unwrap(); }
        image.write_data(&[page as u8]).unwrap();
    }
}

fn ome(order: &str, data: &str, calibration: &str) -> String {
    format!("<?xml version=\"1.0\"?><OME xmlns=\"http://www.openmicroscopy.org/Schemas/OME/2016-06\"><Image ID=\"Image:0\"><Pixels ID=\"Pixels:0\" Type=\"uint8\" DimensionOrder=\"{order}\" SizeX=\"1\" SizeY=\"1\" SizeC=\"2\" SizeZ=\"3\" SizeT=\"2\" {calibration}><Channel ID=\"Channel:0:0\"/><Channel ID=\"Channel:0:1\"/>{data}</Pixels></Image></OME>")
}

#[test]
fn ome_dimension_orders_and_physical_units() {
    let dir = tempfile::tempdir().unwrap();
    let axes = StackAxes { channels: 2, slices: 3, frames: 2 };
    for order in ["XYCZT", "XYCTZ", "XYZCT", "XYZTC", "XYTCZ", "XYTZC"] {
        let xml = ome(order, "<TiffData/>", "PhysicalSizeX=\"250\" PhysicalSizeXUnit=\"nm\" PhysicalSizeY=\"0.0004\" PhysicalSizeYUnit=\"mm\" PhysicalSizeZ=\"2\"");
        let path = dir.path().join(format!("{order}.ome.tif"));
        write_gray(&path, &xml, 12);
        let opened = image_file::open_detailed(&path).unwrap();
        let stack = &opened[0].stack;
        assert_eq!(stack.axes(), axes);
        assert_eq!(stack.scale.unit, "um");
        assert!((stack.scale.pixel_width-0.25).abs()<1e-12);
        assert!((stack.scale.pixel_height-0.4).abs()<1e-12);
        assert_eq!(stack.scale.pixel_depth, 2.0);
        for t in 0..2 { for z in 0..3 { for c in 0..2 {
            let coords = [c,z,t]; let dims = [2,3,2];
            let indexes: Vec<usize> = order.as_bytes()[2..].iter().map(|x| match x { b'C'=>0,b'Z'=>1,b'T'=>2,_=>unreachable!() }).collect();
            let expected = coords[indexes[0]] + dims[indexes[0]] * (coords[indexes[1]] + dims[indexes[1]] * coords[indexes[2]]);
            assert_eq!(stack.frame(axes.page(c,z,t).unwrap()).value_at(0,0), expected as f64, "{order} C{c} Z{z} T{t}");
        }}}
    }
}

#[test]
fn ome_explicit_ifds_are_reordered_and_incomplete_layouts_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("reversed.ome.tif");
    let mut mapping = String::new();
    for t in 0..2 { for z in 0..3 { for c in 0..2 {
        let page = (t*3+z)*2+c;
        mapping.push_str(&format!("<TiffData IFD=\"{}\" FirstC=\"{c}\" FirstZ=\"{z}\" FirstT=\"{t}\"/>", 11-page));
    }}}
    write_gray(&path, &ome("XYCZT", &mapping, ""), 12);
    let opened = image_file::open_detailed(&path).unwrap();
    assert_eq!(opened[0].stack.scale.unit, "px");
    assert!(opened[0].roi_warning.is_some());
    for page in 0..12 { assert_eq!(opened[0].stack.frame(page).value_at(0,0), (11-page) as f64); }
    write_gray(&path, &ome("XYCZT", "<TiffData IFD=\"0\"/>", ""), 12);
    assert!(image_file::open_detailed(&path).is_err());
    write_gray(&path, &ome("XYCZT", "<TiffData><UUID FileName=\"other.tif\">urn:uuid:x</UUID></TiffData>", ""), 12);
    assert!(image_file::open_detailed(&path).is_err());
}
