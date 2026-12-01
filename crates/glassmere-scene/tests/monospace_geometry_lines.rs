//! Pins how `MonospaceMeasurer` geometry treats line breaks: a point on an
//! empty line hits that line, `caret` of the offset before a line break is the
//! end of its line, every byte offset has at most one caret stop, and `rtl`
//! moves lines only in a block that wraps.
use glassmere_scene::{
    MonospaceMeasurer, Point, Rect, TextAlign, TextGeometry, TextMeasurer, TextStyle, TextWrap,
};

/// 10 pixels: a cell is 6 wide and a line 14 tall.
fn style() -> TextStyle {
    TextStyle {
        font_size: 10.0,
        ..TextStyle::default()
    }
}

fn geometry(text: &str) -> TextGeometry {
    MonospaceMeasurer.geometry(text, &style(), None)
}

fn at(x: f32, y: f32) -> Point {
    Point { x, y }
}

fn stops(geometry: &TextGeometry) -> Vec<usize> {
    geometry.carets.iter().map(|stop| stop.byte).collect()
}

/// A point on an empty line gives that line's offset, whichever side of the
/// text the neighbouring graphemes are on.
#[test]
fn a_point_on_an_empty_line_hits_that_line() {
    let geometry = geometry("a\n\nb");
    assert_eq!(geometry.lines[1].bytes, 2..2);
    assert_eq!(geometry.hit(at(1.0, 21.0)), 2);
    assert_eq!(geometry.hit(at(100.0, 21.0)), 2);
    assert_eq!(geometry.hit(at(1.0, 14.0)), 2);
    assert_eq!(geometry.hit(at(1.0, 27.9)), 2);
    // The neighbouring lines keep their own points.
    assert_eq!(geometry.hit(at(1.0, 5.0)), 0);
    assert_eq!(geometry.hit(at(1.0, 28.0)), 3);
    // The same through `hit_affinity`.
    assert_eq!(geometry.hit_affinity(at(1.0, 21.0)).0, 2);

    // Several empty lines, the first line and the last one.
    let geometry = self::geometry("\n\nb\n");
    assert_eq!(geometry.hit(at(1.0, 5.0)), 0);
    assert_eq!(geometry.hit(at(1.0, 19.0)), 1);
    assert_eq!(geometry.hit(at(1.0, 33.0)), 2);
    assert_eq!(geometry.hit(at(1.0, 47.0)), 4);
    // Below the block, the last line is the nearest, and it is empty.
    assert_eq!(geometry.hit(at(1.0, 500.0)), 4);
}

/// `caret` of the offset just before a line break is the end of that line, not
/// the last stop of the text.
#[test]
fn the_caret_before_a_line_break_is_the_end_of_its_line() {
    let geometry = geometry("a\nb");
    let end = geometry.caret(1);
    assert_eq!((end.x, end.y, end.width, end.height), (6.0, 0.0, 1.0, 14.0));
    assert_eq!(
        geometry.caret(1),
        geometry.caret_at(1, glassmere_scene::Affinity::Upstream)
    );
    // A line that is longer, then an empty line after the break.
    let geometry = self::geometry("abc\n\nb");
    assert_eq!(geometry.caret(3).x, 18.0);
    assert_eq!(geometry.caret(3).y, 0.0);
    // A carriage return and a line feed are one break.
    let geometry = self::geometry("a\r\nb");
    assert_eq!((geometry.caret(1).x, geometry.caret(1).y), (6.0, 0.0));
    // An offset inside a grapheme still has no place of its own: the last stop.
    assert_eq!(geometry.caret(2), geometry.carets.last().unwrap().rect);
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

/// `rtl` shifts the lines of a block that wraps and no other; `align` is
/// not read in either.
#[test]
fn right_to_left_moves_only_wrapped_blocks() {
    let x_of = |wrap, align, width| {
        let style = TextStyle {
            rtl: true,
            wrap,
            align,
            ..style()
        };
        MonospaceMeasurer.geometry("ab", &style, width).clusters[0]
            .rect
            .x
    };
    assert_eq!(x_of(TextWrap::Word, TextAlign::Start, Some(100.0)), 88.0);
    assert_eq!(x_of(TextWrap::Word, TextAlign::End, Some(100.0)), 88.0);
    assert_eq!(x_of(TextWrap::None, TextAlign::Start, Some(100.0)), 0.0);
    assert_eq!(x_of(TextWrap::Word, TextAlign::Start, None), 0.0);
    let unwrapped = TextStyle {
        rtl: true,
        ..style()
    };
    let size = MonospaceMeasurer.measure_styled("ab", &unwrapped, Some(100.0));
    assert_eq!(size.width, 12.0);
    assert_eq!(
        MonospaceMeasurer
            .geometry("", &unwrapped, Some(100.0))
            .carets[0]
            .rect,
        Rect {
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 14.0
        }
    );
}
