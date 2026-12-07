//! A press outside an open popover sends `on_open(false)` whatever widget it lands on, also one
//! that takes the press for itself.

use glassmere_core::{
    App, AppDriver, Axis, Button, CodeEditorOptions, Context, DockLayout, DockNode, DockOptions,
    DockPanel, Effects, Event, ItemId, Length, ListModel, ListState, MonospaceMeasurer, NodeId,
    PopoverOptions, RichDocument, RichEditorOptions, SplitOptions, Style, TextDocument, TouchPhase,
    Ui, VirtualListOptions,
};
use glassmere_scene::{Point, Size};
use glassmere_widgets::UiWidgets;

const ROOT: Size = Size::new(700.0, 500.0);

/// What is declared to the right of the popover's anchor, clear of the 280 px panel.
#[derive(Clone, Copy, Debug)]
enum Outside {
    Button,
    TextInput,
    Slider,
    Divider,
    Dock,
    ListRow,
    Scrollbar,
    TextArea,
    RichEditor,
}

#[derive(Clone)]
enum Msg {
    Open(bool),
    Nop,
}

struct Rows;

impl ListModel for Rows {
    fn len(&self) -> usize {
        50
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(index as u64)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        Some(id.0 as usize)
    }
    fn label(&self, index: usize) -> String {
        format!("Row {index}")
    }
}

struct Page {
    outside: Outside,
    /// Whether the panel holds a text input next to its button.
    field_in_panel: bool,
    open: bool,
    closes: u32,
    area: TextDocument,
    rich: RichDocument,
    list: ListState,
    layout: DockLayout,
}

impl App for Page {
    type Message = Msg;

    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        if let Msg::Open(open) = message {
            self.open = open;
            self.closes += u32::from(!open);
        }
    }

    #[rustfmt::skip]
    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let wide = |height| Style::default().width(Length::Px(300.0)).height(Length::Px(height));
        ui.keyed("bar", |ui| {
            ui.row(Style::default().gap(0.0), |ui| {
                ui.keyed("share", |ui| ui.button("Share"));
                ui.keyed("pop", |ui| {
                    ui.popover(self.open, PopoverOptions::default(), Msg::Open, |ui| {
                        ui.keyed("copy", |ui| ui.button("Copy link"));
                        if self.field_in_panel {
                            ui.keyed("name", |ui| { ui.text_input("Name", "ada", |_| Msg::Nop); });
                        }
                    });
                });
                // Pushes the widget under test past the popover's right edge (x = 280).
                ui.keyed("gap", |ui| ui.column(wide(1.0), |_| {}));
                ui.keyed("x", |ui| match self.outside {
                    Outside::Button => { ui.button(Button::new("Other").style(Style::button().width(Length::Px(200.0)))); }
                    Outside::TextInput => { ui.text_input("Name", "ada", |_| Msg::Nop); }
                    Outside::Slider => { ui.slider("Volume", 5.0, 0.0..=10.0, 1.0, |_| Msg::Nop); }
                    Outside::Divider => ui.split(
                        0.5, Axis::Horizontal, SplitOptions { style: wide(100.0), ..SplitOptions::default() },
                        |_| Msg::Nop, |ui| ui.label("a"), |ui| ui.label("b"),
                    ),
                    Outside::Dock => ui.dock(
                        &self.layout, &[DockPanel::pinned("a", "A"), DockPanel::pinned("b", "B")],
                        DockOptions { style: wide(100.0), ..DockOptions::default() },
                        |_| Msg::Nop, |ui, id| ui.label(id.to_owned()),
                    ),
                    Outside::ListRow => ui.virtual_list(
                        &Rows, &self.list,
                        VirtualListOptions { height: 150.0, row_height: 30.0, style: wide(0.0), ..Default::default() },
                        |_| Msg::Nop,
                    ),
                    Outside::Scrollbar => ui.scroll(wide(100.0), |ui| {
                        for n in 0..40 {
                            ui.keyed(format!("l{n}"), |ui| ui.label(format!("line {n}")));
                        }
                    }),
                    // The area fills its parent's width, so the parent is given one.
                    Outside::TextArea => ui.column(wide(100.0), |ui| {
                        let options = CodeEditorOptions { label: "Notes".into(), style: wide(100.0), ..Default::default() };
                        ui.text_area(&self.area, options, |_| Msg::Nop);
                    }),
                    Outside::RichEditor => {
                        let options = RichEditorOptions {
                            label: "Notes".into(), toolbar: false, style: wide(100.0).padding(8.0), ..Default::default()
                        };
                        ui.rich_editor(&self.rich, options, |_| Msg::Nop);
                    }
                });
            });
        });
    }
}

