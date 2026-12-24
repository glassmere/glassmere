//! Pins how `TextSystem` geometry treats line breaks, with the bundled font: a
//! point on an empty line hits that line, `caret` of the offset before a line
//! break is the end of its line, and every byte offset has at most one caret
//! stop.
use glassmere_scene::{
    Affinity, Point, TextAlign, TextGeometry, TextMeasurer, TextSpan, TextStyle, TextWrap,
};
use glassmere_text::TextSystem;

fn geometry(text: &str) -> TextGeometry {
    let mut system =
        TextSystem::with_fonts([include_bytes!("../fonts/FiraMono-Regular.ttf").to_vec()]);
    system.geometry(text, &style(), None)
}

/// 20 pixels: a cell of Fira Mono is 12 wide and a line 28 tall.
fn style() -> TextStyle {
    TextStyle {
        font_size: 20.0,
        ..TextStyle::default()
    }
}

fn at(x: f32, y: f32) -> Point {
    Point { x, y }
}

fn stops(geometry: &TextGeometry) -> Vec<usize> {
    geometry.carets.iter().map(|stop| stop.byte).collect()
}

/// A point on an empty line gives that line's offset.
#[test]
fn a_point_on_an_empty_line_hits_that_line() {
    let geometry = geometry("a\n\nb");
    assert_eq!(geometry.lines[1].bytes, 2..2);
    assert_eq!(geometry.hit(at(1.0, 42.0)), 2);
    assert_eq!(geometry.hit(at(100.0, 42.0)), 2);
    assert_eq!(geometry.hit(at(1.0, 10.0)), 0);
    assert_eq!(geometry.hit(at(1.0, 70.0)), 3);
    assert_eq!(geometry.hit_affinity(at(1.0, 42.0)).0, 2);

    // Below a block that ends in an empty line the last line is the nearest.
    let geometry = self::geometry("\n\nb\n");
    assert_eq!(geometry.hit(at(1.0, 14.0)), 0);
    assert_eq!(geometry.hit(at(1.0, 42.0)), 1);
    assert_eq!(geometry.hit(at(1.0, 98.0)), 4);
    assert_eq!(geometry.hit(at(1.0, 500.0)), 4);
}

/// `caret` of the offset just before a line break is the end of that line.
#[test]
fn the_caret_before_a_line_break_is_the_end_of_its_line() {
    let geometry = geometry("a\nb");
    let end = geometry.caret(1);
    assert_eq!(
        (end.x, end.y, end.width, end.height),
        (12.0, 0.0, 1.0, 28.0)
    );
    assert_eq!(geometry.caret(1), geometry.caret_at(1, Affinity::Upstream));
    let geometry = self::geometry("abc\n\nb");
    assert_eq!((geometry.caret(3).x, geometry.caret(3).y), (36.0, 0.0));
}

/// A byte offset has one caret stop at most, also at the end of a text that
/// ends with a line break.
#[test]
fn a_byte_offset_has_one_caret_stop_at_most() {
    assert_eq!(stops(&geometry("a\n\nb\n")), [0, 2, 3, 5]);
    assert_eq!(stops(&geometry("a\n")), [0, 2]);
    assert_eq!(stops(&geometry("\n")), [0, 1]);
    assert_eq!(stops(&geometry("")), [0]);
    assert_eq!(stops(&geometry("ab")), [0, 1, 2]);
    for text in ["a\n\nb\n", "\n\n", "x\r\n\r\ny\r\n", "ab\ncd\n\n"] {
        let found = stops(&geometry(text));
        assert!(
            found.windows(2).all(|pair| pair[0] < pair[1]),
            "{text:?} {found:?}"
        );
    }
}

