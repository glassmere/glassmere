//! The "after" code of MIGRATION.md. Each function is one section of it, and
//! it compiles against the version the guide is for, so the guide cannot
//! describe an API that is not there. Keep the two in step.
#![allow(
    dead_code,
    reason = "each function is one section of the guide, and some are only compiled"
)]

use glassmere::devtools::{ExportStatus, InspectorModel};
use glassmere::kernel::{Control, Element, Handler, Kind, SWITCH_TRACK, WidgetFlags, WidgetKind};
use glassmere::render::{RenderFrame, RenderResult, Renderer, wgpu};
use glassmere::{
    App, AppOptions, Button, Cap, CellValue, Color, CoreError, CustomWidget, Dash, Effects, Event,
    EventArea, Fill, FontFamily, FrameStats, Join, Key, Modifiers, Path, Point, PointerButton,
    Primitive, Rect, Role, Scene, Semantics, Size, Stroke, Style, TextDocument, TextStyle, Theme,
    Transition, Ui, UiEvent, WidgetBuilder,
};
use glassmere_testing::Harness;

// ANCHOR: boxed
fn boxed_style_fields() -> Style {
    // The setter is unchanged:
    let by_setter = Style::default().transition(Transition::new(150));

    // Assigning the field wraps the value in a box:
    let by_field = Style {
        transition: Some(Box::new(Transition::new(150))),
        ..Style::default()
    };

    assert_eq!(by_setter.transition, by_field.transition);
    by_setter
}
// ANCHOR_END: boxed

// ANCHOR: non_exhaustive
fn describe(role: Role) -> &'static str {
    match role {
        Role::Button => "a button",
        // A variant can be added in any release, so a match on a
        // `#[non_exhaustive]` enum needs an arm for the rest.
        _ => "something else",
    }
}
// ANCHOR_END: non_exhaustive

// ANCHOR: read_only
fn read_only(stats: glassmere::FrameStats) -> u64 {
    let FrameStats { frame, .. } = stats; // the `..` is now required
    frame
}
// ANCHOR_END: read_only

// ANCHOR: literals
fn literals() -> (AppOptions, Semantics, TextStyle) {
    (
        // Ends with the defaults, so a field added later does not break it.
        AppOptions {
            title: "My app".into(),
            ..AppOptions::default()
        },
        Semantics {
            role: Role::Image,
            label: "Chart".into(),
            ..Semantics::default()
        },
        TextStyle {
            font_size: 14.0,
            ..TextStyle::default()
        },
    )
}
// ANCHOR_END: literals

// ANCHOR: strokes
fn strokes(path: Path, color: Color) -> Primitive {
    // 0.1.9: path.with_cap(LineCap::Round).with_join(LineJoin::Round).dashed(&[6.0, 4.0], 0.0)
    // The path is only a shape. How it is stroked is the stroke's business:
    Primitive::Path {
        path,
        // `fill` holds a brush and a rule; a colour converts into one.
        fill: Some(color.into()),
        stroke: Some(Stroke {
            width: 3.0,
            color,
            cap: Cap::Round,
            join: Join::Round,
            dash: Some(Dash::new([6.0, 4.0])),
            ..Stroke::default()
        }),
    }
}

fn fills() -> Option<Fill> {
    Some(Color::rgb(26, 156, 143).into())
}
// ANCHOR_END: strokes

// ANCHOR: removed
fn removed(document: &TextDocument, harness: &mut Harness<Nothing>) {
    // `TextDocument::rope` is gone; the document answers for its own text.
    let _all: String = document.text();
    let _first: String = document.line(0);
    let _length: usize = document.len_chars();

    // `Harness::state_mut` is gone.
    let _app: &mut Nothing = harness.app_mut();
}
// ANCHOR_END: removed

