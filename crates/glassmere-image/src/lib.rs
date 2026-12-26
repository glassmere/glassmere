//! Decoding for `glassmere_scene::Image`: PNG, JPEG, WebP and GIF through the
//! `image` crate, animated GIF, WebP and APNG as animated images, SVG through
//! `resvg`, and a [`Loader`] that decodes files on a background thread.
//!
//! # Limits
//!
//! Image files are untrusted input, so decoding is bounded, and a file over a
//! limit is an `Err`:
//!
//! - A file read by [`load`] or the [`Loader`] is at most 256 MiB.
//! - A raster image (and each frame of an animation) is at most 16384 pixels
//!   along a side, and its decoded pixels, counted as at least 4 bytes each,
//!   take at most 256 MiB, so the biggest square picture is 8192 by 8192.
//! - An SVG file is at most 16 MiB, and its elements nest at most 32 levels
//!   deep, because the parser and the converter recurse once per level and a
//!   stack overflow aborts the process. An entity that holds markup counts as
//!   too deep. An element counts what it uses as nested in it: a pattern,
//!   mask, clip path, filter or marker that it names in an attribute, in
//!   `style` or in a style sheet, or by inheriting a `fill`, `stroke` or
//!   marker, the target of a `use` or `feImage`, and an SVG in an image, so
//!   patterns that fill a shape with the next one are about 15 deep, and
//!   masks on masks about 30. A cycle of references is cut where it closes,
//!   and an `href` chain of patterns, gradients or filters is not counted,
//!   since it takes no stack. Style sheets that would take seconds to apply,
//!   such as 50000 rules for each of 50000 elements, are an error as well,
//!   and so is an SVG that would take more than about ten seconds to parse or
//!   to convert, going by an estimate that leaves out the search for missing
//!   characters in other fonts: one that uses a long path tens of thousands of
//!   times, say. A vector image is rasterized at up to the same side and byte
//!   limits; a larger request gets no pixels, and the renderers draw nothing
//!   for it.
//! - An animation is kept only while its frames add up to 32 MiB; past that
//!   it is its first frame, as a still image.
//! - An SVG shows only the images it holds as `data:` URLs. A file or an
//!   address that it names is never read, and draws nothing, and so does a
//!   raster image over the limits of a raster file.
//! - A decoder that panics on a damaged file gives an `Err` for that file, and
//!   the [`Loader`] goes on with the next one.
#![warn(missing_docs)]

mod references;
mod styles;

use glassmere_scene::{Image, ImageFrame, Size, VectorImage};
use image::{DynamicImage, ImageBuffer};
use moxcms::{ColorProfile, DataColorSpace, Layout, TransformExecutor, TransformOptions};
use resvg::{tiny_skia, usvg};
use std::collections::HashMap;
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;
use styles::Steps;

/// An animation keeps every frame decoded, premultiplied, so it is kept only
/// while the frames add up to this many bytes (a 480 by 270 GIF keeps up to
/// 64 of them). A longer one shows its first frame, as a still image.
const MAX_ANIMATION_BYTES: usize = 32 << 20;
/// The longest side, in pixels, of a decoded image or a rasterized SVG.
const MAX_IMAGE_SIDE: u32 = 16_384;
/// The most bytes a decoded image, a rasterized SVG or an image file may take.
const MAX_IMAGE_BYTES: u64 = 256 << 20;
/// The largest SVG file that is parsed.
const MAX_SVG_BYTES: usize = 16 << 20;
/// The deepest element nesting of an SVG file that is parsed, counting what an
/// element uses as nested in it (see the `references` module). The XML parser
/// and the converter recurse once per level, and a stack overflow aborts the
/// process, so this stays well under the levels that overflow a stack in a
/// build with unoptimized dependencies: 70 on 1 MiB (a Windows main thread)
/// and 146 on the 2 MiB of the loader thread for the parser, and about 150 and
/// 300 for the converter in a chain of patterns.
const MAX_SVG_DEPTH: u32 = 32;
/// The most fallback fonts that are remembered. A document can ask for a
/// million characters, so the memory starts over when it is full, which is far
/// more characters than honest documents look for.
const MAX_FALLBACKS: usize = 4096;

