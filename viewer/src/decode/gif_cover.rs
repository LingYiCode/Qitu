// SPDX-License-Identifier: AGPL-3.0-only
//! A still GIF cover needs neither a disposal canvas nor an expanded RGBA patch.
use super::{FILE_LIMIT, Failure, Picture, RAW_LIMIT, checked, dimensions, reduced_size};
use gif::streaming_decoder::{Block, Decoded, OutputBuffer, StreamingDecoder};
use image::{Rgba, RgbaImage};
use std::{
    io::{BufRead, Read},
    ops::Range,
    sync::atomic::{AtomicBool, Ordering},
};

#[cfg(test)]
mod tests;

struct Cover {
    size: (u32, u32),
    left: u32,
    top: u32,
    stride: usize,
    rows: Vec<usize>,
    indices: Vec<u8>,
    colors: [Rgba<u8>; 256],
}

struct Span {
    output: u32,
    patch: Range<usize>,
    samples: u32,
}

// Downscaling only. Match image 0.25.10's thumbnail cells before clipping
// them to the patch. Both ends must use the same f32 start: 16 -> 14 at
// output 6, for example, ends at ceil(8.000001), not ceil(7 * ratio).
fn spans(input: u32, output: u32, origin: u32, extent: usize) -> impl Iterator<Item = Span> {
    let ratio = input as f32 / output as f32;
    (0..output).filter_map(move |at| {
        let start = at as f32 * ratio;
        let lo = (start.ceil() as u32).min(input - 1);
        let hi = ((start + ratio).ceil() as u32).min(input);
        let from = lo.saturating_sub(origin) as usize;
        let to = (hi.saturating_sub(origin) as usize).min(extent);
        (from < to).then_some(Span {
            output: at,
            patch: from..to,
            samples: hi - lo,
        })
    })
}

impl Cover {
    // Skip whole transparent margins instead of visiting every logical
    // pixel. The denominator still includes those zeroes at patch edges.
    fn thumbnail(&self, w: u32, h: u32, cancel: &AtomicBool) -> Result<RgbaImage, Failure> {
        let mut image = RgbaImage::new(w, h);
        let columns: Vec<_> = spans(self.size.0, w, self.left, self.stride).collect();
        for row in spans(self.size.1, h, self.top, self.rows.len()) {
            checked(cancel)?;
            let offsets = &self.rows[row.patch];
            for col in &columns {
                let count = col.samples * row.samples;
                let pixel = &mut image[(col.output, row.output)];
                if count == 1 {
                    *pixel = self.colors[self.indices[offsets[0] + col.patch.start] as usize];
                    continue;
                }
                let mut sums = [count / 2; 4];
                for &offset in offsets {
                    let line = &self.indices[offset + col.patch.start..offset + col.patch.end];
                    for &index in line {
                        for (sum, value) in sums.iter_mut().zip(self.colors[index as usize].0) {
                            *sum += u32::from(value);
                        }
                    }
                }
                pixel.0 = if count.is_power_of_two() {
                    sums.map(|v| (v >> count.trailing_zeros()) as u8)
                } else {
                    sums.map(|v| (v / count) as u8)
                };
            }
        }
        Ok(image)
    }

    fn lines(&self) -> impl Iterator<Item = &[u8]> {
        let width = self
            .stride
            .min(self.size.0.saturating_sub(self.left) as usize);
        self.rows
            .iter()
            .take(self.size.1.saturating_sub(self.top) as usize)
            .map(move |&start| &self.indices[start..start + width])
    }

    // The image crate accumulates 8-bit thumbnail channels in u32. Only
    // a single cell spanning the whole 20 MP canvas can overflow that sum.
    fn one_pixel(&self, cancel: &AtomicBool) -> Result<RgbaImage, Failure> {
        let count = u64::from(self.size.0) * u64::from(self.size.1);
        let mut sums = [count / 2; 4];
        for line in self.lines() {
            checked(cancel)?;
            for &index in line {
                for (sum, value) in sums.iter_mut().zip(self.colors[index as usize].0) {
                    *sum += u64::from(value);
                }
            }
        }
        Ok(RgbaImage::from_pixel(
            1,
            1,
            Rgba(sums.map(|v| (v / count) as u8)),
        ))
    }
}

