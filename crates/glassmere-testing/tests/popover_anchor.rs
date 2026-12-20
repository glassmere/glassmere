//! A widget that holds a popover or a popup is as large as it is without one,
//! and so is what follows it. Taffy measures a node only while it has no
//! children, and the overlay is one.
mod support;

use glassmere_core::{
    Action, App, Button, ComboBox, Command, CustomWidget, Effects, Event, ImageOptions, Label,
    Length, Menu, MenuButton, MenuEntry, MenuItem, PopoverOptions, RichText, Role, Semantics,
    Style, TextOverflow, TextWrap, Ui, WidgetBuilder, WidgetInput,
};
use glassmere_scene::{Color, Image, Rect, Size};
use glassmere_testing::Harness;
use glassmere_widgets::{DatePicker, UiWidgets};
use support::find_keyed;

/// What sits before the popover, in a row, with a button after it: widgets
/// whose size comes from measuring, and others whose style gives it.
#[derive(Clone, Copy, Debug)]
enum Anchor {
    Custom,
    CustomWithMinHeight,
    Label,
    Button,
    Link,
    Image,
    RichText,
    MenuButton,
    ComboBox,
    Checkbox,
    Radio,
    Switch,
    Slider,
    RangeSlider,
    Progress,
    Spinner,
    ColorButton,
    Collapsible,
    /// Text that wraps, in a column 120 px wide.
    WrappedLabel,
    /// Text cut with `…`, in a column 60 px wide.
    EllipsisLabel,
    /// A box narrower than its text.
    NarrowLabel,
    /// A button with a `min_width` its text does not reach.
    MinWidthButton,
}

const ALL: [Anchor; 22] = [
    Anchor::Custom,
    Anchor::CustomWithMinHeight,
    Anchor::Label,
    Anchor::Button,
    Anchor::Link,
    Anchor::Image,
    Anchor::RichText,
    Anchor::MenuButton,
    Anchor::ComboBox,
    Anchor::Checkbox,
    Anchor::Radio,
    Anchor::Switch,
    Anchor::Slider,
    Anchor::RangeSlider,
    Anchor::Progress,
    Anchor::Spinner,
    Anchor::ColorButton,
    Anchor::Collapsible,
    Anchor::WrappedLabel,
    Anchor::EllipsisLabel,
    Anchor::NarrowLabel,
    Anchor::MinWidthButton,
];

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Open(bool),
    Grow,
}

struct Page {
    anchor: Anchor,
    open: bool,
    /// Whether the anchor was made larger after it was declared.
    grown: bool,
}

fn page(anchor: Anchor, open: bool) -> Harness<Page> {
    let page = Page {
        anchor,
        open,
        grown: false,
    };
    Harness::app(Size::new(1000.0, 700.0), page)
}

fn custom(width: f32) -> impl FnOnce(&WidgetInput) -> CustomWidget {
    move |_| CustomWidget {
        size: Size::new(width, 32.0),
        semantics: Semantics {
            role: Role::Button,
            label: "Anchor".into(),
            ..Semantics::default()
        },
        ..CustomWidget::default()
    }
}

