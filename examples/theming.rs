//! Theming: a stylesheet with classes and inheritance, the dark, light and
//! high-contrast themes, a font the application ships and window zoom.
//! Run it with `cargo run -p glassmere-examples --example theming`.
use glassmere::UiWidgets;
use glassmere::{
    Align, App, AppOptions, Button, Checkbox, Color, ColorPicker, Effects, FocusRing, Font,
    FontFamily, Gradient, KeyCap, Label, Length, Paint, Shadow, Size, Style, Switch, TextInput,
    TextWrap, Theme, Transition, Ui, run, zoom_step,
};
use std::path::PathBuf;

#[derive(Clone)]
enum Msg {
    Dark,
    Light,
    HighContrast,
    HighContrastLight,
    Save,
    Delete,
    Name(String),
    Notify(bool),
    Volume(f64),
    Zoom(f32),
    Ink(Color),
    PickInk(bool),
}

struct Theming {
    stylesheet: PathBuf,
    name: String,
    volume: f64,
    notify: bool,
    saves: u32,
    deleted: u32,
    /// The colour of the inherited text, until one is picked the accent.
    ink: Option<Color>,
    picking: bool,
}

impl App for Theming {
    type Message = Msg;

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Dark => effects.set_theme(Theme::dark()),
            Msg::Light => effects.set_theme(Theme::light()),
            Msg::HighContrast => effects.set_theme(Theme::high_contrast()),
            Msg::HighContrastLight => effects.set_theme(Theme::high_contrast_light()),
            Msg::Save => self.saves += 1,
            Msg::Delete => self.deleted += 1,
            Msg::Name(name) => self.name = name,
            Msg::Notify(notify) => self.notify = notify,
            Msg::Volume(volume) => self.volume = volume,
            Msg::Zoom(zoom) => effects.set_zoom(zoom),
            Msg::Ink(ink) => self.ink = Some(ink),
            Msg::PickInk(open) => self.picking = open,
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        // Read tokens before borrowing `ui` mutably for declarations.
        let theme = ui.theme().clone();
        let title = ui.class("title");
        // A sheet's variables hold one colour; no one grey reads on both themes.
        let muted = ui.class("muted").foreground(theme.text_muted);
        let code = ui.class("code");
        let primary = ui.class("primary");
        let danger = ui.class("danger");
        let large = ui.class("primary.large");
        let bold = Style {
            font_weight: Some(700),
            ..Style::default()
        };
        let page = Style {
            width: Length::Percent(1.0),
            height: Length::Percent(1.0),
            padding: 28.0,
            gap: 16.0,
            ..Style::default()
        };
        let panel = Style {
            padding: 20.0,
            gap: 12.0,
            radius: 12.0,
            width: Length::Percent(1.0),
            background: Some(theme.surface),
            ..Style::default()
        };
        ui.scroll(page, |ui| {
            self.header(ui, title, &muted, &theme);
            ui.container(panel.clone(), |ui| {
                ui.label(Label::new("Stylesheet classes").style(bold.clone()));
                ui.row(Style::default().gap(8.0).wrap_items(true), |ui| {
                    ui.button(
                        Button::new("Save (primary)")
                            .style(primary.clone())
                            .on_click(Msg::Save),
                    );
                    ui.button(
                        Button::new("Delete (danger)")
                            .style(danger)
                            .on_click(Msg::Delete),
                    );
                    ui.button(
                        Button::new("Disabled primary")
                            .enabled(false)
                            .style(primary),
                    );
                    ui.button(
                        Button::new("Large (primary.large)")
                            .style(large)
                            .on_click(Msg::Save),
                    );
                });
                ui.label(
                    Label::new(format!("Saved {} · deleted {}", self.saves, self.deleted))
                        .style(muted.clone()),
                );
                ui.label(
                    Label::new("class danger extends primary { background: #dc2626 }")
                        .style(code.width(Length::Percent(1.0)).wrap(TextWrap::Word)),
                );
            });
            self.inherited(ui, &theme, &panel, &bold);
            shipped_font(ui, &panel);
            swatches(ui, &theme, &panel);
            contrast(ui, &theme, &panel, &bold, &muted);
            self.typed_overrides(ui, &theme, panel, bold, muted);
        });
    }
}