// ANCHOR: pressed
fn painted_checkbox<M: Clone + 'static>(
    toggle: M,
) -> WidgetBuilder<impl FnOnce(&glassmere::WidgetInput) -> CustomWidget, M> {
    // A widget with the role of a checkbox is pressed like a button: a click,
    // Enter and Space activate it, once. Ask for that with `on_click`
    // instead of handling Enter and Space in `on_event`: a widget that
    // listens to the keyboard now hears a key and then an `Activate` for
    // each press.
    WidgetBuilder::new(|input: &glassmere::WidgetInput| CustomWidget {
        size: Size::new(24.0, 24.0),
        semantics: Semantics {
            role: Role::Checkbox,
            label: "Notify me".into(),
            focusable: true,
            checked: Some(input.pressed),
            ..Semantics::default()
        },
        ..CustomWidget::default()
    })
    .on_click(toggle)
}
// ANCHOR_END: pressed

// ANCHOR: pointer_events
fn pointer_events(point: Point) -> (Vec<Event>, Option<Point>) {
    // 0.1.9: Event::PointerMoved(point), Event::PointerDown, Event::PointerUp,
    // and Event::PointerDownWithShift for a press with Shift held.
    let sent = vec![
        Event::pointer_moved(point),
        Event::pointer_down(),
        Event::PointerDown {
            button: PointerButton::Middle,
            modifiers: Modifiers {
                control: true,
                ..Modifiers::default()
            },
        },
        Event::pointer_up(),
    ];
    // 0.1.9: UiEvent::PointerUp(at)
    let heard = UiEvent::PointerUp {
        position: point,
        button: PointerButton::Primary,
        modifiers: Modifiers::default(),
    };
    let clicked = match heard {
        // Name the button, or a middle click counts as a click too.
        UiEvent::PointerUp {
            position,
            button: PointerButton::Primary,
            ..
        } => Some(position),
        _ => None,
    };
    (sent, clicked)
}
// ANCHOR_END: pointer_events

// ANCHOR: errors
fn start() -> Result<(), Box<dyn std::error::Error>> {
    glassmere::run(AppOptions::default(), Nothing)?;
    Ok(())
}

fn messages() -> String {
    // `set_property` returned a `String`:
    Style::default()
        .set_property("padding", "x")
        .unwrap_err()
        .to_string()
}

// `set_cell` is declared with `CoreError`:
fn set_cell(_row: usize, _column: usize, _value: CellValue) -> Result<(), CoreError> {
    Err(CoreError::Cell("This grid is read-only.".into()))
}
// ANCHOR_END: errors

// ANCHOR: inspector_model
fn inspector_model(model: &mut InspectorModel) -> usize {
    // 0.1.9: model.nodes.len() and model.export_path = Some("failed: disk full".into())
    let count = model.nodes().len();
    model.export = Some(ExportStatus::Failed("disk full".into()));
    count
}
// ANCHOR_END: inspector_model
// ANCHOR: font_family
fn font_family(name: &str) -> (FontFamily, String, bool) {
    // 0.1.9: FontFamily::Named(name.to_owned())
    let family = FontFamily::Named(name.into());
    // 0.1.9: FontFamily::Named(name) => name.clone()
    let shown = match &family {
        FontFamily::Named(name) => name.to_string(),
        _ => String::from("a generic family"),
    };
    // 0.1.9: matches!(&family, FontFamily::Named(name) if name == "Inter")
    let is_inter = matches!(&family, FontFamily::Named(name) if &**name == "Inter");
    (family, shown, is_inter)
}
// ANCHOR_END: font_family

// ANCHOR: render_frame
fn draw(
    renderer: &mut Renderer,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    target: &wgpu::TextureView,
    scene: &Scene,
    exposed_only: bool,
    damage: &[Rect],
) -> RenderResult<()> {
    // 0.1.9: renderer.render_cached(device, queue, target, [800, 600], 1.0,
    //            scene, Color::WHITE, !exposed_only, damage)
    let mut frame = RenderFrame::new(device, queue, target, [800, 600], 1.0, scene, Color::WHITE);
    frame.scene_changed = !exposed_only;
    frame.damage = damage;
    renderer.render_cached(frame)
}
// ANCHOR_END: render_frame