fn within(context: &Context, mut id: NodeId, ancestor: NodeId) -> bool {
    loop {
        if id == ancestor {
            return true;
        }
        match context.node(id).and_then(|node| node.parent) {
            Some(parent) => id = parent,
            None => return false,
        }
    }
}

#[derive(Clone, Copy)]
enum Pointer {
    Mouse,
    Finger,
}

/// A page with its popover open, after two frames.
struct Rig {
    page: Page,
    driver: AppDriver<Msg>,
    context: Context,
}

impl Rig {
    fn new(outside: Outside, field_in_panel: bool) -> Self {
        let mut rig = Rig {
            page: Page {
                outside,
                field_in_panel,
                open: true,
                closes: 0,
                area: TextDocument::from_text(
                    "one
two",
                ),
                rich: RichDocument::from_markdown("alpha beta"),
                list: ListState::default(),
                layout: DockLayout::new(DockNode::row(
                    0.5,
                    DockNode::tabs(["a"]),
                    DockNode::tabs(["b"]),
                )),
            },
            driver: AppDriver::new(|| true),
            context: Context::new(),
        };
        rig.frame();
        rig.frame();
        rig
    }

    fn frame(&mut self) {
        self.driver.frame(
            &mut self.page,
            &mut self.context,
            ROOT,
            &mut MonospaceMeasurer,
        );
    }

    /// The centre of the widget at `target`, moved by `at`.
    fn point(&self, target: &[&str], at: impl Fn(Point) -> Point) -> Point {
        let bounds = self
            .context
            .node(self.context.find(target).unwrap())
            .unwrap()
            .bounds;
        at(Point {
            x: bounds.x + bounds.width / 2.0,
            y: bounds.y + bounds.height / 2.0,
        })
    }

    fn press(&mut self, point: Point, pointer: Pointer) {
        match pointer {
            Pointer::Mouse => {
                self.context.event(Event::pointer_moved(point));
                self.context.event(Event::pointer_down());
                self.context.event(Event::pointer_up());
            }
            Pointer::Finger => {
                for phase in [TouchPhase::Started, TouchPhase::Ended] {
                    self.context.event(Event::Touch {
                        id: 1,
                        phase,
                        position: point,
                        force: None,
                        pen: None,
                    });
                }
            }
        }
        self.frame();
        self.frame();
    }
}

/// Opens the popover, presses the widget at `target` (moved by `at`) clear of the panel, and
/// returns how often the app was told the popover closed, whether it is still open and the key
/// of the focused node.
fn press_outside(
    outside: Outside,
    target: &[&str],
    at: impl Fn(Point) -> Point,
    pointer: Pointer,
) -> (u32, bool, Option<String>) {
    let mut rig = Rig::new(outside, false);
    let point = rig.point(target, at);
    // The press must land on the widget under test and clear of the panel.
    let hit = rig.context.hit_test(point).unwrap();
    let popover = rig.context.find(&["bar", "share", "pop"]).unwrap();
    let panel = rig.context.node(popover).unwrap().bounds;
    assert!(!within(&rig.context, hit, popover) && point.x > panel.x + panel.width);
    assert!(within(
        &rig.context,
        hit,
        rig.context.find(&["bar", "x"]).unwrap()
    ));
    rig.press(point, pointer);
    let focused = rig.context.focused().and_then(|id| rig.context.details(id));
    (
        rig.page.closes,
        rig.page.open,
        focused.map(|details| details.key),
    )
}

