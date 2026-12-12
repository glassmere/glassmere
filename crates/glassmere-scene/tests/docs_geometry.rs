//! Pins what the documentation of the geometry helpers, `Affine`, the layer
//! move of `Primitive::translated` and `MonospaceMeasurer` says: how empty and
//! disjoint rectangles combine, what a cell and a line measure, where wrapped
//! text breaks, which stops a caret has, and how directions are assigned.
use glassmere_scene::{
    Affine, Affinity, Color, Dash, MonospaceMeasurer, Point, Primitive, Rect, Size, TextMeasurer,
    TextStyle, TextWrap,
};

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

fn at(x: f32, y: f32) -> Point {
    Point { x, y }
}

fn style(font_size: f32) -> TextStyle {
    TextStyle {
        font_size,
        ..TextStyle::default()
    }
}

fn wrapped(font_size: f32) -> TextStyle {
    TextStyle {
        wrap: TextWrap::Word,
        ..style(font_size)
    }
}

#[test]
fn a_rectangle_contains_its_left_and_top_edges_and_an_empty_one_nothing() {
    let rect = rect(0.0, 0.0, 10.0, 10.0);
    assert!(rect.contains(at(0.0, 0.0)));
    assert!(!rect.contains(at(10.0, 5.0)));
    assert!(!rect.contains(at(5.0, 10.0)));
    assert!(!self::rect(1.0, 1.0, 0.0, 0.0).contains(at(1.0, 1.0)));
}

#[test]
fn the_union_counts_an_empty_rectangle_by_its_position() {
    let a = rect(0.0, 0.0, 10.0, 10.0);
    assert_eq!(
        a.union(rect(20.0, 30.0, 0.0, 0.0)),
        rect(0.0, 0.0, 20.0, 30.0)
    );
    assert_eq!(a.union(rect(5.0, 5.0, 0.0, 0.0)), a);
    assert_eq!(
        a.union(rect(20.0, 30.0, 5.0, 5.0)),
        rect(0.0, 0.0, 25.0, 35.0)
    );
}

#[test]
fn the_intersection_of_rectangles_that_do_not_overlap_has_no_extent() {
    let a = rect(0.0, 0.0, 10.0, 10.0);
    assert_eq!(
        a.intersect(rect(5.0, 5.0, 10.0, 10.0)),
        rect(5.0, 5.0, 5.0, 5.0)
    );
    // Apart along x only: the width goes, the height stays.
    assert_eq!(
        a.intersect(rect(20.0, 5.0, 10.0, 10.0)),
        rect(20.0, 5.0, 0.0, 5.0)
    );
    // Apart along both.
    assert_eq!(
        a.intersect(rect(20.0, 30.0, 10.0, 10.0)),
        rect(20.0, 30.0, 0.0, 0.0)
    );
    // Sharing an edge is not overlapping.
    assert_eq!(
        a.intersect(rect(10.0, 0.0, 10.0, 10.0)),
        rect(10.0, 0.0, 0.0, 10.0)
    );
    assert_eq!(
        a.intersect(rect(5.0, 5.0, 0.0, 0.0)),
        rect(5.0, 5.0, 0.0, 0.0)
    );
}

#[test]
fn transforms_apply_in_the_order_the_docs_give() {
    let first = Affine::translate(5.0, 0.0).then(Affine::scale(2.0, 2.0));
    assert_eq!(first.apply(at(1.0, 1.0)), at(12.0, 2.0));
    // Clockwise on screen, where y grows downward: right turns into down.
    let turned = Affine::rotate(90.0).apply(at(1.0, 0.0));
    assert!(turned.x.abs() < 1e-6 && (turned.y - 1.0).abs() < 1e-6);
    let about = Affine::scale(2.0, 2.0).about(at(10.0, 10.0));
    assert_eq!(about.apply(at(11.0, 10.0)), at(12.0, 10.0));
    assert!(Affine::translate(9e-6, 0.0).is_identity());
    assert!(!Affine::translate(1.1e-5, 0.0).is_identity());
}