/// A paragraph separator that is not a line break, before text of the other
/// direction, is shaped like any other character.
#[test]
fn a_paragraph_separator_between_directions_does_not_panic() {
    for separator in ['\u{2029}', '\u{85}', '\u{1c}', '\u{1d}', '\u{1e}'] {
        for text in [
            format!("a{separator}\u{5d0}"),
            format!("\u{5d0}{separator}a"),
        ] {
            let geometry = geometry(&text);
            assert_eq!(geometry.lines.len(), 1, "{text:?}");
            assert_eq!(geometry.lines[0].bytes, 0..text.len(), "{text:?}");
        }
    }
}

/// A rich block has the lines and caret stops of the same text shaped plain.
#[test]
fn a_rich_block_breaks_lines_where_plain_text_does() {
    let mut system =
        TextSystem::with_fonts([include_bytes!("../fonts/FiraMono-Regular.ttf").to_vec()]);
    for text in [
        "\u{e9}\r\nb",
        "a\n",
        "\n\n",
        "\r\n",
        "a\rb",
        "a\n\r\nb",
        "\u{e9}\u{2029}b",
    ] {
        for base in [None, Some(false), Some(true)] {
            let style = TextStyle { base, ..style() };
            let plain = system.geometry(text, &style, None);
            // Split inside a line ending where there is one.
            let at = text.find('\r').map_or(1, |at| at + 1);
            let at = (at..=text.len())
                .find(|at| text.is_char_boundary(*at))
                .unwrap();
            let spans = [TextSpan::new(&text[..at]), TextSpan::new(&text[at..])];
            let rich = system.geometry_rich(&spans, &style, None);
            assert_eq!(rich, plain, "{text:?} {base:?}");
        }
    }
}

/// A line feed and the CRLF after it are two breaks, and each line starts
/// after the one before it.
#[test]
fn a_line_feed_before_a_crlf_is_a_break_of_its_own() {
    let geometry = geometry("a\n\r\nb");
    let lines: Vec<_> = geometry
        .lines
        .iter()
        .map(|line| line.bytes.clone())
        .collect();
    assert_eq!(lines, [0..1, 2..2, 4..5]);
    assert_eq!(stops(&geometry), [0, 2, 4, 5]);
}

/// The caret of an empty line stands where the text typed on it appears.
#[test]
fn the_caret_of_an_empty_line_is_where_its_text_would_start() {
    let mut system =
        TextSystem::with_fonts([include_bytes!("../fonts/FiraMono-Regular.ttf").to_vec()]);
    for align in [
        TextAlign::Start,
        TextAlign::Center,
        TextAlign::End,
        TextAlign::Justify,
    ] {
        for rtl in [false, true] {
            for base in [None, Some(false), Some(true)] {
                let style = TextStyle {
                    wrap: TextWrap::Word,
                    align,
                    rtl,
                    base,
                    ..style()
                };
                // The place of nothing is within the place of one letter:
                // its edge at the start or end, its middle when centred.
                let typed = system.geometry("a\n.", &style, Some(200.0));
                let letter = typed.clusters.last().unwrap().rect;
                let empty = system.geometry("a\n", &style, Some(200.0));
                let caret = empty.carets.last().unwrap().rect.x;
                assert!(
                    caret >= letter.x - 0.5 && caret <= letter.x + letter.width + 0.5,
                    "{align:?} {rtl} {base:?}: caret {caret}, text {letter:?}"
                );
            }
        }
    }
}

/// A wrap leaves whitespace off both lines; a caret in it stays at the end of
/// the line it was wrapped from.
#[test]
fn a_caret_in_the_spaces_a_wrap_leaves_off_stays_on_their_line() {
    let mut system =
        TextSystem::with_fonts([include_bytes!("../fonts/FiraMono-Regular.ttf").to_vec()]);
    let style = TextStyle {
        wrap: TextWrap::Word,
        ..style()
    };
    for text in ["aaaa    bbbb", "aaaa        ", "aaaa    \nb\nlast"] {
        let geometry = system.geometry(text, &style, Some(60.0));
        for byte in 0..=6 {
            let caret = geometry.caret(byte);
            assert_eq!(caret.y, 0.0, "{text:?} {byte}");
            assert!(caret.x <= 60.0, "{text:?} {byte}: {caret:?}");
        }
        let stops = stops(&geometry);
        assert!(stops.windows(2).all(|pair| pair[0] < pair[1]), "{stops:?}");
    }
}

