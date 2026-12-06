//! GIF palette decoding and animation frame compositing.
use std::{
    fs::File,
    io::{BufReader, Read},
    path::Path,
};

use crate::{
    image_file::{FileResult, OpenedImage},
    lut::Lut,
    model::{Calibration, Frame, Pixels, Stack},
};

const MAX_STACK_BYTES: usize = 768 * 1024 * 1024;

pub(crate) fn is_gif(path: &Path) -> FileResult<bool> {
    let mut file = File::open(path)?;
    let mut header = [0u8; 6];
    let n = file.read(&mut header)?;
    Ok(n == 6 && (&header == b"GIF87a" || &header == b"GIF89a"))
}

pub(crate) fn read(path: &Path) -> FileResult<OpenedImage> {
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::Indexed);
    options.set_memory_limit(gif::MemoryLimit::Bytes(
        (MAX_STACK_BYTES as u64).try_into()?,
    ));
    options.check_frame_consistency(true);
    let mut decoder = options.read_info(BufReader::new(File::open(path)?))?;
    let (width, height) = (decoder.width() as usize, decoder.height() as usize);
    let pixels = width
        .checked_mul(height)
        .filter(|&n| n > 0)
        .ok_or("GIF 尺寸无效。")?;
    let bytes = pixels
        .checked_mul(4)
        .filter(|&n| n <= MAX_STACK_BYTES)
        .ok_or("GIF 解码后超过 768 MiB 的工作区上限。")?;
    let global = decoder.global_palette().map(ToOwned::to_owned);
    let background_index = decoder.bg_color();
    let background = background_index
        .and_then(|i| global.as_deref()?.get(i * 3..i * 3 + 3))
        .map(|c| [c[0], c[1], c[2], 255]);
    let mut canvas = vec![0u8; bytes];
    let mut frames = Vec::<Vec<u8>>::new();
    let mut indexed = None;
    while let Some(frame) = decoder.read_next_frame()? {
        if (frames.len() + 1)
            .checked_mul(bytes)
            .is_none_or(|n| n > MAX_STACK_BYTES)
        {
            return Err("GIF 图像栈解码后超过 768 MiB 的工作区上限。".into());
        }
        let palette = frame
            .palette
            .as_deref()
            .or(global.as_deref())
            .ok_or("GIF 图像缺少颜色表。")?;
        let (left, top, fw, fh) = (
            frame.left as usize,
            frame.top as usize,
            frame.width as usize,
            frame.height as usize,
        );
        if frame.buffer.len() != fw * fh {
            return Err("GIF 帧像素数据长度无效。".into());
        }
        if frames.is_empty() && frame.transparent.is_none() {
            if let Some(color) = background {
                for pixel in canvas.chunks_exact_mut(4) {
                    pixel.copy_from_slice(&color);
                }
            }
        }
        if frames.is_empty()
            && left == 0
            && top == 0
            && fw == width
            && fh == height
            && frame.transparent.is_none()
        {
            indexed = Some((frame.buffer.to_vec(), palette.to_vec()));
        } else {
            indexed = None;
        }
        let mut rendered = canvas.clone();
        for y in 0..fh {
            for x in 0..fw {
                let index = frame.buffer[y * fw + x];
                if frame.transparent == Some(index) {
                    continue;
                }
                let pi = index as usize * 3;
                if pi + 2 >= palette.len() {
                    return Err("GIF 帧引用了颜色表以外的索引。".into());
                }
                let dest = ((top + y) * width + left + x) * 4;
                rendered[dest..dest + 4].copy_from_slice(&[
                    palette[pi],
                    palette[pi + 1],
                    palette[pi + 2],
                    255,
                ]);
            }
        }
        match frame.dispose {
            gif::DisposalMethod::Any | gif::DisposalMethod::Keep => {
                canvas.copy_from_slice(&rendered)
            }
            gif::DisposalMethod::Background => {
                canvas.copy_from_slice(&rendered);
                let color = if frame.transparent.map(usize::from) == background_index
                    && frame.transparent.is_some()
                {
                    [0; 4]
                } else {
                    background.unwrap_or([0; 4])
                };
                for y in top..top + fh {
                    let start = (y * width + left) * 4;
                    for pixel in canvas[start..start + fw * 4].chunks_exact_mut(4) {
                        pixel.copy_from_slice(&color);
                    }
                }
            }
            gif::DisposalMethod::Previous => {}
        }
        frames.push(rendered);
    }
    if frames.is_empty() {
        return Err("GIF 文件中没有图像帧。".into());
    }
    if let Some((indices, palette)) = indexed {
        let mut colors = [[0u8; 3]; 256];
        for (i, color) in palette.chunks_exact(3).enumerate() {
            if i < 256 {
                colors[i].copy_from_slice(color);
            }
        }
        let stack = Stack::single(
            Frame::new(width, height, Pixels::Gray8(indices))?,
            Calibration::default(),
        );
        return Ok(OpenedImage {
            stack,
            lut: Lut::from_colors(colors),
            display: None,
            composite: None,
            roi: None,
            overlay: Vec::new(),
            roi_warning: None,
            metadata_unpreserved: true,
            format: "GIF",
        });
    }
    let opaque = frames
        .iter()
        .all(|f| f.chunks_exact(4).all(|p| p[3] == 255));
    let grayscale = opaque
        && frames
            .iter()
            .all(|f| f.chunks_exact(4).all(|p| p[0] == p[1] && p[1] == p[2]));
    let frames = frames
        .into_iter()
        .map(|f| {
            let pixels = if grayscale {
                Pixels::Gray8(f.chunks_exact(4).map(|p| p[0]).collect())
            } else if opaque {
                Pixels::Rgb(f.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect())
            } else {
                Pixels::Rgba(f)
            };
            Frame::new(width, height, pixels)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(OpenedImage {
        stack: Stack::new(frames, Calibration::default())?,
        lut: Lut::Gray,
        display: None,
        composite: None,
        roi: None,
        overlay: Vec::new(),
        roi_warning: None,
        metadata_unpreserved: true,
        format: "GIF",
    })
}
