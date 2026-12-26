// SPDX-License-Identifier: AGPL-3.0-only
//! Decode one composited canvas per request. Static preview has separate limits.
use super::{Failure, PREVIEW_EDGE, Picture, Reader, checked, dimensions, finish, open_file};
use image::{
    AnimationDecoder, DynamicImage, Frames, ImageDecoder, ImageError, Limits,
    codecs::gif::GifDecoder, metadata::Orientation,
};
use std::{
    cell::Cell,
    io::{self, BufReader, Read, Seek, SeekFrom},
    path::Path,
    rc::Rc,
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};

#[cfg(test)]
mod tests;

const MAX_HEADER: u64 = 1024 * 1024;
const MAX_CANVAS: u64 = 2_560_000;
const MAX_PIXELS_PER_PASS: u64 = 512_000_000;
const MAX_FRAMES: u64 = 1_000;
const STEP_TIMEOUT: Duration = Duration::from_secs(5);

// gif reads extension metadata before image::Limits can be set. Bound that
// phase separately, then keep the original file length as the stream limit.
struct Budget {
    remaining: Cell<u64>,
    started: Cell<Instant>,
}

impl Budget {
    fn expired(&self) -> bool {
        self.started.get().elapsed() > STEP_TIMEOUT
    }
}

struct Input<'a> {
    reader: Reader<'a>,
    budget: Rc<Budget>,
}

impl Read for Input<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.budget.expired() {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "GIF 解码超时"));
        }
        let left = self.budget.remaining.get();
        let n = buf.len().min(left as usize);
        if n == 0 {
            return Ok(0);
        }
        let read = self.reader.read(&mut buf[..n])?;
        self.budget.remaining.set(left - read as u64);
        Ok(read)
    }
}

impl Seek for Input<'_> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.reader.seek(pos)
    }
}

fn failure(error: ImageError) -> Failure {
    match error {
        ImageError::Limits(_) => Failure::TooLarge,
        _ => Failure::Corrupt,
    }
}

/// One pass over a GIF. Open and advance it on the same background thread.
pub struct GifStream<'a> {
    frames: Frames<'a>,
    budget: Rc<Budget>,
    cancel: &'a AtomicBool,
    limit: u64,
    count: u64,
}

impl<'a> GifStream<'a> {
    pub fn open(path: &Path, cancel: &'a AtomicBool) -> Result<Self, Failure> {
        checked(cancel)?;
        let (file, meta) = open_file(path)?;
        let header = MAX_HEADER.min(meta.len());
        let budget = Rc::new(Budget {
            remaining: Cell::new(header),
            started: Cell::new(Instant::now()),
        });
        let input = Input {
            reader: Reader { file, cancel },
            budget: budget.clone(),
        };
        let decoder = GifDecoder::new(BufReader::new(input));
        checked(cancel)?;
        if budget.expired()
            || (decoder.is_err() && budget.remaining.get() == 0 && meta.len() > header)
        {
            return Err(Failure::TooLarge);
        }
        let mut decoder = decoder.map_err(failure)?;
        budget
            .remaining
            .set(meta.len() - header + budget.remaining.get());
        let (width, height) = decoder.dimensions();
        dimensions(width, height)?;
        let pixels = u64::from(width) * u64::from(height);
        if width.max(height) > PREVIEW_EDGE || pixels > MAX_CANVAS {
            return Err(Failure::TooLarge);
        }
        // The iterator can hold a disposal canvas and a partial frame while
        // composing a third RGBA buffer. A subframe must fit the canvas size.
        let mut limits = Limits::default();
        limits.max_image_width = Some(width);
        limits.max_image_height = Some(height);
        limits.max_alloc = Some(12 * pixels);
        decoder.set_limits(limits).map_err(failure)?;
        Ok(Self {
            frames: decoder.into_frames(),
            budget,
            cancel,
            limit: MAX_FRAMES.min(MAX_PIXELS_PER_PASS / pixels),
            count: 0,
        })
    }

    /// A pause does not count towards the per-step time limit. Stop on error.
    pub fn next_frame(&mut self) -> Result<Option<(Picture, Duration)>, Failure> {
        checked(self.cancel)?;
        self.budget.started.set(Instant::now());
        let next = self.frames.next();
        checked(self.cancel)?;
        if self.budget.expired() {
            return Err(Failure::TooLarge);
        }
        let Some(frame) = next.transpose().map_err(failure)? else {
            return if self.count == 0 {
                Err(Failure::Corrupt)
            } else {
                Ok(None)
            };
        };
        // Check after next() so a file exactly at the limit can end normally.
        if self.count >= self.limit {
            return Err(Failure::GifPassLimit);
        }
        self.count += 1;
        let delay = Duration::from(frame.delay());
        let delay = if delay <= Duration::from_millis(10) {
            Duration::from_millis(100)
        } else {
            delay.max(Duration::from_millis(33))
        };
        let image = frame.into_buffer();
        let size = image.dimensions();
        let picture = finish(
            DynamicImage::ImageRgba8(image),
            size,
            Orientation::NoTransforms,
            PREVIEW_EDGE,
            false,
            self.cancel,
        )?;
        Ok(Some((picture, delay)))
    }
}
