//! Compiles the Rust snippets of docs/state.md and docs/widgets.md as they are
//! written there (with the items they leave out declared beside them), and runs
//! the ones whose behaviour the text states.
#![allow(
    dead_code,
    unused_variables,
    reason = "the snippets are compiled as the docs show them, with what they leave unused"
)]
#![expect(
    clippy::let_underscore_must_use,
    reason = "a send fails only when the receiver is gone, and the sender has nothing left to do then"
)]
use glassmere::UiWidgets;
use glassmere::app::{Action, bind, change};
use glassmere::{
    App, AppOptions, Autocomplete, Button, Checkbox, Color, Component, CustomWidget, DockLayout,
    DockNode, Effects, EventArea, Length, Memo, NumberOptions, Path, Point, Primitive, Radio, Role,
    Semantics, Signal, Size, Store, Style, Tab, TabStyle, Ui, UiEvent, WidgetBuilder, WidgetInput,
    run,
};

// ---------------------------------------------------------------- state.md

#[derive(Clone)]
enum Msg {
    Add,
}

struct Counter {
    count: u32,
}

impl App for Counter {
    type Message = Msg;
    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        match message {
            Msg::Add => self.count += 1,
        }
    }
    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.button(Button::new("Add one").on_click(Msg::Add));
        ui.label(format!("{}", self.count));
    }
}

fn counter_main() -> Result<(), Box<dyn std::error::Error>> {
    let options = AppOptions::default();
    run(options, Counter { count: 0 })?;
    Ok(())
}

// Fields without messages.
mod form {
    use super::*;

    #[derive(Clone)]
    pub enum Msg {
        Set(Action<Form>),
        Submit,
    }

    impl From<Action<Form>> for Msg {
        fn from(change: Action<Form>) -> Self {
            Self::Set(change)
        }
    }

    #[derive(Default)]
    pub struct Form {
        name: String,
        subscribed: bool,
    }

    impl Form {
        #[expect(clippy::unused_self, reason = "the snippet is the one in the docs")]
        fn send(&mut self) {}
    }

    impl App for Form {
        type Message = Msg;

        fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
            match message {
                Msg::Set(change) => change(self),
                Msg::Submit => self.send(),
            }
        }

        fn view(&self, ui: &mut Ui<'_, Msg>) {
            ui.text_input(
                "Name",
                &self.name,
                bind(|form: &mut Self, name| form.name = name),
            );
            ui.checkbox(
                "Subscribe",
                self.subscribed,
                bind(|form: &mut Self, on| form.subscribed = on),
            );
            ui.button(Button::new("Clear").on_click(change(|form: &mut Self| form.name.clear())));
            ui.button(Button::new("Submit").on_click(Msg::Submit));
        }
    }

    // "A `Component` binds its own fields the same way, through its own message."
    #[derive(Clone)]
    pub enum PartMsg {
        Set(Action<Part>),
    }

    impl From<Action<Part>> for PartMsg {
        fn from(change: Action<Part>) -> Self {
            Self::Set(change)
        }
    }

    #[derive(Default)]
    pub struct Part {
        pub name: String,
    }

    impl Component for Part {
        type Message = PartMsg;
        fn update(&mut self, message: PartMsg, _: &mut Effects<'_, PartMsg>) {
            let PartMsg::Set(change) = message;
            change(self);
        }
        fn view(&self, ui: &mut Ui<'_, PartMsg>) {
            ui.text_input(
                "Name",
                &self.name,
                bind(|part: &mut Self, name| part.name = name),
            );
        }
    }
}

// Identity: keyed rows.
mod keyed {
    use super::*;

