// SPDX-License-Identifier: AGPL-3.0-only
use crate::model::redirected;
use image::{
    DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, RgbImage, RgbaImage,
    metadata::Orientation,
};
use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use zune_jpeg::{
    JpegDecoder, JpegScale,
    errors::DecodeErrors,
    zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions},
};

mod alpha_scale;
pub(crate) mod gif_cover;
mod gif_stream;
pub use gif_stream::GifStream;

pub const THUMB_EDGE: u32 = 256;
pub const LARGE_THUMB_EDGE: u32 = 512;
pub const PREVIEW_EDGE: u32 = 4096;
const FILE_LIMIT: u64 = 64 * 1024 * 1024;
const PIXEL_LIMIT: u64 = 20_000_000;
const RAW_LIMIT: u64 = 80 * 1024 * 1024;

#[derive(Debug)]
pub struct Picture {
    pub bgra: RgbaImage,
    pub width: u32,
    pub height: u32,
    /// False only when zero-alpha texels cannot border a visible texel.
    pub needs_alpha_edges: bool,
}

fn swap_rb(pixels: &mut [[u8; 4]]) {
    for p in pixels {
        p.swap(0, 2);
    }
}

impl Picture {
    /// Convert the rendered image, retaining its original dimensions.
    /// Detect mixed clear/visible pixels during the existing channel swap.
    pub fn from_rgba(mut rgba: RgbaImage, width: u32, height: u32) -> Self {
        const CLEAR: u32 = 1;
        const VISIBLE: u32 = 2;
        let mut seen = 0;
        // Work on whole pixels so channel conversion and alpha classification
        // can be vectorized together. RGBA → ABGR → BGRA in memory order.
        for p in rgba.as_chunks_mut::<4>().0 {
            let value = u32::from_le_bytes(*p);
            seen |= if value >> 24 == 0 { CLEAR } else { VISIBLE };
            *p = value.swap_bytes().rotate_right(8).to_le_bytes();
        }
        Self {
            bgra: rgba,
            width,
            height,
            needs_alpha_edges: seen == (CLEAR | VISIBLE),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Failure {
    Missing,
    TooLarge,
    /// Another valid GIF frame exists beyond this pass's playback budget.
    GifPassLimit,
    Corrupt,
    Cancelled,
}
impl Failure {
    pub fn text(self) -> &'static str {
        match self {
            Self::Missing => "文件不存在或无法读取",
            Self::TooLarge => "图片超过解码限制",
            Self::GifPassLimit => "GIF 播放已达上限",
            Self::Corrupt => "无法解码，文件可能已损坏",
            Self::Cancelled => "已取消读取",
        }
    }
}

struct Reader<'a> {
    file: File,
    cancel: &'a AtomicBool,
}
impl Reader<'_> {
    fn check(&self) -> io::Result<()> {
        if self.cancel.load(Ordering::Relaxed) {
            Err(io::Error::other("已取消"))
        } else {
            Ok(())
        }
    }
}
impl Read for Reader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.check()?;
        let count = buf.len().min(1024 * 1024);
        self.file.read(&mut buf[..count])
    }
}
impl Seek for Reader<'_> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.check()?;
        self.file.seek(pos)
    }
}

const MAX_SIDE: u32 = 16384;

fn checked(cancel: &AtomicBool) -> Result<(), Failure> {
    if cancel.load(Ordering::Relaxed) {
        Err(Failure::Cancelled)
    } else {
        Ok(())
    }
}

pub(crate) fn dimensions(w: u32, h: u32) -> Result<(), Failure> {
    if w == 0 || h == 0 {
        return Err(Failure::Corrupt);
    }
    if w.max(h) > MAX_SIDE || u64::from(w) * u64::from(h) > PIXEL_LIMIT {
        return Err(Failure::TooLarge);
    }
    Ok(())
}

fn scale_for(long: u32, edge: u32) -> Option<JpegScale> {
    if long <= edge {
        return None;
    }
    // Larger fractional IDCT kernels cost more than full decode here.
    [
        JpegScale::Eighth,
        JpegScale::Quarter,
        JpegScale::ThreeEighths,
        JpegScale::Half,
    ]
    .into_iter()
    .find(|s| (long * s.numerator() as u32).div_ceil(s.denominator() as u32) >= edge)
}

