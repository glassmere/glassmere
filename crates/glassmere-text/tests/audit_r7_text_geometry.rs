//! Pins what the documentation of `TextStyle`, `TextAlign`, `TextLine` and
//! `TextGeometry` says about the shaper in this crate, with the bundled font:
//! which caret stops a line has, what the bytes of a wrapped line are, how
//! letter spacing and line height are read, and where each alignment puts the
//! lines of a wrapped block.
use glassmere_scene::{
    Affinity, Point, TextAlign, TextGeometry, TextMeasurer, TextStyle, TextWrap,
};
use glassmere_text::TextSystem;

fn system() -> TextSystem {
    TextSystem::with_fonts([include_bytes!(
        "../../glassmere-render-wgpu/fonts/FiraMono-Regular.ttf"
    )
    .to_vec()])
}

/// 20 pixels: a cell of Fira Mono is 12 wide and a line 28 tall.
fn style() -> TextStyle {
    TextStyle {
        font_size: 20.0,
        ..TextStyle::default()
    }
}

fn wrapped() -> TextStyle {
    TextStyle {
        wrap: TextWrap::Word,
        ..style()
    }
}

fn xs(geometry: &TextGeometry) -> Vec<f32> {
    geometry.clusters.iter().map(|c| c.rect.x).collect()
}

#[test]
fn a_line_break_has_no_cluster_and_the_offset_before_it_no_caret_stop() {
    let geometry = system().geometry("a\nb", &style(), None);
    let ranges: Vec<_> = geometry.clusters.iter().map(|c| c.bytes.clone()).collect();
    assert_eq!(ranges, [0..1, 2..3]);
    let stops: Vec<usize> = geometry.carets.iter().map(|stop| stop.byte).collect();
    assert_eq!(stops, [0, 2, 3]);
    // One pixel wide and as tall as the line.
    assert!(geometry.carets.iter().all(|c| c.rect.width == 1.0));
    assert!(geometry.carets.iter().all(|c| c.rect.height == 28.0));
    // The offset before the break is not a stop, so `caret` gives the end of
    // the line that the grapheme before it is on.
    assert_eq!(geometry.caret(1), geometry.caret_at(1, Affinity::Upstream));
    assert_eq!(geometry.caret(1).y, 0.0);
    assert_eq!(geometry.lines[0].bytes, 0..1);
    assert_eq!(geometry.lines[1].bytes, 2..3);
    // `Upstream` finds it from the grapheme before.
    assert_eq!(geometry.caret_at(1, Affinity::Upstream).x, 12.0);
    assert_eq!(geometry.caret_at(1, Affinity::Upstream).y, 0.0);
}

#[test]
fn a_line_that_wraps_at_a_space_leaves_the_space_out_of_both_lines() {
    let geometry = system().geometry("one two three four five six", &wrapped(), Some(100.0));
    let ranges: Vec<_> = geometry
        .lines
        .iter()
        .map(|line| line.bytes.clone())
        .collect();
    assert_eq!(ranges, [0..7, 8..13, 14..18, 19..27]);
}

#[test]
fn a_word_too_long_for_the_width_breaks_inside() {
    let geometry = system().geometry("abcdefghijkl", &wrapped(), Some(100.0));
    // Eight cells of 12 fit in 100.
    let ranges: Vec<_> = geometry
        .lines
        .iter()
        .map(|line| line.bytes.clone())
        .collect();
    assert_eq!(ranges, [0..8, 8..12]);
}

#[test]
fn letter_spacing_is_logical_pixels_after_every_glyph_and_line_height_falls_back() {
    let mut system = system();
    let mut width = |spacing: f32| {
        let style = TextStyle {
            letter_spacing: spacing,
            ..style()
        };
        system.measure_styled("abc", &style, None).width
    };
    assert_eq!(width(0.0), 36.0);
    assert!((width(2.0) - 42.0).abs() < 1e-3);
    assert!((width(-1.0) - 33.0).abs() < 1e-3);
    let mut height = |line_height: f32| {
        let style = TextStyle {
            line_height,
            ..style()
        };
        system.measure_styled("abc", &style, None).height
    };
    assert_eq!(height(1.4), 28.0);
    for unusable in [f32::NAN, f32::INFINITY, 0.0, -1.0] {
        assert_eq!(height(unusable), 28.0);
    }
    assert_eq!(height(2.0), 40.0);
}

