//! What each kind of change asks the context to redo, as the architecture
//! blog post's table says: nothing, paint only, text, layout, scroll, theme.
use glassmere_core::{Context, Dirty, Event, FrameStats, Length, MonospaceMeasurer, Style, Ui};
use glassmere_scene::{Color, Point, Size};

const SIZE: Size = Size::new(400.0, 300.0);

fn run(context: &mut Context, view: impl FnOnce(&mut Ui<'_>)) -> FrameStats {
    context.run(SIZE, &mut MonospaceMeasurer, view)
}

#[derive(Clone)]
struct Knobs {
    colour: Color,
    radius: f32,
    text: &'static str,
    width: f32,
    padding: f32,
    gap: f32,
    grow: f32,
}

impl Default for Knobs {
    fn default() -> Self {
        Self {
            colour: Color::rgb(10, 20, 30),
            radius: 4.0,
            text: "ab",
            width: 100.0,
            padding: 4.0,
            gap: 4.0,
            grow: 0.0,
        }
    }
}

fn view(ui: &mut Ui<'_>, knobs: &Knobs) {
    ui.keyed("page", |ui| {
        ui.column(
            Style {
                gap: knobs.gap,
                padding: knobs.padding,
                ..Style::default()
            },
            |ui| {
                ui.keyed("card", |ui| {
                    ui.container(
                        Style {
                            background: Some(knobs.colour),
                            radius: knobs.radius,
                            width: Length::Px(knobs.width),
                            grow: knobs.grow,
                            ..Style::default()
                        },
                        |ui| {
                            ui.keyed("text", |ui| ui.label(knobs.text));
                        },
                    );
                });
                ui.keyed("other", |ui| ui.label("other"));
                ui.keyed("button", |ui| {
                    ui.button("Press");
                });
                ui.keyed("scroll", |ui| {
                    ui.scroll(
                        Style {
                            height: Length::Px(60.0),
                            width: Length::Px(200.0),
                            ..Style::default()
                        },
                        |ui| {
                            for row in 0..30 {
                                ui.keyed(format!("row{row}"), |ui| ui.label(format!("row {row}")));
                            }
                        },
                    );
                });
            },
        );
    });
}

fn settled(knobs: &Knobs) -> Context {
    let mut context = Context::new();
    run(&mut context, |ui| view(ui, knobs));
    run(&mut context, |ui| view(ui, knobs));
    context
}

/// A declaration that changes nothing is reconciliation only: no layout pass, no scene
/// rebuilt, no dirty flag.
#[test]
fn nothing_changed_asks_for_no_layout_and_no_scene() {
    let knobs = Knobs::default();
    let mut context = settled(&knobs);
    let stats = run(&mut context, |ui| view(ui, &knobs));
    assert_eq!(stats.layout_passes, 0);
    assert!(!stats.scene_rebuilt);
    assert!(stats.dirty.is_empty(), "{:?}", stats.dirty);
    assert_eq!(stats.created + stats.removed, 0);
}

/// A new colour or radius asks for paint and no layout, and measures no text.
#[test]
fn colour_and_radius_repaint_without_layout() {
    let knobs = Knobs::default();
    let mut context = settled(&knobs);
    let changed = Knobs {
        colour: Color::rgb(200, 20, 30),
        ..knobs.clone()
    };
    let stats = run(&mut context, |ui| view(ui, &changed));
    assert_eq!(stats.layout_passes, 0, "colour asked for layout");
    assert!(stats.scene_rebuilt);
    assert!(stats.dirty.contains(Dirty::PAINT));
    assert!(!stats.dirty.contains(Dirty::LAYOUT));
    assert_eq!(stats.text_measures, 0);
    let rounder = Knobs {
        radius: 9.0,
        ..changed
    };
    let stats = run(&mut context, |ui| view(ui, &rounder));
    assert_eq!(stats.layout_passes, 0, "radius asked for layout");
    assert!(stats.scene_rebuilt);
    assert!(!stats.dirty.contains(Dirty::LAYOUT));
}

/// Hovering and pressing a button repaint it and ask for no layout.
#[test]
fn hover_and_press_repaint_without_layout() {
    let knobs = Knobs::default();
    let mut context = settled(&knobs);
    let button = context.find(&["page", "button"]).unwrap();
    let bounds = context.node(button).unwrap().bounds;
    let at = Point {
        x: bounds.x + bounds.width / 2.0,
        y: bounds.y + bounds.height / 2.0,
    };
    context.event(Event::PointerMoved(at));
    let stats = run(&mut context, |ui| view(ui, &knobs));
    assert_eq!(stats.layout_passes, 0, "hover asked for layout");
    assert!(stats.scene_rebuilt);
    context.event(Event::PointerDown);
    let stats = run(&mut context, |ui| view(ui, &knobs));
    assert_eq!(stats.layout_passes, 0, "press asked for layout");
    assert!(stats.scene_rebuilt);
}

/// New text is measured again, and layout runs only when the measured size differs.
#[test]
fn text_measures_again_and_lays_out_only_when_the_size_changed() {
    let knobs = Knobs::default();
    let mut context = settled(&knobs);
    // Same number of characters: the monospace measurement is the same.
    let same = Knobs {
        text: "cd",
        ..knobs.clone()
    };
    let stats = run(&mut context, |ui| view(ui, &same));
    assert!(stats.text_measures > 0);
    assert_eq!(
        stats.layout_passes, 0,
        "text of the same size asked for layout"
    );
    assert!(stats.scene_rebuilt);
    assert!(stats.dirty.contains(Dirty::TEXT));
    let longer = Knobs {
        text: "cdefghijkl",
        ..same
    };
    let stats = run(&mut context, |ui| view(ui, &longer));
    assert!(stats.text_measures > 0);
    assert!(
        stats.layout_passes > 0,
        "text of another size did not lay out"
    );
}

/// A new width, padding, gap or grow factor asks for layout.
#[test]
fn width_padding_gap_and_grow_lay_out() {
    for change in [
        |k: &mut Knobs| k.width = 150.0,
        |k: &mut Knobs| k.padding = 12.0,
        |k: &mut Knobs| k.gap = 12.0,
        |k: &mut Knobs| k.grow = 1.0,
    ] {
        let knobs = Knobs::default();
        let mut context = settled(&knobs);
        let mut changed = knobs.clone();
        change(&mut changed);
        let stats = run(&mut context, |ui| view(ui, &changed));
        assert!(stats.layout_passes > 0);
        assert!(stats.scene_rebuilt);
        assert!(stats.dirty.contains(Dirty::LAYOUT));
    }
}

/// Scrolling moves the offset and asks for paint, not for layout.
#[test]
fn scrolling_asks_for_paint_and_no_layout() {
    let knobs = Knobs::default();
    let mut context = settled(&knobs);
    let scroll = context.find(&["page", "scroll"]).unwrap();
    let bounds = context.node(scroll).unwrap().bounds;
    context.event(Event::PointerMoved(Point {
        x: bounds.x + 10.0,
        y: bounds.y + 10.0,
    }));
    run(&mut context, |ui| view(ui, &knobs));
    context.event(Event::Scroll {
        delta_x: 0.0,
        delta_y: 20.0,
    });
    let stats = run(&mut context, |ui| view(ui, &knobs));
    assert_eq!(stats.layout_passes, 0, "scrolling asked for layout");
    assert!(stats.scene_rebuilt);
    assert!(stats.dirty.contains(Dirty::PAINT));
    assert!(!stats.dirty.contains(Dirty::LAYOUT));
}

/// A theme switch drops every paint cache and repaints; with the same fonts it asks
/// for no layout.
#[test]
fn a_theme_switch_repaints_and_lays_out_nothing_when_fonts_stay() {
    let knobs = Knobs::default();
    let mut context = settled(&knobs);
    let before = context.memory().cached_nodes;
    assert!(before > 0);
    context.set_theme(glassmere_core::Theme::light());
    // Every paint cache is dropped at once.
    assert_eq!(context.memory().cached_nodes, 0);
    let stats = run(&mut context, |ui| view(ui, &knobs));
    assert_eq!(stats.layout_passes, 0, "a theme switch asked for layout");
    assert!(stats.scene_rebuilt);
    assert!(stats.paint_nodes > 0);
}

/// Damage rectangles 8 logical pixels apart are one, 9 apart are two, and there are
/// never more than eight.
#[test]
fn damage_is_merged_within_eight_pixels_and_capped_at_eight() {
    // Labels one under the other, `gap` apart, every one changing colour.
    fn labels(ui: &mut Ui<'_>, gap: f32, count: usize, colour: Color, only_ends: bool) {
        ui.column(
            Style {
                gap,
                ..Style::default()
            },
            |ui| {
                for index in 0..count {
                    let touched = !only_ends || index == 0 || index + 1 == count;
                    ui.keyed(format!("l{index}"), |ui| {
                        ui.label(glassmere_core::Label::new("x").style(Style {
                            foreground: Some(if touched { colour } else { Color::WHITE }),
                            ..Style::default()
                        }));
                    });
                }
            },
        );
    }
    let pairs = |gap: f32| {
        let mut context = Context::new();
        for _ in 0..2 {
            run(&mut context, |ui| {
                labels(ui, gap, 2, Color::rgb(1, 2, 3), false);
            });
        }
        run(&mut context, |ui| {
            labels(ui, gap, 2, Color::rgb(9, 9, 9), false);
        });
        context.damage_regions().len()
    };
    assert_eq!(pairs(8.0), 1, "rectangles 8 px apart are merged");
    assert_eq!(pairs(9.0), 2, "rectangles 9 px apart are not");
    let mut context = Context::new();
    let tall = Size::new(400.0, 900.0);
    for colour in [
        Color::rgb(1, 2, 3),
        Color::rgb(1, 2, 3),
        Color::rgb(9, 9, 9),
    ] {
        context.run(tall, &mut MonospaceMeasurer, |ui| {
            labels(ui, 40.0, 12, colour, false);
        });
    }
    assert_eq!(context.damage_regions().len(), 8, "never more than eight");
}

fn id_of(context: &Context, label: &str) -> glassmere_core::NodeId {
    context
        .snapshots()
        .into_iter()
        .find(|node| node.semantics.label == label)
        .unwrap_or_else(|| panic!("no node labelled {label}"))
        .id
}

/// Identity is the call site and its count among the container's widgets: a
/// widget declared on its own line keeps its node when an earlier line stops
/// declaring, and the rows of one line in a loop are told apart only by
/// order unless `Ui::keyed` names them.
#[test]
fn identity_is_the_call_site_and_keyed_rows_follow_their_names() {
    let mut context = Context::new();
    let banner = |ui: &mut Ui<'_>, shown: bool| {
        if shown {
            ui.label("Welcome back");
        }
        ui.text_input("Name", "", |_| ());
    };
    run(&mut context, |ui| banner(ui, true));
    let before = id_of(&context, "Name");
    run(&mut context, |ui| banner(ui, false));
    assert_eq!(id_of(&context, "Name"), before, "the field moved identity");

    // A loop without names: removing the first row hands its node to the next.
    let rows = |ui: &mut Ui<'_>, items: &[&str]| {
        for item in items {
            ui.label(*item);
        }
    };
    let mut context = Context::new();
    run(&mut context, |ui| rows(ui, &["a", "b", "c"]));
    let (a, b) = (id_of(&context, "a"), id_of(&context, "b"));
    run(&mut context, |ui| rows(ui, &["b", "c"]));
    assert_eq!(
        id_of(&context, "b"),
        a,
        "an unkeyed row takes the node above it"
    );
    assert_ne!(id_of(&context, "b"), b);

    // The same loop with `keyed`: a row keeps its node.
    let keyed = |ui: &mut Ui<'_>, items: &[&str]| {
        for item in items {
            ui.keyed(item.to_string(), |ui| ui.label(*item));
        }
    };
    let mut context = Context::new();
    run(&mut context, |ui| keyed(ui, &["a", "b", "c"]));
    let b = id_of(&context, "b");
    run(&mut context, |ui| keyed(ui, &["b", "c"]));
    assert_eq!(id_of(&context, "b"), b, "a keyed row lost its node");
}