impl Theming {
    fn header(&self, ui: &mut Ui<'_, Msg>, title: Style, muted: &Style, theme: &Theme) {
        ui.label(Label::new(format!("Theming · {} theme", theme.name)).style(title));
        ui.label(
            Label::new(format!(
                "Edit {} while this window is open: classes and tokens reload within about a \
                     tenth of a second. The theme follows the OS preference until a button \
                     below overrides it.",
                self.stylesheet.display()
            ))
            .style(muted.clone()),
        );
        let plain = edged(theme, Style::button());
        ui.row(Style::default().gap(8.0).wrap_items(true), |ui| {
            ui.button(
                Button::new("Dark theme")
                    .style(plain.clone())
                    .on_click(Msg::Dark),
            );
            ui.button(
                Button::new("Light theme")
                    .style(plain.clone())
                    .on_click(Msg::Light),
            );
            // What the system's contrast setting switches to, previewed.
            ui.button(
                Button::new("High contrast")
                    .style(plain.clone())
                    .on_click(Msg::HighContrast),
            );
            ui.button(
                Button::new("High contrast light")
                    .style(plain.clone())
                    .on_click(Msg::HighContrastLight),
            );
        });
        // Ctrl (Command on macOS) with + and - zooms too: `zoom_keys`.
        let zoom = ui.zoom();
        let zoom_row = Style::default()
            .gap(8.0)
            .align_items(Align::Center)
            .wrap_items(true);
        let (smaller, larger) = (zoom_step(zoom, false), zoom_step(zoom, true));
        ui.row(zoom_row, |ui| {
            ui.button(
                Button::new("Zoom out")
                    .style(plain.clone())
                    .enabled(smaller < zoom)
                    .on_click(Msg::Zoom(smaller)),
            );
            ui.button(
                Button::new("100%")
                    .style(plain.clone())
                    .on_click(Msg::Zoom(1.0)),
            );
            ui.button(
                Button::new("Zoom in")
                    .style(plain)
                    .enabled(larger > zoom)
                    .on_click(Msg::Zoom(larger)),
            );
            ui.label(Label::new(format!("{:.0}%", zoom * 100.0)).style(muted.clone()));
        });
    }

    fn inherited(&self, ui: &mut Ui<'_, Msg>, theme: &Theme, panel: &Style, bold: &Style) {
        let inherited = Style {
            gap: 8.0,
            font_family: Some(FontFamily::Serif),
            foreground: Some(self.ink.unwrap_or(theme.accent)),
            ..panel.clone()
        };
        let ink = self.ink.unwrap_or(theme.accent);
        let wrapped = wrapped_text();
        ui.container(inherited, |ui| {
            ui.row(Style::default().gap(12.0).wrap_items(true), |ui| {
                ui.label(Label::new("Inherited text properties").style(bold.clone()));
                // A swatch that opens a colour picker below it, narrower than the default.
                let picker = ColorPicker::new("Text colour").style(Style {
                    width: Length::Px(240.0),
                    gap: 6.0,
                    ..Style::default()
                });
                ui.color_button(picker, ink, self.picking, Msg::PickInk, Msg::Ink);
            });
            ui.label(
                Label::new(format!(
                    "This label sets nothing: serif and {} come from the container.",
                    inherited_ink(self.ink)
                ))
                .style(wrapped.clone()),
            );
            ui.label(
                Label::new("This one overrides the size only.").style(Style {
                    font_size: Some(22.0),
                    ..wrapped
                }),
            );
            ui.row(Style::default(), |ui| {
                ui.label("Nested rows inherit too.");
            });
        });
    }

