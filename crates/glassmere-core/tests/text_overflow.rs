//! `text_overflow: Ellipsis`: a line that is wider than its box ends with `…`.
use glassmere_core::{
    Context, Event, ItemId, Key, Label, Length, ListModel, ListState, Modifiers, MonospaceMeasurer,
    Role, Style, StyleSheet, TextCut, TextOverflow, TextWrap, TreeItem, TreeModel, Ui,
    VirtualListOptions,
};
use glassmere_scene::{Point, Primitive, Rect, Size, TextGeometry, TextMeasurer, TextStyle};
use unicode_segmentation::UnicodeSegmentation;

const LONG: &str = "The quick brown fox jumps over the lazy dog";

fn show(context: &mut Context, text: &str, width: f32, overflow: TextOverflow) {
    let style = Style::default()
        .width(Length::Px(width))
        .text_overflow(overflow);
    show_styled(context, text, style);
}

fn show_styled(context: &mut Context, text: &str, style: Style) {
    let text = text.to_owned();
    context.run(
        Size::new(500.0, 100.0),
        &mut MonospaceMeasurer,
        move |ui: &mut Ui<'_>| {
            ui.keyed("label", |ui| {
                ui.label(Label::new(text.clone()).style(style.clone()));
            });
        },
    );
}

/// The text the label draws.
fn drawn(context: &Context) -> String {
    context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Text { text, .. } | Primitive::StyledText { text, .. } => Some(text.clone()),
            _ => None,
        })
        .expect("the label is drawn")
}

/// The width of the narrowest clip the label's text is drawn inside.
fn clipped_to(context: &Context) -> f32 {
    let mut clips = Vec::new();
    for primitive in &context.scene().primitives {
        match primitive {
            Primitive::PushClip(rect) => clips.push(rect.width),
            Primitive::PopClip => {
                clips.pop();
            }
            Primitive::Text { .. } | Primitive::StyledText { .. } => {
                return clips.into_iter().fold(f32::INFINITY, f32::min);
            }
            _ => {}
        }
    }
    panic!("the label is drawn");
}

fn width(text: &str) -> f32 {
    MonospaceMeasurer
        .measure_styled(text, &TextStyle::default(), None)
        .width
}

#[test]
fn without_it_the_text_is_all_there_and_cut_at_the_edge() {
    let mut context = Context::new();
    show(&mut context, LONG, 100.0, TextOverflow::Clip);
    assert_eq!(drawn(&context), LONG);
    assert!(width(LONG) > 100.0);
    assert_eq!(clipped_to(&context), 100.0);
}

#[test]
fn a_style_that_says_nothing_ends_an_overlong_line_with_an_ellipsis() {
    let mut context = Context::new();
    show_styled(
        &mut context,
        LONG,
        Style::default().width(Length::Px(100.0)),
    );
    let shown = drawn(&context);
    assert!(shown.ends_with('\u{2026}'), "{shown}");
    assert!(width(&shown) <= 100.0 + 0.01, "{shown}");
}

#[test]
fn an_overlong_line_ends_with_an_ellipsis_where_the_next_character_would_not_fit() {
    let mut context = Context::new();
    show(&mut context, LONG, 100.0, TextOverflow::Ellipsis);
    let shown = drawn(&context);
    assert!(shown.ends_with('\u{2026}'), "{shown}");
    assert!(shown.len() < LONG.len());
    assert!(LONG.starts_with(shown.trim_end_matches('\u{2026}')));
    assert!(width(&shown) <= 100.0 + 0.01, "{shown}: {}", width(&shown));
    // The next character on would not have fitted.
    let kept = shown.trim_end_matches('\u{2026}').chars().count();
    let longer: String = LONG.chars().take(kept + 1).chain(['\u{2026}']).collect();
    assert!(width(&longer) > 100.0, "{longer}: {}", width(&longer));
}

#[test]
fn it_follows_the_room_the_box_has() {
    let mut context = Context::new();
    show(&mut context, LONG, 100.0, TextOverflow::Ellipsis);
    let narrow = drawn(&context);
    show(&mut context, LONG, 220.0, TextOverflow::Ellipsis);
    let wide = drawn(&context);
    assert!(wide.len() > narrow.len(), "{narrow} then {wide}");
    assert!(wide.ends_with('\u{2026}'));
    // Wide enough for all of it: no ellipsis.
    show(&mut context, LONG, 900.0, TextOverflow::Ellipsis);
    assert_eq!(drawn(&context), LONG);
    // And narrow again.
    show(&mut context, LONG, 100.0, TextOverflow::Ellipsis);
    assert_eq!(drawn(&context), narrow);
}