    #[derive(Clone)]
    pub enum Msg {
        Rename(u32, String),
    }
    pub struct Row {
        pub id: u32,
        pub name: String,
    }
    pub struct Rows {
        pub rows: Vec<Row>,
    }
    impl App for Rows {
        type Message = Msg;
        fn update(&mut self, _: Msg, _: &mut Effects<'_, Msg>) {}
        fn view(&self, ui: &mut Ui<'_, Msg>) {
            for row in &self.rows {
                let id = row.id;
                ui.keyed(row.id.to_string(), |ui| {
                    ui.text_input("Name", &row.name, move |name| Msg::Rename(id, name))
                });
            }
        }
    }
}

// Work on other threads.
mod jobs {
    use super::*;

    #[derive(Clone)]
    pub enum Msg {
        Search(String),
        Found(String),
    }
    fn find(query: &str) -> Vec<String> {
        vec![query.to_owned()]
    }
    #[derive(Default)]
    pub struct Page {
        results: Vec<String>,
    }
    impl App for Page {
        type Message = Msg;
        fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
            match message {
                Msg::Search(query) => {
                    effects.spawn(
                        "search",
                        move |out| {
                            for record in find(&query) {
                                if out.cancelled() {
                                    return;
                                }
                                let _ = out.send_blocking(record);
                            }
                        },
                        Msg::Found,
                    );
                }
                Msg::Found(record) => self.results.push(record),
            }
        }
        fn view(&self, _: &mut Ui<'_, Msg>) {}
    }
}

// The store.
fn store() {
    let store = Store::new();
    let quantity = store.signal("quantity", 3.0);
    let price = store.signal("price", 12.5);
    let (count, each) = (quantity.clone(), price.clone());
    let subtotal = store.memo("subtotal", move || count.get() * each.get());
    assert_eq!(subtotal.get(), 37.5);
    quantity.set(4.0);
    assert_eq!(subtotal.get(), 50.0);
}

// Ui::memo
mod memoed {
    use super::*;
    pub struct Page {
        rows: Vec<String>,
        selected: usize,
    }
    impl Page {
        pub fn view(&self, ui: &mut Ui<'_, ()>, style: Style) {
            ui.memo(&(&self.rows, self.selected), style, |ui| {});
        }
    }
}

// Declaring nothing.
mod nothing {
    use super::*;

    #[derive(Clone)]
    pub enum Msg {
        Add,
    }
    pub struct Page {
        pub caption: Memo<String>,
    }
    impl App for Page {
        type Message = Msg;
        fn update(&mut self, _: Msg, _: &mut Effects<'_, Msg>) {}
        fn view(&self, ui: &mut Ui<'_, Msg>) {
            ui.bound_label(&self.caption); // a Memo<String> or a Signal<String>
            ui.button(Button::new("Add").on_click(Msg::Add));
        }

        fn view_state(&self) -> Option<u64> {
            Some(0) // the view reads nothing else
        }
    }
    pub struct Page2 {
        pub caption: Signal<String>,
    }
    impl App for Page2 {
        type Message = Msg;
        fn update(&mut self, _: Msg, _: &mut Effects<'_, Msg>) {}
        fn view(&self, ui: &mut Ui<'_, Msg>) {
            ui.bound_label(&self.caption);
        }
    }
}

// Docking.
#[test]
fn docking_snippet_and_text_form() {
    let layout = DockLayout::new(DockNode::row(
        0.22,
        DockNode::tabs(["files", "search"]),
        DockNode::column(0.7, DockNode::tabs(["editor"]), DockNode::tabs(["output"])),
    ));
    let text = "dock v1
main {
    split horizontal 0.22 {
        tabs 0 \"files\" \"search\"
        split vertical 0.7 {
            tabs 0 \"editor\"
            tabs 0 \"output\"
        }
    }
}
float 300 140 320 220 {
    tabs 0 \"preview\"
}
window 1 640 480 {
    tabs 0 \"inspector\"
}
";
    let parsed = DockLayout::parse(text).expect("the documented text parses");
    assert_eq!(parsed.to_text(), text, "and is what to_text writes");
    assert_eq!(parsed.root, layout.root);
    assert_eq!(parsed.floating.len(), 1);
    assert_eq!(parsed.windows.len(), 1);
    assert_eq!(
        layout
            .to_text()
            .lines()
            .take(10)
            .collect::<Vec<_>>()
            .join("\n")
            + "\n",
        text.lines().take(10).collect::<Vec<_>>().join("\n") + "\n"
    );
    // A comment, duplicate ids, a malformed file.
    let commented =
        DockLayout::parse("dock v1 // header\nmain { tabs 0 \"a\" \"a\" \"b\" }\n").unwrap();
    assert_eq!(commented.panels(), ["a", "b"]);
    let error = DockLayout::parse("dock v1\nmain {\n  tabs x \"a\"\n}\n").unwrap_err();
    assert_eq!(error.line, 3);
}

// --------------------------------------------------------------- widgets.md

#[track_caller]
fn labelled_slider<M: 'static>(
    ui: &mut Ui<'_, M>,
    label: &str,
    value: f64,
    on_change: impl Fn(f64) -> M + 'static,
) {
    ui.row(Style::default().gap(8.0), |ui| {
        ui.label(label);
        ui.slider(label, value, 0.0..=1.0, 0.05, on_change);
    });
}

mod searching {
    use super::*;

