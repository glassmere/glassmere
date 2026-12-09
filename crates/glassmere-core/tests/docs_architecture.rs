//! What docs/architecture.md, docs/state.md and docs/widgets.md say about
//! what a change costs, how a widget is identified, how a batch is made and
//! how a widget of the application's own is sized and hears events.
use glassmere_core::{
    Action, App, AppDriver, Button, Context, CustomWidget, Dirty, Effects, Event, FrameStats, Key,
    Label, Length, Modifiers, MonospaceMeasurer, NumberOptions, Role, Semantics, Style, Theme, Ui,
    UiEvent, WidgetBuilder, WidgetInput,
};
use glassmere_scene::{Color, Point, Size};
use glassmere_widgets::UiWidgets;

const ROOT: Size = Size::new(400.0, 300.0);

fn run(context: &mut Context, size: Size, view: impl FnOnce(&mut Ui<'_>)) -> FrameStats {
    context.run(size, &mut MonospaceMeasurer, view)
}

/// A column with an inherited colour and font size, a container with a
/// background, a radius and a width that holds a label with a font size of
/// its own, and `others` labels after it.
#[allow(
    clippy::too_many_arguments,
    reason = "one argument for each input the test varies"
)]
fn page(
    ui: &mut Ui<'_>,
    background: Color,
    radius: f32,
    width: f32,
    text: &str,
    label_size: f32,
    others: usize,
    inherited: (Option<Color>, Option<f32>),
) {
    let column = Style {
        foreground: inherited.0,
        font_size: inherited.1,
        ..Style::default()
    };
    ui.column(column, |ui| {
        let boxed = Style {
            background: Some(background),
            radius,
            width: Length::Px(width),
            height: Length::Px(40.0),
            ..Style::default()
        };
        ui.container(boxed, |ui| {
            let own = Style {
                font_size: Some(label_size),
                ..Style::default()
            };
            ui.label(Label::new(text).style(own));
        });
        for index in 0..others {
            ui.keyed(format!("other{index}"), |ui| ui.label("other"));
        }
    });
}

/// The "Invalidation" table of the architecture guide, one row at a time.
#[test]
fn each_change_asks_for_the_work_the_invalidation_table_lists() {
    let (red, blue) = (Color::rgb(200, 0, 0), Color::rgb(0, 0, 200));
    let mut context = Context::new();
    let declare = |context: &mut Context,
                   background,
                   radius,
                   width,
                   text: &str,
                   label_size,
                   others,
                   inherited| {
        run(context, ROOT, |ui| {
            page(
                ui, background, radius, width, text, label_size, others, inherited,
            );
        })
    };
    let none = (None, None);
    declare(&mut context, red, 4.0, 100.0, "hi", 14.0, 2, none);

    let stats = declare(&mut context, red, 4.0, 100.0, "hi", 14.0, 2, none);
    assert_eq!(
        stats.dirty,
        Dirty::empty(),
        "no change: reconciliation only"
    );
    assert!(!stats.scene_rebuilt);

    for stats in [
        declare(&mut context, blue, 4.0, 100.0, "hi", 14.0, 2, none),
        declare(&mut context, blue, 6.0, 100.0, "hi", 14.0, 2, none),
    ] {
        assert!(stats.dirty.contains(Dirty::PAINT) && !stats.dirty.contains(Dirty::LAYOUT));
        assert!(stats.scene_rebuilt && stats.layout_passes == 0);
        assert!(stats.paint_cache_hits > 0, "the other chunks are reused");
    }

    let stats = declare(&mut context, blue, 6.0, 120.0, "hi", 14.0, 2, none);
    assert!(stats.dirty.contains(Dirty::LAYOUT) && stats.layout_passes == 1);
    assert!(stats.scene_rebuilt);

    let stats = declare(&mut context, blue, 6.0, 120.0, "ho", 14.0, 2, none);
    assert!(stats.dirty.contains(Dirty::TEXT) && stats.text_measures > 0);
    assert_eq!(stats.layout_passes, 0, "same measured size: no layout");

    let stats = declare(&mut context, blue, 6.0, 120.0, "hoho", 14.0, 2, none);
    assert!(stats.dirty.contains(Dirty::TEXT | Dirty::LAYOUT) && stats.layout_passes == 1);

    let stats = declare(&mut context, blue, 6.0, 120.0, "hoho", 16.0, 2, none);
    assert!(stats.dirty.contains(Dirty::TEXT | Dirty::LAYOUT));

    let stats = declare(&mut context, blue, 6.0, 120.0, "hoho", 16.0, 3, none);
    assert!(
        stats
            .dirty
            .contains(Dirty::TREE | Dirty::LAYOUT | Dirty::ACCESSIBILITY)
    );
    assert_eq!(stats.created, 1);

    let stats = declare(&mut context, blue, 6.0, 120.0, "hoho", 16.0, 2, none);
    assert!(
        stats
            .dirty
            .contains(Dirty::TREE | Dirty::LAYOUT | Dirty::ACCESSIBILITY)
    );
    assert_eq!(stats.removed, 1);

    let stats = declare(
        &mut context,
        blue,
        6.0,
        120.0,
        "hoho",
        16.0,
        2,
        (Some(red), None),
    );
    assert!(stats.dirty.contains(Dirty::PAINT) && stats.layout_passes == 0);
    assert_eq!(stats.text_measures, 0, "a colour is not re-measured");

    let stats = declare(
        &mut context,
        blue,
        6.0,
        120.0,
        "hoho",
        16.0,
        2,
        (Some(red), Some(20.0)),
    );
    assert!(stats.dirty.contains(Dirty::TEXT | Dirty::LAYOUT) && stats.layout_passes == 1);
    assert_eq!(
        stats.text_measures, 2,
        "only the labels without a font size of their own"
    );
}

