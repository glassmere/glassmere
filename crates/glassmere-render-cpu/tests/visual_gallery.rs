//! Pixel snapshots of the built-in widgets in the states people see: a
//! slider under the pointer and disabled, switches on and off, a scroll area
//! with a border scrolled part way, an open drop-down list, a tooltip and a
//! dialog, in the dark and the light theme. They catch a change to how a
//! widget looks that no assertion about the scene names.
//!
//! Text is shaped with the bundled Fira Mono, so the pixels do not depend on
//! the fonts installed. A pixel may differ by a little between machines (the
//! rasterizer's float math), so a pixel counts as different when a channel is
//! more than 24 levels off, and a snapshot matches when at most 0.2% of its
//! pixels differ. `UPDATE_SNAPSHOTS=1` writes the snapshots afresh; a
//! failed comparison writes what it drew next to the snapshot, as
//! `<name>.actual.png`, to look at.
use glassmere_core::{
    App, AppDriver, Button, Context, DialogOptions, Effects, Event, Key, Label, Length, Modifiers,
    Role, Style, Theme, Ui,
};
use glassmere_core::{
    CodeEditorOptions, ComboBox, Date, FormField, NumberOptions, RichDocument, RichEditorOptions,
    TextDocument, TextInput, Time,
};
use glassmere_render_cpu::CpuRenderer;
use glassmere_scene::{Point, Size};
use glassmere_text::TextSystem;
use glassmere_widgets::{ColorPicker, DatePicker, TimeInput, UiWidgets};
use std::path::PathBuf;
use std::time::Duration;

const SIZE: Size = Size::new(480.0, 400.0);

fn fonts() -> TextSystem {
    TextSystem::with_fonts([include_bytes!("../fonts/FiraMono-Regular.ttf").to_vec()])
}

/// Nothing the gallery is sent changes it: each picture is one state.
#[derive(Clone)]
enum Msg {
    Ignored,
}

struct Gallery {
    page: &'static str,
    dialog: bool,
}

fn row() -> Style {
    Style::default().gap(8.0)
}

impl App for Gallery {
    type Message = Msg;

    fn update(&mut self, _: Msg, _: &mut Effects<'_, Msg>) {}

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let page = Style::default()
            .width(Length::Percent(1.0))
            .height(Length::Percent(1.0))
            .padding(16.0)
            .gap(8.0);
        match self.page {
            "controls" => ui.column(page, |ui| {
                ui.slider("Volume", 30.0, 0.0..=100.0, 1.0, |_| Msg::Ignored);
                ui.enabled(false, |ui| {
                    ui.slider("Muted", 60.0, 0.0..=100.0, 1.0, |_| Msg::Ignored);
                });
                ui.row(row(), |ui| {
                    ui.switch("Off", false, |_| Msg::Ignored);
                    ui.switch("On", true, |_| Msg::Ignored);
                    ui.checkbox("Box", true, |_| Msg::Ignored);
                });
                ui.row(row(), |ui| {
                    ui.combo_box("Theme", 0, &["Dark", "Light", "System"], |_| Msg::Ignored);
                    ui.button(Button::new("Tip"));
                    ui.tooltip("A tooltip");
                });
            }),
            "fields" | "fields-disabled" => ui.column(page, |ui| {
                ui.enabled(self.page == "fields", fields);
            }),
            "colour" => ui.column(page, |ui| {
                let blue = glassmere_scene::Color::rgb(37, 99, 235);
                ui.color_picker(ColorPicker::new("Accent"), blue, |_| Msg::Ignored);
            }),
            _ => ui.column(page, |ui| {
                ui.scroll(
                    Style::default()
                        .width(Length::Px(200.0))
                        .height(Length::Px(140.0))
                        .border(2.0)
                        .radius(6.0),
                    |ui| {
                        for row in 0..20 {
                            ui.label(Label::new(format!("Row {row}")));
                        }
                    },
                );
                ui.dialog(
                    "ask",
                    self.dialog,
                    DialogOptions::new("Delete?"),
                    |_| Msg::Ignored,
                    |ui| ui.label("It cannot be undone."),
                );
            }),
        }
    }
}

struct Rig {
    app: Gallery,
    driver: AppDriver<Msg>,
    context: Context,
    text: TextSystem,
    now: Duration,
}

impl Rig {
    fn new(page: &'static str, theme: Theme) -> Self {
        let mut rig = Self {
            app: Gallery {
                page,
                dialog: false,
            },
            driver: AppDriver::new(|| true),
            context: Context::new(),
            text: fonts(),
            now: Duration::ZERO,
        };
        rig.context.set_theme(theme);
        rig.frame();
        rig
    }

