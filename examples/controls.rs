//! Text and controls: text and password fields, choices, a number field, a
//! suggesting field, menus, toasts and a toggle the application paints itself.
//! `--rtl` mirrors the window.
//! Run it with `cargo run -p glassmere-examples --example controls`.
#![expect(
    clippy::let_underscore_must_use,
    reason = "a send fails only when the receiver is gone, and the sender has nothing left to do then"
)]
use glassmere::UiWidgets;
use glassmere::{
    Align, App, AppOptions, Button, Checkbox, Color, Cursor, CustomWidget, DirectionChoice,
    Effects, FontFamily, FormField, Label, Length, Link, MenuItem, NumberOptions, Primitive, Rect,
    Role, Semantics, Size, Slider, Style, TextInput, TextWrap, Theme, ThemeChoice, Toast, Ui,
    WidgetBuilder, WidgetInput, run, suggest,
};
use std::time::Duration;

const FIRST_NAME: &str = "Hello, 世界 👩‍💻";

const CITIES: [&str; 10] = [
    "Berlin",
    "Bern",
    "Bergen",
    "Bratislava",
    "Brno",
    "Brussels",
    "Bucharest",
    "Budapest",
    "Prague",
    "Paris",
];

/// A toggle the application paints. It is a checkbox for the keyboard and a
/// screen reader (Enter and Space click it, and `checked` is read out), a click
/// is a press and release on it, and the pointer over it is a hand.
fn pill(ui: &mut Ui<'_, Msg>, label: &str, on: bool, send: fn(bool) -> Msg) {
    // Coloured and sized as the built-in switch is: a 40 by 22 track in the
    // theme's groove or accent, a knob 3 px inside it that takes the window's
    // colour on the accent, and the label 10 px on, in a widget 44 high with
    // 6 px around the track: the focus ring's 2 and a gap of 4.
    let theme = ui.theme();
    let (track, accent, ink) = (theme.track, theme.accent, theme.text);
    let knob = if on {
        theme.window
    } else if theme.thumb == theme.accent {
        // An off knob in the accent would read as on.
        theme.window
    } else {
        theme.thumb
    };
    let style = ui.text_style();
    let shown = ui.measure_text(label, &style);
    let label = label.to_owned();
    let widget = WidgetBuilder::new(move |_: &WidgetInput| {
        let fill = if on { accent } else { track };
        let edge = if on { 21.0 } else { 3.0 };
        CustomWidget {
            size: Size::new(6.0 + 50.0 + shown.width + 6.0, 44.0),
            semantics: Semantics {
                role: Role::Checkbox,
                label: label.clone(),
                focusable: true,
                checked: Some(on),
                ..Semantics::default()
            },
            primitives: vec![
                Primitive::Quad {
                    rect: Rect {
                        x: 6.0,
                        y: 11.0,
                        width: 40.0,
                        height: 22.0,
                    },
                    color: fill,
                    radius: 11.0,
                },
                Primitive::Quad {
                    rect: Rect {
                        x: 6.0 + edge,
                        y: 14.0,
                        width: 16.0,
                        height: 16.0,
                    },
                    color: knob,
                    radius: 8.0,
                },
                Primitive::Text {
                    rect: Rect {
                        x: 56.0,
                        y: (44.0 - shown.height) / 2.0,
                        width: shown.width,
                        height: shown.height,
                    },
                    text: label,
                    font_size: style.font_size,
                    color: ink,
                },
            ],
            ..CustomWidget::default()
        }
    })
    .on_click(send(!on));
    // The radius is the focus ring's.
    let style = Style::default().radius(8.0).cursor(Cursor::Pointer);
    ui.widget(style, widget);
}

/// A link the application paints. `Role::Link` makes it a link to a screen
/// reader and a pressed widget: Enter and Space click it, as they do the
/// built-in link.
fn painted_link(ui: &mut Ui<'_, Msg>, label: &str, on_click: Msg) {
    let accent = ui.theme().accent;
    let mut style = ui.text_style();
    style.font_size = 14.0;
    // The width of the text, so that the underline ends with it. The 3 px
    // around it, as the built-in link has, keep the focus ring off the text.
    let width = ui.measure_text(label, &style).width;
    let label = label.to_owned();
    let widget = WidgetBuilder::new(move |_: &WidgetInput| CustomWidget {
        size: Size::new(3.0 + width + 3.0, 26.0),
        semantics: Semantics {
            role: Role::Link,
            label: label.clone(),
            focusable: true,
            ..Semantics::default()
        },
        primitives: vec![
            Primitive::Text {
                rect: Rect {
                    x: 3.0,
                    y: 3.0,
                    width,
                    height: 20.0,
                },
                text: label.clone(),
                font_size: 14.0,
                color: accent,
            },
            Primitive::Quad {
                rect: Rect {
                    x: 3.0,
                    y: 22.0,
                    width,
                    height: 1.0,
                },
                color: accent,
                radius: 0.0,
            },
        ],
        ..CustomWidget::default()
    })
    .on_click(on_click);
    // The radius is the focus ring's, as the built-in link's.
    let style = Style::default().radius(3.0).cursor(Cursor::Pointer);
    ui.widget(style, widget);
}