#[test]
fn moving_a_layer_moves_what_it_shows_by_the_same_amount() {
    let transform = Affine::rotate(30.0).about(at(50.0, 50.0));
    let layer = Primitive::PushLayer {
        bounds: rect(0.0, 0.0, 100.0, 100.0),
        opacity: 1.0,
        transform,
    };
    let offset = at(7.0, 3.0);
    let Primitive::PushLayer {
        bounds,
        transform: moved,
        ..
    } = layer.translated(offset)
    else {
        panic!("a layer stays a layer");
    };
    assert_eq!(bounds, rect(7.0, 3.0, 100.0, 100.0));
    // A point of the content, before and after the move of the layer.
    let before = transform.apply(at(20.0, 30.0));
    let after = moved.apply(at(27.0, 33.0));
    assert!((after.x - before.x - 7.0).abs() < 1e-3);
    assert!((after.y - before.y - 3.0).abs() < 1e-3);
}

#[test]
fn colours_decode_to_linear_light_and_keep_their_alpha_as_it_is() {
    let [red, _, _, alpha] = Color(128, 128, 128, 128).linear();
    assert!((red - 0.215_86).abs() < 1e-4);
    assert!((alpha - 128.0 / 255.0).abs() < 1e-6);
    assert_eq!(Color::WHITE.linear(), [1.0; 4]);
}

#[test]
fn a_cell_is_six_tenths_of_the_size_and_a_line_is_one_and_four_tenths() {
    let mut measurer = MonospaceMeasurer;
    assert_eq!(measurer.measure("ab", 10.0), Size::new(12.0, 14.0));
    // Sizes under one count as one.
    let small = measurer.measure("ab", 0.5);
    assert!((small.width - 1.2).abs() < 1e-6 && (small.height - 1.4).abs() < 1e-6);
    // A cell is never narrower than 0.1, whatever the spacing.
    let tight = TextStyle {
        letter_spacing: -10.0,
        ..style(10.0)
    };
    let size = measurer.measure_styled("ab", &tight, None);
    assert!((size.width - 0.2).abs() < 1e-6);
    // The line height is a multiple of the size, or 1.4 where it is not usable.
    for bad in [-2.0, 0.0, f32::NAN, f32::INFINITY] {
        let lines = TextStyle {
            line_height: bad,
            ..style(10.0)
        };
        assert_eq!(measurer.measure_styled("ab", &lines, None).height, 14.0);
    }
    let double = TextStyle {
        line_height: 2.0,
        ..style(10.0)
    };
    assert_eq!(measurer.measure_styled("ab", &double, None).height, 20.0);
}

#[test]
fn wrapping_breaks_after_as_many_cells_as_fit_and_at_least_one() {
    let mut measurer = MonospaceMeasurer;
    let mut lines = |style: &TextStyle, width: Option<f32>| {
        measurer
            .geometry("abcdef", style, width)
            .lines
            .iter()
            .map(|line| line.bytes.clone())
            .collect::<Vec<_>>()
    };
    // A cell is 6 wide here.
    assert_eq!(lines(&wrapped(10.0), Some(12.0)), [0..2, 2..4, 4..6]);
    assert_eq!(lines(&wrapped(10.0), Some(13.0)), [0..2, 2..4, 4..6]);
    assert_eq!(lines(&wrapped(10.0), Some(0.0)).len(), 6);
    // Without wrapping, a width changes nothing, and neither does none.
    let one_line = |found: Vec<std::ops::Range<usize>>| found.len() == 1 && found[0] == (0..6);
    assert!(one_line(lines(&style(10.0), Some(12.0))));
    assert!(one_line(lines(&wrapped(10.0), None)));
}

#[test]
fn a_caret_has_no_stop_before_a_line_break_and_an_empty_line_has_one() {
    let mut measurer = MonospaceMeasurer;
    let text = style(10.0);
    let geometry = measurer.geometry("a\nb", &text, None);
    let stops: Vec<usize> = geometry.carets.iter().map(|stop| stop.byte).collect();
    assert_eq!(stops, [0, 2, 3]);
    let ranges: Vec<_> = geometry.clusters.iter().map(|c| c.bytes.clone()).collect();
    assert_eq!(ranges, [0..1, 2..3]);
    // The offset before the break is found from the grapheme before it.
    assert_eq!(
        geometry.caret(1),
        geometry.carets[0].rect.translated(at(6.0, 0.0))
    );
    assert_eq!(
        geometry.caret_at(1, Affinity::Upstream),
        geometry
            .caret_at(0, Affinity::Downstream)
            .translated(at(6.0, 0.0)),
    );
    assert_eq!(geometry.carets[0].rect.width, 1.0);
    assert_eq!(geometry.carets[0].rect.height, 14.0);

    // An empty line has a stop of its own.
    let geometry = measurer.geometry("a\n\nb", &text, None);
    let stops: Vec<usize> = geometry.carets.iter().map(|stop| stop.byte).collect();
    assert_eq!(stops, [0, 2, 3, 4]);
    assert_eq!(geometry.lines[1].bytes, 2..2);
    assert_eq!(geometry.hit(at(1.0, 35.0)), 3);
}