/// The "Invalidation" table again, for a window and a theme that change.
#[test]
fn a_new_window_size_and_theme_ask_for_the_work_the_invalidation_table_lists() {
    let (red, blue) = (Color::rgb(200, 0, 0), Color::rgb(0, 0, 200));
    let mut context = Context::new();
    let narrow = Size::new(300.0, 300.0);
    let view = |ui: &mut Ui<'_>| {
        page(
            ui,
            blue,
            6.0,
            120.0,
            "hoho",
            16.0,
            2,
            (Some(red), Some(20.0)),
        );
    };
    run(&mut context, ROOT, view);
    let stats = run(&mut context, narrow, view);
    assert!(stats.dirty.contains(Dirty::LAYOUT | Dirty::PAINT) && stats.layout_passes == 1);

    context.set_theme(Theme::light());
    let stats = run(&mut context, narrow, view);
    assert!(stats.dirty.contains(Dirty::PAINT) && stats.layout_passes == 0);
    assert_eq!(stats.paint_cache_hits, 0, "the paint caches were dropped");

    let mut larger = Theme::dark();
    larger.font_size += 4.0;
    context.set_theme(larger);
    let stats = run(&mut context, narrow, |ui| {
        ui.label("a theme font");
        ui.label("is measured again");
    });
    assert!(stats.dirty.contains(Dirty::TEXT) && stats.layout_passes == 1);
}

fn buttons_in(ui: &mut Ui<'_>, order: [usize; 3]) {
    for index in order {
        ui.keyed(format!("b{index}"), |ui| {
            ui.button(Button::new(format!("button {index}")));
        });
    }
}

#[test]
fn reordering_asks_for_layout_and_hover_and_focus_only_for_paint() {
    let mut context = Context::new();
    run(&mut context, ROOT, |ui| buttons_in(ui, [0, 1, 2]));
    let stats = run(&mut context, ROOT, |ui| buttons_in(ui, [2, 0, 1]));
    assert!(stats.dirty.contains(Dirty::TREE | Dirty::LAYOUT));
    assert_eq!(stats.created + stats.removed, 0);

    let first = context.find(&["b2"]).unwrap();
    let at = context.node(first).unwrap().bounds;
    context.event(Event::pointer_moved(Point {
        x: at.x + 5.0,
        y: at.y + 5.0,
    }));
    let stats = run(&mut context, ROOT, |ui| buttons_in(ui, [2, 0, 1]));
    assert!(stats.dirty.contains(Dirty::PAINT) && stats.layout_passes == 0);

    let second = context.find(&["b0"]).unwrap();
    context.action(second, Action::Focus);
    let stats = run(&mut context, ROOT, |ui| buttons_in(ui, [2, 0, 1]));
    assert!(stats.dirty.contains(Dirty::PAINT | Dirty::ACCESSIBILITY));
    assert_eq!(stats.layout_passes, 0);
}

