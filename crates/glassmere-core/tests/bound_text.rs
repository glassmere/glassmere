//! A label bound to a signal or memo follows it, and a view that says what
//! it reads is not run again for a message that changes nothing it reads.
mod support;

use glassmere_core::{
    Action, App, AppDriver, Button, Context, Effects, Event, FrameStats, Key, Length, Memo,
    Modifiers, MonospaceMeasurer, Signal, Store, Style, TextEdit, TextSource, TouchPhase, Ui,
};
use glassmere_scene::{Point, Primitive, Size};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use support::{Host, center, turn};

const SIZE: Size = Size::new(400.0, 300.0);

#[derive(Clone)]
enum Msg {
    Add,
    Rename,
}

/// How an app answers `view_state`.
#[derive(Clone, Copy, PartialEq)]
enum Declares {
    /// Not at all: every message runs the view.
    Never,
    /// A constant: the view reads nothing that a message changes.
    Constant,
    /// The number of items listed, which `Msg::Add` changes.
    Items,
}

/// A text source that counts how often its text is read.
#[derive(Clone)]
struct Watched<T> {
    source: T,
    reads: Rc<Cell<u32>>,
}

impl<T> Watched<T> {
    fn new(source: T) -> Self {
        Self {
            source,
            reads: Rc::new(Cell::new(0)),
        }
    }
}

impl<T: TextSource> TextSource for Watched<T> {
    fn version(&self) -> u64 {
        self.source.version()
    }

    fn text(&self) -> String {
        self.reads.set(self.reads.get() + 1);
        self.source.text()
    }
}

struct Counter {
    count: Signal<u32>,
    caption: Watched<Memo<String>>,
    name: Watched<Signal<String>>,
    items: u32,
    declares: Declares,
    views: Rc<Cell<u32>>,
}

impl Counter {
    fn new(declares: Declares) -> Self {
        let store = Store::new();
        let count = store.signal("count", 0u32);
        let read = count.clone();
        let caption = store.memo("caption", move || format!("Count {}", read.get()));
        Self {
            count,
            caption: Watched::new(caption),
            name: Watched::new(store.signal("name", "Ada".to_string())),
            items: 0,
            declares,
            views: Rc::new(Cell::new(0)),
        }
    }
}

impl App for Counter {
    type Message = Msg;

    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        match message {
            Msg::Add => {
                self.count.update(|count| *count += 1);
                self.items += 1;
            }
            Msg::Rename => self.name.source.set("Grace Hopper".to_string()),
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        self.views.set(self.views.get() + 1);
        ui.keyed("caption", |ui| ui.bound_label(&self.caption));
        ui.keyed("name", |ui| ui.bound_label(&self.name));
        ui.keyed("add", |ui| ui.button(Button::new("Add").on_click(Msg::Add)));
        ui.keyed("rename", |ui| {
            ui.button(Button::new("Rename").on_click(Msg::Rename))
        });
        ui.keyed("rows", |ui| {
            ui.scroll(Style::default().height(Length::Px(80.0)), |ui| {
                for row in 0..20 {
                    ui.keyed(row.to_string(), |ui| {
                        ui.button(Button::new("Row").on_click(Msg::Add))
                    });
                }
            });
        });
    }

    fn view_state(&self) -> Option<u64> {
        match self.declares {
            Declares::Never => None,
            Declares::Constant => Some(0),
            Declares::Items => Some(u64::from(self.items)),
        }
    }
}

struct Rig {
    app: Counter,
    driver: AppDriver<Msg>,
    context: Context,
}

impl Rig {
    fn new(declares: Declares) -> Self {
        let mut rig = Self {
            app: Counter::new(declares),
            driver: AppDriver::new(|| true),
            context: Context::new(),
        };
        rig.frame();
        rig
    }

    fn frame(&mut self) -> FrameStats {
        self.driver.frame(
            &mut self.app,
            &mut self.context,
            SIZE,
            &mut MonospaceMeasurer,
        )
    }

    fn press(&mut self, key: &str) -> FrameStats {
        let target = self.context.find(&[key]).unwrap();
        self.context.action(target, Action::Activate);
        self.frame()
    }

    fn text(&self, key: &str) -> String {
        let id = self.context.find(&[key]).unwrap();
        self.context.node(id).unwrap().semantics.label.clone()
    }