fn jpeg(input: Vec<u8>, edge: u32, cancel: &Arc<AtomicBool>) -> Result<Picture, Failure> {
    // Read SOF geometry before allocating any planes. The decoder reports
    // an early dimension cap as a generic format error; classify it below.
    let options = DecoderOptions::default()
        .set_strict_mode(true)
        .set_max_width(u16::MAX as usize)
        .set_max_height(u16::MAX as usize);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(input.as_slice()), options);
    let token = Arc::clone(cancel);
    decoder.set_cancel(move || token.load(Ordering::Relaxed));
    let classify = |err: DecodeErrors| match err {
        DecodeErrors::Cancelled => Failure::Cancelled,
        _ if cancel.load(Ordering::Relaxed) => Failure::Cancelled,
        DecodeErrors::LargeDimensions(_) => Failure::TooLarge,
        _ => Failure::Corrupt,
    };
    decoder.decode_headers().map_err(classify)?;
    let (w, h) = decoder.dimensions().ok_or(Failure::Corrupt)?;
    let (w, h) = (w as u32, h as u32);
    dimensions(w, h)?;
    let orientation = decoder
        .exif()
        .and_then(|data| Orientation::from_exif_chunk(data))
        .unwrap_or(Orientation::NoTransforms);
    // Most JPEGs are YCbCr. Ask for the renderer's native BGRA directly;
    // grayscale, RGB and CMYK JPEGs use the decoder's general RGB conversion.
    let native = decoder.input_colorspace() == Some(ColorSpace::YCbCr);
    let colors = if native {
        ColorSpace::BGRA
    } else {
        ColorSpace::RGB
    };
    let scale = scale_for(w.max(h), edge).filter(|s| decoder.scaled_dimensions(*s).is_some());
    decoder.set_options(
        decoder
            .options()
            .set_max_width(MAX_SIDE as usize)
            .set_max_height(MAX_SIDE as usize)
            .jpeg_set_out_colorspace(colors)
            .jpeg_set_scale(scale),
    );
    let (dw, dh) = decoder.output_dimensions().ok_or(Failure::Corrupt)?;
    if decoder.output_buffer_size().ok_or(Failure::Corrupt)? as u64 > RAW_LIMIT {
        return Err(Failure::TooLarge);
    }
    let pixels = decoder.decode().map_err(classify)?;
    drop(decoder);
    drop(input);
    checked(cancel)?;
    let image = if native {
        DynamicImage::ImageRgba8(
            RgbaImage::from_raw(dw as u32, dh as u32, pixels).ok_or(Failure::Corrupt)?,
        )
    } else {
        DynamicImage::ImageRgb8(
            RgbImage::from_raw(dw as u32, dh as u32, pixels).ok_or(Failure::Corrupt)?,
        )
    };
    finish(image, (w, h), orientation, edge, native, cancel)
}

fn open_file(path: &Path) -> Result<(File, fs::Metadata), Failure> {
    let metadata = fs::symlink_metadata(path).map_err(|_| Failure::Missing)?;
    if !metadata.is_file() || redirected(&metadata) {
        return Err(Failure::Missing);
    }
    if metadata.len() > FILE_LIMIT {
        return Err(Failure::TooLarge);
    }
    let file = File::open(path).map_err(|_| Failure::Missing)?;
    Ok((file, metadata))
}

fn decode(path: &Path, edge: u32, cancel: &Arc<AtomicBool>) -> Result<Picture, Failure> {
    checked(cancel)?;
    let (file, metadata) = open_file(path)?;
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("svg"))
    {
        if metadata.len() > crate::organizer::svg::MAX_BYTES {
            return Err(Failure::TooLarge);
        }
        let mut data = Vec::with_capacity(metadata.len() as usize);
        file.take(metadata.len() + 1)
            .read_to_end(&mut data)
            .map_err(|_| Failure::Missing)?;
        return crate::organizer::svg::render(&data, edge, cancel);
    }
    let mut input = BufReader::with_capacity(64 * 1024, Reader { file, cancel });
    // Peek without seeking back to zero or rereading the buffered prefix.
    let peek = input.fill_buf();
    checked(cancel)?;
    let format =
        image::guess_format(peek.map_err(|_| Failure::Missing)?).map_err(|_| Failure::Corrupt)?;
    if format == ImageFormat::Jpeg {
        // A JPEG entropy decoder checks its position frequently. Keep those
        // seeks in memory and keep checking cancellation during file reads.
        let mut bytes = vec![0; metadata.len() as usize];
        let read = input.read_exact(&mut bytes);
        checked(cancel)?;
        read.map_err(|_| Failure::Missing)?;
        return jpeg(bytes, edge, cancel);
    }
    raster(input, format, edge, cancel)
}