#[test]
fn alignment_puts_the_lines_of_a_wrapped_block_where_the_docs_say() {
    let mut system = system();
    let mut at = |align, rtl, text: &str, wrap| {
        let style = TextStyle {
            align,
            rtl,
            wrap,
            ..style()
        };
        xs(&system.geometry(text, &style, Some(200.0)))
    };
    let wrap = TextWrap::Word;
    assert_eq!(at(TextAlign::Start, false, "ab", wrap), [0.0, 12.0]);
    assert_eq!(at(TextAlign::Start, true, "ab", wrap), [176.0, 188.0]);
    assert_eq!(at(TextAlign::End, false, "ab", wrap), [176.0, 188.0]);
    assert_eq!(at(TextAlign::End, true, "ab", wrap), [0.0, 12.0]);
    assert_eq!(at(TextAlign::Center, false, "ab", wrap), [88.0, 100.0]);
    assert_eq!(at(TextAlign::Center, true, "ab", wrap), [88.0, 100.0]);
    // A block that is not wrapped has no width to align in.
    assert_eq!(at(TextAlign::End, true, "ab", TextWrap::None), [0.0, 12.0]);
    // Without `rtl`, a line of right-to-left text starts at the right edge.
    let hebrew = at(TextAlign::Start, false, "\u{5e9}\u{5dc}", wrap);
    assert_eq!(hebrew, [188.0, 176.0]);
}

#[test]
fn justify_stretches_every_wrapped_line_but_the_last_of_each_paragraph() {
    let text = "one two three four five six seven eight nine ten";
    let style = TextStyle {
        align: TextAlign::Justify,
        ..wrapped()
    };
    let right_edges = |geometry: &TextGeometry| -> Vec<f32> {
        geometry
            .lines
            .iter()
            .map(|line| {
                geometry
                    .clusters
                    .iter()
                    .filter(|c| c.bytes.start >= line.bytes.start && c.bytes.end <= line.bytes.end)
                    .map(|c| c.rect.x + c.rect.width)
                    .fold(0.0, f32::max)
            })
            .collect()
    };
    let mut system = system();
    let one = system.geometry(text, &style, Some(200.0));
    assert_eq!(right_edges(&one), [200.0, 200.0, 200.0, 36.0]);
    let two = system.geometry(&format!("{text}\n{text}"), &style, Some(200.0));
    let edges = right_edges(&two);
    assert_eq!(edges.len(), 8);
    assert_eq!((edges[3], edges[7]), (36.0, 36.0));
    assert!(edges[..3].iter().chain(&edges[4..7]).all(|e| *e == 200.0));
}

#[test]
fn a_forced_base_direction_is_every_lines_and_offsets_stay_the_texts() {
    let style = TextStyle {
        base: Some(true),
        ..style()
    };
    let geometry = system().geometry("ab\ncd", &style, None);
    assert!(geometry.lines.iter().all(|line| line.rtl));
    assert_eq!(geometry.lines[0].bytes, 0..2);
    assert_eq!(geometry.lines[1].bytes, 3..5);
    // The letters themselves stay left to right.
    assert!(geometry.clusters.iter().all(|c| !c.rtl));
}

#[test]
fn a_point_between_lines_picks_the_nearest_grapheme_of_the_nearest_line() {
    let geometry = system().geometry("ab\ncd", &style(), None);
    assert_eq!(geometry.hit(Point { x: 100.0, y: 5.0 }), 2);
    assert_eq!(geometry.hit(Point { x: 1.0, y: 40.0 }), 3);
    assert_eq!(geometry.hit(Point { x: 100.0, y: 40.0 }), 5);
}