    fn width(&self, key: &str) -> f32 {
        let id = self.context.find(&[key]).unwrap();
        self.context.node(id).unwrap().bounds.width
    }
}

#[test]
fn a_bound_label_shows_the_source_when_the_view_declares_it() {
    let _turn = turn();
    let rig = Rig::new(Declares::Never);
    assert_eq!(rig.text("caption"), "Count 0");
    assert_eq!(rig.text("name"), "Ada");
}

#[test]
fn without_a_view_state_every_message_runs_the_view() {
    let _turn = turn();
    let mut rig = Rig::new(Declares::Never);
    let before = rig.app.views.get();
    let stats = rig.press("add");
    assert!(stats.declared);
    assert_eq!(rig.app.views.get(), before + 1);
    assert_eq!(rig.text("caption"), "Count 1");
}

#[test]
fn a_message_that_leaves_the_view_state_alone_skips_the_view_and_still_updates_the_label() {
    let _turn = turn();
    let mut rig = Rig::new(Declares::Constant);
    let before = rig.app.views.get();
    let narrow = rig.width("caption");
    let stats = rig.press("add");
    assert_eq!(stats.messages, 1);
    assert!(!stats.declared, "the view was not run");
    assert_eq!(rig.app.views.get(), before);
    assert_eq!(rig.text("caption"), "Count 1");
    // Nine more, so that the text grows by a character and layout follows.
    for _ in 0..9 {
        rig.press("add");
    }
    assert_eq!(rig.app.views.get(), before);
    assert_eq!(rig.text("caption"), "Count 10");
    assert!(
        rig.width("caption") > narrow,
        "the label was measured again"
    );
}

#[test]
fn a_source_the_message_did_not_touch_is_not_shown_again() {
    let _turn = turn();
    let mut rig = Rig::new(Declares::Constant);
    rig.press("add");
    let (caption, name) = (rig.app.caption.reads.get(), rig.app.name.reads.get());
    let stats = rig.press("rename");
    assert!(!stats.declared);
    assert_eq!(rig.text("name"), "Grace Hopper");
    assert_eq!(rig.text("caption"), "Count 1");
    // Only the source that moved was read again.
    assert_eq!(rig.app.name.reads.get(), name + 1);
    assert_eq!(rig.app.caption.reads.get(), caption);
}

#[test]
fn a_changed_view_state_runs_the_view() {
    let _turn = turn();
    let mut rig = Rig::new(Declares::Items);
    let before = rig.app.views.get();
    let stats = rig.press("add");
    assert!(stats.declared);
    assert_eq!(rig.app.views.get(), before + 1);
    rig.press("add");
    assert_eq!(rig.app.views.get(), before + 2);
    assert_eq!(rig.text("caption"), "Count 2");
    // A message that leaves the state as it was does not run the view.
    rig.press("rename");
    assert_eq!(rig.app.views.get(), before + 2, "rename leaves the items");
    assert_eq!(rig.text("name"), "Grace Hopper");
}

#[test]
fn a_frame_with_nothing_to_show_changes_nothing() {
    let _turn = turn();
    let mut rig = Rig::new(Declares::Constant);
    rig.press("add");
    let (caption, name) = (rig.app.caption.reads.get(), rig.app.name.reads.get());
    let stats = rig.frame();
    assert!(!stats.declared);
    assert_eq!(rig.text("caption"), "Count 1");
    // Nothing is read, measured, laid out or painted.
    assert_eq!(rig.app.caption.reads.get(), caption);
    assert_eq!(rig.app.name.reads.get(), name);
    assert_eq!(stats.text_measures, 0);
    assert_eq!(stats.layout_passes, 0);
    assert!(!stats.scene_rebuilt);
}

/// A real press and release, and a real Enter, as a window delivers them:
/// the press itself queues nothing and must not run the view either.
#[test]
fn a_click_and_a_key_press_leave_a_covered_view_alone() {
    let _turn = turn();
    let mut rig = Rig::new(Declares::Constant);
    let before = rig.app.views.get();
    let id = rig.context.find(&["add"]).unwrap();
    let bounds = rig.context.node(id).unwrap().bounds;
    let point = Point {
        x: bounds.x + bounds.width / 2.0,
        y: bounds.y + bounds.height / 2.0,
    };
    for (step, event) in [
        Event::pointer_moved(point),
        Event::pointer_down(),
        Event::pointer_up(),
        Event::KeyDown {
            key: Key::Enter,
            modifiers: Modifiers::default(),
            repeat: false,
        },
        Event::KeyUp(Key::Enter),
        Event::KeyDown {
            key: Key::Space,
            modifiers: Modifiers::default(),
            repeat: false,
        },
        Event::Text(TextEdit::Insert(" ".into())),
        Event::KeyUp(Key::Space),
    ]
    .into_iter()
    .enumerate()
    {
        rig.context.event(event);
        rig.frame();
        assert_eq!(
            rig.app.views.get(),
            before,
            "the view ran after step {step}"
        );
    }
    assert_eq!(rig.text("caption"), "Count 3");
}