#[test]
fn a_new_text_is_cut_afresh() {
    let mut context = Context::new();
    show(&mut context, LONG, 100.0, TextOverflow::Ellipsis);
    show(
        &mut context,
        "Pack my box with five dozen liquor jugs",
        100.0,
        TextOverflow::Ellipsis,
    );
    let shown = drawn(&context);
    assert!(shown.starts_with("Pack"), "{shown}");
    assert!(shown.ends_with('\u{2026}'));
}

#[test]
fn a_label_that_stops_ellipsizing_draws_all_of_its_text() {
    let mut context = Context::new();
    show(&mut context, LONG, 100.0, TextOverflow::Ellipsis);
    assert!(drawn(&context).ends_with('\u{2026}'));
    // The same keyed label with other text and no ellipsis any more.
    show(&mut context, "Pack my box", 100.0, TextOverflow::Clip);
    assert_eq!(drawn(&context), "Pack my box");
    // Wrapping instead of clipping ends it as well.
    show(&mut context, LONG, 100.0, TextOverflow::Ellipsis);
    assert!(drawn(&context).ends_with('\u{2026}'));
    let wrapping = Style {
        wrap: TextWrap::Word,
        ..Style::default()
            .width(Length::Px(100.0))
            .text_overflow(TextOverflow::Ellipsis)
    };
    show_styled(&mut context, LONG, wrapping);
    assert_eq!(drawn(&context), LONG);
}

#[test]
fn the_name_a_screen_reader_gets_is_the_whole_text() {
    let mut context = Context::new();
    show(&mut context, LONG, 100.0, TextOverflow::Ellipsis);
    let node = context.node(context.find(&["label"]).unwrap()).unwrap();
    assert_eq!(node.semantics.label, LONG);
    assert_eq!(node.semantics.role, Role::Label);
}

/// A measurer that gives every code point a cell of its own, as a font does
/// that draws a combining mark or a joiner as a glyph: the start of a
/// cluster measures narrower than the cluster, so only the cut itself keeps
/// a cluster whole.
struct PerCodePoint;

impl TextMeasurer for PerCodePoint {
    fn measure_styled(&mut self, text: &str, style: &TextStyle, width: Option<f32>) -> Size {
        let cells = "x".repeat(text.chars().count());
        MonospaceMeasurer.measure_styled(&cells, style, width)
    }

    fn geometry(&mut self, text: &str, style: &TextStyle, width: Option<f32>) -> TextGeometry {
        MonospaceMeasurer.geometry(text, style, width)
    }
}

#[test]
fn it_cuts_between_characters_that_belong_together() {
    // A family emoji is seven code points and one character; accents combine.
    let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\u{200D}\u{1F466}";
    let text = format!("e\u{301}e\u{301}e\u{301}{family}{family}");
    let boundaries: Vec<usize> = text
        .grapheme_indices(true)
        .map(|(at, _)| at)
        .chain([text.len()])
        .collect();
    let cell = 0.6 * 16.0;
    // Twenty code points: a room for each count of cells short of all of them,
    // and half a cell over, so a cut inside a cluster would fit.
    for cells in 1..20 {
        let room = cells as f32 * cell + 0.5;
        let mut context = Context::new();
        let label = Label::new(text.clone()).style(
            Style::default()
                .width(Length::Px(room))
                .text_overflow(TextOverflow::Ellipsis),
        );
        context.run(
            Size::new(500.0, 100.0),
            &mut PerCodePoint,
            |ui: &mut Ui<'_>| {
                ui.keyed("label", |ui| {
                    ui.label(label.clone());
                });
            },
        );
        let shown = drawn(&context);
        let kept = shown.strip_suffix('\u{2026}').expect(&shown);
        assert!(text.starts_with(kept), "{kept:?}");
        // Whole clusters only: no lone combining mark, joiner or half a family.
        assert!(boundaries.contains(&kept.len()), "{cells}: {kept:?}");
        // And as many as fit: the next cluster would not have.
        let next = boundaries.iter().find(|&&at| at > kept.len()).unwrap();
        let longer = format!("{}\u{2026}", &text[..*next]);
        assert!(
            longer.chars().count() as f32 * cell > room,
            "{cells}: {kept:?}"
        );
    }
}

