//! Pins what `docs/performance.md` and `docs/profiling.md` say about which
//! frames declare, lay out and paint, on the form the benchmark scenarios
//! use and on two small applications of their own.

use glassmere_bench::{
    Change, Controls, ControlsMsg, Form, FormMsg, List, ListMsg, Outline, Run, SHOWN, Source,
    Table, WINDOW, controls_part, part, scenarios,
};
use glassmere_core::{
    Action, App, AppDriver, Context, Dirty, Easing, Effects, Event, Label, Length,
    MonospaceMeasurer, NodeId, Style, Transition, Ui,
};
use glassmere_scene::{Color, Point};
use std::time::Duration;

fn form(change: Change) -> Run<Form, MonospaceMeasurer> {
    Run::new(Form::new(300, change), MonospaceMeasurer)
}

/// A frame with no input declares nothing; a message declares the whole form
/// again, and behind `Ui::memo` the rows are skipped.
#[test]
fn a_message_declares_the_form_and_an_idle_frame_does_not() {
    let mut run = form(Change::Heading);
    let idle = run.frame([]);
    assert!(!idle.declared);
    assert_eq!(idle.elements, 0);

    let declared = run.frame([FormMsg::Tick]);
    assert!(declared.declared);
    // 300 rows of a row container and four widgets, the heading, the scroll
    // area and the keyed form.
    assert_eq!(declared.elements, 300 * 5 + 2);
    assert_eq!((declared.created, declared.removed), (0, 0));

    let mut run = Run::new(Form::memoized(300), MonospaceMeasurer);
    let stats = run.frame([FormMsg::Tick]);
    assert_eq!(stats.skipped, 300);
    assert_eq!(stats.elements, 302);
}

/// One row's text changes a frame, as `form/one-row` says: the heading and
/// that row are measured again, and no other.
#[test]
fn one_row_changes_the_text_of_one_row_a_frame() {
    let mut run = form(Change::OneRow);
    for tick in 1..=2 * SHOWN {
        let stats = run.frame([FormMsg::Tick]);
        assert_eq!(stats.text_measures, 2, "tick {tick}");
    }
}

/// A keyed child added to a long list is one node made, and removed from it
/// one node removed.
#[test]
fn a_keyed_child_that_comes_and_goes_is_one_node_made_then_one_removed() {
    let mut run = Run::new(List::new(1_000), MonospaceMeasurer);
    let came = run.frame([ListMsg::Toggle]);
    assert_eq!((came.created, came.removed), (1, 0));
    let went = run.frame([ListMsg::Toggle]);
    assert_eq!((went.created, went.removed), (0, 1));
}

/// A wheel step over a plain scroll area moves every box and declares and
/// lays out nothing.
#[test]
fn a_wheel_step_over_a_scroll_area_declares_nothing() {
    let mut run = form(Change::Heading);
    run.context
        .event(Event::pointer_moved(Point { x: 600.0, y: 400.0 }));
    run.frame([]);
    run.context.event(Event::scroll(0.0, 120.0));
    let stats = run.frame([]);
    assert!(!stats.declared);
    assert_eq!(stats.elements, 0);
    assert_eq!(stats.layout_passes, 0);
    assert!(stats.paint_nodes > 0);
}

/// The pointer moving between widgets the view did not observe repaints a few
/// nodes and declares and lays out nothing.
#[test]
fn hover_between_unobserved_widgets_only_repaints() {
    let mut run = form(Change::Heading);
    for at in 1..8usize {
        let over = part(&run.context, at / 3 % SHOWN, 1 + at % 3);
        run.context.event(Event::pointer_moved(Point {
            x: over.x + over.width / 2.0,
            y: over.y + over.height / 2.0,
        }));
        let stats = run.frame([]);
        assert!(!stats.declared, "step {at}");
        assert_eq!(stats.layout_passes, 0, "step {at}");
        assert!((1..=8).contains(&stats.paint_nodes), "step {at}");
    }
}