// Import already owns the exact bytes used for the digest. Reuse them
// rather than opening the staged copy, with the same limits as a preview.
pub(crate) fn load_bytes(
    bytes: Vec<u8>,
    edge: u32,
    cancel: &Arc<AtomicBool>,
) -> Result<Picture, Failure> {
    checked(cancel)?;
    if bytes.len() as u64 > FILE_LIMIT || edge == 0 || edge > PREVIEW_EDGE {
        return Err(Failure::TooLarge);
    }
    let format = image::guess_format(&bytes).map_err(|_| Failure::Corrupt)?;
    if format == ImageFormat::Jpeg {
        return jpeg(bytes, edge, cancel);
    }
    raster(io::Cursor::new(bytes), format, edge, cancel)
}

fn raster(
    input: impl BufRead + Seek,
    format: ImageFormat,
    edge: u32,
    cancel: &AtomicBool,
) -> Result<Picture, Failure> {
    if format == ImageFormat::Gif {
        return gif_cover::decode(input, edge, cancel);
    }
    if !matches!(
        format,
        ImageFormat::Png
            | ImageFormat::WebP
            | ImageFormat::Bmp
            | ImageFormat::Ico
            | ImageFormat::Tiff
    ) {
        return Err(Failure::Corrupt);
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(RAW_LIMIT);
    let mut reader = ImageReader::with_format(input, format);
    reader.limits(limits);
    let classify = |error: image::ImageError| match error {
        _ if cancel.load(Ordering::Relaxed) => Failure::Cancelled,
        image::ImageError::Limits(_) => Failure::TooLarge,
        _ => Failure::Corrupt,
    };
    let mut decoder = reader.into_decoder().map_err(classify)?;
    let (w, h) = decoder.dimensions();
    dimensions(w, h)?;
    if decoder.total_bytes() > RAW_LIMIT {
        return Err(Failure::TooLarge);
    }
    let orientation = decoder.orientation().map_err(classify)?;
    checked(cancel)?;
    let image = DynamicImage::from_decoder(decoder).map_err(classify)?;
    // Straight RGBA must be averaged by coverage before any upload edge
    // treatment. Keep JPEG, indexed GIF and other pixel formats unchanged.
    let image = match (image, reduced_size(w, h, edge)) {
        (DynamicImage::ImageRgba8(src), Some((tw, th))) => {
            DynamicImage::ImageRgba8(alpha_scale::thumbnail(src, tw, th, cancel)?)
        }
        (other, _) => other,
    };
    finish(image, (w, h), orientation, edge, false, cancel)
}

// A final reduction by at most 2 on each axis needs only one or two source
// pixels per axis per output pixel. Duplicate a single sample to get the same
// rounded box average in all four cases. Reuse the column boundaries per row.
// The destination advances no faster than the first source pixel, so we
// can release the original allocation's unused tail without a second frame.
fn reduce_bgra(
    src: RgbaImage,
    tw: u32,
    th: u32,
    cancel: &AtomicBool,
) -> Result<RgbaImage, Failure> {
    let (w, h) = src.dimensions();
    let columns: Vec<_> = (0..=tw).map(|x| (x * w).div_ceil(tw) as usize).collect();
    let mut bytes = src.into_raw();
    let pixels = bytes.as_chunks_mut::<4>().0;
    let mut dst = 0;
    for y in 0..th {
        if y % 32 == 0 {
            checked(cancel)?;
        }
        let top = ((y * h).div_ceil(th) * w) as usize;
        let bottom = ((((y + 1) * h).div_ceil(th) - 1) * w) as usize;
        for col in columns.windows(2) {
            let (l, r) = (col[0], col[1] - 1);
            let (a, b, c, d) = (
                pixels[top + l],
                pixels[top + r],
                pixels[bottom + l],
                pixels[bottom + r],
            );
            pixels[dst] = std::array::from_fn(|i| {
                ((u16::from(a[i]) + u16::from(b[i]) + u16::from(c[i]) + u16::from(d[i]) + 2) >> 2)
                    as u8
            });
            dst += 1;
        }
    }
    bytes.truncate(dst * 4);
    bytes.shrink_to_fit();
    RgbaImage::from_raw(tw, th, bytes).ok_or(Failure::Corrupt)
}

// Base the aspect ratio on the original dimensions. Reduced IDCT rounds
// both axes up and can otherwise add a pixel to a portrait or panorama.
fn reduced_size(w: u32, h: u32, edge: u32) -> Option<(u32, u32)> {
    let long = w.max(h);
    let fit = |n: u32| ((n * edge + long / 2) / long).max(1);
    (long > edge).then(|| (fit(w), fit(h)))
}

fn finish(
    mut image: DynamicImage,
    (w, h): (u32, u32),
    orientation: Orientation,
    edge: u32,
    native: bool,
    cancel: &AtomicBool,
) -> Result<Picture, Failure> {
    checked(cancel)?;
    if let Some((tw, th)) = reduced_size(w, h, edge)
        && (image.width() != tw || image.height() != th)
    {
        image = match image {
            DynamicImage::ImageRgba8(src)
                if native
                    && (tw..=tw * 2).contains(&src.width())
                    && (th..=th * 2).contains(&src.height()) =>
            {
                DynamicImage::ImageRgba8(reduce_bgra(src, tw, th, cancel)?)
            }
            other => other.thumbnail_exact(tw, th),
        };
    }
    checked(cancel)?;
    image.apply_orientation(orientation);
    let (width, height) = match orientation {
        Orientation::Rotate90
        | Orientation::Rotate270
        | Orientation::Rotate90FlipH
        | Orientation::Rotate270FlipH => (h, w),
        _ => (w, h),
    };
    let picture = if !native && image.has_alpha() {
        Picture::from_rgba(image.into_rgba8(), width, height)
    } else {
        // Native YCbCr JPEG decoding fills A with 255. For all other
        // alpha-less sources into_rgba8() supplies the same opaque channel.
        let mut bgra = image.into_rgba8();
        if !native {
            swap_rb(bgra.as_chunks_mut::<4>().0);
        }
        Picture {
            bgra,
            width,
            height,
            needs_alpha_edges: false,
        }
    };
    checked(cancel)?;
    Ok(picture)
}

pub(crate) fn thumbnail_only(ext: &str) -> bool {
    ["svg", "avif", "mp4", "webm", "mov", "m4v"]
        .iter()
        .any(|format| ext.eq_ignore_ascii_case(format))
}

/// Pick a stable long-edge tier using the size actually painted by GPUI.
/// Cover crops the longer axis, so the uncropped texture can exceed the box.
pub fn thumbnail_edge(width: u32, height: u32, w: f32, h: f32, cover: bool, dpi: f32) -> u32 {
    let longest = width.max(height);
    if longest <= THUMB_EDGE || width.min(height) == 0 || w.min(h) <= 0. || w.max(h) * dpi <= 128. {
        return THUMB_EDGE;
    }
    let (sx, sy) = (w / width as f32, h / height as f32);
    let fit = if cover { sx.max(sy) } else { sx.min(sy) };
    // Allow a few pixels of layout rounding near 256 before upgrading.
    if fit * longest as f32 * dpi > THUMB_EDGE as f32 + 8. {
        LARGE_THUMB_EDGE
    } else {
        THUMB_EDGE
    }
}

fn poster_only(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(thumbnail_only)
}

/// Only the existing thumbnail is eligible for the larger gallery tier.
/// A first request may fall back to a normal 256px decode. During an upgrade
/// the caller already has a usable image and passes no fallback.
pub fn large_thumbnail(
    thumb: &Path,
    fallback: Option<&Path>,
    cancel: &Arc<AtomicBool>,
) -> Result<Picture, Failure> {
    let result = load(thumb, None, LARGE_THUMB_EDGE, cancel);
    if let Err(error) = &result
        && *error != Failure::Cancelled
        && let Some(path) = fallback
        && !poster_only(path)
    {
        return load(path, None, THUMB_EDGE, cancel);
    }
    result
}

pub fn load(
    path: &Path,
    thumb: Option<&Path>,
    edge: u32,
    cancel: &Arc<AtomicBool>,
) -> Result<Picture, Failure> {
    checked(cancel)?;
    if edge == 0 || edge > PREVIEW_EDGE {
        return Err(Failure::TooLarge);
    }
    // Legacy web libraries retain raster posters for video and images that
    // the native decoder cannot open. Never try to play or load that original.
    if let Some(thumb) = thumb
        && poster_only(path)
    {
        return decode(thumb, edge, cancel);
    }
    if edge <= THUMB_EDGE
        && let Some(thumb) = thumb
    {
        match decode(thumb, edge, cancel) {
            Ok(image) => return Ok(image),
            Err(Failure::Cancelled) => return Err(Failure::Cancelled),
            Err(_) => {}
        }
    }
    decode(path, edge, cancel)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{
        Frame, Rgb, Rgba,
        codecs::{gif::GifEncoder, jpeg::JpegEncoder},
    };
    use std::{
        io::{Cursor, Write},
        path::PathBuf,
        sync::atomic::AtomicUsize,
        time::Instant,
    };

    pub(super) struct Input(pub(super) PathBuf);
    impl Input {
        pub(super) fn new(data: &[u8]) -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "qitu-decode-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            File::create_new(&path).unwrap().write_all(data).unwrap();
            Self(path)
        }
        pub(super) fn load(&self, edge: u32) -> Result<Picture, Failure> {
            load(&self.0, None, edge, &Arc::new(AtomicBool::new(false)))
        }
    }
    impl Drop for Input {
        fn drop(&mut self) {
            fs::remove_file(&self.0).unwrap();
        }
    }

    fn jpeg_bytes(w: u32, h: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        let pixels = RgbImage::from_fn(w, h, |x, _| {
            if x < w / 2 {
                Rgb([240, 30, 12])
            } else {
                Rgb([20, 220, 40])
            }
        });
        JpegEncoder::new_with_quality(&mut bytes, 94)
            .encode_image(&pixels)
            .unwrap();
        bytes
    }

    #[test]
    fn native_decode_never_undershoots_requested_long_side() {
        use JpegScale::*;
        for (long, expected) in [
            (2041, Some(Eighth)),
            (2040, Some(Quarter)),
            (1020, Some(ThreeEighths)),
            (680, Some(Half)),
            (511, Some(Half)),
            (510, None),
            (256, None),
        ] {
            assert_eq!(scale_for(long, 256), expected);
        }
        assert_eq!(scale_for(4032, 1280), Some(ThreeEighths));
        assert_eq!(scale_for(4032, 2048), None);
        let cancel = AtomicBool::new(false);
        let input = RgbaImage::from_fn(13, 9, |x, y| {
            Rgba([(x * 15) as u8, (y * 21) as u8, (x * y) as u8, 255])
        });
        for (w, h) in [(13, 9), (8, 5), (7, 9), (13, 5)] {
            assert_eq!(
                reduce_bgra(input.clone(), w, h, &cancel).unwrap(),
                image::imageops::thumbnail(&input, w, h)
            );
        }
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(reduce_bgra(input, 8, 5, &cancel), Err(Failure::Cancelled));
    }

    #[test]
    fn reduced_output_keeps_bgra_and_coded_geometry_after_exif() {
        let source = jpeg_bytes(257, 129);
        for (edge, expected) in [
            (32, (32, 16)),
            (64, (64, 32)),
            (96, (96, 48)),
            (128, (128, 64)),
            (256, (256, 128)),
            (4096, (257, 129)),
        ] {
            let output = Input::new(&source).load(edge).unwrap();
            assert_eq!((output.width, output.height), (257, 129));
            assert_eq!(output.bgra.dimensions(), expected);
            assert!(!output.needs_alpha_edges);
            assert!(output.bgra.pixels().all(|p| p[3] == 255));
            let [b, g, r, a] = output.bgra[(3, 3)].0;
            assert!(r > 215 && g < 55 && b < 35 && a == 255, "{r} {g} {b} {a}");
        }
        let mut exif = b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
        exif.extend([6, 0, 0, 0, 0, 0, 0, 0]);
        let mut rotated = vec![255, 216, 255, 225];
        rotated.extend(((exif.len() + 2) as u16).to_be_bytes());
        rotated.extend(exif);
        rotated.extend(&source[2..]);
        let image = Input::new(&rotated).load(64).unwrap();
        assert_eq!((image.width, image.height), (129, 257));
        assert_eq!(image.bgra.dimensions(), (32, 64));
        assert!(image.bgra[(3, 3)].0[2] > 215);
        assert!(image.bgra[(3, 60)].0[1] > 195);
    }

    #[test]
    fn two_scan_progressive_grayscale_decodes_at_full_and_reduced_sizes() {
        // 16 gray blocks, one DC scan followed by an all-zero AC scan.
        let mut data = vec![255, 216, 255, 219, 0, 67, 0];
        data.extend([1; 64]);
        data.extend([
            255, 194, 0, 11, 8, 0, 32, 0, 32, 1, 1, 17, 0, 255, 196, 0, 38,
        ]);
        for class in [0, 16] {
            data.extend([class, 1]);
            data.extend([0; 16]);
        }
        for (start, end) in [(0, 0), (1, 63)] {
            data.extend([255, 218, 0, 8, 1, 1, 0, start, end, 0, 0, 0]);
        }
        data.extend([255, 217]);
        let input = Input::new(&data);
        for edge in [4, 8, 16, 32] {
            let image = input.load(edge).unwrap();
            assert_eq!(image.bgra.dimensions(), (edge, edge));
            assert!(!image.needs_alpha_edges);
            assert!(image.bgra.pixels().all(|p| p.0 == [128, 128, 128, 255]));
        }
    }

    #[test]
    fn edge_hint_follows_actual_png_and_webp_pixels_after_resizing() {
        let pixels = RgbaImage::from_fn(4, 2, |x, _| {
            Rgba([12, 91, 122, [0, 128, 1, 255][x as usize]])
        });
        for format in [ImageFormat::Png, ImageFormat::WebP] {
            let mut bytes = Cursor::new(Vec::new());
            pixels.write_to(&mut bytes, format).unwrap();
            let source = Input::new(bytes.get_ref());
            let image = source.load(THUMB_EDGE).unwrap();
            assert!(image.needs_alpha_edges);
            assert_eq!(image.bgra[(0, 0)][3], 0);
            assert_eq!(image.bgra[(1, 0)].0, [122, 91, 12, 128]);
            // Both output cells contain a visible texel. Varying nonzero
            // alpha alone does not require edge extension.
            let reduced = source.load(2).unwrap();
            assert!(!reduced.needs_alpha_edges);
            assert_eq!(reduced.bgra.dimensions(), (2, 1));
            assert!(reduced.bgra.pixels().all(|p| p[3] > 0));
        }
    }

    #[test]
    fn preserves_png_alpha_gif_first_frame_and_thumbnail_fallback() {
        let mut png = Cursor::new(Vec::new());
        let pixels = RgbaImage::from_pixel(7, 6, Rgba([12, 91, 122, 155]));
        pixels.write_to(&mut png, ImageFormat::Png).unwrap();
        let original = Input::new(&png.into_inner());
        let bad = Input::new(b"invalid");
        let mut gif = Vec::new();
        {
            let mut encoder = GifEncoder::new(&mut gif);
            for v in [60, 189] {
                encoder
                    .encode_frame(Frame::new(RgbaImage::from_pixel(
                        3,
                        2,
                        Rgba([v, 0, 10, 255]),
                    )))
                    .unwrap();
            }
        }
        let thumb = Input::new(&gif);
        let cancel = Arc::new(AtomicBool::new(false));
        let get = |path: &Input, edge| load(&original.0, Some(&path.0), edge, &cancel).unwrap();
        assert_eq!(get(&bad, THUMB_EDGE).bgra[(0, 0)].0, [122, 91, 12, 155]);
        assert_eq!(get(&thumb, THUMB_EDGE).bgra[(0, 0)].0, [10, 0, 60, 255]);
        assert_eq!(get(&thumb, 1280).bgra.dimensions(), (7, 6));
    }

    #[test]
    fn gallery_tiers_follow_painted_size_including_dpi_and_cover() {
        let edge = |w, h, cover, dpi| thumbnail_edge(1200, 600, w, h, cover, dpi);
        assert_eq!(edge(48., 48., true, 2.), THUMB_EDGE);
        assert_eq!(edge(210., 140., false, 1.), THUMB_EDGE);
        assert_eq!(edge(328., 328., true, 1.25), LARGE_THUMB_EDGE);
        assert_eq!(edge(170., 150., false, 2.), LARGE_THUMB_EDGE);
        assert_eq!(edge(220., 220., false, 1.), THUMB_EDGE);
        assert_eq!(edge(220., 220., true, 1.), LARGE_THUMB_EDGE);
        assert_eq!(edge(260., 140., false, 1.), THUMB_EDGE);
        assert_eq!(thumbnail_edge(256, 128, 800., 640., true, 2.), THUMB_EDGE);
        assert_eq!(thumbnail_edge(0, 320, 512., 512., true, 1.), THUMB_EDGE);
        assert_eq!(thumbnail_edge(1500, 100, 48., 48., true, 2.), THUMB_EDGE);
        assert_eq!(
            thumbnail_edge(800, 1800, 256., 148., false, 1.25),
            THUMB_EDGE
        );
    }

    #[test]
    fn large_gallery_reads_only_the_webp_and_falls_back_at_the_regular_tier() {
        let mut data = Cursor::new(Vec::new());
        let pixels = RgbaImage::from_fn(512, 320, |x, _| {
            Rgba([if x.is_multiple_of(2) { 255 } else { 0 }, 64, 33, 255])
        });
        pixels.write_to(&mut data, ImageFormat::WebP).unwrap();
        let thumb = Input::new(data.get_ref());
        let missing = thumb.0.with_extension("jpg");
        let bad = Input::new(b"corrupt");
        let original = Input::new(&jpeg_bytes(1024, 768));
        let cancel = Arc::new(AtomicBool::new(false));
        let high = large_thumbnail(&thumb.0, Some(&missing), &cancel).unwrap();
        assert!(!high.needs_alpha_edges);
        assert_eq!(high.bgra.dimensions(), (512, 320));
        assert_eq!(high.bgra[(0, 0)].0, [33, 64, 255, 255]);
        assert_eq!(high.bgra[(1, 0)].0, [33, 64, 0, 255]);
        let low = load(&missing, Some(&thumb.0), THUMB_EDGE, &cancel).unwrap();
        assert_eq!(low.bgra.dimensions(), (256, 160));
        for path in [&missing, &bad.0] {
            let fallback = large_thumbnail(path, Some(&original.0), &cancel).unwrap();
            assert_eq!(fallback.bgra.dimensions(), (256, 192));
            assert!(large_thumbnail(path, None, &cancel).is_err());
        }
        assert_eq!(
            large_thumbnail(&bad.0, Some(&missing.with_extension("mp4")), &cancel).unwrap_err(),
            Failure::Corrupt
        );
        let preview = load(&original.0, Some(&thumb.0), 1280, &cancel).unwrap();
        assert_eq!(preview.bgra.dimensions(), (1024, 768));
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(
            large_thumbnail(&thumb.0, Some(&original.0), &cancel).unwrap_err(),
            Failure::Cancelled
        );
    }

    #[test]
    fn web_posters_are_available_at_their_full_size_even_for_an_offline_original() {
        let thumb = Input::new(&jpeg_bytes(512, 320));
        let token = Arc::new(AtomicBool::new(false));
        for ext in ["mp4", "webm", "mov", "m4v", "SVG", "avif"] {
            let original = thumb.0.with_extension(ext);
            let image = load(&original, Some(&thumb.0), 1280, &token).unwrap();
            assert_eq!(image.bgra.dimensions(), (512, 320));
            assert_eq!(
                load(&original, Some(&thumb.0), THUMB_EDGE, &token)
                    .unwrap()
                    .bgra
                    .width(),
                256
            );
        }
        assert_eq!(
            load(&thumb.0.with_extension("png"), Some(&thumb.0), 1280, &token).unwrap_err(),
            Failure::Missing
        );
    }

    #[test]
    fn import_bytes_match_disk_decode_and_obey_cancellation() {
        let bytes = jpeg_bytes(349, 239);
        let token = Arc::new(AtomicBool::new(false));
        let disk = Input::new(&bytes).load(128).unwrap();
        let memory = load_bytes(bytes.clone(), 128, &token).unwrap();
        assert_eq!((disk.width, disk.height), (memory.width, memory.height));
        assert_eq!(disk.bgra, memory.bgra);
        assert_eq!(
            load_bytes(vec![], 128, &token).unwrap_err(),
            Failure::Corrupt
        );
        assert_eq!(
            load_bytes(bytes.clone(), 0, &token).unwrap_err(),
            Failure::TooLarge
        );
        token.store(true, Ordering::Relaxed);
        assert_eq!(
            load_bytes(bytes, 128, &token).unwrap_err(),
            Failure::Cancelled
        );
    }

    #[test]
    fn malformed_or_oversized_input_is_rejected_before_allocating_pixels() {
        assert!(dimensions(5000, 4000).is_ok());
        assert_eq!(dimensions(0, 1), Err(Failure::Corrupt));
        let mut data = jpeg_bytes(32, 32);
        let pos = data.windows(2).position(|b| b == [255, 192]).unwrap();
        let input = Input::new(&data[..pos + 4]);
        assert_eq!(input.load(256).unwrap_err(), Failure::Corrupt);
        assert_eq!(
            Input::new(&data[..data.len() - 24]).load(8).unwrap_err(),
            Failure::Corrupt
        );
        assert_eq!(input.load(0).unwrap_err(), Failure::TooLarge);
        assert_eq!(input.load(4097).unwrap_err(), Failure::TooLarge);
        for (w, h) in [(5001u16, 4000u16), (16385, 10)] {
            data[pos + 5..pos + 7].copy_from_slice(&h.to_be_bytes());
            data[pos + 7..pos + 9].copy_from_slice(&w.to_be_bytes());
            assert_eq!(
                Input::new(&data).load(THUMB_EDGE).unwrap_err(),
                Failure::TooLarge
            );
        }
        File::create(&input.0)
            .unwrap()
            .set_len(FILE_LIMIT + 1)
            .unwrap();
        assert_eq!(input.load(256).unwrap_err(), Failure::TooLarge);
        let cancelled = Arc::new(AtomicBool::new(true));
        assert_eq!(
            load(&input.0, Some(&input.0), 256, &cancelled).unwrap_err(),
            Failure::Cancelled
        );
    }

    #[test]
    #[ignore = "cargo test --release --lib benchmark_jpeg -- --ignored --nocapture"]
    fn benchmark_jpeg() {
        let mut data = Vec::new();
        {
            let pixels = RgbImage::from_fn(4032, 3024, |x, y| {
                Rgb([
                    (x / 8) as u8,
                    (y / 6) as u8,
                    ((x * 37 + y * 29) ^ (x * y)) as u8,
                ])
            });
            JpegEncoder::new_with_quality(&mut data, 90)
                .encode_image(&pixels)
                .unwrap();
        }
        let file = Input::new(&data);
        for edge in [256, 1280, 2048] {
            for optimized in [false, true] {
                let mut times = Vec::new();
                for _ in 0..5 {
                    let start = Instant::now();
                    let pixels = if optimized {
                        file.load(edge).unwrap().bgra
                    } else {
                        let mut decoder = ImageReader::open(&file.0)
                            .unwrap()
                            .with_guessed_format()
                            .unwrap()
                            .into_decoder()
                            .unwrap();
                        let orientation = decoder.orientation().unwrap();
                        let mut image = DynamicImage::from_decoder(decoder).unwrap();
                        image.apply_orientation(orientation);
                        let mut bytes = image.thumbnail(edge, edge).into_rgba8();
                        for pixel in bytes.as_chunks_mut::<4>().0 {
                            pixel.swap(0, 2);
                        }
                        bytes
                    };
                    assert_eq!(pixels.dimensions(), (edge, edge * 3 / 4));
                    std::hint::black_box(pixels);
                    times.push(start.elapsed());
                }
                times.sort_unstable();
                eprintln!(
                    "4032×3024 → {edge}px, optimized={optimized}, median {:?}/image",
                    times[2]
                );
            }
        }
    }
}