/// Why an image could not be loaded or decoded.
#[derive(Debug)]
#[non_exhaustive]
pub enum ImageError {
    /// The file could not be opened or read.
    Io(std::io::Error),
    /// The file or the picture is over a limit in the [crate docs](crate); the
    /// text says which.
    TooLarge(String),
    /// The raster decoder rejected the bytes.
    Decode(Box<dyn Error + Send + Sync>),
    /// The bytes are not a raster format, and the SVG parser rejected them too.
    Svg(Box<dyn Error + Send + Sync>),
    /// A decoder panicked on the bytes.
    Panicked,
    /// The image has no pixels.
    Empty,
    /// [`load`] failed on this file; `source` is why.
    File {
        /// The file that was asked for.
        path: PathBuf,
        /// What went wrong with it.
        source: Box<ImageError>,
    },
}

impl fmt::Display for ImageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(f),
            Self::TooLarge(text) => f.write_str(text),
            Self::Decode(error) => error.fmt(f),
            Self::Svg(error) => write!(f, "not a supported image: {error}"),
            Self::Panicked => f.write_str("the image decoder panicked"),
            Self::Empty => f.write_str("empty image"),
            Self::File { path, source } => write!(f, "{}: {source}", path.display()),
        }
    }
}

impl Error for ImageError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Decode(error) | Self::Svg(error) => Some(error.as_ref()),
            Self::File { source, .. } => Some(source.as_ref()),
            Self::TooLarge(_) | Self::Panicked | Self::Empty => None,
        }
    }
}

/// The decoder limits for every raster format.
fn limits() -> image::Limits {
    let mut limits = image::Limits::no_limits();
    limits.max_image_width = Some(MAX_IMAGE_SIDE);
    limits.max_image_height = Some(MAX_IMAGE_SIDE);
    limits.max_alloc = Some(MAX_IMAGE_BYTES);
    limits
}

/// Whether `width` by `height` pixels of `bytes_per_pixel` bytes are within
/// the side and byte limits.
fn fits(width: u32, height: u32, bytes_per_pixel: u64) -> bool {
    width <= MAX_IMAGE_SIDE
        && height <= MAX_IMAGE_SIDE
        && u64::from(width) * u64::from(height) * bytes_per_pixel <= MAX_IMAGE_BYTES
}

/// Decodes an image file's bytes. The format is detected from the content;
/// anything that is not a known raster format is tried as SVG.
///
/// An animated GIF, WebP or APNG becomes an animated image (`Image::animated`)
/// with every frame composited to the full picture, its delays and its loop
/// count. A frame that asks for 10 ms or less lasts 100 ms. An
/// animation that does not fit in 32 MiB of decoded frames, or fails to decode
/// whole, is the still image of its first frame.
///
/// # Errors
///
/// An image over the limits in the [crate docs](crate), or one a decoder
/// panics on, is an [`ImageError`].
pub fn decode(bytes: &[u8]) -> Result<Image, ImageError> {
    guarded(|| match image::guess_format(bytes) {
        Ok(format) => animation(bytes, format).map_or_else(|| raster(bytes), Ok),
        Err(_) => svg(bytes),
    })
}

/// Runs a decoder, and a panic in it is an `Err`: the bytes are untrusted, and
/// a decoder that panics on them must not take the caller, or the loader
/// thread, down.
fn guarded(
    decoder: impl FnOnce() -> Result<Image, ImageError> + std::panic::UnwindSafe,
) -> Result<Image, ImageError> {
    std::panic::catch_unwind(decoder).unwrap_or_else(|_| Err(ImageError::Panicked))
}

/// Reads and decodes a file; errors name the path.
///
/// # Errors
///
/// Returns [`ImageError::File`], with the path and the reason, when the file
/// cannot be read or decoded.
pub fn load(path: &Path) -> Result<Image, ImageError> {
    load_with(path, decode)
}

fn load_with(
    path: &Path,
    decode: impl FnOnce(&[u8]) -> Result<Image, ImageError>,
) -> Result<Image, ImageError> {
    read(path)
        .and_then(|bytes| decode(&bytes))
        .map_err(|error| ImageError::File {
            path: path.to_owned(),
            source: Box::new(error),
        })
}