#[test]
fn a_stylesheet_has_text_overflow() {
    let sheet = StyleSheet::parse(
        "class cell {\ntext-overflow: ellipsis\n}\nclass plain {\ntext-overflow: clip\n}",
    )
    .unwrap();
    assert_eq!(
        sheet.class("cell").unwrap().text_overflow,
        TextOverflow::Ellipsis
    );
    assert_eq!(
        sheet.class("plain").unwrap().text_overflow,
        TextOverflow::Clip
    );
    assert!(StyleSheet::parse("class bad {\ntext-overflow: fade\n}").is_err());
}

#[test]
fn a_line_in_a_tree_row_that_fills_the_row_ends_with_an_ellipsis_at_the_edge_of_the_tree() {
    let item = |id: u64, parent: Option<u64>| {
        let mut item = TreeItem::new(ItemId(id), "row");
        item.parent = parent.map(ItemId);
        item
    };
    let mut tree = TreeModel::new(vec![item(1, None), item(2, Some(1))]).unwrap();
    tree.set_expanded(ItemId(1), true);
    let list = ListState::default();
    let mut context = Context::new();
    context.run(
        Size::new(500.0, 100.0),
        &mut MonospaceMeasurer,
        |ui: &mut Ui<'_>| {
            let options = VirtualListOptions {
                height: 80.0,
                row_height: 24.0,
                style: Style::default().width(Length::Px(200.0)),
                ..VirtualListOptions::default()
            };
            ui.tree_view_with(
                &tree,
                &list,
                options,
                |_| (),
                |ui, _, index, _| {
                    ui.keyed("label", |ui| {
                        ui.label(
                            Label::new(format!("{LONG} {index}")).style(
                                Style::default()
                                    .width(Length::Percent(1.0))
                                    .min_width(Length::Px(0.0))
                                    .shrink(1.0)
                                    .text_overflow(TextOverflow::Ellipsis),
                            ),
                        );
                    });
                },
            );
        },
    );
    let rows: Vec<_> = context
        .snapshots()
        .into_iter()
        .filter(|node| {
            node.semantics.role == Role::Label && node.semantics.label.starts_with("The quick")
        })
        .collect();
    assert_eq!(rows.len(), 2);
    // The tree is 200 wide and its second row is indented by 18.
    for row in rows {
        assert!(row.bounds.x + row.bounds.width <= 200.0, "{:?}", row.bounds);
    }
    let drawn: Vec<String> = context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Text { text, .. } | Primitive::StyledText { text, .. } => Some(text.clone()),
            _ => None,
        })
        .filter(|text| text.starts_with("The quick"))
        .collect();
    assert_eq!(drawn.len(), 2, "{drawn:?}");
    assert!(
        drawn.iter().all(|text| text.ends_with('\u{2026}')),
        "{drawn:?}"
    );
}

const PATH: &str = "/home/ana/projects/glassmere/crates/core/src/tree/ellipsis.rs";

fn show_cut(context: &mut Context, text: &str, style: Style, cut: TextCut, selectable: bool) {
    let mut label = Label::new(text).style(style).cut(cut);
    if selectable {
        label = label.selectable();
    }
    context.run(
        Size::new(900.0, 100.0),
        &mut MonospaceMeasurer,
        move |ui: &mut Ui<'_>| {
            ui.keyed("label", |ui| ui.label(label.clone()));
        },
    );
}

fn wide(width: f32) -> Style {
    Style::default().width(Length::Px(width))
}

#[test]
fn cut_at_the_start_a_line_keeps_its_end_and_follows_the_box() {
    let mut context = Context::new();
    let mut lengths = Vec::new();
    for room in [100.0, 220.0, 100.0] {
        show_cut(&mut context, PATH, wide(room), TextCut::Start, false);
        let shown = drawn(&context);
        let kept = shown.strip_prefix('\u{2026}').expect(&shown);
        assert!(PATH.ends_with(kept), "{shown}");
        assert!(width(&shown) <= room + 0.01, "{shown}");
        // The next character back would not have fitted.
        let longer = format!("\u{2026}{}", &PATH[PATH.len() - kept.len() - 1..]);
        assert!(width(&longer) > room, "{longer}");
        lengths.push(shown.len());
    }
    assert!(lengths[1] > lengths[0] && lengths[2] == lengths[0]);
    show_cut(&mut context, PATH, wide(900.0), TextCut::Start, false);
    assert_eq!(drawn(&context), PATH);
    // Exactly as wide as the text: nothing is cut.
    show_cut(&mut context, PATH, wide(width(PATH)), TextCut::Start, false);
    assert_eq!(drawn(&context), PATH);
    let node = context.node(context.find(&["label"]).unwrap()).unwrap();
    assert_eq!(node.semantics.label, PATH);
}