#[test]
fn a_tap_leaves_a_covered_view_alone() {
    let _turn = turn();
    let mut rig = Rig::new(Declares::Constant);
    let before = rig.app.views.get();
    let id = rig.context.find(&["add"]).unwrap();
    let bounds = rig.context.node(id).unwrap().bounds;
    let position = Point {
        x: bounds.x + bounds.width / 2.0,
        y: bounds.y + bounds.height / 2.0,
    };
    for phase in [TouchPhase::Started, TouchPhase::Ended] {
        rig.context.event(Event::Touch {
            id: 1,
            phase,
            position,
            force: None,
            pen: None,
        });
        rig.frame();
        assert_eq!(
            rig.app.views.get(),
            before,
            "the view ran on a touch {phase:?}"
        );
    }
    assert_eq!(rig.text("caption"), "Count 1");
}

#[test]
fn a_touch_pan_and_its_fling_over_a_scroll_area_leave_a_covered_view_alone() {
    let _turn = turn();
    let mut rig = Rig::new(Declares::Constant);
    let before = rig.app.views.get();
    let id = rig.context.find(&["rows", "0"]).unwrap();
    let bounds = rig.context.node(id).unwrap().bounds;
    let x = bounds.x + bounds.width / 2.0;
    let y = bounds.y + bounds.height / 2.0;
    let offset = |rig: &Rig| {
        let id = rig.context.find(&["rows"]).unwrap();
        rig.context.node(id).unwrap().scroll.unwrap().offset
    };
    let mut time = 0;
    for (phase, travelled) in [
        (TouchPhase::Started, 0.0),
        (TouchPhase::Moved, 20.0),
        (TouchPhase::Moved, 40.0),
        (TouchPhase::Ended, 40.0),
    ] {
        time += 10;
        rig.context.set_now(Duration::from_millis(time));
        rig.context.event(Event::Touch {
            id: 1,
            phase,
            position: Point {
                x,
                y: y - travelled,
            },
            force: None,
            pen: None,
        });
        rig.frame();
        assert_eq!(rig.app.views.get(), before, "the view ran on {phase:?}");
    }
    let panned = offset(&rig);
    for _ in 0..5 {
        time += 16;
        rig.context.set_now(Duration::from_millis(time));
        rig.frame();
    }
    assert!(offset(&rig) > panned, "it flung");
    assert_eq!(rig.app.views.get(), before, "the view ran during the fling");
}

/// A name, and beside it a button whose hover the view reads.
struct Beside {
    name: Signal<String>,
    hovered: Cell<bool>,
}

impl App for Beside {
    type Message = ();

    fn update(&mut self, (): (), _: &mut Effects<'_, ()>) {}

    fn view(&self, ui: &mut Ui<'_, ()>) {
        ui.keyed("person", |ui| {
            ui.row(Style::default(), |ui| {
                ui.bound_label(&self.name);
                let button = Button::new("Edit").on_click(());
                let button = ui.keyed("edit", |ui| ui.button(button));
                self.hovered.set(button.hovered());
            });
        });
    }

    fn view_state(&self) -> Option<u64> {
        Some(0)
    }
}

#[test]
fn a_label_that_grows_and_pushes_a_button_from_under_the_pointer_tells_the_view() {
    let _turn = turn();
    let mut app = Beside {
        name: Store::new().signal("name", "Ada".to_string()),
        hovered: Cell::new(false),
    };
    let mut driver = AppDriver::new(|| true);
    let mut context = Context::new();
    let mut settle = |app: &mut Beside, context: &mut Context| {
        driver.frame(app, context, SIZE, &mut MonospaceMeasurer);
        while context.animating() {
            driver.frame(app, context, SIZE, &mut MonospaceMeasurer);
        }
    };
    settle(&mut app, &mut context);
    let middle = center(&context, &["person", "edit"]);
    context.event(Event::pointer_moved(middle));
    settle(&mut app, &mut context);
    assert!(app.hovered.get());
    app.name.set("Grace Hopper".to_string());
    settle(&mut app, &mut context);
    assert_eq!(context.hovered(), None, "the button is further right");
    assert!(!app.hovered.get(), "and the view knows");
}

/// A name, and beside it a part that is told how much room it has.
struct Room {
    name: Signal<String>,
    told: Cell<f32>,
}

impl App for Room {
    type Message = &'static str;

