//! Hostile and oversized files are an `Err`, never an abort or a panic, and
//! the loader goes on after one.
use glassmere_image::{ImageError, Loader, decode, load};
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{DynamicImage, ExtendedColorType, ImageEncoder, ImageFormat, RgbImage};
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::time::Duration;

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend(kind);
    out.extend(data);
    out.extend(crc32(&out[start..]).to_be_bytes());
}

/// A PNG that only declares `width` by `height` pixels of 1-bit grey. The
/// pixel data is one byte, so a decoder that believes the header is wrong.
fn declared_png(width: u32, height: u32) -> Vec<u8> {
    let mut header = [width.to_be_bytes(), height.to_be_bytes()].concat();
    header.extend([1, 0, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &header);
    chunk(&mut out, b"IDAT", &[0x78, 0x9c, 0x63, 0, 0, 0, 1, 0, 1]);
    chunk(&mut out, b"IEND", &[]);
    out
}

fn encoded(format: ImageFormat, width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    DynamicImage::ImageRgb8(RgbImage::new(width, height))
        .write_to(&mut Cursor::new(&mut bytes), format)
        .unwrap();
    bytes
}

/// The text of the error of a decode that is over a limit, which must be `TooLarge`.
fn too_large(bytes: &[u8]) -> String {
    match decode(bytes) {
        Err(ImageError::TooLarge(text)) => text,
        other => panic!("not TooLarge: {:?}", other.map(|_| ())),
    }
}

#[test]
fn a_png_that_declares_a_terabyte_of_pixels_is_too_large() {
    // The second is wide and tall enough for its pixel count to wrap a 64-bit count.
    for (width, height) in [(1 << 20, 1 << 20), ((1 << 30) | 2, i32::MAX as u32)] {
        let text = too_large(&declared_png(width, height));
        assert!(text.contains("too large"), "{width} by {height}: {text}");
    }
}

#[test]
fn a_raster_image_is_at_most_16384_pixels_along_a_side() {
    // WebP stops at 16383 pixels itself, so it never reaches the limit.
    for format in [ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::Gif] {
        assert!(decode(&encoded(format, 16_384, 1)).is_ok(), "{format:?}");
        assert!(decode(&encoded(format, 16_385, 1)).is_err(), "{format:?}");
        assert!(decode(&encoded(format, 1, 16_385)).is_err(), "{format:?}");
    }
}

#[test]
fn a_decoded_image_over_256_mib_is_an_error() {
    // 8192 by 8193 grey pixels is 64 MiB in the file's own format and a
    // little over 256 MiB as the RGBA the scene holds.
    let (width, height) = (8192, 8193);
    let mut bytes = Vec::new();
    PngEncoder::new_with_quality(&mut bytes, CompressionType::Fast, FilterType::NoFilter)
        .write_image(
            &vec![0; width as usize * height as usize],
            width,
            height,
            ExtendedColorType::L8,
        )
        .unwrap();
    let text = too_large(&bytes);
    assert!(text.contains("8192 by 8193 pixels"), "{text}");
}

#[test]
fn a_file_over_256_mib_is_an_error_that_names_it() {
    let directory = scratch_directory("big-file");
    let path = directory.join("video.png");
    // One byte over the limit, as a hole in the file: nothing is written.
    std::fs::File::create(&path)
        .unwrap()
        .set_len((256 << 20) + 1)
        .unwrap();
    let error = load(&path).unwrap_err().to_string();
    assert!(
        error.contains("video.png") && error.contains("too large"),
        "{error}"
    );
    std::fs::remove_dir_all(&directory).unwrap();
}

const SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"/>"#;

#[test]
fn an_svg_file_over_16_mib_is_an_error() {
    let mut svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4">"#.to_vec();
    svg.resize(svg.len() + (16 << 20), b' ');
    svg.extend(b"</svg>");
    assert!(decode(&svg).is_err());
}

const SVG_OPEN: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4">"#;

/// A root with `groups` nested `<g>` and a rect in the innermost: `groups + 2` levels.
fn nested_svg(groups: usize) -> Vec<u8> {
    format!(
        r#"{SVG_OPEN}{}<rect width="1" height="1"/>{}</svg>"#,
        "<g>".repeat(groups),
        "</g>".repeat(groups)
    )
    .into_bytes()
}

#[test]
fn an_svg_nested_32_levels_deep_decodes() {
    assert!(decode(&nested_svg(30)).unwrap().vector().is_some());
}

// The XML parser recurses once per level, so 100000 used to overflow the stack and abort.
#[test]
fn an_svg_nested_over_32_levels_is_an_error() {
    for groups in [31, 100_000] {
        let error = decode(&nested_svg(groups)).unwrap_err().to_string();
        assert!(
            error.contains("nested at most 32 levels"),
            "{groups}: {error}"
        );
    }
}

#[test]
fn an_svg_cannot_hide_its_nesting_in_quotes_or_entities() {
    // Both documents are well formed, so only the depth limit can reject them, and
    // 40 levels are enough: the parser's own limit would answer with another error.
    // A `>` inside an attribute value does not end the tag.
    let quoted = format!(
        r#"{SVG_OPEN}{}{}</svg>"#,
        r#"<g a="/>">"#.repeat(40),
        "</g>".repeat(40)
    );
    // An entity is expanded in place, so what it holds counts at the place it is used.
    let deep = format!("{}{}", "<g>".repeat(40), "</g>".repeat(40));
    let entity = format!(r#"<!DOCTYPE svg [<!ENTITY deep "{deep}">]>{SVG_OPEN}&deep;</svg>"#);
    for (name, svg) in [("quoted", quoted), ("entity", entity)] {
        let text = too_large(svg.as_bytes());
        assert!(text.contains("nested at most 32 levels"), "{name}: {text}");
    }
}

#[test]
fn siblings_do_not_add_up_to_nesting() {
    // A self-closing tag is a level only while it is open, and so is any other.
    let rects = r#"<rect width="1" height="1"/>"#.repeat(100);
    let groups = r#"<g><rect width="1" height="1"/></g>"#.repeat(100);
    for children in [rects, groups] {
        let svg = format!("{SVG_OPEN}<g>{children}</g></svg>");
        assert!(decode(svg.as_bytes()).unwrap().vector().is_some());
    }
}

#[test]
fn markup_the_parser_skips_does_not_count_as_nesting() {
    let open = "<g>".repeat(100);
    let svg = format!(
        r#"<?xml version="1.0"?><!DOCTYPE svg [<!ENTITY ns "http://www.w3.org/2000/svg">]>
        <!-- {open} --><svg xmlns="&ns;" width="4" height="4"><style><![CDATA[ {open} ]]></style></svg>"#
    );
    assert!(decode(svg.as_bytes()).is_ok());
}

/// A `<use>` of a chain of `hops` groups, each of which is a `<use>` of the one before.
/// Each hop is nested in the one before once the `<use>` is expanded, though the
/// document itself is 3 levels deep.
fn use_chain(hops: usize) -> Vec<u8> {
    let mut svg = format!(r#"{SVG_OPEN}<defs><rect id="u0" width="1" height="1"/>"#);
    for hop in 1..=hops {
        svg += &format!(r##"<g id="u{hop}"><use href="#u{}"/></g>"##, hop - 1);
    }
    svg += &format!(r##"</defs><use href="#u{hops}"/></svg>"##);
    svg.into_bytes()
}

#[test]
fn a_chain_of_use_elements_nested_over_the_limit_is_an_error() {
    assert!(decode(&use_chain(5)).unwrap().vector().is_some());
    let error = decode(&use_chain(200)).unwrap_err();
    // The SVG parser's own depth limit, which the options set to the same 32 levels.
    assert!(matches!(error, ImageError::Svg(_)), "{error:?}");
    assert!(error.to_string().contains("nodes limit"), "{error}");
}

#[test]
fn an_svg_is_rasterized_up_to_16384_pixels_along_a_side() {
    let image = decode(SVG).unwrap();
    let vector = image.vector().unwrap();
    assert_eq!(vector.rasterize(16_384, 1).len(), 16_384 * 4);
    assert!(vector.rasterize(16_385, 1).is_empty());
    assert!(vector.rasterize(1, 16_385).is_empty());
    // Within the side limit but 1 GiB of pixels: refused before it allocates.
    assert!(vector.rasterize(16_384, 16_384).is_empty());
}

fn scratch_directory(name: &str) -> PathBuf {
    let directory =
        std::env::temp_dir().join(format!("glassmere-image-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

#[test]
fn the_loader_answers_an_svg_nested_100000_levels_deep() {
    let directory = scratch_directory("deep");
    let path = directory.join("deep.svg");
    std::fs::write(&path, nested_svg(100_000)).unwrap();

    let (woken, wakes) = channel();
    let loader = Loader::new(move || woken.send(()).unwrap());
    loader.request(path);
    wakes.recv_timeout(Duration::from_secs(20)).unwrap();
    let error = loader.finished().next().unwrap().1.unwrap_err();
    assert!(
        error.to_string().contains("nested at most 32 levels"),
        "{error}"
    );
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn the_loader_goes_on_after_the_hosts_wake_up_panics() {
    let directory = scratch_directory("wake");
    let (first, second) = (directory.join("first.png"), directory.join("second.png"));
    std::fs::write(&first, encoded(ImageFormat::Png, 3, 2)).unwrap();
    std::fs::write(&second, encoded(ImageFormat::Png, 3, 2)).unwrap();

    let (woken, wakes) = channel();
    let calls = AtomicUsize::new(0);
    let loader = Loader::new(move || {
        woken.send(()).unwrap();
        if calls.fetch_add(1, Ordering::SeqCst) == 0 {
            panic!("the wake-up failed");
        }
    });
    loader.request(first);
    loader.request(second);
    for _ in 0..2 {
        wakes.recv_timeout(Duration::from_secs(20)).unwrap();
    }
    assert_eq!(loader.finished().count(), 2);
    std::fs::remove_dir_all(&directory).unwrap();
}