#[test]
fn changing_the_cut_alone_cuts_again() {
    let mut context = Context::new();
    show_cut(&mut context, LONG, wide(100.0), TextCut::End, false);
    assert!(drawn(&context).ends_with('\u{2026}'));
    show_cut(&mut context, LONG, wide(100.0), TextCut::Start, false);
    assert!(drawn(&context).starts_with('\u{2026}'));
    show_cut(&mut context, LONG, wide(100.0), TextCut::End, false);
    assert!(drawn(&context).ends_with('\u{2026}'));
}

#[test]
fn a_label_that_clips_or_wraps_ignores_the_cut() {
    for style in [
        wide(100.0).text_overflow(TextOverflow::Clip),
        wide(100.0).wrap(TextWrap::Word),
    ] {
        let mut context = Context::new();
        show_cut(&mut context, LONG, style, TextCut::Start, false);
        assert_eq!(drawn(&context), LONG);
    }
}

#[test]
fn a_right_to_left_line_loses_its_logical_start() {
    let text = "\u{5d0}\u{5d1}\u{5d2}\u{5d3}\u{5d4}\u{5d5}\u{5d6}\u{5d7}\u{5d8}\u{5d9}";
    let mut context = Context::new();
    show_cut(&mut context, text, wide(48.0), TextCut::Start, false);
    let shown = drawn(&context);
    let kept = shown.strip_prefix('\u{2026}').expect(&shown);
    assert!(!kept.is_empty() && text.ends_with(kept), "{shown}");
}

#[test]
fn a_selectable_label_cut_at_the_start_selects_what_is_under_the_pointer() {
    let mut context = Context::new();
    // Ten cells: `…` and the last nine characters.
    show_cut(&mut context, PATH, wide(96.0), TextCut::Start, true);
    assert_eq!(drawn(&context), "\u{2026}lipsis.rs");
    let bounds = context
        .node(context.find(&["label"]).unwrap())
        .unwrap()
        .bounds;
    let at = |cell: f32| Point {
        x: bounds.x + cell * 9.6 + 1.0,
        y: bounds.y + bounds.height / 2.0,
    };
    let highlight = |context: &Context| -> Vec<Rect> {
        context
            .scene()
            .primitives
            .iter()
            .filter_map(|primitive| match primitive {
                Primitive::Quad { rect, color, .. } if *color == context.theme().highlight => {
                    Some(*rect)
                }
                _ => None,
            })
            .collect()
    };
    let drag = |context: &mut Context, from: Point, to: Point| {
        context.event(Event::pointer_moved(from));
        context.event(Event::pointer_down());
        context.event(Event::pointer_moved(to));
        context.event(Event::pointer_up());
        show_cut(context, PATH, wide(96.0), TextCut::Start, true);
    };
    // The last two characters.
    drag(&mut context, at(8.0), at(10.0));
    assert_eq!(context.selected_text(), Some("rs"));
    let rects = highlight(&context);
    assert_eq!(rects.len(), 1, "{rects:?}");
    assert!(
        (rects[0].x - (bounds.x + 8.0 * 9.6)).abs() < 0.01,
        "{rects:?}"
    );
    assert!((rects[0].width - 2.0 * 9.6).abs() < 0.01, "{rects:?}");
    // Across the `…`: the hidden start is taken too, and the `…` shows it.
    drag(&mut context, at(9.8), at(0.0));
    assert_eq!(context.selected_text(), Some(PATH));
    let rects = highlight(&context);
    let width: f32 = rects.iter().map(|rect| rect.width).sum();
    assert!((width - 10.0 * 9.6).abs() < 0.01, "{rects:?}");
    // By the keyboard the caret walks the whole text, hidden part and all.
    for (key, shift) in [(Key::Home, false), (Key::ArrowRight, true)] {
        context.event(Event::KeyDown {
            key,
            modifiers: Modifiers {
                shift,
                ..Modifiers::default()
            },
            repeat: false,
        });
    }
    show_cut(&mut context, PATH, wide(96.0), TextCut::Start, true);
    assert_eq!(context.selected_text(), Some("/"));
    assert!((highlight(&context)[0].width - 9.6).abs() < 0.01);
    // Shift and End take the whole line, whose end is all that is shaped.
    context.event(Event::KeyDown {
        key: Key::End,
        modifiers: Modifiers {
            shift: true,
            ..Modifiers::default()
        },
        repeat: false,
    });
    show_cut(&mut context, PATH, wide(96.0), TextCut::Start, true);
    assert_eq!(context.selected_text(), Some(PATH));
    let node = context.node(context.find(&["label"]).unwrap()).unwrap();
    assert_eq!(node.semantics.label, PATH);
}