fn scroll_list(ui: &mut Ui<'_>) {
    ui.keyed("list", |ui| {
        let list = Style {
            width: Length::Px(160.0),
            height: Length::Px(100.0),
            gap: 0.0,
            ..Style::default()
        };
        ui.scroll(list, |ui| {
            for index in 0..10 {
                ui.keyed(index.to_string(), |ui| {
                    let item = Style {
                        width: Length::Px(120.0),
                        height: Length::Px(40.0),
                        padding: 0.0,
                        ..Style::button()
                    };
                    ui.button(Button::new(format!("Item {index}")).style(item));
                });
            }
        });
    });
}

fn offsets(context: &Context) -> Vec<f32> {
    context
        .snapshots()
        .iter()
        .filter_map(|node| node.scroll.map(|scroll| scroll.offset))
        .collect()
}

/// A scroll moves paint and semantics without layout, and what `Ui::memo`
/// keeps still scrolls.
#[test]
fn a_scroll_asks_for_paint_and_semantics_and_a_kept_memo_still_scrolls() {
    let mut context = Context::new();
    run(&mut context, ROOT, scroll_list);
    context.event(Event::pointer_moved(Point { x: 10.0, y: 10.0 }));
    context.event(Event::scroll(0.0, 80.0));
    let stats = run(&mut context, ROOT, scroll_list);
    assert_eq!(stats.dirty, Dirty::PAINT | Dirty::ACCESSIBILITY);
    assert_eq!(stats.layout_passes, 0);

    let mut context = Context::new();
    let view = |ui: &mut Ui<'_>| {
        ui.memo(&1u32, Style::default(), scroll_list);
    };
    run(&mut context, ROOT, view);
    context.event(Event::pointer_moved(Point { x: 10.0, y: 10.0 }));
    context.event(Event::scroll(0.0, 80.0));
    let stats = run(&mut context, ROOT, view);
    assert_eq!(stats.skipped, 1, "the memo kept its subtree");
    assert_eq!(offsets(&context), [80.0]);
    context.event(Event::scroll(0.0, 10.0));
    let stats = run(&mut context, ROOT, view);
    assert_eq!(stats.skipped, 1);
    assert_eq!(offsets(&context), [90.0]);
}

/// A helper that declares widgets, called from two lines and from a loop.
#[track_caller]
fn helper(ui: &mut Ui<'_>) {
    ui.row(Style::default().gap(8.0), |ui| {
        ui.label("a");
        ui.slider("s", 0.5, 0.0..=1.0, 0.1, |_| ());
    });
}

fn root_keys(context: &Context) -> Vec<(glassmere_core::NodeId, String)> {
    let root = context.root();
    context
        .snapshots()
        .iter()
        .filter(|node| node.parent == Some(root))
        .map(|node| (node.id, context.details(node.id).unwrap().key))
        .collect()
}

#[test]
fn a_widget_is_identified_by_its_line_and_repeats_of_a_line_by_order() {
    let mut context = Context::new();
    run(&mut context, ROOT, |ui| {
        helper(ui);
        helper(ui);
        for _ in 0..2 {
            helper(ui);
        }
    });
    let keys: Vec<_> = root_keys(&context)
        .into_iter()
        .map(|(_, key)| key)
        .collect();
    assert_eq!(keys.len(), 4);
    let line = |key: &str| key.split(':').nth(1).unwrap().parse::<u32>().unwrap();
    assert_ne!(line(&keys[0]), line(&keys[1]), "two lines, two identities");
    assert_eq!(line(&keys[2]), line(&keys[3]));
    assert!(keys[3].ends_with("#1") && !keys[2].contains('#'));
    assert!(
        keys.iter()
            .all(|key| key.starts_with("docs_architecture.rs:"))
    );

    // A widget behind an `if` does not move the identity of the one after it.
    let mut second = Vec::new();
    for shown in [true, false, true] {
        run(&mut context, ROOT, |ui| {
            if shown {
                ui.label("first");
            }
            ui.label("second");
        });
        let keys = root_keys(&context);
        second.push(keys.last().cloned().unwrap());
    }
    assert!(second.iter().all(|entry| *entry == second[0]));
}

#[derive(Clone)]
enum Msg {
    Add,
}

struct Clicks {
    count: u32,
}

impl App for Clicks {
    type Message = Msg;

