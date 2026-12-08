//! A control declared inside `Ui::map` sends its message as the outer view's
//! `f(message)`, whichever kind of handler it keeps: a field with its submit,
//! a number field and its stepper, an autocomplete, a combo box, a custom widget
//! that hears events or clicks, and the buttons and edits of a rich editor.
use glassmere_core::{
    App, Autocomplete, Block, BlockKind, CustomWidget, Effects, EventArea, Key, NumberOptions,
    RichDocument, RichEditorOptions, RichOp, Role, Semantics, Style, TextInput, Ui, UiEvent,
    WidgetBuilder,
};
use glassmere_scene::Size;
use glassmere_testing::Harness;

mod support;
use support::find_keyed;

const SUGGESTIONS: [&str; 2] = ["apple", "banana"];
const THEMES: [&str; 2] = ["Light", "Dark"];

#[derive(Clone, Debug)]
enum Inner {
    Name(String),
    Submitted,
    Width(f64),
    Query(String),
    Picked(usize),
    Searched,
    Choice(usize),
    Event(UiEvent),
    Clicked,
    Rich(RichOp),
}

#[derive(Clone, Debug)]
struct Outer(Inner);

struct Mapped {
    rich: RichDocument,
    clicks: bool,
    log: Vec<Inner>,
}

impl App for Mapped {
    type Message = Outer;

    fn update(&mut self, Outer(message): Outer, _: &mut Effects<'_, Outer>) {
        if let Inner::Rich(op) = &message {
            self.rich.apply(op.clone());
        }
        self.log.push(message);
    }

    fn view(&self, ui: &mut Ui<'_, Outer>) {
        ui.map(Outer, |ui| {
            ui.text_input(
                TextInput::new("Name").on_submit(Inner::Submitted),
                "",
                Inner::Name,
            );
            ui.number_input(
                "Width",
                0.0,
                NumberOptions::default().range(0.0, 100.0).step(5.0),
                Inner::Width,
            );
            ui.autocomplete_with(
                "Search",
                "",
                &SUGGESTIONS,
                Inner::Query,
                Autocomplete::new()
                    .on_pick(Inner::Picked)
                    .on_submit(Inner::Searched),
            );
            ui.combo_box("Theme", 0, &THEMES, Inner::Choice);
            let mut pad = WidgetBuilder::new(|_: &glassmere_core::WidgetInput| CustomWidget {
                size: Size::new(100.0, 40.0),
                semantics: Semantics {
                    role: Role::Button,
                    label: "Pad".into(),
                    focusable: true,
                    ..Semantics::default()
                },
                input: EventArea::pointer(),
                ..CustomWidget::default()
            })
            .on_event(|event| Some(Inner::Event(event)));
            if self.clicks {
                pad = pad.on_click(Inner::Clicked);
            }
            ui.keyed("pad", |ui| ui.widget(Style::default(), pad));
            let options = RichEditorOptions {
                label: "Notes".into(),
                ..RichEditorOptions::default()
            };
            ui.rich_editor(&self.rich, options, Inner::Rich);
        });
    }
}

fn harness(clicks: bool) -> Harness<Mapped> {
    Harness::app(
        Size::new(500.0, 700.0),
        Mapped {
            rich: RichDocument::from_blocks(vec![Block::new(BlockKind::Paragraph, "Hi")]),
            clicks,
            log: Vec::new(),
        },
    )
}

#[test]
fn a_mapped_text_field_sends_its_edits_and_its_submit() {
    let mut harness = harness(false);
    harness.focus(harness.by_label("Name"));
    harness.type_text("ab");
    harness.press(Key::Enter);
    assert!(matches!(
        harness.state().log.as_slice(),
        [Inner::Name(text), Inner::Submitted] if text == "ab"
    ));
}

#[test]
fn a_mapped_number_field_sends_a_typed_number_and_a_stepped_one() {
    let mut harness = harness(false);
    harness.focus(harness.by_label("Width"));
    harness.type_text("15");
    harness.press(Key::Enter);
    harness.click(find_keyed(&harness, "$more"));
    let log = &harness.state().log;
    assert!(
        matches!(log.as_slice(), [Inner::Width(typed), Inner::Width(stepped)] if *typed == 15.0 && *stepped == 5.0),
        "{log:?}"
    );
}

#[test]
fn a_mapped_autocomplete_sends_its_text_its_pick_and_its_submit() {
    let mut harness = harness(false);
    harness.focus(harness.by_label("Search"));
    harness.type_text("ap");
    harness.click(harness.by_label("apple"));
    harness.focus(harness.by_label("Search"));
    harness.press(Key::Enter);
    let log = &harness.state().log;
    assert!(
        matches!(
            log.as_slice(),
            [Inner::Query(typed), Inner::Query(picked), Inner::Picked(0), ..]
                if typed == "ap" && picked == "apple"
        ),
        "{log:?}"
    );
    assert!(matches!(log.last(), Some(Inner::Searched)), "{log:?}");
}

#[test]
fn a_mapped_combo_box_sends_the_index_picked() {
    let mut harness = harness(false);
    harness.click(harness.by_label("Theme"));
    harness.click(harness.by_label("Dark"));
    assert!(matches!(harness.state().log.as_slice(), [Inner::Choice(1)]));
}

#[test]
fn a_mapped_widget_sends_the_events_it_hears() {
    let mut harness = harness(false);
    harness.click(harness.find(&["pad"]));
    let log = &harness.state().log;
    assert!(
        log.iter()
            .any(|message| matches!(message, Inner::Event(UiEvent::PointerDown { .. }))),
        "{log:?}"
    );
}

#[test]
fn a_mapped_widget_sends_its_click() {
    let mut harness = harness(true);
    harness.click(harness.find(&["pad"]));
    let log = &harness.state().log;
    assert!(
        log.iter().any(|message| matches!(message, Inner::Clicked)),
        "{log:?}"
    );
    assert!(
        log.iter()
            .any(|message| matches!(message, Inner::Event(UiEvent::PointerDown { .. }))),
        "{log:?}"
    );
}

#[test]
fn a_mapped_rich_editor_sends_its_edits_and_its_toolbar_buttons() {
    let mut harness = harness(false);
    harness.focus(harness.by_label("Notes"));
    harness.type_text("x");
    harness.click(find_keyed(&harness, "$mark-B"));
    // The toolbar button gives the focus back to the text.
    assert_eq!(
        harness.context().focused(),
        Some(find_keyed(&harness, "$area"))
    );
    let log = &harness.state().log;
    assert!(
        matches!(log.first(), Some(Inner::Rich(RichOp::Insert(text))) if text == "x"),
        "{log:?}"
    );
    assert!(
        matches!(log.last(), Some(Inner::Rich(RichOp::Toggle(_)))),
        "{log:?}"
    );
}