#[test]
fn directions_come_from_the_blocks_and_neighbours_and_rtl_moves_lines_to_the_right() {
    let mut measurer = MonospaceMeasurer;
    let text = style(10.0);
    let hebrew = measurer.geometry("\u{5d0}\u{5d1}", &text, None);
    assert!(hebrew.lines[0].rtl && hebrew.clusters.iter().all(|c| c.rtl));
    // Logical order runs right to left: the first letter is on the right.
    assert!(hebrew.clusters[0].rect.x > hebrew.clusters[1].rect.x);
    // A space takes the direction of the grapheme before it.
    let mixed = measurer.geometry("ab \u{5d0}", &text, None);
    let directions: Vec<bool> = mixed.clusters.iter().map(|c| c.rtl).collect();
    assert_eq!(directions, [false, false, false, true]);
    // A forced base direction sets the line's, not the letters'.
    let forced = TextStyle {
        base: Some(true),
        ..text.clone()
    };
    let latin = measurer.geometry("ab", &forced, None);
    assert!(latin.lines[0].rtl && latin.clusters.iter().all(|c| !c.rtl));
    // `rtl` shifts the lines of a wrapped block to the right edge of a finite
    // width, and does not move a block that is not wrapped.
    let right = TextStyle {
        rtl: true,
        ..text.clone()
    };
    assert_eq!(
        measurer.geometry("ab", &right, Some(100.0)).clusters[0]
            .rect
            .x,
        0.0
    );
    let right = TextStyle {
        wrap: TextWrap::Word,
        ..right
    };
    let shifted = measurer.geometry("ab", &right, Some(100.0));
    assert_eq!(shifted.clusters[0].rect.x, 88.0);
    // `align` is not read.
    let end = TextStyle {
        align: glassmere_scene::TextAlign::End,
        ..text
    };
    assert_eq!(
        measurer.geometry("ab", &end, Some(100.0)).clusters[0]
            .rect
            .x,
        0.0
    );
}

#[test]
fn a_dash_with_a_non_finite_offset_draws_solid_like_one_with_a_bad_length() {
    // The documented ways to draw solid: no pattern, a negative, non-finite or
    // empty length, a sum of nothing, and an offset that is not finite.
    let bad_length = [
        Dash::new([]),
        Dash::new([-1.0, 2.0]),
        Dash::new([f32::NAN, 2.0]),
        Dash::new([f32::INFINITY, 2.0]),
        Dash::new([0.0, 0.0]),
        // Each is a length, but not together.
        Dash::new([f32::MAX, f32::MAX]),
    ];
    for dash in &bad_length {
        assert_eq!(dash.pattern(), None, "{dash:?}");
    }
    for offset in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let dash = Dash {
            offset,
            ..Dash::new([2.0, 1.0])
        };
        assert_eq!(dash.pattern(), None, "an offset of {offset}");
        // The same pattern with an offset that is a number draws dashes.
        assert_eq!(
            Dash {
                offset: 1.0,
                ..dash
            }
            .pattern(),
            Some(vec![2.0, 1.0])
        );
    }
    // However far the offset is, as long as it is finite: it wraps, and the
    // pattern is not the renderer's to refuse.
    for offset in [-1.0e6, 0.0, 1.0e30] {
        let dash = Dash {
            offset,
            ..Dash::new([2.0, 1.0])
        };
        assert_eq!(
            dash.pattern(),
            Some(vec![2.0, 1.0]),
            "an offset of {offset}"
        );
    }
    // An odd list is repeated to pair up the drawn and the skipped.
    assert_eq!(
        Dash::new([1.0, 2.0, 3.0]).pattern(),
        Some(vec![1.0, 2.0, 3.0, 1.0, 2.0, 3.0])
    );
}