/// A colour change reaches paint and not layout; a text change reaches layout;
/// a change of the window's width declares and lays out.
#[test]
fn colour_reaches_paint_text_reaches_layout_and_a_resize_both() {
    let mut run = form(Change::Colours);
    let colours = run.frame([FormMsg::Tick]);
    assert!(colours.declared);
    assert_eq!(colours.layout_passes, 0);
    assert!(!colours.dirty.contains(Dirty::LAYOUT));
    assert!(colours.dirty.contains(Dirty::PAINT));

    let mut run = form(Change::Texts);
    let texts = run.frame([FormMsg::Tick]);
    assert_eq!(texts.layout_passes, 1);
    assert!(texts.dirty.contains(Dirty::LAYOUT));

    let mut run = form(Change::Heading);
    run.size.width -= 200.0;
    let resized = run.frame([]);
    assert!(resized.declared);
    assert_eq!(resized.layout_passes, 1);
}

/// The contracts `examples/bench.rs` asserts, which no job runs: the first
/// frame of an application declares, and frames with no input after it
/// declare nothing.
fn opens_declaring_then_idles<A: App>(mut app: A) {
    let mut driver = AppDriver::new(|| true);
    let mut context = Context::new();
    let mut frame = || driver.frame(&mut app, &mut context, WINDOW, &mut MonospaceMeasurer);
    let open = frame();
    assert!(open.declared && open.elements > 0);
    // The table declares once more after its opening frame, before it settles.
    frame();
    for step in 0..3 {
        assert!(!frame().declared, "idle frame {step}");
    }
}

#[test]
fn the_table_the_tree_and_the_source_open_declaring_and_then_idle() {
    opens_declaring_then_idles(Table::new());
    opens_declaring_then_idles(Outline::with_nodes(1_000));
    opens_declaring_then_idles(Source::new(1_000));
}

/// The scenarios that send input assert, in a debug build, that each step of
/// it reached a widget; `cargo bench` runs a scenario once in a test, so this
/// takes two cycles of each.
#[test]
fn every_input_of_the_interaction_scenarios_reaches_a_widget() {
    for scenario in scenarios().into_iter().filter(|scenario| {
        ["form/interact", "controls/interact", "combo/navigate"].contains(&scenario.name)
    }) {
        let mut built = (scenario.build)();
        for _ in 0..12 {
            built.step();
        }
    }
}

/// The first `rows` rows of the controls, every part of them, in the window.
fn controls_parts_are_in_the_window(context: &Context, rows: usize) {
    for row in 0..rows {
        for index in 0..8 {
            let rect = controls_part(context, row, index);
            assert!(
                rect.width > 0.0 && rect.height > 0.0,
                "row {row} part {index}"
            );
            assert!(
                rect.x >= 0.0
                    && rect.y >= 0.0
                    && rect.x + rect.width <= WINDOW.width
                    && rect.y + rect.height <= WINDOW.height,
                "row {row} part {index}: {rect:?}"
            );
        }
    }
}

/// The controls scenarios hover and click parts of the first `SHOWN` rows,
/// which must be in the window to be hit, and the sections `controls/interact`
/// opens stay short enough that its eight rows stay in it too.
#[test]
fn the_controls_scenarios_act_on_parts_that_are_in_the_window() {
    let mut run = Run::new(Controls::new(100), MonospaceMeasurer);
    run.frame([ControlsMsg::Tick]);
    controls_parts_are_in_the_window(&run.context, SHOWN);
    run.frame((0..8).map(|row| ControlsMsg::Open(row, true)));
    controls_parts_are_in_the_window(&run.context, 8);
}

/// Enter on a section header opens it when the key is let go, so the scenario
/// that presses Enter there must let go of it.
#[test]
fn the_controls_interaction_scenario_opens_a_section() {
    let scenario = scenarios()
        .into_iter()
        .find(|scenario| scenario.name == "controls/interact")
        .expect("the scenario");
    let mut built = (scenario.build)();
    assert!(!built.describe().contains("expanded: Some(true)"));
    // The header is the fourth step.
    for _ in 0..4 {
        built.step();
    }
    assert!(built.describe().contains("expanded: Some(true)"));
}

struct Wall {
    lit: bool,
}

#[derive(Clone)]
enum WallMsg {
    Retarget,
}

impl App for Wall {
    type Message = WallMsg;

    fn update(&mut self, _: WallMsg, _: &mut Effects<'_, WallMsg>) {
        self.lit = !self.lit;
    }