/// Reads a file, but not past the byte limit: a video or a disk image handed
/// over as a picture must be an `Err`, not an allocation that aborts.
fn read(path: &Path) -> Result<Vec<u8>, ImageError> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(MAX_IMAGE_BYTES + 1).read_to_end(&mut bytes))
        .map_err(ImageError::Io)?;
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err(ImageError::TooLarge(format!(
            "file is too large (over {} MiB)",
            MAX_IMAGE_BYTES >> 20
        )));
    }
    Ok(bytes)
}

fn raster(bytes: &[u8]) -> Result<Image, ImageError> {
    use image::ImageDecoder;
    let text = |error: image::ImageError| match error {
        image::ImageError::Limits(_) => {
            ImageError::TooLarge(format!("image is too large: {error}"))
        }
        error => ImageError::Decode(Box::new(error)),
    };
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(ImageError::Io)?;
    reader.limits(limits());
    let mut decoder = reader.into_decoder().map_err(text)?;
    // `from_decoder` allocates the whole output without looking at `max_alloc`,
    // and the RGBA copy below is a second buffer.
    let (width, height) = decoder.dimensions();
    let bytes_per_pixel = u64::from(decoder.color_type().bytes_per_pixel()).max(4);
    if !fits(width, height, bytes_per_pixel) {
        return Err(ImageError::TooLarge(format!(
            "image is too large ({width} by {height} pixels)"
        )));
    }
    // Cameras store rotation as metadata instead of rotating the pixels.
    let orientation = decoder.orientation().map_err(text)?;
    // A profile that cannot be read counts as none.
    let profile = decoder.icc_profile().ok().flatten();
    let mut decoded = DynamicImage::from_decoder(decoder).map_err(text)?;
    if let Some(converted) = profile.and_then(|icc| to_srgb(&decoded, &icc)) {
        decoded = converted;
    }
    decoded.apply_orientation(orientation);
    let rgba = decoded.into_rgba8();
    let (width, height) = rgba.dimensions();
    Image::from_rgba8(width, height, rgba.into_raw()).ok_or(ImageError::Empty)
}

/// Converts pixels decoded in the embedded ICC profile `icc` to sRGB. `None`
/// keeps them as they are: the profile is unreadable, is neither RGB nor grey
/// (CMYK files arrive as RGB without it), or already behaves as sRGB.
fn to_srgb(image: &DynamicImage, icc: &[u8]) -> Option<DynamicImage> {
    // The profile is untrusted input; a panic in parsing it must not end the
    // loader thread.
    std::panic::catch_unwind(|| convert(image, icc))
        .ok()
        .flatten()
}

fn convert(image: &DynamicImage, icc: &[u8]) -> Option<DynamicImage> {
    let source = ColorProfile::new_from_slice(icc).ok()?;
    let grey = match source.color_space {
        DataColorSpace::Rgb => false,
        DataColorSpace::Gray => true,
        _ => return None,
    };
    if grey && image.color().has_color() {
        return None;
    }
    let srgb = ColorProfile::new_srgb();
    let options = TransformOptions::default();
    let layout = if grey {
        Layout::GrayAlpha
    } else {
        Layout::Rgba
    };
    let transform = source
        .create_transform_8bit(layout, &srgb, Layout::Rgba, options)
        .ok()?;
    if behaves_as_srgb(&*transform, layout) {
        return None;
    }
    let (width, height) = (image.width(), image.height());
    let wide = matches!(
        image,
        DynamicImage::ImageLuma16(_)
            | DynamicImage::ImageLumaA16(_)
            | DynamicImage::ImageRgb16(_)
            | DynamicImage::ImageRgba16(_)
    );
    // Alpha passes through the transform untouched.
    if wide {
        // 16-bit files convert before they are reduced to 8 bits.
        let transform = source
            .create_transform_16bit(layout, &srgb, Layout::Rgba, options)
            .ok()?;
        let samples = if grey {
            image.to_luma_alpha16().into_raw()
        } else {
            image.to_rgba16().into_raw()
        };
        let converted = transformed(&*transform, &samples, layout.channels())?;
        Some(DynamicImage::ImageRgba16(ImageBuffer::from_raw(
            width, height, converted,
        )?))
    } else {
        let samples = if grey {
            image.to_luma_alpha8().into_raw()
        } else {
            image.to_rgba8().into_raw()
        };
        let converted = transformed(&*transform, &samples, layout.channels())?;
        Some(DynamicImage::ImageRgba8(ImageBuffer::from_raw(
            width, height, converted,
        )?))
    }
}

