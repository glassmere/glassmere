//! Pins how `TextSystem` geometry treats line breaks, with the bundled font: a
//! point on an empty line hits that line, `caret` of the offset before a line
//! break is the end of its line, and every byte offset has at most one caret
//! stop.
use glassmere_scene::{Affinity, Point, TextGeometry, TextMeasurer, TextStyle};
use glassmere_text::TextSystem;

fn geometry(text: &str) -> TextGeometry {
    let mut system = TextSystem::with_fonts([include_bytes!(
        "../../glassmere-render-wgpu/fonts/FiraMono-Regular.ttf"
    )
    .to_vec()]);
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
