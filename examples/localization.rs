//! Localization: Fluent catalogs, plurals, a language switch at run time, and
//! the framework's own controls (the number stepper, the find bar of a code
//! editor) following along. Run it with `--features icu`
//! and numbers and dates follow the language as well. German leaves `name`
//! untranslated on purpose, to show the fallback to English.
#![expect(clippy::print_stderr, reason = "an example reports on standard error")]
use glassmere::fluent::FluentMessages;
use glassmere::{
    Align, App, AppOptions, Button, CodeEditorOptions, Date, DateStyle, Effects, FindState, Label,
    Length, Messages, NumberOptions, Size, Style, TextDocument, TextOp, TextWrap, Toast, Ui, run,
    tr,
};

const LOCALES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/locales");

/// Tall enough for the whole page, with the notes editor at `NOTES_HEIGHT`.
const SIZE: Size = Size::new(760.0, 900.0);
/// The find bar and its replace row take about 140 px of it, so that the
/// document keeps several lines.
const NOTES_HEIGHT: f32 = 260.0;

/// The languages with a catalog and a button. Any other locale starts in
/// English: the messages fall back to it, and the number and date format of
/// an unknown language is the root locale's, which matches no catalog.
const LANGUAGES: [&str; 3] = ["en", "cs-CZ", "de"];

fn supported(locale: &str) -> &str {
    let language = locale.split(['-', '_']).next().unwrap_or_default();
    if LANGUAGES
        .iter()
        .any(|known| known.split('-').next() == Some(language))
    {
        locale
    } else {
        "en"
    }
}

fn messages(locale: &str) -> Option<Box<dyn Messages>> {
    let mut messages = FluentMessages::new(locale, "en").ok()?;
    if let Err(error) = messages.load_dir(LOCALES) {
        eprintln!("catalog not loaded: {error}");
    }
    Some(Box::new(messages))
}

/// Switches the messages, and with `--features icu` the number and date format.
fn set_locale(effects: &mut Effects<'_, Msg>, locale: &str) {
    let locale = supported(locale);
    effects.set_messages(messages(locale));
    // With `--features icu`, numbers and dates follow the language too.
    #[cfg(feature = "icu")]
    effects.set_format(
        glassmere::icu::IcuFormat::new(locale)
            .ok()
            .map(|format| Box::new(format) as Box<dyn glassmere::LocaleFormat>),
    );
}

#[derive(Clone)]
enum Msg {
    Locale(String),
    Add,
    Remove,
    Weight(f64),
    Name(String),
    /// The toast text, localized when the button was declared.
    Save(String),
    Edit(TextOp),
}

struct Localization {
    start: String,
    count: i32,
    weight: f64,
    name: String,
    notes: TextDocument,
    find: FindState,
}

impl App for Localization {
    type Message = Msg;