/// Runs `samples` with `channels` per pixel through `transform` into RGBA.
fn transformed<T: Copy + Default>(
    transform: &dyn TransformExecutor<T>,
    samples: &[T],
    channels: usize,
) -> Option<Vec<T>> {
    let mut converted = vec![T::default(); samples.len() / channels * 4];
    transform.transform(samples, &mut converted).ok()?;
    Some(converted)
}

/// Whether the transform keeps a spread of colours within one code of where
/// they were, as every sRGB profile does. Those images skip the conversion
/// and stay byte for byte as decoded.
fn behaves_as_srgb(transform: &dyn TransformExecutor<u8>, layout: Layout) -> bool {
    const LEVELS: [u8; 5] = [0, 64, 128, 192, 255];
    let grey = layout == Layout::GrayAlpha;
    let mut colours = Vec::new();
    if grey {
        colours.extend(LEVELS.map(|level| [level; 3]));
    } else {
        for r in LEVELS {
            for g in LEVELS {
                colours.extend(LEVELS.map(|b| [r, g, b]));
            }
        }
    }
    let mut samples = Vec::new();
    let mut expected = Vec::new();
    for [r, g, b] in colours {
        if grey {
            samples.extend([r, 255]);
        } else {
            samples.extend([r, g, b, 255]);
        }
        expected.extend([r, g, b, 255]);
    }
    transformed(transform, &samples, layout.channels()).is_some_and(|actual| {
        actual
            .iter()
            .zip(&expected)
            .all(|(actual, expected)| actual.abs_diff(*expected) <= 1)
    })
}

/// Whether two frames of `width` by `height` pixels, 4 bytes each, are within
/// the animation limit. The side limit has rejected a size that could overflow
/// by the time this is asked, but the sum does not rely on that.
fn animation_fits(width: u32, height: u32) -> bool {
    (u64::from(width) * u64::from(height))
        .checked_mul(8)
        .is_some_and(|bytes| bytes <= MAX_ANIMATION_BYTES as u64)
}