#[derive(Clone)]
enum Msg {
    Name(String),
    Password(String),
    Submitted,
    Notify(bool),
    Airplane(bool),
    Advanced(bool),
    Budget(std::ops::RangeInclusive<f64>),
    Documentation,
    Mode(usize),
    Volume(f64),
    Theme(usize),
    Quantity(f64),
    City(String),
    Action(usize),
    /// The Undo button of the draft toast.
    Undo,
    Export,
    ExportFailed,
}

struct Controls {
    name: String,
    password: String,
    notifications: bool,
    airplane: bool,
    advanced: bool,
    budget: std::ops::RangeInclusive<f64>,
    opened: u32,
    mode: usize,
    volume: f64,
    theme: usize,
    quantity: f64,
    city: String,
    action: String,
    submissions: u32,
    exporting: bool,
}

/// The menu's items, shared by the view and the `Action` message.
fn actions() -> [MenuItem; 3] {
    [
        MenuItem::new("Save draft"),
        MenuItem::disabled("Publish (unavailable)"),
        MenuItem::new("Reset name"),
    ]
}

impl App for Controls {
    type Message = Msg;

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Name(name) => self.name = name,
            Msg::Password(password) => self.password = password,
            Msg::Submitted => self.submissions += 1,
            Msg::Notify(on) => self.notifications = on,
            Msg::Airplane(on) => self.airplane = on,
            Msg::Advanced(open) => self.advanced = open,
            Msg::Budget(range) => self.budget = range,
            Msg::Documentation => self.opened += 1,
            Msg::Mode(mode) => self.mode = mode,
            Msg::Volume(volume) => self.volume = volume,
            Msg::Theme(theme) => {
                self.theme = theme;
                effects.set_theme(if theme == 1 {
                    Theme::light()
                } else {
                    Theme::dark()
                });
            }
            Msg::Quantity(quantity) => self.quantity = quantity,
            Msg::City(city) => self.city = city,
            Msg::Action(index) => {
                if index == 0 {
                    self.action = "saved".into();
                    // Toasts confirm without taking focus; the action comes back as a message.
                    effects.toast_with(
                        Toast::success("Draft saved").action("Undo").tag("draft"),
                        |_| Msg::Undo,
                    );
                } else {
                    self.action = "reset".into();
                    self.name = FIRST_NAME.into();
                    effects.toast(Toast::new("Name reset"));
                }
            }
            Msg::Undo => self.action = "save undone".into(),
            Msg::Export => {
                self.exporting = true;
                // Work on a thread; what it sends arrives as a message.
                let _ = effects.spawn(
                    "export",
                    |sender| {
                        std::thread::sleep(Duration::from_millis(1500));
                        let _ = sender.send(());
                    },
                    |()| Msg::ExportFailed,
                );
            }
            Msg::ExportFailed => {
                self.exporting = false;
                effects.toast(Toast::error(
                    "Export failed: the disk is full. Free some space and try again.",
                ));
            }
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let (muted, accent) = (ui.theme().text_muted, ui.theme().accent);
        let bold = Style {
            font_weight: Some(700),
            ..Style::default()
        };
        let page = Style {
            width: Length::Percent(1.0),
            height: Length::Percent(1.0),
            padding: 28.0,
            gap: 18.0,
            ..Style::default()
        };
        let intro = Style {
            width: Length::Percent(1.0),
            wrap: TextWrap::Word,
            foreground: Some(muted),
            ..Style::default()
        };
        let columns = Style {
            gap: 32.0,
            // One column under the other in a window too narrow for both.
            wrap_items: true,
            width: Length::Percent(1.0),
            ..Style::default()
        };
        let text_column = Style {
            width: Length::Px(360.0),
            gap: 12.0,
            ..Style::default()
        };
        let wrapped = Style {
            width: Length::Px(340.0),
            wrap: TextWrap::Word,
            ..Style::default()
        };
        let choice_column = Style {
            width: Length::Px(340.0),
            gap: 12.0,
            ..Style::default()
        };
        let footer = Style {
            font_size: Some(13.0),
            foreground: Some(muted),
            ..Style::default()
        };
        ui.scroll(page, |ui| {
            ui.label(Label::new("Text & controls").style(Style {
                font_size: Some(30.0),
                ..bold.clone()
            }));
            ui.label(
                Label::new(
                    "Native text editing and standard controls. Tab moves focus; arrow keys adjust \
                 values and navigate choices. Resize the window to see this paragraph wrap.",
                )
                .style(intro),
            );
            ui.row(columns, |ui| {
                ui.column(text_column, |ui| {
                    self.text_editing(ui, &bold, &wrapped, muted, accent);
                });
                ui.column(choice_column, |ui| {
                    self.choices_and_actions(ui, bold, muted, &wrapped);
                });
            });
            ui.label(
                Label::new("Event-driven rendering · system fonts · native accessibility")
                    .style(footer),
            );
        });
    }
}

