//! The geometry of a shaped block costs time in proportion to its length, for
//! one very long line and for a long paragraph that wraps into many lines.
//!
//! Sixteen times the text takes about sixteen times as long when the cost is
//! linear and 256 times as long when it is quadratic, so each test allows 64:
//! a narrower margin failed on a shared runner. The fastest of a few calls of
//! each size is compared, which keeps a
//! busy machine from failing them. The text is shaped before the first call,
//! so what is timed is reading the shaped lines.
use glassmere_scene::{TextMeasurer, TextStyle, TextWrap};
use glassmere_text::TextSystem;
use std::time::{Duration, Instant};

fn system() -> TextSystem {
    TextSystem::with_fonts([include_bytes!("../fonts/FiraMono-Regular.ttf").to_vec()])
}

/// The shortest of three calls of `geometry` on text that is already shaped.
fn fastest(system: &mut TextSystem, text: &str, style: &TextStyle, width: Option<f32>) -> Duration {
    let _ = system.geometry(text, style, width);
    (0..3)
        .map(|_| {
            let started = Instant::now();
            std::hint::black_box(system.geometry(text, style, width));
            started.elapsed()
        })
        .min()
        .unwrap()
}

fn assert_linear(style: &TextStyle, width: Option<f32>, characters: usize) {
    let mut system = system();
    let prose = |n: usize| "lorem ipsum dolor sit amet ".repeat(n / 27 + 1)[..n].to_owned();
    let small = fastest(&mut system, &prose(characters), style, width);
    let large = fastest(&mut system, &prose(16 * characters), style, width);
    // A floor under the small time, so that a call too quick to measure does
    // not make the ratio meaningless.
    let floor = small.max(Duration::from_micros(200));
    assert!(
        large < 64 * floor,
        "{characters} characters took {small:?} and {} took {large:?}",
        16 * characters
    );
}

#[test]
fn one_long_line_has_its_geometry_in_linear_time() {
    assert_linear(&TextStyle::default(), None, 1_000);
}

#[test]
fn a_long_wrapped_paragraph_has_its_geometry_in_linear_time() {
    let wrapped = TextStyle {
        wrap: TextWrap::Word,
        ..TextStyle::default()
    };
    assert_linear(&wrapped, Some(240.0), 2_000);
}