    fn update(&mut self, name: &'static str, _: &mut Effects<'_, &'static str>) {
        self.name.set(name.to_string());
    }

    fn view(&self, ui: &mut Ui<'_, &'static str>) {
        ui.keyed("row", |ui| {
            ui.row(Style::default().width(Length::Percent(1.0)), |ui| {
                ui.bound_label(&self.name);
                let style = Style::default().grow(1.0);
                ui.keyed("part", |ui| {
                    self.told.set(ui.responsive(style, |_, _| {}));
                });
            });
        });
    }

    fn view_state(&self) -> Option<u64> {
        Some(0)
    }
}

#[test]
fn a_part_beside_a_label_that_changes_in_every_frame_learns_the_room_left_at_last() {
    let _turn = turn();
    for changes in 1..=8 {
        let app = Room {
            name: Store::new().signal("name", "Ada".to_string()),
            told: Cell::new(0.0),
        };
        let mut host = Host::new(app, SIZE);
        let settle = |host: &mut Host<Room>| {
            while host.context.animating() {
                host.frame();
            }
        };
        host.frame();
        settle(&mut host);
        for name in ["Grace Hopper", "Ada"].iter().cycle().take(changes) {
            host.send(name);
            host.frame();
        }
        settle(&mut host);
        let room = support::bounds(&host.context, &["row", "part"]).width;
        assert_eq!(host.app.told.get(), room, "after {changes} changes");
    }
}

fn text_of(primitive: &Primitive) -> Option<String> {
    match primitive {
        Primitive::Text { text, .. } | Primitive::StyledText { text, .. } => Some(text.clone()),
        _ => None,
    }
}

/// A text in a view that scrolls, and that a message replaces.
struct Log(Signal<String>);

impl App for Log {
    type Message = &'static str;

    fn update(&mut self, text: &'static str, _: &mut Effects<'_, &'static str>) {
        self.0.set(text.to_string());
    }

    fn view(&self, ui: &mut Ui<'_, &'static str>) {
        ui.keyed("log", |ui| {
            ui.scroll(Style::default().height(Length::Px(80.0)), |ui| {
                ui.column(Style::default().width(Length::Px(100.0)), |ui| {
                    ui.bound_label(&self.0);
                });
            });
        });
    }

    fn view_state(&self) -> Option<u64> {
        Some(0)
    }
}

fn log(text: &str) -> Host<Log> {
    let mut host = Host::new(Log(Store::new().signal("log", text.to_string())), SIZE);
    host.frame();
    host
}

#[test]
fn a_view_whose_bound_text_no_longer_scrolls_loses_the_focus_and_its_ring() {
    let _turn = turn();
    let mut host = log("one\ntwo\nthree\nfour\nfive\nsix\nseven\neight");
    let view = host.context.find(&["log"]).unwrap();
    assert!(host.context.action(view, Action::Focus));
    host.frame();
    assert_eq!(host.context.focused(), Some(view));
    host.send("one\ntwo");
    host.frame();
    assert_eq!(host.context.focused(), None);
    let ring = Point { x: 1.0, y: 40.0 };
    let mut damage = host.context.damage_regions().iter();
    assert!(damage.any(|region| region.contains(ring)));
}

#[test]
fn a_bound_text_that_becomes_one_overlong_line_ends_with_an_ellipsis() {
    let _turn = turn();
    let mut host = log("one\ntwo");
    for (text, drawn) in [
        ("The quick brown fox jumps", "The quick…"),
        ("The quick brown fox\njumps", "The quick brown fox\njumps"),
    ] {
        host.send(text);
        host.frame();
        let mut texts = host.context.scene().primitives.iter().filter_map(text_of);
        assert_eq!(texts.next().as_deref(), Some(drawn));
    }
}