// ANCHOR: key_down
fn key_down(event: &Event) -> (Event, bool) {
    // 0.1.9: Event::KeyDown { key: Key::Tab, shift: true, repeat: false }
    let sent = Event::KeyDown {
        key: Key::Tab,
        modifiers: Modifiers {
            shift: true,
            ..Modifiers::default()
        },
        repeat: false,
    };
    // 0.1.9: Event::KeyDown { shift, .. } => *shift
    let shifted = matches!(event, Event::KeyDown { modifiers, .. } if modifiers.shift);
    (sent, shifted)
}
// ANCHOR_END: key_down

// ANCHOR: ui_event_key
fn ui_event_key(event: &UiEvent) -> (UiEvent, bool) {
    // 0.1.9: UiEvent::Key { key: Key::Tab, shift: true }
    let heard = UiEvent::Key {
        key: Key::Tab,
        modifiers: Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    };
    // 0.1.9: UiEvent::Key { shift, .. } => *shift
    let shifted = matches!(event, UiEvent::Key { modifiers, .. } if modifiers.shift);
    (heard, shifted)
}
// ANCHOR_END: ui_event_key

// ANCHOR: kernel_widget
#[derive(Clone, Debug, PartialEq)]
struct Meter;

impl WidgetKind for Meter {
    // What the inspector calls the node: the name of its `Kind` variant.
    fn name(&self) -> &'static str {
        "Meter"
    }

    // What it is to assistive technology, which the kernel read from its `Kind`.
    fn role(&self) -> Option<Role> {
        Some(Role::ProgressBar)
    }

    // What fills its box, which the kernel painted for `Kind::Progress`.
    fn background(
        &self,
        theme: &Theme,
        enabled: bool,
        _hovered: bool,
        _pressed: bool,
    ) -> Option<Color> {
        Some(if enabled { theme.track } else { theme.control })
    }
}

fn meter<M: 'static>(ui: &mut Ui<'_, M>) {
    let key = ui.next_key();
    ui.push(Element {
        enabled: ui.enabled,
        // The widget is in the element when it is pushed.
        control: Control::Widget(Box::new(Meter)),
        // Before: `Element::new(key, Kind::Progress)`
        ..Element::new(key, Kind::Widget)
    });
}

#[derive(Clone, Debug, PartialEq)]
struct Pill(bool);

fn pill<M: 'static>(ui: &mut Ui<'_, M>, label: &str, on: bool, on_toggle: impl Fn(bool) -> M) {
    let key = ui.next_key();
    ui.push(Element {
        text: label.to_owned(),
        enabled: ui.enabled,
        // The widget is in the element when it is pushed.
        control: Control::Widget(Box::new(Pill(on))),
        // Before: `Element::new(key, Kind::Switch)`
        ..Element::new(key, Kind::Widget)
    });
    ui.set_handler(Handler::Message(on_toggle(!on)));
}

impl WidgetKind for Pill {
    // What the inspector calls the node: before, the name of its `Kind`
    // variant, `"Switch"`.
    fn name(&self) -> &'static str {
        "Pill"
    }

    // A pressed role is enough for a click and the Activate action; Enter and
    // Space also need the Tab stop below.
    fn role(&self) -> Option<Role> {
        Some(Role::Checkbox)
    }

    fn checked(&self) -> Option<bool> {
        Some(self.0)
    }

    // A stop of the Tab order, as `Kind::Switch` was.
    fn focus_stop(&self) -> bool {
        true
    }

    // Its text is measured and placed as a label's, a form field around it
    // gives it the field's label, help and error, and assistive technology
    // reads it as a switch and not as a plain check box.
    fn flags(&self) -> WidgetFlags {
        WidgetFlags::TEXT_LEAF | WidgetFlags::TAKES_VALUE | WidgetFlags::SWITCH
    }

    // The room before the text, where the track is drawn: the track and its gap.
    fn lead(&self) -> f32 {
        SWITCH_TRACK.0 + 10.0
    }
}
// ANCHOR_END: kernel_widget

// ANCHOR: function_key_2
fn function_key_2(key: &Key) -> &'static str {
    // 0.1.9: use glassmere::Key::F2;  match &key { F2 => .. }
    match *key {
        Key::F2 => "edit",
        _ => "other",
    }
}
// ANCHOR_END: function_key_2