    fn frame(&mut self) {
        self.context.set_now(self.now);
        self.driver
            .frame(&mut self.app, &mut self.context, SIZE, &mut self.text);
    }

    /// Frames until every transition and the tooltip delay are over.
    fn settle(&mut self) {
        for _ in 0..10 {
            self.now += Duration::from_millis(200);
            self.frame();
        }
    }

    fn event(&mut self, event: Event) {
        self.context.event(event);
        self.frame();
    }

    fn at(&self, role: Role, label: &str, fx: f32) -> Point {
        let node = self
            .context
            .snapshots()
            .into_iter()
            .find(|node| node.semantics.role == role && node.semantics.label == label)
            .unwrap_or_else(|| panic!("no {role:?} {label}"));
        let b = node.bounds;
        Point {
            x: b.x + b.width * fx,
            y: b.y + b.height - 15.0,
        }
    }

    fn pixels(&mut self) -> Vec<u8> {
        self.settle();
        CpuRenderer::with_text_system(fonts())
            .render(
                [SIZE.width as u32, SIZE.height as u32],
                1.0,
                self.context.scene(),
                self.context.theme().window,
            )
            .to_vec()
    }
}

fn snapshot(name: &str, pixels: &[u8]) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots");
    let path = dir.join(format!("{name}.png"));
    let (width, height) = (SIZE.width as u32, SIZE.height as u32);
    let write = |path: &PathBuf| {
        let file = std::fs::File::create(path).unwrap();
        let mut encoder = png::Encoder::new(file, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(pixels)
            .unwrap();
    };
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() || !path.exists() {
        let missing = !path.exists();
        std::fs::create_dir_all(&dir).unwrap();
        write(&path);
        assert!(
            !missing,
            "{name}: wrote a new snapshot, review it and run again"
        );
        return;
    }
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut expected = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut expected).unwrap();
    expected.truncate(info.buffer_size());
    assert_eq!((info.width, info.height), (width, height), "{name}: size");
    let off = expected
        .as_chunks::<4>()
        .0
        .iter()
        .zip(pixels.as_chunks::<4>().0)
        .filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 24))
        .count();
    // Up to 0.2% of the pixels, a few edges' worth.
    let allowed = (width * height) as usize / 500;
    if off > allowed {
        write(&dir.join(format!("{name}.actual.png")));
        panic!("{name}: {off} pixels differ (at most {allowed}); see {name}.actual.png");
    }
}

#[test]
fn controls_look_as_they_did() {
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let mut rig = Rig::new("controls", theme);
        // The pointer on the first slider's thumb, then the tooltip shown.
        let thumb = rig.at(Role::Slider, "Volume", 0.31);
        rig.event(Event::pointer_moved(thumb));
        snapshot(&format!("gallery-controls-{name}"), &rig.pixels());
        let tip = rig.at(Role::Button, "Tip", 0.5);
        rig.event(Event::pointer_moved(tip));
        snapshot(&format!("gallery-tooltip-{name}"), &rig.pixels());
        // The drop-down list open.
        rig.event(Event::pointer_moved(rig.at(Role::ComboBox, "Theme", 0.5)));
        rig.event(Event::pointer_down());
        rig.event(Event::pointer_up());
        snapshot(&format!("gallery-list-{name}"), &rig.pixels());
        rig.event(Event::KeyDown {
            key: Key::Escape,
            modifiers: Modifiers::default(),
            repeat: false,
        });
    }
}

#[test]
fn scroll_areas_and_dialogs_look_as_they_did() {
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let mut rig = Rig::new("surfaces", theme);
        rig.event(Event::pointer_moved(Point { x: 60.0, y: 60.0 }));
        for _ in 0..3 {
            rig.event(Event::scroll(0.0, 37.0));
        }
        snapshot(&format!("gallery-scroll-{name}"), &rig.pixels());
        rig.app.dialog = true;
        rig.driver.invalidate();
        rig.frame();
        snapshot(&format!("gallery-dialog-{name}"), &rig.pixels());
    }
}

/// A field as wide as a column of the fields page.
fn field() -> Style {
    Style {
        padding: 10.0,
        ..Style::button()
    }
    .width(Length::Px(216.0))
    .height(Length::Px(44.0))
}