/// The whole animation of a GIF, WebP or APNG. `None` for anything else, for
/// a single frame (the still path decodes those) and for one that fails or is
/// too big to keep.
fn animation(bytes: &[u8], format: image::ImageFormat) -> Option<Image> {
    use image::codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder};
    use image::{ImageDecoder, ImageFormat};
    // These decoders start without the limits `ImageReader` applies, and a
    // picture too big for two of its frames cannot be kept anyway.
    // Also returns what the frames are turned and converted by.
    fn bounded(decoder: &mut impl ImageDecoder) -> Option<Metadata> {
        decoder.set_limits(limits()).ok()?;
        let (width, height) = decoder.dimensions();
        animation_fits(width, height).then_some(())?;
        // Metadata that cannot be read must not cost the animation.
        Some((
            decoder
                .orientation()
                .unwrap_or(image::metadata::Orientation::NoTransforms),
            decoder.icc_profile().ok().flatten(),
        ))
    }
    let input = std::io::Cursor::new(bytes);
    match format {
        ImageFormat::Gif => {
            let mut decoder = GifDecoder::new(input).ok()?;
            let metadata = bounded(&mut decoder)?;
            // A GIF counts the repeats after the first play.
            frames(decoder, 1, metadata)
        }
        ImageFormat::WebP => {
            let mut decoder = WebPDecoder::new(input).ok()?;
            let metadata = bounded(&mut decoder)?;
            if decoder.has_animation() {
                frames(decoder, 0, metadata)
            } else {
                None
            }
        }
        ImageFormat::Png => {
            let mut decoder = PngDecoder::new(input).ok()?;
            let metadata = bounded(&mut decoder)?;
            if decoder.is_apng().ok()? {
                frames(decoder.apng().ok()?, 0, metadata)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// The orientation and the ICC profile of an animation.
type Metadata = (image::metadata::Orientation, Option<Vec<u8>>);

/// Decodes frames until they add up past the cap. `plays_added` is how many
/// plays the format's loop count leaves out.
fn frames<'a>(
    decoder: impl image::AnimationDecoder<'a>,
    plays_added: u32,
    (orientation, mut profile): Metadata,
) -> Option<Image> {
    use image::metadata::LoopCount;
    let loops = match decoder.loop_count() {
        LoopCount::Infinite => None,
        LoopCount::Finite(plays) => Some(plays.checked_add(plays_added)?),
    };
    let mut bytes = 0;
    let mut frames = Vec::new();
    for frame in decoder.into_frames() {
        let frame = frame.ok()?;
        let delay = Duration::from(frame.delay());
        // Browsers give a frame that asks for next to nothing a tenth of a
        // second, which also keeps a file from asking for a redraw per tick.
        let delay = if delay <= Duration::from_millis(10) {
            Duration::from_millis(100)
        } else {
            delay
        };
        let buffer = frame.into_buffer();
        bytes += buffer.as_raw().len();
        if bytes > MAX_ANIMATION_BYTES {
            return None;
        }
        let mut picture = DynamicImage::ImageRgba8(buffer);
        if let Some(icc) = &profile {
            match to_srgb(&picture, icc) {
                Some(converted) => picture = converted,
                // No frame needs it if this one does not.
                None => profile = None,
            }
        }
        picture.apply_orientation(orientation);
        let buffer = picture.into_rgba8();
        let (width, height) = buffer.dimensions();
        let image = Image::from_rgba8(width, height, buffer.into_raw())?;
        frames.push(ImageFrame { image, delay });
    }
    if frames.len() < 2 {
        return None;
    }
    Image::animated(frames, loops)
}

struct Svg(usvg::Tree);

impl VectorImage for Svg {
    fn size(&self) -> Size {
        Size::new(self.0.size().width(), self.0.size().height())
    }

    fn rasterize(&self, width: u32, height: u32) -> Vec<u8> {
        // No pixels at all: the renderers draw nothing for a buffer of the
        // wrong size.
        if !fits(width, height, 4) {
            return Vec::new();
        }
        let Some(mut pixmap) = tiny_skia::Pixmap::new(width, height) else {
            return Vec::new();
        };
        let size = self.0.size();
        let scale = tiny_skia::Transform::from_scale(
            width as f32 / size.width(),
            height as f32 / size.height(),
        );
        resvg::render(&self.0, scale, &mut pixmap.as_mut());
        // tiny-skia pixmaps are premultiplied RGBA8, which is what scenes hold.
        pixmap.take()
    }
}

/// The answers to `select_fallback`: the character and the fonts already used,
/// and the font found for it, if any.
type Fallbacks = HashMap<(char, Vec<usvg::FontKey>), Option<usvg::FontKey>>;

/// A font resolver that searches for the fallback of a character once. `usvg`
/// asks for every text that needs one, and its resolver opens the font files
/// one by one each time, which takes seconds for a few hundred texts.
struct Remembered<R> {
    fonts: R,
    fallbacks: Mutex<Fallbacks>,
}

impl<R> Remembered<R> {
    fn new(fonts: R) -> Self {
        Self {
            fonts,
            fallbacks: Mutex::default(),
        }
    }

    /// The map only ever holds whole answers, so it is good after a panic too.
    fn fallbacks(&self) -> MutexGuard<'_, Fallbacks> {
        self.fallbacks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl<R: usvg::FontResolver> usvg::FontResolver for Remembered<R> {
    fn select_font(&self, font: &usvg::Font) -> Option<usvg::FontKey> {
        self.fonts.select_font(font)
    }

    // `font` is not in the key: `usvg::FontdbResolver` takes the style to match
    // from the first of `used`.
    fn select_fallback(
        &self,
        c: char,
        font: &usvg::Font,
        used: &[usvg::FontKey],
    ) -> Option<usvg::FontKey> {
        let key = (c, used.to_vec());
        if let Some(&answer) = self.fallbacks().get(&key) {
            return answer;
        }
        // Not under the lock: a thread that asks at the same time searches too,
        // and neither waits for the other.
        let answer = self.fonts.select_fallback(c, font, used);
        let mut fallbacks = self.fallbacks();
        if fallbacks.len() >= MAX_FALLBACKS {
            fallbacks.clear();
        }
        fallbacks.insert(key, answer);
        answer
    }

    // `usvg` loads a face once for each document, so this is not remembered.
    fn load(&self, key: usvg::FontKey) -> Option<usvg::FontData> {
        self.fonts.load(key)
    }
}

fn svg(bytes: &[u8]) -> Result<Image, ImageError> {
    // The system fonts are scanned once, when the first SVG text asks for a
    // font; icons never pay for it. Bundle a font database here if apps need
    // identical SVG text on every machine.
    static FONTS: LazyLock<Remembered<usvg::FontdbResolver>> =
        LazyLock::new(|| Remembered::new(usvg::FontdbResolver::system()));
    if bytes.len() > MAX_SVG_BYTES {
        return Err(ImageError::TooLarge(format!(
            "not a supported image: an SVG file is at most {} MiB",
            MAX_SVG_BYTES >> 20
        )));
    }
    // The `svgz` feature of `resvg` is off, and `usvg` says so for a gzip file.
    if bytes.starts_with(&[0x1f, 0x8b]) {
        return Err(ImageError::Svg(Box::new(
            usvg::Error::SvgzFeatureNotEnabled,
        )));
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| ImageError::Svg(Box::new(usvg::Error::NotAnUtf8Str)))?;
    let steps = Steps::new();
    let mut styled = None;
    let (xml, levels) = parse_checked(text, &mut styled, &steps, 1, MAX_SVG_DEPTH)?;
    // An SVG in an `<image>` is converted by `usvg` inside the conversion of the
    // one around it, so it gets the same checks, and the levels of the SVGs
    // around it count against it.
    let held = AtomicU32::new(levels);
    let refused = OnceLock::new();
    let default = usvg::ImageHrefResolver::default_data_resolver();
    let image_href = usvg::ImageHrefResolver {
        resolve_data: Box::new(|mime, data, options, resolvers| {
            // The file is refused, so no more of it is worth any work.
            if refused.get().is_some() {
                return None;
            }
            if let Ok(text) = std::str::from_utf8(&data) {
                let left = MAX_SVG_DEPTH.saturating_sub(held.load(Ordering::Relaxed));
                let mut styled = None;
                // `usvg` parses it once more after the check, so it pays for two.
                match parse_checked(text, &mut styled, &steps, 2, left).map(|(_, own)| own) {
                    Ok(own) => {
                        held.fetch_add(own, Ordering::Relaxed);
                        let data = styled.map_or(data, |text| Arc::new(text.into_bytes()));
                        let image = default(mime, data, options, resolvers);
                        held.fetch_sub(own, Ordering::Relaxed);
                        return image;
                    }
                    Err(error @ ImageError::TooLarge(_)) => {
                        refused.get_or_init(|| error);
                        return None;
                    }
                    // Not an SVG, or not one `usvg` takes: it decides.
                    Err(_) => {}
                }
            }
            // `resvg` decodes a raster image when it draws it, with no limit.
            match default(mime, data, options, resolvers) {
                Some(
                    usvg::ImageKind::JPEG(data)
                    | usvg::ImageKind::PNG(data)
                    | usvg::ImageKind::GIF(data)
                    | usvg::ImageKind::WEBP(data),
                ) if !embedded_fits(&data) => None,
                image => image,
            }
        }),
        // An SVG is untrusted: what it names outside itself is never read.
        resolve_string: Box::new(|_, _, _| None),
    };
    let resolvers = usvg::Resolvers {
        image_href,
        font: &*FONTS,
    };
    // The same depth for what a `<use>` chain expands to.
    let options = usvg::Options {
        max_depth: MAX_SVG_DEPTH,
        ..usvg::Options::default()
    };
    let tree = usvg::Tree::from_xmltree(&xml, &options, &resolvers)
        .map_err(|error| ImageError::Svg(Box::new(error)))?;
    drop(resolvers);
    match refused.into_inner() {
        Some(error) => Err(error),
        None => Ok(Image::from_vector(Svg(tree))),
    }
}

/// Whether a raster image inside an SVG is within the limits of one in a file.
/// One whose header cannot be read is left to `resvg`, which draws nothing for it.
fn embedded_fits(bytes: &[u8]) -> bool {
    image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()
        .and_then(|reader| reader.into_dimensions().ok())
        .is_none_or(|(width, height)| fits(width, height, 4))
}

fn too_deep() -> ImageError {
    ImageError::TooLarge(format!(
        "not a supported image: an SVG is nested at most {MAX_SVG_DEPTH} levels deep, \
         counting what an element uses as nested in it"
    ))
}

fn too_long() -> ImageError {
    ImageError::TooLarge(
        "not a supported image: the SVG takes too long to parse or to convert".into(),
    )
}

/// Parses an SVG the way `usvg` does, after the checks that keep the parser and
/// the converter under the stack limit: the nesting over the bytes, since the
/// parser recurses, then the depth of what the elements refer to, which is at
/// most `limit`. Returns the document and that depth. Style sheets are applied
/// before, and the text with what they say in the elements is left in `styled`.
/// What that takes, for the `parses` that the text gets in all, and what the
/// converter will, comes out of `steps`.
fn parse_checked<'a>(
    text: &'a str,
    styled: &'a mut Option<String>,
    steps: &Steps,
    parses: u64,
    limit: u32,
) -> Result<(roxmltree::Document<'a>, u32), ImageError> {
    let parsing = parser_steps(text.as_bytes()).ok_or_else(too_deep)?;
    let parsing = parsing.saturating_mul(parses);
    if !steps.take(usize::try_from(parsing).unwrap_or(usize::MAX)) {
        return Err(too_long());
    }
    let parse = |text| {
        let options = roxmltree::ParsingOptions {
            allow_dtd: true,
            ..roxmltree::ParsingOptions::default()
        };
        roxmltree::Document::parse_with_options(text, options)
            .map_err(|error| ImageError::Svg(Box::new(usvg::Error::ParsingFailed(error))))
    };
    let mut xml = parse(text)?;
    *styled = styles::applied(text, &xml, steps)?;
    if let Some(text) = styled {
        xml = parse(text)?;
    }
    let (levels, time) = references::levels_and_time(&xml);
    if levels > limit {
        return Err(too_deep());
    }
    // `min` for a sum that is too big for a number.
    if !steps.take((time / 8.0).min(f64::MAX) as usize) {
        return Err(too_long());
    }
    Ok((xml, levels))
}

/// What the XML parser will do for an SVG, in steps of up to 3 nanoseconds, or
/// `None` when its elements nest deeper than `MAX_SVG_DEPTH`. It compares each
/// attribute of an element with those before it, copies and searches the
/// namespaces in scope, and copies the entities.
///
/// `roxmltree` recurses once per level and has no depth option, so this runs
/// before it, over the bytes. Comments, CDATA and processing instructions are
/// skipped, and so are quoted attribute values, which may hold `>`. An entity
/// that holds markup counts as too deep: `roxmltree` expands it in place, and
/// the depth it adds cannot be counted here.
fn parser_steps(bytes: &[u8]) -> Option<u64> {
    const SKIPPED: [(&[u8], &[u8]); 3] =
        [(b"<!--", b"-->"), (b"<![CDATA[", b"]]>"), (b"<?", b"?>")];
    let mut depth = 0_usize;
    // The namespaces in scope at each depth.
    let mut namespaces = [0_u64; MAX_SVG_DEPTH as usize + 1];
    let mut steps = 0_u64;
    // The bytes of the entities, and whether one of them has a reference.
    let (mut entities, mut nested) = (0, false);
    let mut rest = bytes;
    while let Some(at) = rest.iter().position(|&byte| byte == b'<') {
        rest = &rest[at..];
        if let Some((start, end)) = SKIPPED.iter().find(|(start, _)| rest.starts_with(start)) {
            let Some(len) = rest[start.len()..]
                .windows(end.len())
                .position(|window| window == *end)
            else {
                break;
            };
            rest = &rest[start.len() + len + end.len()..];
            continue;
        }
        // A DOCTYPE may hold the declarations after it, so only its start is skipped.
        if rest.starts_with(b"<!") && !rest.starts_with(b"<!ENTITY") {
            rest = &rest[2..];
            continue;
        }
        // A tag or an entity declaration ends at the first `>` outside quotes.
        let mut quote = None;
        let (mut attributes, mut declared, mut word) = (0_u64, 0_u64, false);
        let Some(end) = rest.iter().enumerate().position(|(at, &byte)| match quote {
            Some(open) => {
                if byte == open {
                    quote = None;
                }
                false
            }
            None => {
                if byte == b'"' || byte == b'\'' {
                    quote = Some(byte);
                }
                attributes += u64::from(byte == b'=');
                declared += u64::from(word && rest[at..].starts_with(b"xmlns"));
                word = byte.is_ascii_whitespace();
                byte == b'>'
            }
        }) else {
            break;
        };
        let tag = &rest[..=end];
        rest = &rest[end + 1..];
        if tag.starts_with(b"</") {
            depth = depth.saturating_sub(1);
        } else if tag.starts_with(b"<!") {
            if tag[1..].contains(&b'<') {
                return None;
            }
            entities += tag.len() as u64;
            nested |= tag.contains(&b'&');
        } else {
            depth += 1;
            if depth > MAX_SVG_DEPTH as usize {
                return None;
            }
            let in_scope = namespaces[depth - 1] + declared;
            namespaces[depth] = in_scope;
            let copied = if declared > 0 { in_scope } else { 0 };
            // All of it fits in the number, for a file of `MAX_SVG_BYTES`.
            steps += attributes * attributes + in_scope * (attributes + 1) + copied * copied;
            if tag.ends_with(b"/>") {
                depth -= 1;
            }
        }
    }
    // Each reference is looked up among the entities, and copied. The parser
    // follows at most 255 of them for one that is not in an entity itself.
    let references = bytes.iter().filter(|&&byte| byte == b'&').count() as u64;
    Some(steps + references * entities * if nested { 255 } else { 1 })
}

/// Loads image files on one background thread. `done` runs on that thread
/// after each file, to wake the UI thread, which then drains `finished`.
// One worker; a pool if photo galleries need parallel decoding.
pub struct Loader {
    requests: Sender<PathBuf>,
    results: Receiver<(PathBuf, Result<Image, ImageError>)>,
}

impl Loader {
    /// Starts the worker thread. `done` is called from it after each file,
    /// whether it decoded or failed, so that the host can wake its loop and
    /// call [`finished`](Self::finished).
    ///
    /// # Panics
    ///
    /// Panics if the operating system cannot start the worker thread.
    pub fn new(done: impl Fn() + Send + 'static) -> Self {
        Self::start(done, decode)
    }

    fn start(
        done: impl Fn() + Send + 'static,
        decode: fn(&[u8]) -> Result<Image, ImageError>,
    ) -> Self {
        let (requests, inbox) = channel::<PathBuf>();
        let (outbox, results) = channel();
        std::thread::Builder::new()
            .name("glassmere-image".into())
            .spawn(move || {
                // Ends when the loader is dropped and the channel closes.
                for path in inbox {
                    // `decode` turns a decoder panic into an `Err`, so every
                    // request gets an answer.
                    let result = load_with(&path, decode);
                    if outbox.send((path, result)).is_err() {
                        break;
                    }
                    // The host's code must not end the worker either.
                    #[expect(
                        clippy::let_underscore_must_use,
                        reason = "a panic in the host's callback must not end the worker"
                    )]
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(&done));
                }
            })
            .expect("image loader thread");
        Self { requests, results }
    }

    /// Queues a file to be decoded off the calling thread.
    pub fn request(&self, path: PathBuf) {
        // The worker survives panics and stops only with the loader, so this
        // cannot fail.
        #[expect(
            clippy::let_underscore_must_use,
            reason = "the worker outlives the loader, so the send cannot fail"
        )]
        let _ = self.requests.send(path);
    }

    /// The files the worker has finished since the last call, in request
    /// order, each with its path and the decoded image or the error.
    pub fn finished(&self) -> impl Iterator<Item = (PathBuf, Result<Image, ImageError>)> + '_ {
        self.results.try_iter()
    }
}

#[cfg(test)]
mod tests;