// The crate processes control blocks and LZW. Consume extension events as
// they arrive so a large ICC or XMP payload is never buffered for a cover.
fn event(
    input: &mut impl BufRead,
    decoder: &mut StreamingDecoder,
    mut output: OutputBuffer<'_>,
    cancel: &AtomicBool,
) -> Result<Decoded, Failure> {
    loop {
        checked(cancel)?;
        let bytes = input.fill_buf().map_err(|_| {
            if cancel.load(Ordering::Relaxed) {
                Failure::Cancelled
            } else {
                Failure::Corrupt
            }
        })?;
        if bytes.is_empty() {
            return Err(Failure::Corrupt);
        }
        let (read, event) = decoder
            .update(&bytes[..bytes.len().min(64 * 1024)], &mut output)
            .map_err(|_| Failure::Corrupt)?;
        input.consume(read);
        if !matches!(event, Decoded::Nothing) {
            return Ok(event);
        }
    }
}

fn read_cover(input: impl BufRead, cancel: &AtomicBool) -> Result<Cover, Failure> {
    let mut input = Read::take(input, FILE_LIMIT);
    let mut decoder = StreamingDecoder::new();
    let mut global = None;
    loop {
        match event(&mut input, &mut decoder, OutputBuffer::None, cancel)? {
            Decoded::GlobalPalette(table) => global = Some(table),
            Decoded::FrameMetadata(_) => break,
            Decoded::BlockStart(Block::Trailer) => return Err(Failure::Corrupt),
            _ => {}
        }
    }
    let size = (decoder.width().into(), decoder.height().into());
    dimensions(size.0, size.1)?;
    let frame = decoder.current_frame();
    let stride = usize::from(frame.width);
    let height = usize::from(frame.height);
    // Preserve the former decoder's separate RGBA patch allowance. A legal
    // patch can extend beyond the logical screen and must be clipped.
    if stride == 0 || height == 0 {
        return Err(Failure::Corrupt);
    }
    if (stride * height) as u64 > RAW_LIMIT / 4 {
        return Err(Failure::TooLarge);
    }
    let table = frame
        .palette
        .as_deref()
        .or(global.as_deref())
        .filter(|p| !p.is_empty())
        .ok_or(Failure::Corrupt)?;
    let mut colors = [Rgba([0; 4]); 256];
    for (i, rgb) in table.as_chunks::<3>().0.iter().enumerate() {
        // Preserve the RGB channels even for transparent entries. The
        // thumbnail sampler averages each stored channel separately.
        let alpha = if frame.transparent == Some(i as u8) {
            0
        } else {
            255
        };
        colors[i] = Rgba([rgb[2], rgb[1], rgb[0], alpha]);
    }
    // Map each logical row to its position in the compressed row order.
    // Interlaced GIFs use four passes, including when the frame is clipped.
    let mut rows = vec![0; height];
    let passes: &[(usize, usize)] = if frame.interlaced {
        &[(0, 8), (4, 8), (2, 4), (1, 2)]
    } else {
        &[(0, 1)]
    };
    let mut offset = 0;
    for &(first, step) in passes {
        for start in rows.iter_mut().skip(first).step_by(step) {
            *start = offset;
            offset += stride;
        }
    }
    let mut cover = Cover {
        size,
        left: frame.left.into(),
        top: frame.top.into(),
        stride,
        rows,
        indices: vec![0; stride * height],
        colors,
    };
    let mut filled = 0;
    while filled < cover.indices.len() {
        let output = OutputBuffer::Slice(&mut cover.indices[filled..]);
        let Decoded::BytesDecoded(n) = event(&mut input, &mut decoder, output, cancel)? else {
            return Err(Failure::Corrupt);
        };
        filled += n.get();
    }
    Ok(cover)
}

pub(crate) fn decode(
    input: impl BufRead,
    edge: u32,
    cancel: &AtomicBool,
) -> Result<Picture, Failure> {
    // Release the compressed import bytes before allocating the destination.
    let cover = read_cover(input, cancel)?;
    checked(cancel)?;
    let (width, height) = cover.size;
    let bgra = match reduced_size(width, height, edge) {
        Some((1, 1)) => cover.one_pixel(cancel)?,
        Some((w, h)) => cover.thumbnail(w, h, cancel)?,
        None => {
            let mut image = RgbaImage::new(width, height);
            for (row, line) in image.rows_mut().skip(cover.top as usize).zip(cover.lines()) {
                checked(cancel)?;
                for (pixel, &index) in row.skip(cover.left as usize).zip(line) {
                    *pixel = cover.colors[index as usize];
                }
            }
            image
        }
    };
    checked(cancel)?;
    Ok(Picture {
        bgra,
        width,
        height,
    })
}