/// An editor 60 tall, as wide as a column.
fn editor() -> Style {
    Style::default()
        .width(Length::Px(216.0))
        .height(Length::Px(60.0))
        .padding(8.0)
        .radius(8.0)
}

/// Every kind of field, in two columns: a text field with a value, one
/// empty with its placeholder, one with an error, a combo box and a number
/// field on the left; the date picker, the typed date and time fields, a
/// text area, a rich editor and a code editor on the right.
fn fields(ui: &mut Ui<'_, Msg>) {
    let column = Style::default().width(Length::Px(216.0)).gap(8.0);
    ui.row(Style::default().gap(16.0), |ui| {
        ui.column(column.clone(), |ui| {
            ui.text_input(
                TextInput::<Msg>::new("Name").style(field()),
                "Ada Lovelace",
                |_| Msg::Ignored,
            );
            ui.text_input(
                TextInput::<Msg>::new("Search")
                    .placeholder("Type to filter")
                    .style(field()),
                "",
                |_| Msg::Ignored,
            );
            ui.form_field(
                FormField::new("Email").error("Not an address".to_owned()),
                |ui| {
                    ui.text_input(
                        TextInput::<Msg>::new("Email").style(field()),
                        "ada@",
                        |_| Msg::Ignored,
                    );
                },
            );
            ui.combo_box(
                ComboBox::new("Theme").style(field()),
                1,
                &["Dark", "Light", "System"],
                |_| Msg::Ignored,
            );
            ui.number_input(
                "Count",
                12.0,
                NumberOptions::default()
                    .style(Style::default().width(Length::Px(216.0)))
                    .field_style(field()),
                |_| Msg::Ignored,
            );
        });
        ui.column(column, |ui| {
            ui.date_picker(
                DatePicker::new("Date").style(field()),
                Date::new(2026, 9, 21),
                |_| Msg::Ignored,
            );
            ui.date_input(
                DatePicker::new("Typed date").style(field()),
                Date::new(2026, 9, 21),
                |_| Msg::Ignored,
            );
            ui.time_input(
                TimeInput::new("Time").style(field()),
                Time::new(7, 30, 0),
                |_| Msg::Ignored,
            );
            let area = TextDocument::from_text("A text area\nof two lines");
            ui.text_area(
                &area,
                CodeEditorOptions {
                    style: editor(),
                    line_numbers: false,
                    ..CodeEditorOptions::default()
                },
                |_| Msg::Ignored,
            );
            ui.rich_editor(
                &RichDocument::from_markdown("- A **rich** `bullet`\n\n```\nlet code = 1;\n```"),
                RichEditorOptions {
                    style: editor().height(Length::Px(76.0)),
                    toolbar: false,
                    ..RichEditorOptions::default()
                },
                |_| Msg::Ignored,
            );
            let code = TextDocument::from_text("fn main() {}");
            ui.code_editor(
                &code,
                CodeEditorOptions {
                    style: editor(),
                    line_numbers: false,
                    ..CodeEditorOptions::default()
                },
                |_| Msg::Ignored,
            );
        });
    });
}

/// The edge a field has at rest, the focus ring over it, the error outline
/// and the greyed-out look of a disabled field, in all four themes. A
/// high-contrast theme is shown with the host's border on, as the system's
/// contrast theme is.
#[test]
fn fields_look_as_they_did() {
    for (name, theme, high_contrast) in [
        ("dark", Theme::dark(), false),
        ("light", Theme::light(), false),
        ("high-contrast", Theme::high_contrast(), true),
        ("high-contrast-light", Theme::high_contrast_light(), true),
    ] {
        for page in ["fields", "fields-disabled"] {
            let mut rig = Rig::new(page, theme.clone());
            rig.context.set_high_contrast(high_contrast);
            snapshot(&format!("gallery-{page}-{name}"), &rig.pixels());
        }
        // Focus on the first field: the ring takes the edge's place.
        let mut rig = Rig::new("fields", theme);
        rig.context.set_high_contrast(high_contrast);
        rig.frame();
        let name_field = rig.at(Role::TextInput, "Name", 0.5);
        rig.event(Event::pointer_moved(name_field));
        rig.event(Event::pointer_down());
        rig.event(Event::pointer_up());
        snapshot(&format!("gallery-fields-focus-{name}"), &rig.pixels());
    }
}

/// The hex field of the colour picker is a text field like the others.
#[test]
fn the_colour_picker_hex_field_has_the_edge() {
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        snapshot(
            &format!("gallery-colour-{name}"),
            &Rig::new("colour", theme).pixels(),
        );
    }
}