impl Page {
    fn anchor(&self, ui: &mut Ui<'_, Msg>) {
        let text = if self.grown {
            "Anchor, grown wider"
        } else {
            "Anchor"
        };
        let long = "A label wider than its box";
        match self.anchor {
            Anchor::Custom => {
                let width = if self.grown { 200.0 } else { 120.0 };
                ui.widget(Style::default(), WidgetBuilder::new(custom(width)));
            }
            Anchor::CustomWithMinHeight => {
                let style = Style {
                    min_height: Length::Px(60.0),
                    ..Style::default()
                };
                ui.widget(style, WidgetBuilder::new(custom(120.0)));
            }
            Anchor::Label => ui.label(text),
            Anchor::Button => {
                ui.button(text);
            }
            Anchor::Link => {
                ui.link(text);
            }
            Anchor::Image => ui.image(
                &Image::from_rgba8(30, 20, [255, 0, 0, 255].repeat(600)).unwrap(),
                ImageOptions::default(),
            ),
            Anchor::RichText => {
                let rich = RichText::new().text("Rich ").bold(text);
                ui.rich_text(&rich, Style::default(), |_| Msg::Grow);
            }
            Anchor::MenuButton => {
                ui.menu(text, &[MenuItem::new("One")], |_| Msg::Grow);
            }
            Anchor::ComboBox => {
                ui.combo_box(ComboBox::new(text), 0, &["One", "Two"], |_| Msg::Grow);
            }
            Anchor::Checkbox => {
                ui.checkbox(text, true, |_| Msg::Grow);
            }
            Anchor::Radio => {
                ui.radio(text, 1, 1, |_| Msg::Grow);
            }
            Anchor::Switch => {
                ui.switch(text, true, |_| Msg::Grow);
            }
            Anchor::Slider => {
                ui.slider(text, 5.0, 0.0..=10.0, 1.0, |_| Msg::Grow);
            }
            Anchor::RangeSlider => {
                ui.range_slider(text, 2.0..=6.0, 0.0..=10.0, 1.0, |_| Msg::Grow);
            }
            Anchor::Progress => ui.progress(text, Some(0.5)),
            Anchor::Spinner => ui.spinner(text),
            Anchor::ColorButton => {
                let red = Color::rgb(200, 30, 30);
                ui.color_button(text, red, false, |_| Msg::Grow, |_| Msg::Grow);
            }
            Anchor::Collapsible => {
                ui.collapsible(text, true, |_| Msg::Grow, |ui| ui.label("Body"));
            }
            Anchor::WrappedLabel => ui.label(Label::new(long).style(Style {
                wrap: TextWrap::Word,
                ..Style::default()
            })),
            Anchor::EllipsisLabel => ui.label(Label::new(long).style(Style {
                text_overflow: TextOverflow::Ellipsis,
                ..Style::default()
            })),
            Anchor::NarrowLabel => {
                ui.label(Label::new(long).style(Style::default().width(Length::Px(30.0))));
            }
            Anchor::MinWidthButton => {
                ui.button(Button::new("OK").style(Style {
                    min_width: Length::Px(150.0),
                    ..Style::button()
                }));
            }
        }
    }
}

impl App for Page {
    type Message = Msg;

    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        match message {
            Msg::Open(open) => self.open = open,
            Msg::Grow => self.grown = true,
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let content = |ui: &mut Ui<'_, Msg>| {
            ui.keyed("anchor", |ui| self.anchor(ui));
            ui.popover(self.open, PopoverOptions::default(), Msg::Open, |ui| {
                ui.label("Inside");
            });
            ui.keyed("next", |ui| {
                ui.button("Neighbour");
            });
        };
        match self.anchor {
            Anchor::WrappedLabel => ui.column(Style::default().width(Length::Px(120.0)), content),
            Anchor::EllipsisLabel => ui.column(Style::default().width(Length::Px(60.0)), content),
            _ => ui.row(Style::default(), content),
        }
    }
}

/// The anchor and the button after it, in window coordinates.
fn boxes(harness: &Harness<Page>) -> (Rect, Rect) {
    let bounds = |key: &str| harness.bounds(find_keyed(harness, key));
    (bounds("anchor"), bounds("next"))
}

#[test]
fn an_open_popover_leaves_its_anchor_and_what_follows_where_they_were() {
    let moved: Vec<String> = ALL
        .into_iter()
        .filter_map(|anchor| {
            let (closed, open) = (boxes(&page(anchor, false)), boxes(&page(anchor, true)));
            (closed != open).then(|| format!("{anchor:?}: closed {closed:?}, open {open:?}"))
        })
        .collect();
    assert!(moved.is_empty(), "{}", moved.join("\n"));
}

#[test]
fn a_popover_that_opens_and_closes_leaves_no_trace_in_the_layout() {
    for anchor in ALL {
        let mut harness = page(anchor, false);
        let before = boxes(&harness);
        harness.send(Msg::Open(true));
        harness.send(Msg::Open(false));
        assert_eq!(boxes(&harness), before, "{anchor:?}");
    }
}