/// What `cut_text` answers in a declaration.
fn cut(context: &mut Context, text: &str, style: &TextStyle, room: f32, cut: TextCut) -> String {
    let mut out = String::new();
    context.run(
        Size::new(500.0, 100.0),
        &mut MonospaceMeasurer,
        |ui: &mut Ui<'_>| out = ui.cut_text(text, style, room, cut),
    );
    out
}

#[test]
fn cut_text_cuts_either_end_and_keeps_what_fits() {
    let mut context = Context::new();
    let style = TextStyle::default();
    let mut ask = |text: &str, room: f32, end| cut(&mut context, text, &style, room, end);
    let room = 5.0 * 9.6;
    assert_eq!(ask("abcdefgh", room, TextCut::End), "abcd\u{2026}");
    assert_eq!(ask("abcdefgh", room, TextCut::Start), "\u{2026}efgh");
    assert_eq!(ask("abcde", room, TextCut::Start), "abcde");
    assert_eq!(ask("", room, TextCut::Start), "");
    assert_eq!(ask("", -1.0, TextCut::End), "");
    assert_eq!(ask("abc", f32::INFINITY, TextCut::Start), "abc");
    for room in [1.0, 0.0, -5.0, f32::NAN] {
        assert_eq!(ask("abc", room, TextCut::Start), "\u{2026}", "{room}");
        assert_eq!(ask("abc", room, TextCut::End), "\u{2026}", "{room}");
    }
    assert_eq!(ask("a long\nline", room, TextCut::Start), "a long\nline");
    // Clusters stay whole: a flag is two code points, an accent combines.
    let text = "abc\u{1f1f8}\u{1f1f0}e\u{301}e\u{301}";
    assert_eq!(
        ask(text, 4.0 * 9.6, TextCut::Start),
        "\u{2026}\u{1f1f8}\u{1f1f0}e\u{301}e\u{301}"
    );
}

#[test]
fn cut_text_follows_the_style_and_the_width() {
    let mut context = Context::new();
    let small = TextStyle::default();
    let big = TextStyle {
        font_size: 32.0,
        ..TextStyle::default()
    };
    let first = cut(&mut context, LONG, &small, 100.0, TextCut::End);
    let bigger = cut(&mut context, LONG, &big, 100.0, TextCut::End);
    assert!(bigger.len() < first.len(), "{first} then {bigger}");
    assert_eq!(cut(&mut context, LONG, &small, 100.0, TextCut::End), first);
    let wider = cut(&mut context, LONG, &small, 200.0, TextCut::End);
    assert!(wider.len() > first.len());
}

/// Counts what is measured.
struct Counting(usize);

impl TextMeasurer for Counting {
    fn measure_styled(&mut self, text: &str, style: &TextStyle, width: Option<f32>) -> Size {
        self.0 += 1;
        MonospaceMeasurer.measure_styled(text, style, width)
    }

    fn geometry(&mut self, text: &str, style: &TextStyle, width: Option<f32>) -> TextGeometry {
        MonospaceMeasurer.geometry(text, style, width)
    }
}

#[test]
fn cut_text_is_worked_out_once_while_it_is_asked_for_every_time() {
    let mut context = Context::new();
    let mut measurer = Counting(0);
    let mut declare = |ask: bool| {
        let before = measurer.0;
        context.run(Size::new(500.0, 100.0), &mut measurer, |ui: &mut Ui<'_>| {
            if ask {
                let style = ui.text_style();
                assert!(!ui.cut_text(LONG, &style, 100.0, TextCut::Start).is_empty());
            }
        });
        measurer.0 - before
    };
    assert!(declare(true) > 1);
    assert_eq!(declare(true), 0);
    assert_eq!(declare(true), 0);
    // A declaration that does not ask lets go of it.
    assert_eq!(declare(false), 0);
    assert!(declare(true) > 1);
}

#[test]
fn a_presentational_label_is_cut_at_the_start_too() {
    let mut context = Context::new();
    context.run(
        Size::new(500.0, 100.0),
        &mut MonospaceMeasurer,
        |ui: &mut Ui<'_>| {
            let cut = Label::new(LONG).cut(TextCut::Start).presentational();
            ui.label(cut.style(wide(120.0)));
        },
    );
    let shown = drawn(&context);
    assert!(
        shown.starts_with('…') && shown.ends_with("lazy dog"),
        "{shown}"
    );
    let reported = context.snapshots();
    assert!(reported.iter().all(|node| node.semantics.label != LONG));
}