struct Nothing;

impl App for Nothing {
    type Message = ();
    fn update(&mut self, _: (), _: &mut Effects<'_, ()>) {}
    fn view(&self, ui: &mut Ui<'_, ()>) {
        ui.button(Button::new("A button"));
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Pressed {
    Check,
    Pill(bool),
}

/// The kernel widgets and the pressed role, declared the way the guide shows.
#[derive(Default)]
struct Kernel {
    heard: Vec<Pressed>,
}

impl App for Kernel {
    type Message = Pressed;

    fn update(&mut self, message: Pressed, _: &mut Effects<'_, Pressed>) {
        self.heard.push(message);
    }

    fn view(&self, ui: &mut Ui<'_, Pressed>) {
        meter(ui);
        pill(ui, "Wi-Fi", false, Pressed::Pill);
        ui.widget(Style::default(), painted_checkbox(Pressed::Check));
    }
}

#[test]
fn the_kernel_snippets_declare_what_the_guide_says() {
    let mut harness = Harness::app(Size::new(300.0, 200.0), Kernel::default());
    let tree = harness.snapshot_tree();
    assert!(tree.contains("Meter ProgressBar"), "{tree}");
    assert!(
        tree.contains("Pill Checkbox \"Wi-Fi\" [focusable]"),
        "{tree}"
    );

    // A click and Enter press the pill once each, with the state it is not in.
    let pill = harness.by_label("Wi-Fi");
    assert_eq!(harness.context().node(pill).unwrap().checked, Some(false));
    harness.click(pill);
    harness.focus(pill);
    harness.press(Key::Enter);
    assert_eq!(
        harness.state().heard,
        [Pressed::Pill(true), Pressed::Pill(true)]
    );

    // The same for the painted check box, which asks for it with `on_click`.
    let checkbox = harness.by_label("Notify me");
    harness.click(checkbox);
    harness.focus(checkbox);
    harness.press(Key::Space);
    assert_eq!(harness.state().heard[2..], [Pressed::Check, Pressed::Check]);
}

#[test]
fn the_snippets_do_what_the_guide_says() {
    let _style = boxed_style_fields();
    assert_eq!(describe(Role::Button), "a button");
    let (options, semantics, text) = literals();
    assert_eq!(options.title, "My app");
    assert_eq!(semantics.label, "Chart");
    assert_eq!(text.font_size, 14.0);

    let mut path = Path::new();
    path.move_to(Point { x: 0.0, y: 0.0 })
        .line_to(Point { x: 10.0, y: 10.0 });
    let Primitive::Path { stroke, .. } = strokes(path, Color::rgb(1, 2, 3)) else {
        unreachable!()
    };
    assert_eq!(stroke.unwrap().cap, Cap::Round);
    assert!(fills().is_some());
    let at = Point { x: 3.0, y: 4.0 };
    assert_eq!(pointer_events(at).1, Some(at));

    let mut harness = Harness::app(Size::new(200.0, 100.0), Nothing);
    removed(&TextDocument::default(), &mut harness);
    harness.press(Key::Tab);
    let _ = EventArea::default();

    assert_eq!(
        font_family("Inter"),
        (FontFamily::Named("Inter".into()), "Inter".to_owned(), true)
    );
    assert_eq!(messages(), "invalid number `x`");
    assert_eq!(
        set_cell(0, 0, CellValue::Bool(true))
            .unwrap_err()
            .to_string(),
        "This grid is read-only."
    );

    let plain = UiEvent::Key {
        key: Key::Tab,
        modifiers: Modifiers::default(),
    };
    let (heard, shifted) = ui_event_key(&plain);
    assert!(!shifted);
    assert!(ui_event_key(&heard).1);

    assert_eq!(inspector_model(&mut InspectorModel::default()), 0);

    let (sent, shifted) = key_down(&Event::pointer_down());
    assert!(!shifted);
    assert!(key_down(&sent).1);

    assert_eq!(function_key_2(&Key::F(2)), "edit");
    assert_eq!(function_key_2(&Key::F(3)), "other");
}