#[test]
fn an_anchor_that_changes_while_its_popover_is_open_is_measured_again() {
    // What changes is the text, or the size the custom widget declares.
    for anchor in [
        Anchor::Custom,
        Anchor::Label,
        Anchor::Button,
        Anchor::Link,
        Anchor::RichText,
        Anchor::Checkbox,
        Anchor::Radio,
        Anchor::Switch,
    ] {
        let mut open = page(anchor, true);
        let before = boxes(&open);
        open.send(Msg::Grow);
        let mut closed = page(anchor, false);
        closed.send(Msg::Grow);
        assert_ne!(boxes(&open), before, "{anchor:?} did not change");
        assert_eq!(boxes(&open), boxes(&closed), "{anchor:?}");
    }
}

/// What holds a popup, which opens on it.
#[derive(Clone, Copy, Debug)]
enum Holder {
    MenuButton,
    ComboBox,
    DatePicker,
    ContextArea,
}

struct Menus(Holder);

impl App for Menus {
    type Message = ();

    fn update(&mut self, (): (), _: &mut Effects<'_, ()>) {}

    fn view(&self, ui: &mut Ui<'_, ()>) {
        // The style that sizes a button by its text.
        let plain = Style::button();
        ui.row(Style::default(), |ui| {
            ui.keyed("owner", |ui| match self.0 {
                Holder::MenuButton => {
                    let button = MenuButton::new("Owner").style(plain);
                    ui.menu_with(button, &[MenuItem::new("One")], |_| ());
                }
                Holder::ComboBox => {
                    let combo = ComboBox::new("Owner").style(plain);
                    ui.combo_box(combo, 0, &["One", "Two"], |_| ());
                }
                Holder::DatePicker => {
                    ui.date_picker(DatePicker::new("Owner").style(plain), None, |_| ());
                }
                Holder::ContextArea => {
                    ui.context_menu(
                        &[MenuItem::new("One")],
                        Style::default(),
                        |_| (),
                        |ui| {
                            ui.widget(
                                Style::default(),
                                WidgetBuilder::new(|_: &WidgetInput| CustomWidget {
                                    size: Size::new(120.0, 32.0),
                                    ..CustomWidget::default()
                                }),
                            );
                        },
                    );
                }
            });
            ui.keyed("next", |ui| {
                ui.button("Neighbour");
            });
        });
    }
}

#[test]
fn an_open_popup_leaves_its_owner_and_what_follows_where_they_were() {
    for holder in [
        Holder::MenuButton,
        Holder::ComboBox,
        Holder::DatePicker,
        Holder::ContextArea,
    ] {
        let mut harness = Harness::app(Size::new(1000.0, 700.0), Menus(holder));
        let (owner, next) = (find_keyed(&harness, "owner"), find_keyed(&harness, "next"));
        let closed = (harness.bounds(owner), harness.bounds(next));
        if let Holder::ContextArea = holder {
            harness.event(Event::ContextMenu(harness.center(owner)));
        } else {
            assert!(harness.action(owner, Action::Expand), "{holder:?}");
        }
        harness.run();
        // Found, or the popup did not open.
        find_keyed(&harness, "$popup");
        assert_eq!(
            (harness.bounds(owner), harness.bounds(next)),
            closed,
            "{holder:?}"
        );
    }
}

struct Nested;

impl App for Nested {
    type Message = ();

    fn update(&mut self, (): (), _: &mut Effects<'_, ()>) {}

    fn view(&self, ui: &mut Ui<'_, ()>) {
        let open = |label: &str| MenuEntry::Command(Command::with_id(label, label, None));
        let menu = Menu::new([MenuEntry::submenu("Recent", [open("a.txt"), open("b.txt")])]);
        ui.keyed("file", |ui| {
            ui.command_menu("File", &menu);
        });
    }
}

#[test]
fn the_row_of_a_submenu_keeps_its_size_while_the_submenu_is_open() {
    let mut harness = Harness::app(Size::new(900.0, 400.0), Nested);
    let file = find_keyed(&harness, "file");
    harness.action(file, Action::Expand);
    harness.run();
    let row = harness.find(&["file", "$popup", "0"]);
    let closed = harness.bounds(row);
    harness.action(row, Action::Expand);
    harness.run();
    // Found, or the submenu did not open.
    harness.find(&["file", "$popup", "0", "$popup"]);
    assert_eq!(harness.bounds(row), closed);
}