    fn init(&mut self, effects: &mut Effects<'_, Msg>) {
        set_locale(effects, &self.start);
    }

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Locale(locale) => set_locale(effects, &locale),
            Msg::Add => self.count += 1,
            Msg::Remove => {
                if self.count > 0 {
                    self.count -= 1;
                }
            }
            Msg::Weight(weight) => self.weight = weight,
            Msg::Name(name) => self.name = name,
            Msg::Save(text) => effects.toast(Toast::success(text)),
            Msg::Edit(op) => self.find.apply(&mut self.notes, op, effects),
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let page = Style {
            padding: 28.0,
            gap: 16.0,
            width: Length::Percent(1.0),
            height: Length::Percent(1.0),
            ..Style::default()
        };
        // A scroll view, so that a window shorter than the page can reach its end.
        ui.scroll(page, |ui| {
            ui.label(
                Label::new(format!("{} · {}", ui.tr("title"), ui.locale())).style(Style {
                    font_size: Some(26.0),
                    ..Style::default()
                }),
            );
            ui.label(
                Label::new(ui.tr("intro")).style(
                    Style::default()
                        .width(Length::Percent(1.0))
                        .wrap(TextWrap::Word),
                ),
            );
            ui.row(Style::default().gap(8.0).align_items(Align::Center), |ui| {
                ui.label(ui.tr("language"));
                for (locale, label) in LANGUAGES.into_iter().zip(["English", "Čeština", "Deutsch"])
                {
                    ui.keyed(locale, |ui| {
                        ui.button(Button::new(label).on_click(Msg::Locale(locale.to_owned())))
                    });
                }
            });
            ui.row(Style::default().gap(8.0), |ui| {
                ui.button(Button::new(ui.tr("add")).on_click(Msg::Add));
                ui.button(
                    Button::new(ui.tr("remove"))
                        .enabled(self.count > 0)
                        .on_click(Msg::Remove),
                );
            });
            // `tr!` checks the key and its arguments against locales/en.ftl while compiling.
            ui.label(tr!(ui, "files", count = self.count));
            let today = Date {
                year: 2026,
                month: 9,
                day: 21,
            };
            ui.label(format!(
                "{}  ·  {}",
                ui.format_number(1_234_567.891, 2),
                ui.format_date(today, DateStyle::Long)
            ));
            // The stepper buttons' names are the framework's and follow the language.
            ui.label(ui.tr("weight"));
            ui.number_input(
                ui.tr("weight"),
                self.weight,
                NumberOptions::default()
                    .range(0.0, 100.0)
                    .step(0.5)
                    .suffix(" kg"),
                Msg::Weight,
            );
            ui.label(ui.tr("name"));
            ui.text_input(ui.tr("name"), &self.name, Msg::Name);
            // The text is localized here, where `ui` is; `update` only raises it.
            let saved = tr!(ui, "saved", name = self.name.as_str());
            ui.button(Button::new(ui.tr("save")).on_click(Msg::Save(saved)));
            // The find bar's captions are the framework's too.
            ui.code_editor(
                &self.notes,
                CodeEditorOptions {
                    label: ui.tr("notes"),
                    find: Some(&self.find),
                    style: Style::default()
                        .width(Length::Percent(1.0))
                        .height(Length::Px(NOTES_HEIGHT))
                        .padding(8.0)
                        .radius(8.0),
                    ..CodeEditorOptions::default()
                },
                Msg::Edit,
            );
        });
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    let start = std::env::args()
        .skip_while(|arg| arg != "--locale")
        .nth(1)
        .unwrap_or_else(|| "en".into());
    let notes = TextDocument::from_text("report.pdf\nreport.txt\n");
    let mut find = FindState::default();
    find.open = true;
    find.replace = true;
    find.query = "report".into();
    run(
        AppOptions {
            title: "Glassmere / Localization".into(),
            size: SIZE,
            frame_limit: smoke.then_some(4),
            ..AppOptions::default()
        },
        Localization {
            start,
            count: 2,
            weight: 12.5,
            name: String::from("report.pdf"),
            notes,
            find,
        },
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use glassmere::Role;
    use glassmere_testing::Harness;

    fn localization(size: Size) -> Harness<Localization> {
        localization_in("en", size)
    }

    fn localization_in(locale: &str, size: Size) -> Harness<Localization> {
        let mut find = FindState::default();
        find.open = true;
        find.replace = true;
        find.query = "report".into();
        Harness::app(
            size,
            Localization {
                start: locale.into(),
                count: 2,
                weight: 12.5,
                name: String::from("report.pdf"),
                notes: TextDocument::from_text("report.pdf\nreport.txt\n"),
                find,
            },
        )
    }

    /// The line with the number and the date, in the locale the example started in.
    fn numbers_line(harness: &Harness<Localization>) -> String {
        harness
            .context()
            .snapshots()
            .into_iter()
            .map(|node| node.semantics.label)
            .find(|label| label.contains("  ·  "))
            .expect("the page shows a number and a date")
    }

    fn title(harness: &Harness<Localization>) -> String {
        harness
            .context()
            .snapshots()
            .into_iter()
            .map(|node| node.semantics.label)
            .find(|label| label.contains(" · "))
            .expect("the page has a title")
    }

    #[test]
    fn a_locale_it_has_no_catalog_for_starts_in_english_in_messages_and_formats() {
        let english = localization_in("en", SIZE);
        for unknown in ["xx", "tlh-001", ""] {
            let harness = localization_in(unknown, SIZE);
            assert_eq!(numbers_line(&harness), numbers_line(&english), "{unknown}");
            assert_eq!(title(&harness), title(&english), "{unknown}");
        }
        // A language it has stays, with the region it was given.
        assert!(title(&localization_in("de-AT", SIZE)).ends_with("de-AT"));
    }

    fn page_scroll(harness: &Harness<Localization>) -> f32 {
        harness
            .context()
            .snapshots()
            .into_iter()
            .find(|node| node.semantics.role == Role::ScrollView)
            .and_then(|view| view.scroll)
            .expect("the page is a scroll view")
            .maximum
    }

    /// The height of the text under the find bar and its replace row.
    fn text_height(harness: &Harness<Localization>) -> f32 {
        harness.bounds(harness.by_label("Notes")).height
    }

    #[test]
    fn the_find_bar_leaves_the_notes_several_lines() {
        let height = text_height(&localization(SIZE));
        assert!(height >= 100.0, "the text has {height} px");
    }

    #[test]
    fn the_default_window_shows_the_whole_page() {
        assert_eq!(page_scroll(&localization(SIZE)), 0.0);
    }

    #[test]
    fn a_shorter_window_scrolls_to_the_end_of_the_page() {
        let harness = localization(Size::new(760.0, 820.0));
        assert!(page_scroll(&harness) > 0.0);
        // The editor keeps its height, whatever the window.
        assert_eq!(text_height(&harness), text_height(&localization(SIZE)));
    }

    #[test]
    fn there_is_nothing_to_remove_without_a_file() {
        let mut harness = localization(SIZE);
        harness.send(Msg::Remove);
        harness.send(Msg::Remove);
        let remove = harness.by_label("Remove a file");
        assert!(harness.context().node(remove).unwrap().semantics.disabled);
    }
}