fn assert_dismissed(outside: Outside, target: &[&str], at: impl Fn(Point) -> Point) {
    let (closes, open, _) = press_outside(outside, target, at, Pointer::Mouse);
    assert_eq!(
        (closes, open),
        (1, false),
        "{outside:?}: a press outside sends on_open(false) once"
    );
}

fn same(point: Point) -> Point {
    point
}

#[test]
fn a_press_on_a_button_outside_dismisses_the_popover() {
    assert_dismissed(Outside::Button, &["bar", "x"], same);
}

#[test]
fn a_press_on_a_text_input_outside_dismisses_the_popover() {
    assert_dismissed(Outside::TextInput, &["bar", "x"], same);
}

#[test]
fn a_press_on_a_slider_outside_dismisses_the_popover() {
    assert_dismissed(Outside::Slider, &["bar", "x"], same);
}

#[test]
fn a_press_on_a_split_divider_outside_dismisses_the_popover() {
    assert_dismissed(Outside::Divider, &["bar", "x", "$divider"], same);
}

#[test]
fn a_press_on_a_dock_handle_outside_dismisses_the_popover() {
    // The dock is 300 px wide with a 50/50 split, so its middle is beside the divider.
    assert_dismissed(Outside::Dock, &["bar", "x"], |p| Point {
        x: p.x + 3.0,
        y: p.y,
    });
}

#[test]
fn a_press_on_a_list_row_outside_dismisses_the_popover() {
    assert_dismissed(Outside::ListRow, &["bar", "x", "item-1"], same);
}

#[test]
fn a_press_on_a_scroll_bar_outside_dismisses_the_popover() {
    // The thumb sits at the top of the strip along the right edge, so the middle is track.
    assert_dismissed(Outside::Scrollbar, &["bar", "x"], |p| Point {
        x: p.x + 148.0,
        y: p.y,
    });
}

#[test]
fn a_press_on_a_text_area_outside_dismisses_the_popover() {
    assert_dismissed(Outside::TextArea, &["bar", "x"], same);
}

#[test]
fn a_press_on_a_rich_editor_outside_dismisses_the_popover() {
    assert_dismissed(Outside::RichEditor, &["bar", "x"], same);
}

#[test]
fn the_press_that_dismisses_the_popover_still_focuses_the_text_input_under_it() {
    let (_, _, focused) = press_outside(Outside::TextInput, &["bar", "x"], same, Pointer::Mouse);
    assert_eq!(focused.as_deref(), Some("x"));
}

#[test]
fn a_tap_on_a_text_input_outside_dismisses_the_popover() {
    let (closes, open, focused) =
        press_outside(Outside::TextInput, &["bar", "x"], same, Pointer::Finger);
    assert_eq!((closes, open), (1, false));
    assert_eq!(focused.as_deref(), Some("x"));
}

#[test]
fn a_press_on_a_text_input_inside_the_popover_keeps_it_open() {
    let mut rig = Rig::new(Outside::Button, true);
    let field = ["bar", "share", "pop", "name"];
    let point = rig.point(&field, same);
    let hit = rig.context.hit_test(point).unwrap();
    let popover = rig.context.find(&["bar", "share", "pop"]).unwrap();
    assert!(within(&rig.context, hit, popover));
    rig.press(point, Pointer::Mouse);
    assert_eq!((rig.page.closes, rig.page.open), (0, true));
    let focused = rig.context.focused().and_then(|id| rig.context.details(id));
    assert_eq!(focused.map(|details| details.key).as_deref(), Some("name"));
}