    fn typed_overrides(
        &self,
        ui: &mut Ui<'_, Msg>,
        theme: &Theme,
        panel: Style,
        bold: Style,
        muted: Style,
    ) {
        let outlined = Style::button()
            .background(Color::TRANSPARENT)
            .foreground(theme.accent)
            .on_hover(Paint::background(theme.control_hover))
            .on_pressed(Paint {
                background: Some(theme.accent),
                foreground: Some(theme.window),
                ..Paint::default()
            })
            .on_focused(Paint {
                radius: Some(2.0),
                ..Paint::default()
            })
            // Tab to this button: the ring is its own, in the accent colour.
            .focus_ring(FocusRing::new(3.0).color(theme.accent).inset(1.0));
        let field = edged(
            theme,
            Style {
                width: Length::Px(280.0),
                height: Length::Px(44.0),
                padding: 10.0,
                ..Style::button()
            },
        );
        ui.container(panel, |ui| {
            ui.label(Label::new("Typed classes and state overrides in Rust").style(bold));
            ui.row(Style::default().gap(12.0).wrap_items(true), |ui| {
                ui.button(Button::new("Outlined action").style(outlined));
                // A disabled button keeps its own background, faded.
                ui.button(
                    Button::new("Disabled accent")
                        .enabled(false)
                        .style(Style::button().background(theme.accent)),
                );
                // A key cap with a border and a background of its own.
                ui.key_cap(KeyCap::new("F2").style(Style {
                    border: 2.0,
                    border_color: Some(theme.accent),
                    background: Some(theme.control),
                    padding: 6.0,
                    radius: 6.0,
                    ..Style::default()
                }));
                ui.text_input(TextInput::new("Name").style(field), &self.name, Msg::Name);
            });
            ui.checkbox("Notifications", self.notify, Msg::Notify);
            ui.slider("Volume", self.volume, 0.0..=100.0, 5.0, Msg::Volume);
            // `accent_color` replaces the theme's accent for one widget, as CSS's
            // `accent-color` does. A builder's `style` replaces the widget's own,
            // so these start from the toggle's, and the tick and the knob are
            // drawn in whichever colour shows on the amber.
            let amber = Style::toggle().accent_color(Color::rgb(245, 158, 11));
            ui.row(Style::default().gap(12.0).wrap_items(true), |ui| {
                ui.checkbox_with(
                    Checkbox::new("Amber check box").style(amber.clone()),
                    self.notify,
                    Msg::Notify,
                );
                ui.switch(
                    Switch::new("Amber switch").style(amber.transition(Transition::new(120))),
                    self.notify,
                    Msg::Notify,
                );
            });
            ui.label(
                Label::new(
                    "Built-in controls paint from theme tokens: control, hover, pressed, focus, \
                         accent, track and selection; `accent_color` sets the accent of one widget.",
                )
                .style(Style {
                    wrap: TextWrap::Word,
                    width: Length::Percent(1.0),
                    ..muted
                }),
            );
        });
    }
}

/// Text that wraps at the width of the panel it is in, rather than running
/// out of it in a narrow window.
fn wrapped_text() -> Style {
    Style::default()
        .width(Length::Percent(1.0))
        .wrap(TextWrap::Word)
}

/// Where the inherited text colour comes from, for the label that says so.
fn inherited_ink(ink: Option<Color>) -> &'static str {
    if ink.is_some() {
        "the colour picked above"
    } else {
        "the accent colour"
    }
}

/// The system's high-contrast setting gives every control an edge; a preview of
/// the theme has no such setting, so this example's buttons and field take one
/// of their own.
fn edged(theme: &Theme, style: Style) -> Style {
    if theme.name.starts_with("high-contrast") {
        style.border(2.0).border_color(theme.track)
    } else {
        style
    }
}

fn shipped_font(ui: &mut Ui<'_, Msg>, panel: &Style) {
    // A font that is not installed: `main` ships it in
    // `AppOptions::fonts`, and a style names it like any other.
    ui.container(
        Style {
            font_family: Some(FontFamily::Named("Fira Mono".into())),
            ..panel.clone()
        },
        |ui| {
            // The file has one weight, regular, so a bold label here
            // would be drawn from another family.
            ui.label(Label::new("A font the application ships").style(Style {
                font_size: Some(18.0),
                ..wrapped_text()
            }));
            ui.label(
                Label::new(
                    "Fira Mono, from AppOptions::fonts, whatever this system has installed.",
                )
                .style(wrapped_text()),
            );
        },
    );
}