impl Controls {
    fn text_editing(
        &self,
        ui: &mut Ui<'_, Msg>,
        bold: &Style,
        wrapped: &Style,
        muted: Color,
        accent: Color,
    ) {
        let name_field = Style {
            width: Length::Px(340.0),
            height: Length::Px(46.0),
            padding: 10.0,
            ..Style::button()
        };
        let hint = Style {
            font_size: Some(14.0),
            foreground: Some(muted),
            ..wrapped.clone()
        };
        let serif = Style {
            font_family: Some(FontFamily::Serif),
            font_weight: Some(700),
            italic: Some(true),
            font_size: Some(22.0),
            ..Style::default()
        };
        let mono = Style {
            font_family: Some(FontFamily::Monospace),
            foreground: Some(accent),
            ..Style::default()
        };
        ui.label(Label::new("01 / Text editing").style(bold.clone()));
        // A required field: its error shows once a submit found it empty.
        let missing = (self.submissions > 0 && self.name.trim().is_empty())
            .then(|| "Enter a name".to_owned());
        let name = FormField::new("Name")
            .required(true)
            .help("Enter submits it")
            .error(missing);
        ui.form_field(name, |ui| {
            ui.text_input(
                TextInput::new("")
                    .placeholder("Type a name")
                    .style(name_field)
                    .on_submit(Msg::Submitted),
                &self.name,
                Msg::Name,
            );
        });
        ui.label(Label::new(format!("Text: {}", self.name)).style(wrapped.clone()));
        ui.label(format!("Submissions: {}", self.submissions));
        ui.label("Password");
        ui.text_input(
            TextInput::new("Password")
                .password_with_reveal()
                .placeholder("Hidden until you show it"),
            &self.password,
            Msg::Password,
        );
        ui.label(
            Label::new(
                "Select with Shift + arrows or drag. Ctrl/Cmd + A, C, X, V and Z \
                             handle selection, clipboard and undo. Enter submits.",
            )
            .style(hint),
        );
        // A drag, a double click (a word), a triple click (a paragraph) or Shift + arrows select it,
        // and Ctrl/Cmd + C copies it; nothing edits it.
        ui.label(
            Label::new(
                "Order 4711 shipped on Monday. Drag across this text, double click a word \
                             or triple click the paragraph, then copy it.",
            )
            .selectable()
            .style(wrapped.clone()),
        );
        ui.label(Label::new("Shaped serif · bold italic").style(serif));
        ui.label(Label::new("let native = true;").style(mono));
        // Disabled, so it never sends: the name's message is only a placeholder here.
        ui.enabled(false, |ui| {
            ui.text_input("Unavailable field", "Unavailable field", Msg::Name);
        });
        // Busy indicators only while the export runs, so the window is idle after.
        let centered = Style {
            gap: 12.0,
            align_items: Align::Center,
            ..Style::default()
        };
        ui.row(centered, |ui| {
            ui.enabled(!self.exporting, |ui| {
                ui.button(Button::new("Export in the background").on_click(Msg::Export));
            });
            if self.exporting {
                ui.spinner("Exporting");
            }
        });
        if self.exporting {
            ui.progress("Export progress", None);
        }
        // Enter activates a focused link; opening the page is the application's to do.
        ui.link(Link::new("Read the documentation").on_click(Msg::Documentation));
        painted_link(ui, "Painted link", Msg::Documentation);
        if self.opened > 0 {
            ui.label(format!("Documentation opened: {}", self.opened));
        }
    }