    fn update(&mut self, _: Msg, _: &mut Effects<'_, Msg>) {
        self.count += 1;
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.keyed("button", |ui| {
            ui.button(Button::new("Add").on_click(Msg::Add))
        });
        ui.keyed("check", |ui| {
            ui.checkbox("Notify", false, |_| Msg::Add);
        });
        ui.keyed("radio", |ui| {
            ui.radio("Quiet", 1, 0, |_| Msg::Add);
        });
        ui.keyed("number", |ui| {
            ui.number_input("Count", 1.0, NumberOptions::default(), |_| Msg::Add);
        });
        ui.keyed("autocomplete", |ui| {
            ui.autocomplete("Pick", "", &["x"], |_| Msg::Add);
        });
    }
}

#[test]
fn activations_in_one_batch_each_send_and_the_fields_have_the_documented_heights() {
    let mut app = Clicks { count: 0 };
    let mut driver = AppDriver::new(|| true);
    let mut context = Context::new();
    let mut frame = |app: &mut Clicks, context: &mut Context| {
        driver.frame(app, context, ROOT, &mut MonospaceMeasurer)
    };
    frame(&mut app, &mut context);
    let height = |context: &Context, key: &str| {
        let id = context.find(&[key]).unwrap();
        context.node(id).unwrap().bounds.height
    };
    let tall = height(&context, "button");
    assert!((tall - 46.4).abs() < 1e-3, "button is {tall} tall");
    // A check box and a radio button keep to the 44 px of a finger.
    for key in ["check", "radio"] {
        assert_eq!(height(&context, key), 44.0, "{key}");
    }
    assert_eq!(height(&context, "number"), 44.0);
    assert_eq!(height(&context, "autocomplete"), 44.0);

    for key in ["button", "check"] {
        let id = context.find(&[key]).unwrap();
        context.action(id, Action::Activate);
        context.action(id, Action::Activate);
        let before = app.count;
        let stats = frame(&mut app, &mut context);
        assert_eq!((stats.messages, app.count - before), (2, 2), "{key}");
    }
}

struct Listening {
    heard: Vec<UiEvent>,
    role: Role,
}

#[derive(Clone)]
enum Heard {
    Event(UiEvent),
}

impl App for Listening {
    type Message = Heard;

    fn update(&mut self, Heard::Event(event): Heard, _: &mut Effects<'_, Heard>) {
        self.heard.push(event);
    }

    fn view(&self, ui: &mut Ui<'_, Heard>) {
        let role = self.role;
        ui.keyed("widget", |ui| {
            let build = move |_: &WidgetInput| CustomWidget {
                size: Size::new(50.0, 30.0),
                semantics: Semantics {
                    role,
                    focusable: true,
                    label: "widget".into(),
                    ..Semantics::default()
                },
                ..CustomWidget::default()
            };
            ui.widget(
                Style::default(),
                WidgetBuilder::new(build).on_event(|event| Some(Heard::Event(event))),
            );
        });
    }
}

/// With nothing asked of `input`, a widget hears no pointer or key events,
/// and hears `UiEvent::Activate` only when its role is one that is pressed.
#[test]
fn a_widget_that_asks_for_no_input_hears_only_an_activation_and_only_if_its_role_is_pressed() {
    for (role, activations) in [(Role::Button, 2), (Role::Slider, 0)] {
        let mut app = Listening {
            heard: Vec::new(),
            role,
        };
        let mut driver = AppDriver::new(|| true);
        let mut context = Context::new();
        driver.frame(&mut app, &mut context, ROOT, &mut MonospaceMeasurer);
        let widget = context.find(&["widget"]).unwrap();
        context.action(widget, Action::Focus);
        driver.frame(&mut app, &mut context, ROOT, &mut MonospaceMeasurer);
        context.action(widget, Action::Activate);
        driver.frame(&mut app, &mut context, ROOT, &mut MonospaceMeasurer);
        context.event(Event::KeyDown {
            key: Key::Enter,
            modifiers: Modifiers::default(),
            repeat: false,
        });
        context.event(Event::KeyUp(Key::Enter));
        driver.frame(&mut app, &mut context, ROOT, &mut MonospaceMeasurer);
        context.event(Event::KeyDown {
            key: Key::ArrowUp,
            modifiers: Modifiers::default(),
            repeat: false,
        });
        context.event(Event::pointer_moved(Point { x: 10.0, y: 10.0 }));
        context.event(Event::pointer_down());
        context.event(Event::pointer_up());
        driver.frame(&mut app, &mut context, ROOT, &mut MonospaceMeasurer);
        assert_eq!(app.heard, vec![UiEvent::Activate; activations], "{role:?}");
    }
}