    fn look_up(query: &str) -> Vec<String> {
        vec![query.to_owned()]
    }

    struct Search {
        query: String,
        results: Vec<String>,
    }

    #[derive(Clone)]
    enum SearchMsg {
        Query(String),
    }

    impl Component for Search {
        type Message = SearchMsg;
        fn update(&mut self, message: SearchMsg, _: &mut Effects<'_, SearchMsg>) {
            let SearchMsg::Query(query) = message;
            self.results = look_up(&query);
            self.query = query;
        }
        fn view(&self, ui: &mut Ui<'_, SearchMsg>) {
            ui.text_input("Search", &self.query, SearchMsg::Query);
            for result in &self.results {
                ui.label(result.clone());
            }
        }
    }

    #[derive(Clone)]
    enum Msg {
        Search(SearchMsg),
    }
    struct Parent {
        search: Search,
    }
    impl App for Parent {
        type Message = Msg;
        fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
            match message {
                // In the parent's view, and in its update:
                Msg::Search(message) => self.search.update(message, &mut effects.map(Msg::Search)),
            }
        }
        fn view(&self, ui: &mut Ui<'_, Msg>) {
            ui.component(Style::default(), &self.search, Msg::Search);
        }
    }
}

mod dial {
    use super::*;

    #[derive(Clone, Debug)]
    pub enum DialMsg {
        Heard(UiEvent),
    }
    pub struct Dial;
    impl Dial {
        #[expect(clippy::unused_self, reason = "the snippet is the one in the docs")]
        fn paint(&self, input: &WidgetInput, face: Color, ring: Color) -> Vec<Primitive> {
            Vec::new()
        }
        #[expect(clippy::unused_self, reason = "the snippet is the one in the docs")]
        fn apply(&mut self, event: &UiEvent) {}

        pub fn view<M: Clone + 'static>(
            &self,
            ui: &mut Ui<'_, M>,
            label: &str,
            size: f32,
            wrap: impl Fn(DialMsg) -> M + 'static,
        ) {
            let (face, ring) = (ui.theme().control, ui.theme().accent);
            let widget = WidgetBuilder::new(|input: &WidgetInput| CustomWidget {
                size: Size::new(size, size),
                semantics: Semantics {
                    role: Role::Slider,
                    label: label.into(),
                    focusable: true,
                    ..Semantics::default()
                },
                primitives: self.paint(input, face, ring),
                input: EventArea {
                    pointer: true,
                    keyboard: true,
                    capture: true,
                    consume: true,
                    ..EventArea::default()
                },
                ..CustomWidget::default()
            })
            // Pointer positions in the event are the widget's own.
            .on_event(move |event| Some(wrap(DialMsg::Heard(event))));
            ui.widget(Style::default(), widget);
        }