    fn view(&self, ui: &mut Ui<'_, WallMsg>) {
        ui.keyed("wall", |ui| {
            ui.row(Style::default(), |ui| {
                for index in 0..20 {
                    ui.keyed(format!("cell{index}"), |ui| {
                        ui.label(
                            Label::new("*").style(
                                Style::default()
                                    .width(Length::Px(20.0))
                                    .background(if self.lit {
                                        Color::rgb(220, 40, 60)
                                    } else {
                                        Color::rgb(40, 60, 220)
                                    })
                                    .transition(Transition::new(300).easing(Easing::EaseInOut)),
                            ),
                        );
                    });
                }
            });
        });
    }
}

/// While a transition runs the context asks for frames, and those frames
/// repaint without running the view.
#[test]
fn animation_frames_do_not_declare() {
    let mut run = Run::new(Wall { lit: true }, MonospaceMeasurer);
    let mut now = Duration::ZERO;
    let mut step = |run: &mut Run<Wall, MonospaceMeasurer>, messages: Vec<WallMsg>| {
        now += Duration::from_millis(16);
        run.context.set_now(now);
        run.frame(messages)
    };
    let retarget = step(&mut run, vec![WallMsg::Retarget]);
    assert!(retarget.declared);
    assert!(run.context.animating());
    for _ in 0..5 {
        let between = step(&mut run, Vec::new());
        assert!(!between.declared);
        assert_eq!(between.elements, 0);
        assert!(between.paint_nodes > 0);
    }
}

struct Pane {
    generation: usize,
    stable: bool,
    typed: String,
}

#[derive(Clone)]
enum PaneMsg {
    Next,
    Typed(String),
}

impl App for Pane {
    type Message = PaneMsg;

    fn update(&mut self, message: PaneMsg, _: &mut Effects<'_, PaneMsg>) {
        match message {
            PaneMsg::Next => self.generation += 1,
            PaneMsg::Typed(text) => self.typed = text,
        }
    }

    fn view(&self, ui: &mut Ui<'_, PaneMsg>) {
        let key = if self.stable {
            "pane".to_owned()
        } else {
            format!("pane{}", self.generation)
        };
        ui.keyed(key, |ui| {
            ui.scroll(
                Style::default()
                    .width(Length::Px(200.0))
                    .height(Length::Px(100.0)),
                |ui| {
                    for row in 0..50 {
                        ui.keyed(format!("row{row}"), |ui| ui.label(format!("row {row}")));
                    }
                    ui.keyed("input", |ui| {
                        ui.text_input("Name", &self.typed, PaneMsg::Typed)
                    });
                },
            );
        });
    }
}

/// The scroll offset of the first scroll area under `id`.
fn scroll_offset(context: &Context, id: NodeId) -> Option<f32> {
    let node = context.node(id)?;
    node.scroll.map(|scroll| scroll.offset).or_else(|| {
        node.children
            .iter()
            .find_map(|c| scroll_offset(context, *c))
    })
}

/// A key that changes with every declaration makes a new node each time and
/// drops the scroll offset and the focus the old one had; a stable key keeps
/// both.
#[test]
fn a_changing_key_recreates_the_node_and_its_scroll_and_focus() {
    for stable in [true, false] {
        let path = |generation: usize| {
            if stable {
                "pane".to_owned()
            } else {
                format!("pane{generation}")
            }
        };
        let mut run = Run::new(
            Pane {
                generation: 0,
                stable,
                typed: String::new(),
            },
            MonospaceMeasurer,
        );
        run.context
            .event(Event::pointer_moved(Point { x: 50.0, y: 50.0 }));
        run.context.event(Event::scroll(0.0, 120.0));
        run.frame([]);
        let input = run.context.find(&[&path(0), "input"]).expect("the field");
        assert!(run.context.action(input, Action::Focus));
        assert_eq!(run.context.focused(), Some(input));
        // Focusing the field scrolled it into view.
        run.frame([]);
        let pane = run.context.find(&[&path(0)]).expect("the pane");
        let scrolled = scroll_offset(&run.context, pane).expect("a scroll area");
        assert!(scrolled > 0.0);

        let stats = run.frame([PaneMsg::Next]);
        let pane = run.context.find(&[&path(1)]).expect("the pane");
        let offset = scroll_offset(&run.context, pane).expect("a scroll area");
        if stable {
            assert_eq!((stats.created, stats.removed), (0, 0));
            assert_eq!(offset, scrolled);
            assert!(run.context.focused().is_some());
        } else {
            assert_eq!((stats.created, stats.removed), (52, 52));
            assert_eq!(offset, 0.0);
            assert_eq!(run.context.focused(), None);
        }
    }
}
