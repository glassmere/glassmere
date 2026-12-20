//! The fields of the library fit a popover with `PopoverOptions::default()`
//! (280 px with 12 px of padding: 256 inside), and keep the width they have
//! where there is room. A width the application gives is its own.
mod support;

use glassmere_core::{
    App, ComboBox, Effects, Length, NodeId, NumberOptions, PopoverOptions, Style, TextInput, Ui,
};
use glassmere_scene::Size;
use glassmere_testing::Harness;
use glassmere_widgets::{DatePicker, TimeInput, UiWidgets};
use support::find_keyed;

#[derive(Clone, Copy, Debug)]
enum Field {
    Text,
    Password,
    Number,
    Combo,
    Autocomplete,
    DateInput,
    DatePicker,
    Time,
    /// A field of the application's own style, wider than the panel.
    Wide,
}

/// The fields and the width each has where there is room for it.
const FIELDS: [(Field, f32); 9] = [
    (Field::Text, 280.0),
    (Field::Password, 280.0),
    (Field::Number, 160.0),
    (Field::Combo, 280.0),
    (Field::Autocomplete, 280.0),
    (Field::DateInput, 280.0),
    (Field::DatePicker, 280.0),
    (Field::Time, 160.0),
    (Field::Wide, 300.0),
];

struct Page {
    field: Field,
    popover: bool,
}

impl App for Page {
    type Message = ();

    fn update(&mut self, (): (), _: &mut Effects<'_, ()>) {}

    fn view(&self, ui: &mut Ui<'_, ()>) {
        let field = |ui: &mut Ui<'_, ()>| {
            ui.keyed("field", |ui| match self.field {
                Field::Text => {
                    ui.text_input("Name", "Ada", |_| ());
                }
                Field::Password => {
                    let input = TextInput::new("Password").password_with_reveal();
                    ui.text_input(input, "secret", |_| ());
                }
                Field::Number => {
                    ui.number_input("Count", 3.0, NumberOptions::default(), |_| ());
                }
                Field::Combo => {
                    ui.combo_box(ComboBox::new("Theme"), 0, &["Light", "Dark"], |_| ());
                }
                Field::Autocomplete => {
                    ui.autocomplete("City", "Pra", &["Prague", "Prato"], |_| ());
                }
                Field::DateInput => {
                    ui.date_input(DatePicker::new("From"), None, |_| ());
                }
                Field::DatePicker => {
                    ui.date_picker(DatePicker::new("From"), None, |_| ());
                }
                Field::Time => {
                    ui.time_input(TimeInput::new("At"), None, |_| ());
                }
                Field::Wide => {
                    let wide = Style::button()
                        .width(Length::Px(300.0))
                        .height(Length::Px(44.0));
                    ui.text_input(TextInput::new("Name").style(wide), "Ada", |_| ());
                }
            });
        };
        if self.popover {
            ui.button("Range");
            ui.popover(true, PopoverOptions::default(), |_| (), field);
        } else {
            ui.column(Style::default(), field);
        }
    }
}

fn harness(field: Field, popover: bool) -> Harness<Page> {
    Harness::app(Size::new(1000.0, 700.0), Page { field, popover })
}

/// The nodes under `id` that end past `limit`, as paths. A popup an owner
/// opens is a panel of its own and is left out.
fn past(harness: &Harness<Page>, id: NodeId, limit: f32, found: &mut Vec<String>) {
    let node = harness.context().node(id).unwrap();
    if node.is_popup {
        return;
    }
    if node.bounds.x + node.bounds.width > limit + 0.01 {
        found.push(format!(
            "{} ends at {}",
            harness.path(id),
            node.bounds.x + node.bounds.width
        ));
    }
    for child in node.children {
        past(harness, child, limit, found);
    }
}

#[test]
fn a_field_in_a_default_popover_ends_inside_the_panel() {
    let mut overflowing = Vec::new();
    for (field, _) in FIELDS
        .into_iter()
        .filter(|(field, _)| !matches!(field, Field::Wide))
    {
        let harness = harness(field, true);
        let panel = harness
            .context()
            .node(find_keyed(&harness, "field"))
            .unwrap()
            .parent
            .unwrap();
        let panel = harness.bounds(panel);
        assert_eq!(panel.width, 280.0, "{field:?}");
        let mut found = Vec::new();
        past(
            &harness,
            find_keyed(&harness, "field"),
            panel.x + panel.width - 12.0,
            &mut found,
        );
        overflowing.extend(found.into_iter().map(|path| format!("{field:?}: {path}")));
    }
    assert!(overflowing.is_empty(), "{}", overflowing.join("\n"));
}

#[test]
fn a_field_keeps_its_width_where_there_is_room() {
    for (field, width) in FIELDS {
        let harness = harness(field, false);
        let bounds = harness.bounds(find_keyed(&harness, "field"));
        assert_eq!(bounds.width, width, "{field:?}");
    }
}

#[test]
fn a_width_the_application_gives_is_kept_in_a_popover() {
    let harness = harness(Field::Wide, true);
    let bounds = harness.bounds(find_keyed(&harness, "field"));
    assert_eq!(bounds.width, 300.0);
}