fn swatches(ui: &mut Ui<'_, Msg>, theme: &Theme, panel: &Style) {
    // A margin keeps the swatches apart without a gap in the row, and the
    // border takes room inside the box, so the label starts inside it.
    let swatch = Style {
        padding: 16.0,
        radius: 12.0,
        ..Style::default()
    }
    .margin(4.0)
    .border(2.0)
    .border_color(theme.accent);
    // A panel around them, as ancestors clip: its padding is the room
    // the shadow falls into.
    let swatches = Style {
        gap: 16.0,
        ..panel.clone()
    };
    ui.row(swatches.wrap_items(true), |ui| {
        // A ramp and a shadow, from the typed API.
        let lifted = Style {
            width: Length::Px(220.0),
            height: Length::Px(90.0),
            ..swatch.clone()
        }
        .gradient(Gradient::linear(
            (0.0, 0.0),
            (1.0, 1.0),
            theme.accent,
            theme.control,
        ))
        .shadow(Shadow::lift(Color(0, 0, 0, 150), 10.0, 6.0));
        ui.container(lifted, |ui| {
            ui.label(Label::new("Gradient and shadow").style(Style {
                font_weight: Some(700),
                foreground: Some(theme.text),
                ..Style::default()
            }));
        });
        let disc = Style {
            radius: 45.0,
            width: Length::Px(90.0),
            height: Length::Px(90.0),
            ..swatch.clone()
        }
        .gradient(Gradient::radial(theme.accent, Color(0, 0, 0, 0)));
        ui.container(disc, |_| {});
        let inset = Style {
            width: Length::Px(180.0),
            height: Length::Px(90.0),
            background: Some(theme.window),
            ..swatch
        }
        .shadow(Shadow::new(Color(0, 0, 0, 170), 8.0).inset());
        ui.container(inset, |ui| {
            ui.label(Label::new("Inset").style(Style {
                foreground: Some(theme.text_muted),
                ..Style::default()
            }));
        });
    });
}

fn contrast(ui: &mut Ui<'_, Msg>, theme: &Theme, panel: &Style, bold: &Style, muted: &Style) {
    // What the tokens look like to someone who has to read them:
    // `Theme::contrast_issues` checks the pairs the controls draw one
    // on the other. Set `token text-muted #3a4250` in the stylesheet
    // and watch it show up here.
    ui.container(panel.clone(), |ui| {
        ui.label(Label::new("Contrast").style(bold.clone()));
        let issues = theme.contrast_issues();
        if issues.is_empty() {
            ui.label(
                Label::new("Every token pair the controls use meets WCAG AA.").style(muted.clone()),
            );
        }
        for issue in issues {
            ui.label(
                Label::new(format!(
                    "{} on {}: {}:1, needs {:.1}:1",
                    issue.foreground,
                    issue.background,
                    ratio_text(issue.ratio),
                    issue.minimum
                ))
                .style(wrapped_text()),
            );
        }
    });
}

/// A ratio to two decimals, rounded down: a pair that fails by a hair
/// must not read as equal to the minimum it misses.
fn ratio_text(ratio: f32) -> String {
    format!("{:.2}", (f64::from(ratio) * 100.0).floor() / 100.0)
}