#[test]
fn spaces_hanging_off_a_wrapped_line_are_not_measured() {
    let mut system =
        TextSystem::with_fonts([include_bytes!("../fonts/FiraMono-Regular.ttf").to_vec()]);
    let texts = [
        "aaaa     ",
        "aaaa     bbbb",
        "a     \nb",
        "aaaa\tbbbb",
        "שלום ",
        "abc     שלום     abc",
    ];
    // From the width of one cell up.
    for width in [12.0, 24.0, 30.0, 60.0, 90.0, 107.5] {
        for rtl in [false, true] {
            let style = TextStyle {
                rtl,
                wrap: TextWrap::Word,
                ..style()
            };
            for text in texts {
                let plain = system.measure_styled(text, &style, Some(width));
                assert!(plain.width <= width, "{text:?} at {width}: {plain:?}");
                let spans = [TextSpan {
                    text: text.into(),
                    weight: Some(700),
                    ..TextSpan::default()
                }];
                let rich = system.geometry_rich(&spans, &style, Some(width)).size;
                assert!(rich.width <= width, "rich {text:?} at {width}: {rich:?}");
            }
        }
    }
    // Without a wrap width a caret stands behind the spaces.
    assert_eq!(
        system.measure_styled("aaaa     ", &style(), None).width,
        108.0
    );
}

/// The space a paragraph starts with is left off when its first word fills the
/// line without it; the caret before it is still on that line.
#[test]
fn a_caret_before_the_space_a_first_line_leaves_off_is_where_the_line_starts() {
    let mut system =
        TextSystem::with_fonts([include_bytes!("../fonts/FiraMono-Regular.ttf").to_vec()]);
    let style = TextStyle {
        wrap: TextWrap::Word,
        ..style()
    };
    for (text, start, line) in [(" aaaaa bbbb", 0, 0), ("aa\n aaaaa bbbb", 3, 1)] {
        let geometry = system.geometry(text, &style, Some(60.0));
        let row = &geometry.lines[line];
        assert_eq!(row.bytes, start..start + 6, "{text:?}");
        for byte in start..start + 2 {
            let caret = geometry.caret(byte);
            assert_eq!((caret.x, caret.y), (0.0, row.y), "{text:?} {byte}");
        }
        let stops = stops(&geometry);
        assert!(stops.windows(2).all(|pair| pair[0] < pair[1]), "{stops:?}");
    }
}

/// cosmic-text leaves out the start of a word that it breaks when the word
/// runs against its paragraph and follows another one that does.
#[test]
fn a_long_word_against_the_direction_of_its_paragraph_is_shown_whole() {
    let mut system =
        TextSystem::with_fonts([include_bytes!("../fonts/FiraMono-Regular.ttf").to_vec()]);
    let style = TextStyle {
        wrap: TextWrap::Word,
        ..style()
    };
    for text in [
        "\u{5d0}\u{5d1}\u{5d2}: see https://example.com/a/long/path \u{5d3}\u{5d4}",
        "see \u{5d0}\u{5d1} \u{5d2}\u{5d3}\u{5d4}\u{5d5}\u{5d6}\u{5d7}\u{5d8}\u{5d9} here",
    ] {
        for width in (30..300).step_by(10) {
            let geometry = system.geometry(text, &style, Some(width as f32));
            for (byte, character) in text.char_indices().filter(|(_, c)| *c != ' ') {
                let shown = geometry
                    .clusters
                    .iter()
                    .any(|cluster| cluster.bytes.contains(&byte));
                assert!(shown, "{character:?} at {byte} is gone {width} px wide");
            }
        }
    }
}
