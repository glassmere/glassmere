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
    let svg = String::from_utf8(nested_svg(30)).unwrap();
    // A gradient holds nothing that would be nested in what it fills.
    let filled = r##" fill="url(#g)"/><linearGradient id="g"/>"##;
    for svg in [svg.replace("/>", filled), svg] {
        assert!(decode(svg.as_bytes()).unwrap().vector().is_some(), "{svg}");
    }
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
    // The reference check sees the chain before the SVG parser's own depth limit does.
    assert!(matches!(error, ImageError::TooLarge(_)), "{error:?}");
    assert!(error.to_string().contains("32 levels"), "{error}");

    // An element can have two `href`, and `usvg` takes the one of XLink.
    let two = String::from_utf8(use_chain(200)).unwrap();
    let two = two.replace("<use href=", r##"<use href="#u0" xlink:href="##);
    let xlink = r#"xmlns:xlink="http://www.w3.org/1999/xlink" width="4""#;
    let error = decode(two.replacen(r#"width="4""#, xlink, 1).as_bytes()).unwrap_err();
    assert!(error.to_string().contains("32 levels"), "{error}");
}

// What an element refers to counts as nested in it: usvg walks into a pattern,
// mask, clip path, filter or marker from the element that uses it, once per
// hop, and a chain of them aborts the process like deep nesting does, with
// every element of the chain side by side in the file.

/// An SVG of `count` resources that each use the next one, and a shape that
/// uses the first. `head` goes before the resources, and `resource(index, next)`
/// is the markup of one resource, where `next` is the index of the resource it
/// uses unless it is the last.
fn chain(
    count: usize,
    head: &str,
    resource: impl Fn(usize, Option<usize>) -> String,
    user: &str,
) -> Vec<u8> {
    let mut svg = format!("{SVG_OPEN}<defs>{head}");
    for index in 0..count {
        svg += &resource(index, (index + 1 < count).then_some(index + 1));
    }
    format!("{svg}</defs>{user}</svg>").into_bytes()
}

const PATTERN_USER: &str = r##"<rect width="4" height="4" fill="url(#r0)"/>"##;
const PATTERN_OPEN: &str = r#"width="2" height="2" patternUnits="userSpaceOnUse""#;

/// Patterns whose content is `shape(paint)`, where `paint` is the next pattern.
fn patterns(count: usize, shape: impl Fn(&str) -> String) -> Vec<u8> {
    let resource = |index, next: Option<usize>| {
        let paint = next.map_or("red".to_string(), |next| format!("url(#r{next})"));
        format!(
            r#"<pattern id="r{index}" {PATTERN_OPEN}>{}</pattern>"#,
            shape(&paint)
        )
    };
    chain(count, "", resource, PATTERN_USER)
}

fn pattern_fill(count: usize) -> Vec<u8> {
    patterns(count, |paint| {
        format!(r#"<rect width="2" height="2" fill="{paint}"/>"#)
    })
}

fn pattern_stroke(count: usize) -> Vec<u8> {
    patterns(count, |paint| {
        format!(r#"<rect width="2" height="2" fill="none" stroke="{paint}"/>"#)
    })
}

fn pattern_style_attribute(count: usize) -> Vec<u8> {
    patterns(count, |paint| {
        format!(r#"<rect width="2" height="2" style="fill:{paint}"/>"#)
    })
}

fn pattern_inherited_paint(count: usize) -> Vec<u8> {
    patterns(count, |paint| {
        format!(r#"<g fill="{paint}"><rect width="2" height="2"/></g>"#)
    })
}

fn pattern_paint_inherited_in_a_style_attribute(count: usize) -> Vec<u8> {
    patterns(count, |paint| {
        format!(r#"<g style="fill:{paint}"><rect width="2" height="2"/></g>"#)
    })
}

/// Rules that pick the shape of each pattern by `selector`: `.c3` or `#c3`.
fn pattern_style_sheet_by(selector: char, count: usize) -> Vec<u8> {
    let rules: String = (0..count - 1)
        .map(|index| format!("{selector}c{index} {{ fill: url(#r{}) }}", index + 1))
        .collect();
    let attribute = if selector == '.' { "class" } else { "id" };
    let resource = |index, _| {
        format!(
            r#"<pattern id="r{index}" {PATTERN_OPEN}><rect {attribute}="c{index}" width="2" height="2"/></pattern>"#
        )
    };
    chain(
        count,
        &format!("<style>{rules}</style>"),
        resource,
        PATTERN_USER,
    )
}

fn pattern_style_sheet(count: usize) -> Vec<u8> {
    pattern_style_sheet_by('.', count)
}

fn pattern_style_sheet_by_id(count: usize) -> Vec<u8> {
    pattern_style_sheet_by('#', count)
}

fn pattern_through_use(count: usize) -> Vec<u8> {
    let resource = |index, next: Option<usize>| {
        let paint = next.map_or("red".to_string(), |next| format!("url(#r{next})"));
        format!(
            r##"<pattern id="r{index}" {PATTERN_OPEN}><use href="#u{index}"/></pattern><rect id="u{index}" width="2" height="2" fill="{paint}"/>"##
        )
    };
    chain(count, "", resource, PATTERN_USER)
}

fn pattern_paint_reaching_a_use_target(count: usize) -> Vec<u8> {
    // The paint of the group is inherited by what the `use` copies: 10 more levels.
    let target = format!(
        r#"<g id="deep">{}<rect width="2" height="2"/>{}</g>"#,
        "<g>".repeat(9),
        "</g>".repeat(9)
    );
    let resource = |index, next: Option<usize>| {
        let paint = next.map_or("red".to_string(), |next| format!("url(#r{next})"));
        format!(
            r##"<pattern id="r{index}" {PATTERN_OPEN}><g fill="{paint}"><use href="#deep"/></g></pattern>"##
        )
    };
    chain(count, &target, resource, PATTERN_USER)
}

fn mask_on_mask(count: usize) -> Vec<u8> {
    let resource = |index, next: Option<usize>| {
        let mask = next.map_or(String::new(), |next| format!(r##" mask="url(#r{next})""##));
        format!(r#"<mask id="r{index}"{mask}><rect width="4" height="4" fill="white"/></mask>"#)
    };
    chain(
        count,
        "",
        resource,
        r##"<rect width="4" height="4" mask="url(#r0)"/>"##,
    )
}

fn mask_content(count: usize) -> Vec<u8> {
    let resource = |index, next: Option<usize>| {
        let mask = next.map_or(String::new(), |next| format!(r##" mask="url(#r{next})""##));
        format!(r#"<mask id="r{index}"><rect width="4" height="4" fill="white"{mask}/></mask>"#)
    };
    chain(
        count,
        "",
        resource,
        r##"<rect width="4" height="4" mask="url(#r0)"/>"##,
    )
}

fn clip_path_on_clip_path(count: usize) -> Vec<u8> {
    let resource = |index, next: Option<usize>| {
        let clip = next.map_or(String::new(), |next| {
            format!(r##" clip-path="url(#r{next})""##)
        });
        format!(r#"<clipPath id="r{index}"{clip}><rect width="4" height="4"/></clipPath>"#)
    };
    chain(
        count,
        "",
        resource,
        r##"<rect width="4" height="4" clip-path="url(#r0)"/>"##,
    )
}

fn clip_path_content(count: usize) -> Vec<u8> {
    let resource = |index, next: Option<usize>| {
        let clip = next.map_or(String::new(), |next| {
            format!(r##" clip-path="url(#r{next})""##)
        });
        format!(r#"<clipPath id="r{index}"><rect width="4" height="4"{clip}/></clipPath>"#)
    };
    chain(
        count,
        "",
        resource,
        r##"<rect width="4" height="4" clip-path="url(#r0)"/>"##,
    )
}

fn filter_through_fe_image(count: usize) -> Vec<u8> {
    let resource = |index, next: Option<usize>| {
        let filter = next.map_or(String::new(), |next| {
            format!(r##" filter="url(#r{next})""##)
        });
        format!(
            r##"<filter id="r{index}"><feImage href="#g{index}"/></filter><g id="g{index}"><rect width="4" height="4"{filter}/></g>"##
        )
    };
    chain(
        count,
        "",
        resource,
        r##"<rect width="4" height="4" filter="url(#r0)"/>"##,
    )
}

fn marker_in_marker(count: usize) -> Vec<u8> {
    let resource = |index, next: Option<usize>| {
        let marker = next.map_or(String::new(), |next| {
            format!(r##" marker-start="url(#r{next})""##)
        });
        format!(
            r#"<marker id="r{index}" markerWidth="4" markerHeight="4"><path d="M0 0 L2 2" stroke="black"{marker}/></marker>"#
        )
    };
    chain(
        count,
        "",
        resource,
        r##"<path d="M0 0 L4 4" stroke="black" marker-start="url(#r0)"/>"##,
    )
}

/// Each way a resource uses the next, with the most resources in a chain that decode.
#[expect(clippy::type_complexity, reason = "a table of the tests below")]
const CHAINS: [(&str, fn(usize) -> Vec<u8>, usize); 15] = [
    ("a pattern fill", pattern_fill, 15),
    ("a pattern stroke", pattern_stroke, 15),
    ("a pattern style attribute", pattern_style_attribute, 15),
    (
        "a pattern paint inherited from a group",
        pattern_inherited_paint,
        10,
    ),
    (
        "a pattern paint inherited in a style attribute",
        pattern_paint_inherited_in_a_style_attribute,
        10,
    ),
    (
        "a pattern paint from a style sheet",
        pattern_style_sheet,
        15,
    ),
    (
        "a pattern paint from a style sheet by id",
        pattern_style_sheet_by_id,
        15,
    ),
    ("a pattern paint through a use", pattern_through_use, 10),
    (
        "a paint that a use passes to its target",
        pattern_paint_reaching_a_use_target,
        2,
    ),
    ("a mask on a mask", mask_on_mask, 29),
    ("a mask on the content of a mask", mask_content, 15),
    ("a clip path on a clip path", clip_path_on_clip_path, 29),
    (
        "a clip path on the content of a clip path",
        clip_path_content,
        15,
    ),
    ("a filter through feImage", filter_through_fe_image, 7),
    ("a marker on the content of a marker", marker_in_marker, 15),
];

#[test]
fn a_chain_of_resources_decodes_up_to_32_levels_and_not_past_them() {
    for (name, make, most) in CHAINS {
        assert!(decode(&make(most)).unwrap().vector().is_some(), "{name}");
        let error = decode(&make(most + 1)).unwrap_err().to_string();
        assert!(
            error.contains("nested at most 32 levels"),
            "{name}: {error}"
        );
    }
}

// Each of these overflowed the stack and aborted the process, from about 200
// patterns, 930 masks and 990 clip paths.
#[test]
fn a_chain_of_1000_resources_is_an_error_instead_of_an_abort() {
    for (name, make, _) in CHAINS {
        let error = decode(&make(1000)).unwrap_err().to_string();
        assert!(
            error.contains("nested at most 32 levels"),
            "{name}: {error}"
        );
    }
}

#[test]
fn a_chain_of_href_is_walked_in_a_loop_so_it_has_no_limit() {
    let mut svg = format!(
        r##"{SVG_OPEN}<defs><linearGradient id="g1000"><stop offset="0" stop-color="red"/></linearGradient>
        <pattern id="p1000" width="2" height="2" patternUnits="userSpaceOnUse"><rect width="2" height="2"/></pattern>
        <filter id="f1000"><feOffset dx="1"/></filter>"##
    );
    for index in 0..1000 {
        let next = index + 1;
        svg += &format!(
            r##"<linearGradient id="g{index}" href="#g{next}"/>
            <pattern id="p{index}" href="#p{next}" width="2" height="2" patternUnits="userSpaceOnUse"/>
            <filter id="f{index}" href="#f{next}"/>"##
        );
    }
    svg += r##"</defs><rect width="2" height="4" fill="url(#g0)"/>
        <rect x="2" width="2" height="4" fill="url(#p0)" filter="url(#f0)"/></svg>"##;
    assert!(decode(svg.as_bytes()).unwrap().vector().is_some());
}

#[test]
fn a_resource_that_uses_itself_or_a_cycle_of_them_decodes() {
    let cycle = |count| {
        let resource = |index: usize, _| {
            let next = (index + 1) % count;
            format!(
                r##"<pattern id="r{index}" {PATTERN_OPEN}><rect width="2" height="2" fill="url(#r{next})"/></pattern>"##
            )
        };
        chain(count, "", resource, PATTERN_USER)
    };
    for count in [1, 2, 3, 10] {
        assert!(decode(&cycle(count)).unwrap().vector().is_some(), "{count}");
    }
    let mask = format!(
        r##"{SVG_OPEN}<defs><mask id="m" mask="url(#m)"><rect width="4" height="4" fill="white"/></mask>
        <clipPath id="c"><rect width="4" height="4" clip-path="url(#c)"/></clipPath></defs>
        <rect width="4" height="4" mask="url(#m)" clip-path="url(#c)"/></svg>"##
    );
    assert!(decode(mask.as_bytes()).unwrap().vector().is_some());
    // usvg drops only the reference that closes the cycle, so a long one is a long chain.
    assert!(decode(&cycle(1000)).is_err());
}

#[test]
fn resources_that_many_elements_share_decode() {
    let mut svg = format!(
        r##"{SVG_OPEN}<defs>
        <linearGradient id="base"><stop offset="0" stop-color="red"/><stop offset="1" stop-color="blue"/></linearGradient>
        <linearGradient id="a" href="#base"/><linearGradient id="b" href="#a"/>
        <pattern id="dots" {PATTERN_OPEN}><rect width="1" height="1" fill="url(#b)"/></pattern>
        <mask id="fade"><rect width="4" height="4" fill="url(#a)"/></mask>
        <clipPath id="box"><rect width="3" height="3"/></clipPath>
        <marker id="end" markerWidth="2" markerHeight="2"><rect width="1" height="1" fill="url(#b)"/></marker></defs>"##
    );
    for index in 0..300 {
        svg += &format!(
            r##"<g clip-path="url(#box)" mask="url(#fade)"><rect x="{index}" width="4" height="4" fill="url(#dots)" stroke="url(#b)"/><path d="M0 0 L4 4" stroke="url(#a)" marker-end="url(#end)"/></g>"##
        );
    }
    svg += "</svg>";
    assert!(decode(svg.as_bytes()).unwrap().vector().is_some());
}

#[test]
fn a_chain_with_two_ways_through_each_resource_is_measured_without_trying_each() {
    // Every pattern is used by two rects in the one before, so a walk that
    // tried every path would take 2^40 steps.
    let twice = |count| {
        let resource = |index, next: Option<usize>| {
            let paint = next.map_or("red".to_string(), |next| format!("url(#r{next})"));
            format!(
                r#"<pattern id="r{index}" {PATTERN_OPEN}><rect width="1" height="1" fill="{paint}"/><rect x="1" width="1" height="1" fill="{paint}"/></pattern>"#
            )
        };
        chain(count, "", resource, PATTERN_USER)
    };
    assert!(decode(&twice(10)).unwrap().vector().is_some());
    assert!(decode(&twice(40)).is_err());
}

/// An SVG with `inner` as an image in a data URL, `groups` levels down.
fn holding(inner: &[u8], groups: usize) -> Vec<u8> {
    // `%` and `#` would end the data of the URL, and `&`, `<` and `"` the attribute.
    let url = String::from_utf8_lossy(inner)
        .replace('%', "%25")
        .replace('#', "%23")
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;");
    format!(
        r#"{SVG_OPEN}{}<image width="4" height="4" href="data:image/svg+xml,{url}"/>{}</svg>"#,
        "<g>".repeat(groups),
        "</g>".repeat(groups)
    )
    .into_bytes()
}

// The converter decodes the SVG in an image element on its own, with the same
// recursion, so the checks run on it too. 100000 groups overflowed the parser.
#[test]
fn an_svg_cannot_hide_its_nesting_or_its_chains_in_an_svg_image() {
    for hidden in [nested_svg(100_000), pattern_fill(1000), mask_on_mask(1000)] {
        let error = decode(&holding(&hidden, 0)).unwrap_err().to_string();
        assert!(error.contains("nested at most 32 levels"), "{error}");
    }
}

/// The `svgz` feature of `resvg` is off, so a gzip file was always an error that
/// says so. It must not become "not UTF-8", and no check can run on its text.
#[test]
fn an_svgz_file_is_an_error_that_says_svgz_is_off() {
    let gzip_header = [0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3];
    let error = decode(&gzip_header).unwrap_err().to_string();
    assert!(error.contains("svgz"), "{error}");
}

#[test]
fn an_svg_in_an_svg_adds_its_levels_to_the_levels_around_it() {
    // 22 levels inside, and 10 around the image: the 32 that are allowed.
    let inner = nested_svg(20);
    assert!(decode(&holding(&inner, 8)).unwrap().vector().is_some());
    assert!(decode(&holding(&inner, 9)).is_err());
    // Four documents inside one another fit, and five do not.
    let mut svg = nested_svg(5);
    for count in 1..=5 {
        if count > 1 {
            svg = holding(&svg, 6);
        }
        assert_eq!(decode(&svg).is_ok(), count <= 4, "{count} documents");
    }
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

// A comment may stand wherever white space may, and the converter skips it.
#[test]
fn a_comment_in_a_style_sheet_does_not_hide_a_chain() {
    for (name, comment) in [
        ("before the brace", " /* x */"),
        ("with a brace", "/* } */"),
    ] {
        let svg = String::from_utf8(pattern_style_sheet(16)).unwrap();
        let svg = if comment == "/* } */" {
            svg.replace("{ fill", "{ /* } */ fill")
        } else {
            svg.replace(" { fill", &format!("{comment} {{ fill"))
        };
        let error = decode(svg.as_bytes()).map(|_| ()).unwrap_err().to_string();
        assert!(error.contains("32 levels"), "{name}: {error}");
    }
    // Nor does one in a `style` attribute, after a `;` that ends nothing.
    let svg = String::from_utf8(pattern_fill(16)).unwrap();
    let hidden = svg.replace(r#"fill="url("#, r#"style="/*;*/fill:url("#);
    assert_ne!(hidden, svg);
    let error = decode(hidden.as_bytes()).unwrap_err().to_string();
    assert!(error.contains("32 levels"), "{error}");
}

/// What `decode` says of `svg`, which it has to say within 30 seconds.
fn soon(name: &str, svg: String) -> Result<(), ImageError> {
    let (answer, decoded) = channel();
    std::thread::spawn(move || answer.send(decode(svg.as_bytes()).map(|_| ())));
    decoded
        .recv_timeout(Duration::from_secs(30))
        .unwrap_or_else(|_| panic!("{name} takes minutes"))
}

/// An SVG of `body`, with the style sheet `rules`.
fn styled(rules: &str, body: &str) -> String {
    format!("{SVG_OPEN}<style>{rules}</style>{body}</svg>")
}

// `usvg` counts the lines from the start of the text at every value, and tries
// every choice of ancestors for a selector.
#[test]
fn a_style_sheet_takes_no_minutes() {
    let rules: String = (0..50_000)
        .map(|index| format!(".c{index}{{fill:#{index:06x};stroke-width:1}}"))
        .collect();
    let rect = r#"<rect class="c7" width="1" height="1"/>"#;
    soon("a long style sheet", styled(&rules, rect)).unwrap();

    let selector = format!("q {}rect{{fill:red}}", "g ".repeat(14));
    let body = [&"<g>".repeat(28), &rect.repeat(100), &"</g>".repeat(28)];
    let body = body.map(String::as_str).concat();
    soon("a long selector", styled(&selector, &body)).unwrap();
}

#[test]
fn styles_that_would_take_minutes_are_an_error() {
    let rect = r#"<rect width="1" height="1"/>"#;
    let rules = "rect{fill:red}".repeat(50_000);
    let svg = styled(&rules, &rect.repeat(50_000));
    for kind in ["<style>", "<style type='Text/CSS'>"] {
        let svg = svg.replace("<style>", kind);
        let error = soon("many rules", svg).unwrap_err();
        assert!(matches!(error, ImageError::TooLarge(_)), "{error}");
    }

    let style = "fill:red;".repeat(400_000);
    let svg = format!(r#"{SVG_OPEN}<rect style="{style}"/></svg>"#);
    let error = soon("a long attribute", svg).unwrap_err();
    assert!(matches!(error, ImageError::TooLarge(_)), "{error}");
}

#[test]
fn a_style_sheet_of_an_svg_in_an_svg_is_applied_within_the_same_limit() {
    let rect = r#"<rect width="4" height="4"/>"#;
    let red = holding(styled("rect{fill:#f00}", rect).as_bytes(), 0);
    // As a file that starts with a byte order mark.
    let red = ["\u{feff}".as_bytes(), &red].concat();
    let pixels = decode(&red).unwrap().vector().unwrap().rasterize(4, 4);
    assert_eq!(pixels, [255, 0, 0, 255].repeat(16));

    let rules = "rect{fill:red}".repeat(50_000);
    let slow = holding(styled(&rules, &rect.repeat(50_000)).as_bytes(), 0);
    let error = soon("many rules", String::from_utf8(slow).unwrap()).unwrap_err();
    assert!(error.to_string().contains("too long"), "{error}");
}

/// `body` in an SVG.
fn document(body: &str) -> String {
    format!("{SVG_OPEN}{body}</svg>")
}

const RECT: &str = r#"<rect width="1" height="1"/>"#;

/// `count` groups that each use the one before `each` times, over `target`, which has the id `a0`.
fn expanded(target: &str, count: usize, each: usize) -> String {
    let mut body = format!("<defs>{target}");
    for level in 1..=count {
        let uses = format!(r##"<use href="#a{}"/>"##, level - 1).repeat(each);
        body += &format!(r#"<g id="a{level}">{uses}</g>"#);
    }
    document(&format!(r##"{body}</defs><use href="#a{count}"/>"##))
}

/// An image of `inner`, with the id `a0`.
fn image(inner: &str) -> String {
    let svg = String::from_utf8(holding(inner.as_bytes(), 0)).unwrap();
    let image = &svg[SVG_OPEN.len()..svg.len() - "</svg>".len()];
    image.replace("<image", "<image id='a0'")
}

/// Each of these keeps the XML parser busy for about 10 seconds or more, from a
/// file of at most a few MB.
fn slow_to_parse() -> Vec<(&'static str, String)> {
    let attributes =
        |count| -> String { (0..count).map(|index| format!(" a{index}='1'")).collect() };
    let namespaces = |count| -> String {
        (0..count)
            .map(|index| format!(" xmlns:x{index}='u'"))
            .collect()
    };
    let entities = |list: &[(&str, String)], references: String| {
        let list = list
            .iter()
            .map(|(name, text)| format!("<!ENTITY {name} '{text}'>"));
        let svg = document(&format!("<desc>{references}</desc>"));
        format!("<!DOCTYPE svg [{}]>{svg}", list.collect::<String>())
    };
    vec![
        (
            "many attributes",
            document(&format!("<g{}/>", attributes(200_000))),
        ),
        (
            "an image of many attributes used 900 times",
            expanded(
                &image(&document(&format!("<g{}/>", attributes(10_000)))),
                2,
                30,
            ),
        ),
        (
            "many namespaces in many elements",
            document(&format!(
                "<g{}>{}</g>",
                namespaces(3000),
                "<g xmlns:y='v'/>".repeat(3000)
            )),
        ),
        (
            "names in many namespaces",
            document(&format!(
                "<g{}>{}</g>",
                namespaces(10_000),
                "<x9999:g/>".repeat(400_000)
            )),
        ),
        (
            "a long entity",
            entities(&[("e", "a".repeat(1 << 20))], "&e;".repeat(100_000)),
        ),
        (
            "an entity of many entities",
            entities(
                &[("e", "a".repeat(1 << 16)), ("f", "&e;".repeat(200))],
                "&f;".repeat(500),
            ),
        ),
    ]
}

/// Each of these keeps the converter busy for over 10 seconds, most for minutes,
/// from a file of at most a few MB.
fn slow_to_convert() -> Vec<(&'static str, String)> {
    let many = |count| RECT.repeat(count);
    let text = |characters: usize| format!("<text>{}</text>", "a ".repeat(characters / 2));
    let spans = |span: &str| document(&format!("<text>{}</text>", span.repeat(20_000)));
    let dashes = "1 ".repeat(100_000);
    let families = "a, ".repeat(100_000);
    vec![
        (
            "a path used 90000 times",
            expanded(
                &format!(r#"<path id="a0" d="M0 0{}"/>"#, "L1 1 0 1".repeat(10_000)),
                2,
                300,
            ),
        ),
        (
            "a text used 90000 times",
            expanded(
                &format!(r#"<text id="a0">{}</text>"#, "a".repeat(100)),
                2,
                300,
            ),
        ),
        ("a long text", document(&text(400_000))),
        (
            "a long text by reference",
            document(&format!(
                r##"<g id="t">{}</g><text><tref href="#t"/></text>"##,
                "a ".repeat(200_000)
            )),
        ),
        ("many spans in a text", spans("<tspan>ab</tspan>")),
        // None of these starts a new chunk of the text.
        (
            "positions that are not numbers",
            spans("<tspan x='a1'>ab</tspan>"),
        ),
        ("empty positions", spans("<tspan x=''>ab</tspan>")),
        ("positions of nothing", spans("<tspan x='1'/>ab")),
        (
            "a long dash list",
            document(&format!(
                r#"<g stroke="red" stroke-dasharray="{dashes}">{}</g>"#,
                many(10_000)
            )),
        ),
        (
            "a long dash list in a style",
            document(&format!(
                r#"<g stroke="red" style="stroke-dasharray:{dashes}">{}</g>"#,
                many(10_000)
            )),
        ),
        (
            "a long dash list over uses",
            expanded(
                r#"<rect id="a0" width="1" height="1" stroke="red"/>"#,
                2,
                100,
            )
            .replace(
                "<use href=\"#a2\"/></svg>",
                &format!(r##"<g stroke-dasharray="{dashes}"><use href="#a2"/></g></svg>"##),
            ),
        ),
        (
            "a long list of families",
            document(&format!(
                r#"<g font-family="{families}">{}</g>"#,
                "<text>a</text>".repeat(1000)
            )),
        ),
        (
            "an image used 10000 times",
            expanded(&image(&document(&many(20_000))), 2, 100),
        ),
    ]
}

/// The same, for what a resource costs each of its users.
fn slow_resources() -> Vec<(&'static str, String)> {
    let many = |count| RECT.repeat(count);
    let used = |resource: &str, attribute: &str| {
        let user = format!(r##"<rect width="2" height="2" {attribute}="url(#p)"/>"##);
        document(&format!("{resource}{}", user.repeat(10_000)))
    };
    let mask = format!(
        r#"<mask id="p" maskContentUnits="objectBoundingBox">{}</mask>"#,
        many(2000)
    );
    // Twice as many ways to each one as to the one before it.
    let doubled: String = (0..1100)
        .map(|index| {
            let next = index + 1;
            format!(r##"<linearGradient id="g{index}" href="#g{next}" x:href="#g{next}"/>"##)
        })
        .collect();
    // Patterns that are each converted once, and walked once for every user.
    let nested: String = (0..12)
        .map(|index| {
            let user = format!(
                r##"<rect width="1" height="1" fill="url(#p{})"/>"##,
                index + 1
            );
            format!(
                r#"<pattern id="p{index}" {PATTERN_OPEN}>{}</pattern>"#,
                user.repeat(30)
            )
        })
        .collect();
    vec![
        ("a big mask", used(&mask, "mask")),
        (
            "a big mask beside more than a number can count",
            used(
                &format!(
                    r##"{doubled}<pattern id="q"><use href="#g0" fill="url(#q)"/></pattern>{mask}"##
                ),
                "mask",
            )
            .replacen("<svg", r#"<svg xmlns:x="http://www.w3.org/1999/xlink""#, 1),
        ),
        (
            "a big filter",
            used(
                &format!(r#"<filter id="p">{}</filter>"#, "<feOffset/>".repeat(3000)),
                "filter",
            ),
        ),
        (
            "a pattern that draws nothing",
            used(
                &format!(
                    r#"<pattern id="p" width="1" height="1">{}</pattern>"#,
                    "<rect display='none'/>".repeat(100_000)
                ),
                "fill",
            ),
        ),
        ("a gradient of many stops", {
            let stops = "<stop offset='0'/>".repeat(100_000);
            let user = r#"<rect width="2" height="2" fill="url(#p)"/>"#.repeat(50_000);
            document(&format!(
                r#"<linearGradient id="p">{stops}</linearGradient>{user}"#
            ))
        }),
        (
            "a marker on many points",
            document(&format!(
                r##"<marker id="m">{}</marker><path marker-mid="url(#m)" d="M0 0{}"/>"##,
                many(100),
                "L1 1 0 1".repeat(50_000)
            )),
        ),
        (
            "a marker on many points of a polyline",
            document(&format!(
                r##"<marker id="m">{}</marker><polyline marker-mid="url(#m)" points="0 0{}"/>"##,
                many(100),
                " 1 1 0 1".repeat(50_000)
            )),
        ),
        (
            "a paint from further out",
            document(&format!(
                r##"<pattern id="p" width="1" height="1" patternContentUnits="objectBoundingBox">{}</pattern><linearGradient id="q"/><g fill="url(#p)"><g stroke="url(#q)">{}</g></g>"##,
                many(5000),
                many(10_000)
            )),
        ),
        (
            "patterns in patterns",
            document(&format!(
                r##"{nested}<pattern id="p12" {PATTERN_OPEN}>{RECT}</pattern><rect width="4" height="4" fill="url(#p0)"/>"##
            )),
        ),
    ]
}

/// The same, for small things in great numbers.
fn slow_numbers() -> Vec<(&'static str, String)> {
    let chain: String = (0..30_000)
        .map(|index| format!(r##"<linearGradient id="g{index}" href="#g{}"/><rect width="1" height="1" fill="url(#g{index})"/>"##, index + 1))
        .collect();
    vec![
        (
            "equal stops",
            document(&format!(
                r##"<linearGradient id="p">{}</linearGradient><rect width="1" height="1" fill="url(#p)"/>"##,
                "<stop offset='0'/>".repeat(400_000)
            )),
        ),
        ("a long chain of href", document(&chain)),
        (
            "many copies of a gradient",
            document(&format!(
                r##"<linearGradient id="g"><stop offset="0"/><stop offset="1"/></linearGradient>{}"##,
                r##"<rect width="1" height="1" fill="url(#g)"/>"##.repeat(250_000)
            )),
        ),
        (
            "many clipped shapes",
            document(&format!(
                r##"<clipPath id="c" clipPathUnits="objectBoundingBox">{RECT}</clipPath>{}"##,
                r##"<rect width="1" height="1" clip-path="url(#c)"/>"##.repeat(250_000)
            )),
        ),
        (
            "many SVGs",
            document(&r#"<svg width="1" height="1"/>"#.repeat(250_000)),
        ),
        (
            "many uses of a symbol",
            document(&format!(
                r##"<symbol id="s">{RECT}</symbol>{}"##,
                r##"<use href="#s"/>"##.repeat(250_000)
            )),
        ),
    ]
}

#[test]
fn an_svg_that_would_take_minutes_is_an_error() {
    let slow = [
        slow_to_parse(),
        slow_to_convert(),
        slow_resources(),
        slow_numbers(),
    ];
    for (name, svg) in slow.into_iter().flatten() {
        let error = soon(name, svg).expect_err(name);
        assert!(matches!(error, ImageError::TooLarge(_)), "{name}: {error}");
        assert!(error.to_string().contains("too long"), "{name}: {error}");
    }
}

// What the limits above must not catch: big files of the kinds that programs write.
#[test]
fn a_big_honest_svg_decodes() {
    let many = |count| RECT.repeat(count);
    let path = format!(r#"<path d="M0 0{}"/>"#, "L1 1 0 1".repeat(250));
    let hatch = r##"<pattern id="h" width="4" height="4" patternUnits="userSpaceOnUse"><path d="M0 0L4 4" style="stroke:#000"/><path d="M4 0L0 4" stroke="black"/></pattern>"##;
    let filled = r##"<rect width="1" height="1" fill="url(#h)"/>"##.repeat(20_000);
    let inkscape: String = (0..10)
        .map(|index| format!(r#" xmlns:n{index}="http://example.org/{index}""#))
        .collect();
    let labelled = r#"<g n1:label="Layer" n2:groupmode="layer" style="fill:#000;stroke:none;font-family:sans-serif"><rect width="1" height="1" n1:connector="0"/></g>"#;
    let paragraph = format!("<text>{}</text>", "word ".repeat(400));
    let lines: String = (0..2000)
        .map(|index| format!(r#"<tspan x="0" y="{index}">{}</tspan>"#, "word ".repeat(16)))
        .collect();
    let spans = format!("<text>{}</text>", "<tspan>ab </tspan>".repeat(50));
    let attributes: String = (0..1000).map(|index| format!(" a{index}='1'")).collect();
    let symbol = format!(r#"<symbol id="s">{}</symbol>"#, many(5));
    let line = "L1 1 0 1".repeat(5_000);
    for (name, body) in [
        ("shapes with a hatch", format!("{hatch}{filled}")),
        (
            "a path used often",
            format!(
                r##"<symbol id="s">{path}</symbol>{}"##,
                r##"<use href="#s"/>"##.repeat(500)
            ),
        ),
        (
            "uses of a symbol",
            format!("{symbol}{}", r##"<use href="#s"/>"##.repeat(10_000)),
        ),
        (
            "markers on a long line",
            format!(
                r##"<marker id="m">{RECT}</marker><path stroke="red" marker-start="url(#m)" marker-mid="url(#m)" d="M0 0{line}"/>"##
            ),
        ),
        ("paragraphs", paragraph.repeat(10)),
        ("a text of many lines", format!("<text>{lines}</text>")),
        (
            "a text of many spans",
            format!("<text>{}</text>", "<tspan>ab </tspan>".repeat(500)),
        ),
        ("texts of many spans", spans.repeat(100)),
        ("many short texts", "<text>abcdefghij</text>".repeat(5_000)),
        (
            "links to a big group",
            format!(
                r##"<g id="g">{}</g>{}"##,
                many(5_000),
                r##"<a href="#g"/>"##.repeat(5_000)
            ),
        ),
        ("an element of many attributes", format!("<g{attributes}/>")),
        (
            "elements with a namespace each",
            r#"<g xmlns:y="http://example.org/y"/>"#.repeat(50_000),
        ),
    ] {
        soon(name, document(&body)).expect(name);
    }
    let svg =
        document(&labelled.repeat(5_000)).replacen("width=", &format!("{inkscape} width="), 1);
    soon("an Inkscape file", svg).unwrap();
    let styles: String = (0..40)
        .map(|index| format!("<!ENTITY st{index} 'fill:#FFFFFF;stroke:none;'>"))
        .collect();
    let styled = r#"<rect style="&st7;" width="1" height="1"/>"#.repeat(5_000);
    let svg = format!("<!DOCTYPE svg [{styles}]>{}", document(&styled));
    soon("styles as entities, as Illustrator had them", svg).unwrap();
    // As draw.io saves its own file in the picture.
    let content = "a".repeat(4 << 20);
    let svg = document(&many(100)).replacen("width=", &format!("content='{content}' width="), 1);
    soon("a long attribute on the root", svg).unwrap();
}

/// `inner` as base64, for a data URL.
fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for chunk in bytes.chunks(3) {
        let bits = chunk.iter().enumerate().fold(0_u32, |bits, (at, &byte)| {
            bits | u32::from(byte) << (16 - 8 * at)
        });
        for at in 0..4 {
            text.push(if at <= chunk.len() {
                char::from(DIGITS[(bits >> (18 - 6 * at)) as usize & 63])
            } else {
                '='
            });
        }
    }
    text
}

#[test]
fn a_raster_image_inside_an_svg_has_the_same_side_limit() {
    // Red, so that what is drawn can be told from nothing.
    let holding = |width, mime: &str| {
        let mut png = Vec::new();
        DynamicImage::ImageRgb8(RgbImage::from_pixel(width, 1, image::Rgb([255, 0, 0])))
            .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
            .unwrap();
        let data = base64(&png);
        let svg = format!(
            r#"{SVG_OPEN}<image width="4" height="4" preserveAspectRatio="none" href="data:{mime};base64,{data}"/></svg>"#
        );
        let image = decode(svg.as_bytes()).unwrap();
        image.vector().unwrap().rasterize(4, 4)
    };
    for mime in ["image/png", "text/plain"] {
        assert!(
            holding(16_384, mime).iter().any(|&byte| byte != 0),
            "{mime}"
        );
        assert!(
            holding(16_385, mime).iter().all(|&byte| byte == 0),
            "{mime}"
        );
    }
}

#[test]
fn an_svg_never_reads_the_files_it_names() {
    let directory = scratch_directory("external");
    let picture = directory.join("secret.png");
    let mut bytes = Vec::new();
    DynamicImage::ImageRgb8(RgbImage::from_pixel(4, 4, image::Rgb([255, 0, 0])))
        .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
        .unwrap();
    std::fs::write(&picture, bytes).unwrap();
    let svg = format!(
        r#"{SVG_OPEN}<image width="4" height="4" href="{}"/></svg>"#,
        picture.display()
    );
    let image = decode(svg.as_bytes()).unwrap();
    let pixels = image.vector().unwrap().rasterize(4, 4);
    assert!(pixels.iter().all(|&byte| byte == 0), "{pixels:?}");
    std::fs::remove_dir_all(&directory).unwrap();
}
