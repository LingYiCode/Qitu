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

// GIF alpha is binary. Count visible samples instead of multiplying each
// channel by 255, and retain hidden color only for entirely clear cells.
// The 20 MP → 1 px case needs more than 32 bits even for an 8-bit sum.
#[derive(Default)]
struct Cell {
    visible: u64,
    color: [u64; 3],
    hidden: [u64; 3],
}

impl Cell {
    fn add(&mut self, Rgba([b, g, r, a]): Rgba<u8>) {
        let channels = if a == 0 {
            &mut self.hidden
        } else {
            self.visible += 1;
            &mut self.color
        };
        channels[0] += u64::from(b);
        channels[1] += u64::from(g);
        channels[2] += u64::from(r);
    }

    fn average(self, samples: u32) -> Rgba<u8> {
        let count = u64::from(samples);
        let (sums, weight) = if self.visible == 0 {
            (self.hidden, count)
        } else {
            (self.color, self.visible)
        };
        let [b, g, r] = if weight.is_power_of_two() {
            sums.map(|v| ((v + weight / 2) >> weight.trailing_zeros()) as u8)
        } else {
            sums.map(|v| ((v + weight / 2) / weight) as u8)
        };
        // Transparent margins outside the patch contribute to area only.
        let a = ((255 * self.visible + count / 2) / count) as u8;
        Rgba([b, g, r, a])
    }
}

// Up to 16×16 samples fit four independent u16 sums in one word
// (256 × 255 < 65536). Keep a second sum for fully transparent cells.
#[derive(Default)]
struct Packed {
    visible: u64,
    total: u64,
}

impl Packed {
    fn add(&mut self, Rgba(bytes): Rgba<u8>) {
        // Spread BGRA into B, R, G, 0/1. GIF alpha is either 0 or 255.
        let pixel = u64::from(u32::from_le_bytes(bytes));
        let lanes = (pixel | (pixel << 24)) & 0x0001_00ff_00ff_00ff;
        self.total += lanes;
        self.visible += if bytes[3] == 0 { 0 } else { lanes };
    }

    fn unpack(self) -> Cell {
        let bgr = |v: u64| [v & 0xffff, (v >> 32) & 0xffff, (v >> 16) & 0xffff];
        Cell {
            visible: self.visible >> 48,
            color: bgr(self.visible),
            // Only read when the cell contains no visible samples.
            hidden: bgr(self.total),
        }
    }
}

// The usual 1–2× shrink covers one, two or four indices. With two
// samples, equal alpha means ordinary rounded averaging (even for two
// hidden colors). Mixed alpha keeps the visible color at half coverage.
fn pair(a: Rgba<u8>, b: Rgba<u8>) -> Rgba<u8> {
    if a[3] == b[3] {
        let mean = |x: u8, y: u8| (u16::from(x) + u16::from(y)).div_ceil(2) as u8;
        Rgba([mean(a[0], b[0]), mean(a[1], b[1]), mean(a[2], b[2]), a[3]])
    } else {
        let mut visible = if a[3] == 0 { b } else { a };
        visible[3] = 128;
        visible
    }
}

// Round just once over all four samples. Binary alpha doubles as a
// mask, so hidden RGB only matters when the whole cell is transparent.
fn quad(pixels: [Rgba<u8>; 4]) -> Rgba<u8> {
    let visible: u8 = pixels.iter().map(|p| p[3] & 1).sum();
    let channel = |i: usize| {
        if visible == 0 {
            let sum: u16 = pixels.iter().map(|p| u16::from(p[i])).sum();
            return ((sum + 2) / 4) as u8;
        }
        let sum: u16 = pixels.iter().map(|p| u16::from(p[i] & p[3])).sum();
        match visible {
            1 => sum as u8,
            2 => sum.div_ceil(2) as u8,
            3 => ((sum + 1) / 3) as u8,
            _ => ((sum + 2) / 4) as u8,
        }
    };
    let alpha = ((u16::from(visible) * 255 + 2) / 4) as u8;
    Rgba([channel(0), channel(1), channel(2), alpha])
}

impl Cover {
    fn visit(
        &self,
        offsets: &[usize],
        columns: &Range<usize>,
        cancel: &AtomicBool,
        mut add: impl FnMut(Rgba<u8>),
    ) -> Result<(), Failure> {
        for (line_no, &offset) in offsets.iter().enumerate() {
            if offsets.len() >= 64 && line_no.is_multiple_of(64) {
                checked(cancel)?;
            }
            for &index in &self.indices[offset + columns.start..offset + columns.end] {
                add(self.colors[index as usize]);
            }
        }
        Ok(())
    }

    fn thumbnail(&self, w: u32, h: u32, cancel: &AtomicBool) -> Result<RgbaImage, Failure> {
        let mut image = RgbaImage::new(w, h);
        let columns: Vec<_> = spans(self.size.0, w, self.left, self.stride).collect();
        for row in spans(self.size.1, h, self.top, self.rows.len()) {
            checked(cancel)?;
            let offsets = &self.rows[row.patch];
            for col in &columns {
                let count = col.samples * row.samples;
                let pixel = &mut image[(col.output, row.output)];
                let at =
                    |offset: usize| self.colors[self.indices[offset + col.patch.start] as usize];
                // Clipped cells still use the *unclipped* area as their
                // denominator. Only specialize complete rectangles.
                *pixel = match (count, offsets) {
                    (1, &[y]) => at(y),
                    (2, &[y]) if col.patch.len() == 2 => pair(at(y), at(y + 1)),
                    (2, &[a, b]) => pair(at(a), at(b)),
                    (4, &[a, b]) if col.patch.len() == 2 => {
                        quad([at(a), at(a + 1), at(b), at(b + 1)])
                    }
                    (..=256, _) => {
                        let mut packed = Packed::default();
                        self.visit(offsets, &col.patch, cancel, |p| packed.add(p))?;
                        packed.unpack().average(count)
                    }
                    _ => {
                        let mut cell = Cell::default();
                        self.visit(offsets, &col.patch, cancel, |p| cell.add(p))?;
                        cell.average(count)
                    }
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
        // Unscaled pixels keep the original palette, including hidden RGB.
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
        // The palette may omit transparency while an offset frame still
        // leaves part of the logical screen clear. Keep the upload check.
        needs_alpha_edges: true,
    })
}