    fn choices_and_actions(
        &self,
        ui: &mut Ui<'_, Msg>,
        bold: Style,
        muted: Color,
        wrapped: &Style,
    ) {
        let quantity = NumberOptions::default()
            .range(0.0, 20.0)
            .step(0.5)
            .suffix(" kg");
        ui.label(Label::new("02 / Choices & actions").style(bold));
        // The readout sits above the controls so it stays in view, and in the
        // accessibility tree, on a short screen: the desktop scripts read it.
        ui.label(format!(
            "State: {} / {} / {:.0} / {}",
            self.notifications, self.mode, self.volume, self.theme
        ));
        ui.label(format!("Fields: {} kg / {}", self.quantity, self.city));
        ui.row(Style::default().gap(8.0), |ui| {
            ui.checkbox("Notifications", self.notifications, Msg::Notify);
            // The same setting with a bigger box.
            ui.checkbox_with(
                Checkbox::new("Large").size(28.0),
                self.notifications,
                Msg::Notify,
            );
        });
        ui.switch("Airplane mode", self.airplane, Msg::Airplane);
        pill(ui, "Notify on mention", self.notifications, Msg::Notify);
        ui.row(Style::default().gap(8.0), |ui| {
            ui.radio("Quiet", self.mode, 0, Msg::Mode);
            ui.radio("Balanced", self.mode, 1, Msg::Mode);
        });
        // A style replaces the default 280 by 64 pixels of a slider.
        ui.slider_with(
            Slider::new("Volume").style(Style {
                width: Length::Px(220.0),
                max_width: Length::Percent(1.0),
                height: Length::Px(64.0),
                padding: 10.0,
                ..Style::button()
            }),
            self.volume,
            0.0..=100.0,
            5.0,
            Msg::Volume,
        );
        ui.progress("Volume level", Some(self.volume / 100.0));
        // Two thumbs that never cross; each is a slider of its own for the keyboard.
        ui.range_slider("Budget", self.budget.clone(), 0.0..=100.0, 5.0, Msg::Budget);
        // The application owns whether it is open; Right opens it and Left closes it.
        ui.collapsible("Advanced", self.advanced, Msg::Advanced, |ui| {
            ui.label(
                Label::new("Only declared while the section is open.").style(Style {
                    foreground: Some(muted),
                    ..wrapped.clone()
                }),
            );
        });
        ui.label("Theme");
        ui.combo_box("Theme", self.theme, &["Dark", "Light"], Msg::Theme);
        // Type, then Enter or Tab commits; arrows, PageUp/PageDown and the buttons step.
        ui.label("Quantity");
        ui.number_input("Quantity", self.quantity, quantity, Msg::Quantity);
        // The app decides what matches; `suggest` is the simple substring source.
        let matches = suggest(&self.city, &CITIES, 6);
        ui.label("City");
        ui.autocomplete("City", &self.city, &matches, Msg::City);
        ui.menu("Actions", &actions(), Msg::Action);
        ui.label(format!("Last action: {}", self.action));
    }
}

impl Controls {
    fn new() -> Self {
        Controls {
            name: String::from(FIRST_NAME),
            password: String::new(),
            notifications: false,
            airplane: false,
            advanced: false,
            budget: 20.0..=80.0,
            opened: 0,
            mode: 0,
            volume: 50.0,
            theme: 0,
            quantity: 2.5,
            city: String::new(),
            action: String::from("none"),
            submissions: 0,
            exporting: false,
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    // `--rtl` mirrors the window as a right-to-left locale would.
    let direction = if std::env::args().any(|arg| arg == "--rtl") {
        DirectionChoice::Rtl
    } else {
        DirectionChoice::Auto
    };
    run(
        AppOptions {
            title: "Glassmere / Text and controls".into(),
            size: Size::new(880.0, 960.0),
            frame_limit: smoke.then_some(3),
            direction,
            // Fixed, so the Theme box and the window agree from the start.
            theme: ThemeChoice::Fixed(Theme::dark()),
            ..AppOptions::default()
        },
        Controls::new(),
    )?;
    Ok(())
}

#[cfg(test)]
#[path = "tests/reachable/mod.rs"]
mod reachable;

#[cfg(test)]
mod tests {
    use super::*;
    use glassmere_testing::Harness;

    fn controls(width: f32, height: f32) -> Harness<Controls> {
        Harness::app(Size::new(width, height), Controls::new())
    }

    #[test]
    fn a_narrow_window_reaches_both_columns() {
        let mut harness = controls(480.0, 360.0);
        assert_eq!(
            reachable::out_of_reach(harness.context()),
            Vec::<String>::new()
        );
        reachable::scroll_to_end(&mut harness);
    }

    #[test]
    fn an_export_that_runs_cannot_be_started_again() {
        let mut harness = controls(880.0, 960.0);
        harness.send(Msg::Export);
        let button = harness.by_label("Export in the background");
        assert!(harness.context().node(button).unwrap().semantics.disabled);
    }

    #[test]
    fn resetting_the_name_brings_back_the_first_one() {
        let mut harness = controls(880.0, 960.0);
        let first = harness.state().name.clone();
        harness.send(Msg::Name("Ada".into()));
        harness.send(Msg::Action(1));
        assert_eq!(harness.state().name, first);
    }
}
