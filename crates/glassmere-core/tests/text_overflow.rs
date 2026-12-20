//! `text_overflow: Ellipsis`: a line that is wider than its box ends with `…`.
use glassmere_core::{
    Context, ItemId, Label, Length, ListModel, ListState, MonospaceMeasurer, Role, Style,
    StyleSheet, TextOverflow, TextWrap, TreeItem, TreeModel, Ui, VirtualListOptions,
};
use glassmere_scene::{Primitive, Size, TextGeometry, TextMeasurer, TextStyle};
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
fn a_line_that_fits_is_left_alone() {
    let mut context = Context::new();
    show(&mut context, "Short", 200.0, TextOverflow::Ellipsis);
    assert_eq!(drawn(&context), "Short");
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