/// Joined, not spelt with a `/`: on Windows a `concat!` path shows both separators.
fn stylesheet_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("theming.style")
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    let stylesheet = stylesheet_path();
    run(
        AppOptions {
            title: "Glassmere / Theming".into(),
            size: Size::new(860.0, 720.0),
            frame_limit: smoke.then_some(3),
            stylesheet: Some(stylesheet.clone()),
            fonts: vec![Font::from_static(include_bytes!(
                "../crates/glassmere-render-wgpu/fonts/FiraMono-Regular.ttf"
            ))],
            zoom_keys: true,
            ..AppOptions::default()
        },
        Theming {
            stylesheet,
            name: String::from("Ada"),
            volume: 40.0,
            notify: true,
            saves: 0,
            deleted: 0,
            ink: None,
            picking: false,
        },
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use glassmere::Role;
    use glassmere_testing::Harness;

    fn theming_app() -> Theming {
        Theming {
            stylesheet: stylesheet_path(),
            name: String::from("Ada"),
            volume: 40.0,
            notify: true,
            saves: 0,
            deleted: 0,
            ink: None,
            picking: false,
        }
    }

    fn theming() -> Harness<Theming> {
        Harness::app(Size::new(860.0, 720.0), theming_app())
    }

    /// The text of the node labelled `label`, with the colour it is drawn in.
    fn ink_of(harness: &Harness<Theming>, label: &str) -> String {
        let scene = harness.snapshot_scene();
        let line = scene
            .lines()
            .find(|line| line.contains(&format!("{label:?}")))
            .unwrap_or_else(|| panic!("no text {label}"));
        line.rsplit(' ').next().unwrap().to_owned()
    }

    #[test]
    fn a_picked_colour_reaches_every_label_in_the_container_and_the_label_that_says_so() {
        let mut harness = theming();
        let before =
            "This label sets nothing: serif and the accent colour come from the container.";
        let accent = harness.context().theme().accent.hex();
        for label in [
            before,
            "This one overrides the size only.",
            "Nested rows inherit too.",
        ] {
            assert_eq!(ink_of(&harness, label), accent, "{label}");
        }
        let swatch = harness.by_label("Text colour #67e8ce");
        harness.click(swatch);
        let blue = harness.by_label("#2563eb");
        harness.click(blue);
        let after =
            "This label sets nothing: serif and the colour picked above come from the container.";
        for label in [
            after,
            "This one overrides the size only.",
            "Nested rows inherit too.",
        ] {
            assert_eq!(ink_of(&harness, label), "#2563eb", "{label}");
        }
        assert!(harness.query_label(before).is_none());
    }

    #[test]
    fn the_amber_toggles_are_filled_in_amber_and_their_marks_show_on_it() {
        use glassmere::Primitive;
        let amber = Color::rgb(245, 158, 11);
        for (button, theme) in [
            ("Dark theme", Theme::dark()),
            ("Light theme", Theme::light()),
        ] {
            let mut harness = theming();
            let button = harness.by_label(button);
            harness.click(button);
            assert_eq!(harness.context().theme().name, theme.name);
            // They are far down the page.
            let toggle = harness.by_label("Amber check box");
            harness.focus(toggle);
            // The box of the check box and the track of the switch.
            let scene = harness.context().scene();
            let fills = scene
                .primitives
                .iter()
                .filter(|primitive| matches!(primitive, Primitive::Quad { color, .. } if *color == amber))
                .count();
            assert_eq!(fills, 2, "{}", theme.name);
            // On it, the window's colour or the text's, whichever is seen.
            let mark = if theme.window.contrast_ratio(amber) >= 3.0 {
                theme.window
            } else {
                theme.text
            };
            assert!(mark.contrast_ratio(amber) >= 3.0, "{}", theme.name);
            assert!(
                scene.primitives.iter().any(|primitive| matches!(
                    primitive,
                    Primitive::Path { stroke: Some(stroke), .. } if stroke.color == mark
                )),
                "{}",
                theme.name
            );
        }
    }

    #[test]
    fn nothing_in_the_page_reaches_past_the_edge_of_a_narrow_window() {
        let narrow = Size::new(360.0, 720.0);
        let harness = Harness::app(
            narrow,
            Theming {
                stylesheet: stylesheet_path(),
                name: String::from("Ada"),
                volume: 40.0,
                notify: true,
                saves: 0,
                deleted: 0,
                ink: None,
                picking: false,
            },
        );
        // Inside the page's padding, and the panel's on top of it for the text
        // in one. The labels of the stylesheet's `muted` class wrap by the
        // class, and the harness loads no stylesheet, so they are not asked.
        let (page, panel) = (narrow.width - 28.0, narrow.width - 28.0 - 20.0);
        let text = [
            "This label sets nothing",
            "A font the application",
            "Fira Mono, from",
            "class danger extends",
        ];
        let mut found = 0;
        for node in harness.context().snapshots() {
            let right = node.bounds.x + node.bounds.width;
            let (role, label) = (node.semantics.role, &node.semantics.label);
            let limit = match role {
                Role::Button | Role::TextInput => page,
                Role::Label if text.iter().any(|start| label.starts_with(start)) => {
                    found += 1;
                    panel
                }
                _ => continue,
            };
            assert!(
                right <= limit + 0.5,
                "{role:?} {label:?} ends at {right}, past {limit}"
            );
        }
        assert_eq!(found, text.len(), "every text above is on the page");
    }

    #[test]
    fn the_muted_text_of_the_stylesheet_is_readable_in_both_themes() {
        use glassmere::{AppDriver, Context, MonospaceMeasurer, Primitive, StyleSheet};
        let sheet = StyleSheet::parse(include_str!("theming.style")).unwrap();
        for theme in [Theme::dark(), Theme::light()] {
            let mut context = Context::new();
            context.set_theme(theme.clone());
            context.set_stylesheet(sheet.clone());
            let mut driver = AppDriver::<Msg>::new(|| true);
            let size = Size::new(860.0, 720.0);
            let mut app = theming_app();
            driver.frame(&mut app, &mut context, size, &mut MonospaceMeasurer);
            let color = context
                .scene()
                .primitives
                .iter()
                .find_map(|primitive| match primitive {
                    Primitive::Text { text, color, .. }
                    | Primitive::StyledText { text, color, .. }
                        if text.starts_with("Edit ") =>
                    {
                        Some(*color)
                    }
                    _ => None,
                })
                .expect("the hint is painted");
            let ratio = color.contrast_ratio(theme.window);
            assert!(ratio >= 4.5, "{}: {color:?} is {ratio:.2} : 1", theme.name);
        }
    }

    #[test]
    fn the_danger_button_is_readable_in_every_state() {
        let sheet = glassmere::StyleSheet::parse(include_str!("theming.style")).unwrap();
        let danger = sheet.class("danger").unwrap();
        let states = danger.states.as_deref().unwrap();
        let ink = danger.foreground.unwrap();
        for background in [
            danger.background,
            states.hover.background,
            states.pressed.background,
        ] {
            let ratio = ink.contrast_ratio(background.unwrap());
            assert!(ratio >= 4.5, "{background:?} is {ratio:.2} : 1");
        }
    }

    #[test]
    fn zoom_buttons_stop_at_the_ends_of_the_range() {
        let mut harness = theming();
        let disabled = |harness: &Harness<Theming>, label: &str| {
            let node = harness.context().node(harness.by_label(label)).unwrap();
            node.semantics.disabled
        };
        for (label, other) in [("Zoom in", "Zoom out"), ("Zoom out", "Zoom in")] {
            for _ in 0..30 {
                if !disabled(&harness, label) {
                    let button = harness.by_label(label);
                    harness.click(button);
                }
            }
            assert!(disabled(&harness, label), "{label} at its end");
            assert!(!disabled(&harness, other), "{other}");
        }
    }

    #[test]
    fn a_failing_ratio_never_reads_as_the_minimum() {
        assert_eq!(ratio_text(2.996), "2.99");
        assert_eq!(ratio_text(4.4999), "4.49");
        assert_eq!(ratio_text(3.0), "3.00");
    }

    #[test]
    fn the_stylesheet_path_has_one_kind_of_separator() {
        let path = stylesheet_path().display().to_string();
        assert!(
            !(path.contains('/') && path.contains('\\')),
            "{path} mixes separators"
        );
    }

    #[test]
    fn the_zoom_buttons_step_as_the_zoom_keys_do() {
        let mut harness = theming();
        let mut zoom = 1.0;
        for _ in 0..4 {
            let button = harness.by_label("Zoom in");
            harness.click(button);
            zoom = zoom_step(zoom, true);
            assert_eq!(harness.context().zoom(), zoom);
        }
        for _ in 0..4 {
            let button = harness.by_label("Zoom out");
            harness.click(button);
            zoom = zoom_step(zoom, false);
            assert_eq!(harness.context().zoom(), zoom);
        }
    }

    #[test]
    fn the_zoom_label_is_centred_on_the_buttons() {
        let mut harness = theming();
        let button = harness.by_label("Zoom in");
        harness.click(button);
        let label = harness.by_label("110%");
        let (button, label) = (
            harness.center(harness.by_label("Zoom in")),
            harness.center(label),
        );
        assert!(
            (button.y - label.y).abs() < 0.5,
            "the buttons are centred on {} and the label on {}",
            button.y,
            label.y
        );
    }
}