        pub fn update(&mut self, message: DialMsg) {
            let DialMsg::Heard(event) = message;
            self.apply(&event);
        }
    }
}

mod paths {
    use super::*;

    fn icons() -> Result<(), Box<dyn std::error::Error>> {
        let tick = Path::from_svg_data("M4 12l5 5L20 6")?;
        let mut dot = Path::new();
        dot.move_to(Point { x: 0.0, y: 5.0 })
            .arc_to((5.0, 5.0), 0.0, true, true, Point { x: 10.0, y: 5.0 })
            .arc_to((5.0, 5.0), 0.0, true, true, Point { x: 0.0, y: 5.0 })
            .close();
        Ok(())
    }

    fn fills(path: Path, color: Color) -> Primitive {
        Primitive::Path {
            path,
            fill: Some(glassmere::Fill::from(color)),
            stroke: Some(glassmere::Stroke {
                width: 2.0,
                color,
                ..Default::default()
            }),
        }
    }
}

mod sizing {
    use super::*;

    fn size_it(ui: &mut Ui<'_, ()>) {
        let style = ui.text_style();
        let label = ui.measure_text("Save changes", &style);
        let size = Size::new(label.width + 24.0, label.height + 12.0);
        let wrapped = ui.measure_text_wrapped("Save changes", &style, 100.0);
    }
}

mod icon {
    use super::*;

    const ICON: f32 = 14.0;
    const GAP: f32 = 8.0;

    #[derive(Clone)]
    enum Msg {
        Save,
    }

    fn icon_button(ui: &mut Ui<'_, Msg>, key: &str, text: &str, message: Msg) {
        let style = ui.text_style();
        let label = ui.measure_text(text, &style);
        let size = Size::new(
            14.0 * 2.0 + ICON + GAP + label.width,
            8.0 * 2.0 + label.height.max(ICON),
        );
        let name = text.to_owned();
        ui.keyed(key, |ui| {
            ui.widget(
                Style::default(),
                WidgetBuilder::new(move |input: &WidgetInput| CustomWidget {
                    size,
                    semantics: Semantics {
                        role: Role::Button,
                        label: name.clone(),
                        focusable: true,
                        ..Semantics::default()
                    },
                    primitives: vec![/* the fill (lighter when `input.hovered`), the icon, the text */],
                    ..CustomWidget::default()
                })
                .on_click(message),
            );
        });
    }
}

mod small {
    use super::*;

    fn smaller(ui: &mut Ui<'_, usize>) {
        ui.checkbox_with(
            Checkbox::new("Notify").style(Style::default().padding(2.0)),
            true,
            |_| 0,
        );
        ui.radio_with(
            Radio::new("Quiet").style(Style::default().padding(2.0)),
            0,
            1,
            |option| option,
        );
        let tabs = [Tab::new("One"), Tab::new("Two")];
        let tab = Style::default().padding(4.0);
        let active = Style::default().padding(4.0);
        ui.tabs_styled(
            0,
            &tabs,
            &TabStyle::new(tab, active),
            |index| index,
            |ui, index| {},
        );
    }
}

mod compact {
    use super::*;

    fn fields(ui: &mut Ui<'_, f64>, count: f64) {
        let on_count = |value: f64| value;
        let compact = Style {
            height: Length::Px(28.0),
            padding: 4.0,
            ..Style::button()
        };
        ui.number_input(
            "Count",
            count,
            NumberOptions::default()
                .field_style(compact.clone())
                .stepper_style(Style {
                    width: Length::Px(20.0),
                    ..compact.clone()
                }),
            on_count,
        );
        // No buttons at all; the arrow keys and the wheel still step it.
        let _no_steppers = NumberOptions::default().without_steppers();
        // The autocomplete's field.
        let _autocomplete = Autocomplete::<f64>::new().style(compact);
    }
}
