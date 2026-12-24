mod support;

use glassmere_core::MonospaceMeasurer;
use glassmere_core::app::Action as Msg;
use glassmere_core::{
    Action, App, AppDriver, AreaBuilder, Autocomplete, Context, DialogOptions, Effects, Event,
    EventArea, GridMsg, ItemId, Key, Length, ListModel, ListState, Modifiers, NodeId,
    NumberOptions, Role, Style, TextEdit, TextInput, TextMove, TouchPhase, Ui, UiEvent,
    VirtualListOptions, suggest,
};
use glassmere_scene::{Point, Primitive, Size, TextMeasurer};
use std::time::Duration;
use support::{Driven, Host, act, on};

const ROOT: Size = Size::new(600.0, 400.0);

fn key(context: &mut Context, key: Key) -> bool {
    context.event(Event::KeyDown {
        key,
        modifiers: Modifiers::default(),
        repeat: false,
    })
}

fn retype(context: &mut Context, text: &str) {
    context.event(Event::Text(TextEdit::SelectAll));
    context.event(Event::Text(TextEdit::Insert(text.into())));
}

fn click(context: &mut Context, id: NodeId) {
    let bounds = context.node(id).unwrap().bounds;
    context.event(Event::pointer_moved(Point {
        x: bounds.x + bounds.width / 2.0,
        y: bounds.y + bounds.height / 2.0,
    }));
    context.event(Event::pointer_down());
    context.event(Event::pointer_up());
}

struct Amount {
    value: f64,
    options: NumberOptions,
}

fn numbers(value: f64, options: NumberOptions) -> Driven<Amount> {
    Driven::new(
        ROOT,
        Amount { value, options },
        |state: &Amount, ui: &mut Ui<'_, Msg<Amount>>| {
            ui.keyed("amount", |ui| {
                ui.number_input(
                    "Amount",
                    state.value,
                    state.options.clone(),
                    on(|s: &mut Amount, value: f64| s.value = value),
                );
            });
            ui.button("elsewhere");
        },
    )
}

fn field(app: &Driven<Amount>) -> NodeId {
    app.context.find(&["amount", "$field"]).unwrap()
}

fn text(app: &Driven<Amount>) -> String {
    app.context.node(field(app)).unwrap().value.unwrap()
}

#[test]
fn typing_commits_on_enter_and_on_blur_and_text_that_is_no_number_reverts() {
    let mut app = numbers(10.0, NumberOptions::default().range(0.0, 100.0).step(5.0));
    assert_eq!(text(&app), "10");
    let field = field(&app);
    app.context.action(field, Action::Focus);

    // A draft is not a value: the app still sees 10 while "4" is on screen,
    // and the node shows it as soon as it is typed, before any declaration.
    retype(&mut app.context, "4");
    assert_eq!(text(&app), "4");
    assert_eq!(app.frame().messages, 0);
    assert_eq!((app.state().value, text(&app).as_str()), (10.0, "4"));
    retype(&mut app.context, "42");
    assert_eq!(text(&app), "42");
    assert_eq!(app.frame().messages, 0);

    // Enter commits: clamped to the range, snapped to the step, reformatted.
    key(&mut app.context, Key::Enter);
    assert!(app.frame().messages > 0);
    assert_eq!((app.state().value, text(&app).as_str()), (40.0, "40"));
    retype(&mut app.context, "1e9");
    key(&mut app.context, Key::Enter);
    app.frame();
    assert_eq!((app.state().value, text(&app).as_str()), (100.0, "100"));

    // Leaving the field commits too.
    retype(&mut app.context, "17");
    app.frame();
    key(&mut app.context, Key::Tab);
    assert!(app.frame().messages > 0);
    assert_eq!((app.state().value, text(&app).as_str()), (15.0, "15"));

    // Not a number: the old value comes back and nothing is sent.
    app.context.action(field, Action::Focus);
    retype(&mut app.context, "abc");
    app.frame();
    assert_eq!(text(&app), "abc");
    key(&mut app.context, Key::Enter);
    assert_eq!(app.frame().messages, 0);
    assert_eq!((app.state().value, text(&app).as_str()), (15.0, "15"));

    // The app changing the number replaces a draft.
    retype(&mut app.context, "99");
    app.frame();
    app.state_mut().value = 30.0;
    app.frame();
    assert_eq!((app.state().value, text(&app).as_str()), (30.0, "30"));
}

/// The view opened it by itself, so no more input need come.
#[test]
fn a_draft_that_a_dialog_takes_the_focus_from_asks_for_the_turn_that_sends_it() {
    let mut app = Driven::new(ROOT, (10.0, false), |state: &(f64, bool), ui| {
        ui.keyed("amount", |ui| {
            let store = on(|s: &mut (f64, bool), value: f64| s.0 = value);
            ui.number_input("Amount", state.0, NumberOptions::default(), store);
        });
        let dialog = DialogOptions::default();
        ui.dialog("ask", state.1, dialog, |_| act(|_| {}), |_| {});
    });
    let field = app.context.find(&["amount", "$field"]).unwrap();
    app.context.action(field, Action::Focus);
    retype(&mut app.context, "42");
    app.frame();
    assert!(!app.context.animating());
    app.state_mut().1 = true;
    app.frame();
    assert_eq!(app.state().0, 10.0);
    assert!(app.context.animating());
    app.frame();
    assert_eq!(app.state().0, 42.0);
    assert!(!app.context.animating());
}

struct TwoRows;

impl ListModel for TwoRows {
    fn len(&self) -> usize {
        2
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

/// A list and the amount of the row selected in it.
#[derive(Default)]
struct Rows {
    list: ListState,
    amounts: [f64; 2],
}

impl Rows {
    fn row(&self) -> usize {
        self.list.selected().map_or(0, |id| id.0 as usize)
    }
}

/// One press can select a row and leave the field of the last one, which
/// sends what was typed in it. That is meant for the row it was typed for.
#[test]
fn a_number_typed_for_one_row_is_not_sent_for_the_row_a_press_selects() {
    type Way<'a> = (&'a str, &'a [&'a str], &'a dyn Fn(&mut Context, NodeId));
    let select = |id: ItemId| act(move |s: &mut Rows| s.list.select(Some(id)));
    let view = move |state: &Rows, ui: &mut Ui<'_, Msg<Rows>>| {
        ui.keyed("list", |ui| {
            let options = VirtualListOptions {
                height: 100.0,
                ..Default::default()
            };
            ui.virtual_list(
                &TwoRows,
                &state.list,
                options,
                move |message| match message {
                    GridMsg::Select(id) => select(id),
                    _ => act(|_| {}),
                },
            );
        });
        ui.keyed("area", |ui| {
            let area = AreaBuilder::new(EventArea::pointer()).on_event(move |event| {
                matches!(event, UiEvent::PointerDown { .. }).then(|| select(ItemId(1)))
            });
            ui.event_area(Style::default(), area, |ui| {
                ui.keyed("second", |ui| ui.button("Second"));
            });
        });
        ui.keyed("amount", |ui| {
            ui.number_input(
                "Amount",
                state.amounts[state.row()],
                NumberOptions::default(),
                on(|s: &mut Rows, value: f64| s.amounts[s.row()] = value),
            );
        });
    };
    let tap = |context: &mut Context, id: NodeId| {
        let bounds = context.node(id).unwrap().bounds;
        let position = Point {
            x: bounds.x + bounds.width / 2.0,
            y: bounds.y + bounds.height / 2.0,
        };
        for phase in [TouchPhase::Started, TouchPhase::Ended] {
            context.event(Event::Touch {
                id: 1,
                phase,
                position,
                force: None,
                pen: None,
            });
        }
    };
    let ask = |context: &mut Context, id: NodeId| {
        context.action(id, Action::Activate);
    };
    let ways: [Way<'_>; 4] = [
        ("a click on the row", &["list", "item-1"], &click),
        ("a tap on the row", &["list", "item-1"], &tap),
        ("assistive technology", &["list", "item-1"], &ask),
        ("an area around a button", &["area", "second"], &click),
    ];
    for (way, target, press) in ways {
        let mut app = Driven::new(ROOT, Rows::default(), view);
        let field = app.context.find(&["amount", "$field"]).unwrap();
        app.context.action(field, Action::Focus);
        retype(&mut app.context, "5");
        app.frame();
        let target = app.context.find(target).unwrap();
        press(&mut app.context, target);
        app.frame();
        assert_eq!(app.state().row(), 1, "{way}");
        assert_eq!(app.state().amounts, [5.0, 0.0], "{way}");
    }
}

/// A number field in an app whose view reads nothing that a message changes,
/// so input that sends nothing declares nothing.
struct Steady;

impl App for Steady {
    type Message = f64;

    fn update(&mut self, _: f64, _: &mut Effects<'_, f64>) {}

    fn view(&self, ui: &mut Ui<'_, f64>) {
        ui.keyed("amount", |ui| {
            ui.number_input("Amount", 10.0, NumberOptions::default(), |value| value);
        });
        ui.keyed("unit", |ui| {
            ui.combo_box("Unit", 0, &["Metres", "Feet"], |_| 0.0)
        });
    }

    fn view_state(&self) -> Option<u64> {
        Some(0)
    }
}

#[test]
fn a_draft_that_reverts_without_a_declaration_is_shaped_as_the_number_again() {
    let (mut driver, mut context) = (AppDriver::new(|| true), Context::new());
    let mut frame =
        |context: &mut Context| driver.frame(&mut Steady, context, ROOT, &mut MonospaceMeasurer);
    frame(&mut context);
    let field = context.find(&["amount", "$field"]).unwrap();
    context.action(field, Action::Focus);
    frame(&mut context);
    frame(&mut context);
    let caret = context.ime_cursor_rect().unwrap();

    // A draft far wider than the field scrolls it to keep the caret in view,
    // and the field has settled by the second frame.
    retype(&mut context, &"x".repeat(200));
    frame(&mut context);
    frame(&mut context);
    assert_ne!(context.ime_cursor_rect().unwrap(), caret);

    // Nothing is sent, so nothing is declared, and the caret is back at the
    // end of "10" in a field that no longer scrolls.
    key(&mut context, Key::Enter);
    let stats = frame(&mut context);
    assert!(!stats.declared && stats.messages == 0);
    assert_eq!(context.node(field).unwrap().value.unwrap(), "10");
    assert_eq!(context.ime_cursor_rect().unwrap(), caret);
}

/// One tap or action both leaves the field, whose number is as it was, and
/// opens the list.
#[test]
fn a_list_opened_from_a_number_field_is_shown_though_the_field_sends_nothing() {
    let (mut driver, mut context) = (AppDriver::new(|| true), Context::new());
    let mut frame =
        |context: &mut Context| driver.frame(&mut Steady, context, ROOT, &mut MonospaceMeasurer);
    frame(&mut context);
    let field = context.find(&["amount", "$field"]).unwrap();
    context.action(field, Action::Focus);
    frame(&mut context);
    context.action(context.find(&["unit"]).unwrap(), Action::Activate);
    frame(&mut context);
    assert!(support::shows(&context, "Feet"));
}

#[test]
fn arrows_pages_buttons_the_wheel_and_assistive_technology_step_the_value() {
    let mut app = numbers(
        1.0,
        NumberOptions::default()
            .range(0.0, 2.0)
            .step(0.25)
            .suffix(" m"),
    );
    assert_eq!(text(&app), "1.00 m");
    let field = field(&app);
    app.context.action(field, Action::Focus);
    key(&mut app.context, Key::ArrowUp);
    key(&mut app.context, Key::ArrowUp);
    assert!(app.frame().messages > 0, "two steps between frames add up");
    assert_eq!((app.state().value, text(&app).as_str()), (1.5, "1.50 m"));
    key(&mut app.context, Key::PageDown);
    app.frame();
    assert_eq!(app.state().value, 0.0, "ten steps down stop at the minimum");

    // Stepping commits a draft first; a decimal comma and the suffix parse.
    retype(&mut app.context, "0,5 m");
    key(&mut app.context, Key::ArrowUp);
    app.frame();
    assert_eq!((app.state().value, text(&app).as_str()), (0.75, "0.75 m"));

    // The buttons step, are skipped by Tab, and switch off at the ends.
    let more = app.context.find(&["amount", "$more"]).unwrap();
    let less = app.context.find(&["amount", "$less"]).unwrap();
    assert!(!app.context.node(more).unwrap().semantics.focusable);
    for _ in 0..5 {
        click(&mut app.context, more);
        app.frame();
    }
    assert_eq!(app.state().value, 2.0);
    assert!(app.context.node(more).unwrap().semantics.disabled);
    click(&mut app.context, less);
    app.frame();
    assert_eq!(app.state().value, 1.75);

    // The wheel steps only with keyboard focus and the pointer on the field.
    // Tab passes the steppers to the button after them.
    key(&mut app.context, Key::Tab);
    app.frame();
    let bounds = app.context.node(field).unwrap().bounds;
    let over = Point {
        x: bounds.x + 10.0,
        y: bounds.y + 10.0,
    };
    app.context.event(Event::pointer_moved(over));
    app.context.event(Event::scroll(0.0, 40.0));
    app.frame();
    assert_eq!(
        app.state().value,
        1.75,
        "not focused: the wheel scrolls the page"
    );
    app.context.action(field, Action::Focus);
    app.context.event(Event::scroll(0.0, 40.0));
    app.frame();
    assert_eq!(app.state().value, 1.5);

    // A spin button with a range, that screen readers can step and set.
    let node = app.context.node(field).unwrap();
    assert_eq!(node.semantics.role, Role::SpinButton);
    assert_eq!(node.semantics.label, "Amount");
    let numeric = node.numeric.unwrap();
    assert_eq!(
        (numeric.value, numeric.min, numeric.max, numeric.step),
        (1.5, 0.0, 2.0, 0.25)
    );
    app.context.action(field, Action::Increment);
    app.frame();
    assert_eq!(app.state().value, 1.75);
    app.context.action(field, Action::SetNumber(0.3));
    app.frame();
    assert_eq!((app.state().value, text(&app).as_str()), (0.25, "0.25 m"));
}

#[test]
fn a_click_on_a_stepper_leaves_the_keyboard_in_its_field() {
    let mut app = numbers(1.0, NumberOptions::default().range(0.0, 10.0));
    let field = field(&app);
    let more = app.context.find(&["amount", "$more"]).unwrap();
    app.context.action(field, Action::Focus);
    click(&mut app.context, more);
    app.frame();
    assert_eq!((app.state().value, text(&app).as_str()), (2.0, "2"));
    assert_eq!(app.context.focused(), Some(field));
    // The arrow keys go on stepping from there.
    key(&mut app.context, Key::ArrowUp);
    app.frame();
    assert_eq!((app.state().value, text(&app).as_str()), (3.0, "3"));

    // A stepper of a field without focus gives it the keyboard.
    // Tab passes the steppers to the button after them.
    key(&mut app.context, Key::Tab);
    app.frame();
    let less = app.context.find(&["amount", "$less"]).unwrap();
    click(&mut app.context, less);
    app.frame();
    assert_eq!(app.state().value, 2.0);
    assert_eq!(app.context.focused(), Some(field));
}

#[test]
fn number_options_format_parse_and_constrain() {
    let plain = NumberOptions::default();
    assert_eq!(plain.format(-0.0), "0");
    assert_eq!(plain.parse(" \u{2212}12 "), Some(-12.0));
    assert_eq!(plain.parse("2.6"), Some(3.0));
    assert_eq!(plain.parse("1,234.5"), None);
    assert_eq!(plain.parse(""), None);
    assert_eq!(plain.parse("NaN"), None);
    assert_eq!(plain.constrain(f64::NAN), 0.0);
    let cents = NumberOptions::default().step(0.01).suffix(" %");
    assert_eq!(cents.format(0.1 + 0.2), "0.30 %");
    assert_eq!(cents.parse("0,3%"), Some(0.3));
    assert_eq!(cents.constrain(0.1 + 0.2), 0.3);
    // Snapping counts from the minimum; without a step only the range applies.
    let odd = NumberOptions::default().range(1.0, 9.0).step(2.0);
    assert_eq!((odd.constrain(4.2), odd.constrain(40.0)), (5.0, 9.0));
    let free = NumberOptions::default().step(0.0).decimals(3);
    assert_eq!(free.format(free.constrain(1.23456)), "1.235");
    assert_eq!(free.constrain(1.23456), 1.23456);
}

const CITIES: [&str; 5] = ["Berlin", "Bern", "Bergen", "Brno", "İzmir"];

#[derive(Default)]
struct Search {
    text: String,
    picked: Option<usize>,
    submitted: bool,
}

fn search() -> Driven<Search> {
    Driven::new(
        ROOT,
        Search::default(),
        |state: &Search, ui: &mut Ui<'_, Msg<Search>>| {
            let matches = suggest(&state.text, &CITIES, 8);
            ui.keyed("city", |ui| {
                ui.autocomplete_with(
                    "City",
                    &state.text,
                    &matches,
                    on(|s: &mut Search, text: String| s.text = text),
                    Autocomplete::new()
                        .on_pick(on(|s: &mut Search, index: usize| s.picked = Some(index)))
                        .on_submit(act(|s: &mut Search| s.submitted = true)),
                );
            });
            ui.button("elsewhere");
        },
    )
}

fn rows(search: &Driven<Search>) -> Vec<String> {
    let Some(popup) = search.context.find(&["city", "$popup"]) else {
        return Vec::new();
    };
    let popup = search.context.node(popup).unwrap();
    popup
        .children
        .iter()
        .map(|row| search.context.node(*row).unwrap().semantics.label.clone())
        .collect()
}

#[test]
fn a_suggestion_that_assistive_technology_focuses_is_lit_and_the_field_keeps_the_keyboard() {
    let mut search = search();
    let field = search.context.find(&["city"]).unwrap();
    search.context.action(field, Action::Focus);
    retype(&mut search.context, "ber");
    search.frame();
    search.frame();
    let bern = search.context.find(&["city", "$popup", "1"]).unwrap();
    assert!(search.context.action(bern, Action::Focus));
    search.frame();
    assert_eq!(rows(&search), ["Berlin", "Bern", "Bergen"]);
    assert_eq!(search.context.focused(), Some(field));
    let node = search.context.node(field).unwrap();
    assert_eq!(node.active_descendant, Some(bern));
    key(&mut search.context, Key::Enter);
    search.frame();
    assert_eq!(search.state().text, "Bern");
}

#[test]
fn typing_offers_the_apps_matches_and_keys_or_a_click_take_one() {
    let mut search = search();
    let field = search.context.find(&["city"]).unwrap();
    search.context.action(field, Action::Focus);
    retype(&mut search.context, "ber");
    search.frame();
    // The event opened the list; the next declaration knows the matches.
    search.frame();
    assert_eq!(rows(&search), ["Berlin", "Bern", "Bergen"]);
    let node = search.context.node(field).unwrap();
    assert_eq!(node.expanded, Some(true));
    assert_eq!(node.active_descendant, None, "nothing is highlighted yet");

    // Typing goes on while the list is open, space included.
    search
        .context
        .event(Event::Text(TextEdit::Insert("g".into())));
    search.frame();
    search.frame();
    assert_eq!(rows(&search), ["Bergen"]);

    // Down highlights, Enter takes it: the text, the caret and the report.
    key(&mut search.context, Key::ArrowDown);
    search.frame();
    assert!(
        search
            .context
            .node(field)
            .unwrap()
            .active_descendant
            .is_some()
    );
    key(&mut search.context, Key::Enter);
    search.frame();
    assert_eq!(
        (search.state().text.as_str(), search.state().picked),
        ("Bergen", Some(0))
    );
    assert!(!search.state().submitted);
    assert!(rows(&search).is_empty());
    let selection = search.context.node(field).unwrap().text_selection.unwrap();
    assert_eq!(selection.range(), 6..6);

    // Enter without a highlight submits the free text.
    search.state_mut().picked = None;
    retype(&mut search.context, "Ber");
    search.frame();
    search.frame();
    assert_eq!(rows(&search).len(), 3);
    key(&mut search.context, Key::Enter);
    search.frame();
    assert!(search.state().submitted && search.state().picked.is_none());
    assert_eq!(search.state().text, "Ber");
    assert!(rows(&search).is_empty());

    // Down reopens a closed list, Up enters from the bottom, Escape closes.
    key(&mut search.context, Key::ArrowDown);
    search.frame();
    assert_eq!(rows(&search).len(), 3);
    key(&mut search.context, Key::Escape);
    search.frame();
    assert!(rows(&search).is_empty());
    assert_eq!(search.state().text, "Ber");

    // A click takes a row and focus stays in the field.
    search.state_mut().picked = None;
    retype(&mut search.context, "br");
    search.frame();
    search.frame();
    let row = search.context.find(&["city", "$popup", "0"]).unwrap();
    click(&mut search.context, row);
    search.frame();
    assert_eq!(
        (search.state().text.as_str(), search.state().picked),
        ("Brno", Some(0))
    );
    assert_eq!(search.context.focused(), Some(field));

    // Leaving the field closes the list.
    retype(&mut search.context, "be");
    search.frame();
    search.frame();
    assert_eq!(rows(&search).len(), 3);
    key(&mut search.context, Key::Tab);
    search.frame();
    assert!(rows(&search).is_empty());
}

struct City {
    text: String,
}

#[test]
fn the_typed_part_of_a_suggestion_is_drawn_bold_whatever_its_case() {
    let mut app = Driven::new(
        ROOT,
        City {
            text: String::new(),
        },
        |state: &City, ui: &mut Ui<'_, Msg<City>>| {
            ui.keyed("city", |ui| {
                let matches = suggest(&state.text, &CITIES, 8);
                ui.autocomplete(
                    "City",
                    &state.text,
                    &matches,
                    on(|s: &mut City, text: String| s.text = text),
                );
            });
            ui.button("elsewhere");
        },
    );
    let field = app.context.find(&["city"]).unwrap();
    app.context.action(field, Action::Focus);
    retype(&mut app.context, "ZM");
    app.frame();
    app.frame();
    let rows: Vec<String> = app
        .context
        .find(&["city", "$popup"])
        .map(|popup| {
            app.context
                .node(popup)
                .unwrap()
                .children
                .iter()
                .map(|row| app.context.node(*row).unwrap().semantics.label.clone())
                .collect()
        })
        .unwrap_or_default();
    assert_eq!(rows, ["İzmir"]);
    let bold: Vec<String> = app
        .context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::RichText { spans, .. } => Some(
                spans
                    .iter()
                    .filter(|span| span.weight == Some(700))
                    .map(|span| span.text.clone())
                    .collect::<String>(),
            ),
            _ => None,
        })
        .collect();
    assert_eq!(bold, ["zm"]);

    // A row that stays in the list follows what is typed next.
    retype(&mut app.context, "ZMI");
    app.frame();
    app.frame();
    let bold: Vec<String> = app
        .context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::RichText { spans, .. } => Some(spans[1].text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(bold, ["zmi"]);
}

#[derive(Default)]
struct Login {
    password: String,
}

fn login() -> Driven<Login> {
    Driven::new(
        ROOT,
        Login::default(),
        |state: &Login, ui: &mut Ui<'_, Msg<Login>>| {
            ui.keyed("password", |ui| {
                ui.text_input(
                    TextInput::new("Password").password(),
                    &state.password,
                    on(|s: &mut Login, text: String| s.password = text),
                );
            });
        },
    )
}

fn drawn(context: &Context) -> Vec<String> {
    context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::StyledText { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_password_field_draws_bullets_and_gives_its_text_to_no_one_but_the_app() {
    let mut app = login();
    let field = app.context.find(&["password"]).unwrap();
    app.context.action(field, Action::Focus);
    app.context
        .event(Event::Text(TextEdit::Insert("hunter 2é".into())));
    app.frame();
    assert_eq!(app.state().password, "hunter 2é");
    let bullets = "\u{2022}".repeat(9);
    assert_eq!(drawn(&app.context), std::slice::from_ref(&bullets));

    let node = app.context.node(field).unwrap();
    assert_eq!(node.semantics.role, Role::PasswordInput);
    assert_eq!(node.value.as_deref(), Some(bullets.as_str()));

    app.context.event(Event::Text(TextEdit::SelectAll));
    assert_eq!(app.context.selected_text(), None);

    // A word step goes to the end rather than to the space it would reveal.
    for (direction, select, word) in [
        (TextMove::Start, false, false),
        (TextMove::Right, true, true),
    ] {
        app.context.event(Event::Text(TextEdit::Move {
            direction,
            select,
            word,
        }));
    }
    app.context.event(Event::Text(TextEdit::Insert("x".into())));
    app.frame();
    assert_eq!(app.state().password, "x");
}

#[test]
fn a_click_in_a_password_field_lands_between_the_bullets() {
    let mut app = login();
    let field = app.context.find(&["password"]).unwrap();
    app.context.action(field, Action::Focus);
    app.context
        .event(Event::Text(TextEdit::Insert("añb".into())));
    app.frame();
    // Bullets are equally wide, so a third of the text's width is after one.
    let (rect, style) = app
        .context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::StyledText { rect, style, .. } => Some((*rect, style.clone())),
            _ => None,
        })
        .unwrap();
    let width = MonospaceMeasurer
        .measure_styled(&"\u{2022}".repeat(3), &style, None)
        .width;
    app.context.event(Event::pointer_moved(Point {
        x: rect.x + width / 3.0 + 1.0,
        y: rect.y + rect.height / 2.0,
    }));
    app.context.event(Event::pointer_down());
    app.context.event(Event::pointer_up());
    app.context.event(Event::Text(TextEdit::Insert("_".into())));
    app.frame();
    assert_eq!(app.state().password, "a_ñb");
}

/// Every text drawn, the field's and the button's.
fn all_text(context: &Context) -> Vec<String> {
    context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::StyledText { text, .. } | Primitive::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn login_with_reveal() -> Driven<Login> {
    Driven::new(
        ROOT,
        Login::default(),
        |state: &Login, ui: &mut Ui<'_, Msg<Login>>| {
            ui.keyed("password", |ui| {
                ui.text_input(
                    TextInput::new("Password").password_with_reveal(),
                    &state.password,
                    on(|s: &mut Login, text: String| s.password = text),
                );
            });
        },
    )
}

/// Texts where the reveal button's two words differ in length.
struct Uneven;

impl glassmere_core::Messages for Uneven {
    fn locale(&self) -> &str {
        "en"
    }
    fn text(&self, key: &str, _: &[(&str, glassmere_core::MessageArg)]) -> Option<String> {
        match key {
            "glassmere-password-show" => Some("Show the text".into()),
            "glassmere-password-hide" => Some("Hide".into()),
            _ => None,
        }
    }
}

#[test]
fn a_reveal_button_is_as_wide_for_one_word_as_for_the_other() {
    let mut app = login_with_reveal();
    app.context.set_messages(Some(Box::new(Uneven)));
    app.frame();
    let field = app.context.find(&["password", "$field"]).unwrap();
    let reveal = app.context.find(&["password", "$reveal"]).unwrap();
    let bounds = |app: &Driven<Login>| {
        (
            app.context.node(field).unwrap().bounds,
            app.context.node(reveal).unwrap().bounds,
        )
    };
    let shown = bounds(&app);
    click(&mut app.context, reveal);
    app.frame();
    assert_eq!(all_text(&app.context), ["", "Hide"]);
    // The field beside it does not move when the word changes.
    assert_eq!(bounds(&app), shown);
}

#[test]
fn a_reveal_button_shows_a_password_and_hides_it_again() {
    let mut app = login_with_reveal();
    let field = app.context.find(&["password", "$field"]).unwrap();
    let reveal = app.context.find(&["password", "$reveal"]).unwrap();
    app.context.action(field, Action::Focus);
    app.context
        .event(Event::Text(TextEdit::Insert("hunter 2".into())));
    app.frame();
    let bullets = "\u{2022}".repeat(8);
    assert_eq!(all_text(&app.context), [bullets.as_str(), "Show"]);
    assert_eq!(
        app.context.node(reveal).unwrap().semantics.label,
        "Show password"
    );

    click(&mut app.context, reveal);
    app.frame();
    assert_eq!(all_text(&app.context), ["hunter 2", "Hide"]);
    // A press on the button leaves the keyboard with the field.
    assert_eq!(app.context.focused(), Some(field));
    let node = app.context.node(field).unwrap();
    assert_eq!(node.semantics.role, Role::PasswordInput);
    assert_eq!(node.value.as_deref(), Some("hunter 2"));
    assert_eq!(
        app.context.node(reveal).unwrap().semantics.label,
        "Hide password"
    );
    // Shown text is plain text: it can be copied.
    app.context.action(field, Action::Focus);
    app.context.event(Event::Text(TextEdit::SelectAll));
    assert_eq!(app.context.selected_text(), Some("hunter 2"));
    // The application never heard of it, and typing still reaches it.
    app.context.event(Event::Text(TextEdit::Insert("x".into())));
    app.frame();
    assert_eq!(app.state().password, "x");
    assert_eq!(all_text(&app.context), ["x", "Hide"]);

    // The keyboard reaches the button too.
    app.context.action(reveal, Action::Activate);
    app.frame();
    assert_eq!(all_text(&app.context), ["\u{2022}", "Show"]);
    app.context.action(field, Action::Focus);
    app.context.event(Event::Text(TextEdit::SelectAll));
    assert_eq!(app.context.selected_text(), None);
}

#[test]
fn a_password_field_and_its_reveal_button_fill_the_width_of_a_plain_field() {
    let app = login_with_reveal();
    let row = app.context.find(&["password"]).unwrap();
    let field = app.context.find(&["password", "$field"]).unwrap();
    let reveal = app.context.find(&["password", "$reveal"]).unwrap();
    let (row, field, reveal) = (
        app.context.node(row).unwrap().bounds,
        app.context.node(field).unwrap().bounds,
        app.context.node(reveal).unwrap().bounds,
    );
    // The width and height of a plain field, as the application declares one.
    let plain = Driven::new(
        ROOT,
        Login::default(),
        |state: &Login, ui: &mut Ui<'_, Msg<Login>>| {
            ui.keyed("password", |ui| {
                ui.text_input(
                    TextInput::new("Password").password(),
                    &state.password,
                    on(|s: &mut Login, text: String| s.password = text),
                );
            });
        },
    );
    let plain = plain
        .context
        .node(plain.context.find(&["password"]).unwrap());
    let plain = plain.unwrap().bounds;
    assert_eq!((row.width, row.height), (plain.width, plain.height));
    assert_eq!(field.height, reveal.height);
    assert_eq!(field.width + 4.0 + reveal.width, row.width);
    assert!(
        app.context
            .node(app.context.find(&["password", "$reveal"]).unwrap())
            .unwrap()
            .semantics
            .focusable
    );
}

#[test]
fn a_drag_held_past_the_edge_of_a_field_keeps_scrolling_it_until_release() {
    #[derive(Default)]
    struct Form {
        text: String,
    }
    let mut app = Driven::new(
        ROOT,
        Form {
            text: "x".repeat(200),
        },
        |state: &Form, ui: &mut Ui<'_, Msg<Form>>| {
            ui.keyed("field", |ui| {
                ui.text_input(
                    "Text",
                    &state.text,
                    on(|s: &mut Form, text: String| s.text = text),
                );
            });
        },
    );
    let field = app.context.find(&["field"]).unwrap();
    let bounds = app.context.node(field).unwrap().bounds;
    let middle = bounds.y + bounds.height / 2.0;
    let selected = |app: &Driven<Form>| app.context.selected_text().map_or(0, str::len);
    let at = |app: &mut Driven<Form>, milliseconds: u64| {
        app.context
            .set_now(std::time::Duration::from_millis(milliseconds));
        app.frame();
    };

    // The field shows the end of its text. Press there and hold to its left.
    at(&mut app, 0);
    app.context.event(Event::pointer_moved(Point {
        x: bounds.x + bounds.width - 20.0,
        y: middle,
    }));
    app.context.event(Event::pointer_down());
    app.context.event(Event::pointer_moved(Point {
        x: bounds.x - 30.0,
        y: middle,
    }));
    at(&mut app, 0);
    let first = selected(&app);
    assert!(first > 0 && first < 100, "{first}");
    // The pointer rests; the clock scrolls and the selection follows.
    assert!(app.context.next_wake().is_some());
    at(&mut app, 100);
    at(&mut app, 200);
    let second = selected(&app);
    assert!(second > first, "{second} > {first}");
    at(&mut app, 300);
    assert!(selected(&app) > second);
    // At the start of the text there is nowhere left to scroll.
    for step in 4..80 {
        at(&mut app, step * 100);
    }
    let all = selected(&app);
    assert!(all > 190, "{all}");
    assert_eq!(app.context.next_wake(), None);

    // Held past the right edge it scrolls back the other way.
    app.context.event(Event::pointer_moved(Point {
        x: bounds.x + bounds.width + 30.0,
        y: middle,
    }));
    at(&mut app, 8000);
    let back = selected(&app);
    assert!(app.context.next_wake().is_some());
    at(&mut app, 8100);
    at(&mut app, 8200);
    assert!(selected(&app) < back);
    app.context.event(Event::pointer_up());
    at(&mut app, 8300);
    assert_eq!(app.context.next_wake(), None);
    // Nothing was typed, so the application's text is as it was.
    assert_eq!(app.state().text.len(), 200);
}

#[test]
fn a_field_left_idle_still_follows_its_caret_when_the_window_narrows() {
    #[derive(Default)]
    struct Form {
        text: String,
    }
    let form = || {
        Driven::new(
            ROOT,
            Form {
                text: "0123456789".repeat(20),
            },
            |state: &Form, ui: &mut Ui<'_, Msg<Form>>| {
                ui.keyed("field", |ui| {
                    ui.text_input(
                        TextInput::new("Text").style(Style {
                            width: Length::Percent(0.5),
                            height: Length::Px(44.0),
                            padding: 10.0,
                            ..Style::default()
                        }),
                        &state.text,
                        on(|s: &mut Form, text: String| s.text = text),
                    );
                });
            },
        )
    };
    let idle = |app: &mut Driven<Form>| {
        for _ in 0..3 {
            app.frame();
        }
    };
    let scene = |app: &Driven<Form>| format!("{:?}", app.context.scene().primitives);
    let focus_end = |app: &mut Driven<Form>| {
        let field = app.context.find(&["field"]).unwrap();
        click(&mut app.context, field);
        key(&mut app.context, Key::End);
        idle(app);
    };

    // A fresh context at each width and caret is the reference.
    let mut app = form();
    focus_end(&mut app);
    for width in [600.0, 300.0, 140.0] {
        app.size = Size::new(width, 400.0);
        idle(&mut app);
        let mut fresh = form();
        fresh.size = app.size;
        focus_end(&mut fresh);
        assert_eq!(scene(&app), scene(&fresh), "end, {width} wide");
    }
    for (name, edge) in [("home", Key::Home), ("end", Key::End)] {
        key(&mut app.context, edge);
        idle(&mut app);
        let mut fresh = form();
        fresh.size = app.size;
        focus_end(&mut fresh);
        key(&mut fresh.context, edge);
        idle(&mut fresh);
        assert_eq!(scene(&app), scene(&fresh), "{name}");
    }
}

#[derive(Default)]
struct Pair {
    first: String,
    second: String,
}

fn pair() -> Driven<Pair> {
    Driven::new(
        ROOT,
        Pair::default(),
        |state: &Pair, ui: &mut Ui<'_, Msg<Pair>>| {
            ui.keyed("first", |ui| {
                ui.text_input(
                    "First",
                    &state.first,
                    on(|s: &mut Pair, text: String| s.first = text),
                );
            });
            ui.keyed("second", |ui| {
                ui.text_input(
                    "Second",
                    &state.second,
                    on(|s: &mut Pair, text: String| s.second = text),
                );
            });
        },
    )
}

/// What the fields draw, without the ones that have no text.
fn drawn_text(context: &Context) -> Vec<String> {
    let mut texts = drawn(context);
    texts.retain(|text| !text.is_empty());
    texts
}

#[test]
fn a_composing_field_loses_its_composition_when_the_window_loses_focus_and_is_repainted() {
    let mut app = pair();
    let first = app.context.find(&["first"]).unwrap();
    app.context.action(first, Action::Focus);
    app.context.event(Event::Text(TextEdit::Preedit {
        text: "にほん".into(),
        selection: None,
    }));
    app.frame();
    assert!(app.context.composing_text());
    assert_eq!(drawn_text(&app.context), ["にほん"]);

    app.context.event(Event::FocusLost);
    let stats = app.frame();
    assert!(!app.context.composing_text());
    assert!(drawn_text(&app.context).is_empty());
    assert!(stats.scene_rebuilt);

    // Nothing is left to cancel, in a frame with or without a declaration.
    assert!(!app.frame().scene_rebuilt);
    app.state_mut();
    let stats = app.frame();
    assert!(stats.declared);
    assert!(!stats.scene_rebuilt);
}

#[test]
fn a_composition_ends_when_focus_moves_and_a_declaration_spares_the_focused_field() {
    let mut app = pair();
    let first = app.context.find(&["first"]).unwrap();
    let second = app.context.find(&["second"]).unwrap();
    app.context.action(first, Action::Focus);
    app.context.event(Event::Text(TextEdit::Preedit {
        text: "にほん".into(),
        selection: None,
    }));
    app.frame();
    assert_eq!(drawn_text(&app.context), ["にほん"]);

    app.context.action(second, Action::Focus);
    app.context.event(Event::Text(TextEdit::Preedit {
        text: "ab".into(),
        selection: None,
    }));
    app.frame();
    assert!(app.context.composing_text());
    assert_eq!(drawn_text(&app.context), ["ab"]);

    // A declaration leaves the focused field's composition alone.
    app.state_mut();
    app.frame();
    assert!(app.context.composing_text());
    assert_eq!(drawn_text(&app.context), ["ab"]);
}

#[test]
fn a_composition_ends_when_the_focus_moves_in_a_frame_that_declares_nothing() {
    let mut app = pair();
    let first = app.context.find(&["first"]).unwrap();
    let second = app.context.find(&["second"]).unwrap();
    app.context.action(first, Action::Focus);
    app.context.event(Event::Text(TextEdit::Preedit {
        text: "にほん".into(),
        selection: None,
    }));
    app.frame();
    assert_eq!(drawn_text(&app.context), ["にほん"]);

    app.context.action(second, Action::Focus);
    let stats = app.frame();
    assert!(!stats.declared);
    assert!(drawn_text(&app.context).is_empty());
    assert!(stats.scene_rebuilt);

    // There is nothing left to go on with when the first field is back.
    app.context.action(first, Action::Focus);
    assert!(!app.context.composing_text());
    app.frame();
    assert!(drawn_text(&app.context).is_empty());
}

/// The view does not run when `view_state` says that nothing has changed.
#[test]
fn a_composition_ends_when_tab_leaves_its_field_and_the_view_does_not_run() {
    struct Still;
    impl App for Still {
        type Message = ();
        fn update(&mut self, (): (), _: &mut Effects<'_, ()>) {}
        fn view(&self, ui: &mut Ui<'_, ()>) {
            let options = NumberOptions::default();
            ui.keyed("first", |ui| ui.number_input("First", 1.0, options, |_| ()));
            ui.keyed("second", |ui| ui.text_input("Second", "", |_| ()));
        }
        fn view_state(&self) -> Option<u64> {
            Some(0)
        }
    }
    let mut host = Host::new(Still, ROOT);
    host.frame();
    let first = host.context.find(&["first", "$field"]).unwrap();
    host.context.action(first, Action::Focus);
    host.context.event(Event::Text(TextEdit::Preedit {
        text: "にほん".into(),
        selection: None,
    }));
    host.frame();
    assert_eq!(drawn_text(&host.context)[0], "1にほん");

    key(&mut host.context, Key::Tab);
    host.frame();
    assert_eq!(drawn_text(&host.context)[0], "1");
}

struct Switched {
    first_on: bool,
    /// A dialog without anything that takes the focus.
    busy: bool,
}

fn switched() -> Driven<Switched> {
    Driven::new(
        ROOT,
        Switched {
            first_on: true,
            busy: false,
        },
        |state: &Switched, ui: &mut Ui<'_, Msg<Switched>>| {
            ui.enabled(state.first_on, |ui| {
                ui.keyed("first", |ui| {
                    ui.text_input("First", "", on(|_: &mut Switched, _: String| ()));
                });
            });
            ui.keyed("second", |ui| {
                ui.text_input("Second", "", on(|_: &mut Switched, _: String| ()));
            });
            let options = DialogOptions::new("Busy");
            ui.dialog("busy", state.busy, options, on(|_, _| ()), |_| {});
        },
    )
}

#[test]
fn a_composition_ends_when_a_dialog_with_nothing_to_focus_opens() {
    let mut app = switched();
    let first = app.context.find(&["first"]).unwrap();
    app.context.action(first, Action::Focus);
    app.context.event(Event::Text(TextEdit::Preedit {
        text: "にほん".into(),
        selection: None,
    }));
    app.frame();
    app.state_mut().busy = true;
    app.frame();
    assert_eq!(app.context.focused(), None);
    assert_eq!(drawn_text(&app.context), ["Busy"]);
}

#[test]
fn a_composition_ends_when_a_declaration_takes_the_focus_from_its_field() {
    let mut app = switched();
    let first = app.context.find(&["first"]).unwrap();
    app.context.action(first, Action::Focus);
    app.context.event(Event::Text(TextEdit::Preedit {
        text: "にほん".into(),
        selection: None,
    }));
    app.frame();
    assert_eq!(drawn_text(&app.context), ["にほん"]);

    // The field stays, and is no longer one that can have the focus.
    app.state_mut().first_on = false;
    let stats = app.frame();
    assert!(stats.declared);
    assert!(drawn_text(&app.context).is_empty());
    assert!(stats.scene_rebuilt);
    assert!(!app.frame().scene_rebuilt);

    // Nothing comes back with the focus.
    app.state_mut().first_on = true;
    app.frame();
    app.context.action(first, Action::Focus);
    assert!(!app.context.composing_text());
    app.frame();
    assert!(drawn_text(&app.context).is_empty());
}

/// `single_line`, as a plain loop: what a field shows of what it is given.
fn one_line(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        if matches!(ch, '\n' | '\r' | '\t') {
            out.push(' ');
        } else if !ch.is_control() {
            out.push(ch);
        }
    }
    out
}

struct Declared {
    value: String,
    changes: usize,
}

fn declared(value: &str) -> Driven<Declared> {
    Driven::new(
        ROOT,
        Declared {
            value: value.into(),
            changes: 0,
        },
        |state: &Declared, ui: &mut Ui<'_, Msg<Declared>>| {
            ui.keyed("field", |ui| {
                // The application does not take what is typed.
                ui.text_input(
                    "Field",
                    &state.value,
                    on(|s: &mut Declared, _: String| s.changes += 1),
                );
            });
        },
    )
}

#[test]
fn a_declared_value_is_shown_without_its_control_characters_and_a_draft_is_reverted() {
    let long = format!("{}\n{}", "a".repeat(512), "b".repeat(511));
    let values = [
        "",
        "name 7",
        "a\tb\r\nc\u{7}d",
        "x\u{85}y",
        "é£©¡ end",
        "emoji 👩‍💻 text longer than eight bytes",
        "\u{7f}\u{9f}",
        long.as_str(),
    ];
    for value in values {
        let shown = one_line(value);
        let mut app = declared(value);
        let field = app.context.find(&["field"]).unwrap();
        app.context.action(field, Action::Focus);
        app.frame();
        let select_all = |app: &mut Driven<Declared>| {
            app.context.event(Event::Text(TextEdit::SelectAll));
            app.frame();
            app.context.selected_text().map(str::to_owned)
        };
        assert_eq!(select_all(&mut app), Some(shown.clone()), "{value:?}");

        // The same value declared again changes nothing.
        app.state_mut();
        let stats = app.frame();
        assert!(stats.declared);
        assert_eq!(stats.messages, 0);
        assert!(!stats.scene_rebuilt, "{value:?}");
        assert_eq!(select_all(&mut app), Some(shown.clone()), "{value:?}");

        // A character the application ignores is taken back.
        app.context
            .event(Event::Text(TextEdit::Insert("\u{e9}".into())));
        app.frame();
        assert_eq!(app.state().changes, 1);
        assert_eq!(select_all(&mut app), Some(shown.clone()), "{value:?}");
        assert!(
            !app.context.event(Event::Text(TextEdit::Undo)),
            "{value:?} kept its history"
        );
        assert_eq!(select_all(&mut app), Some(shown), "{value:?}");
    }
}

#[test]
fn a_number_range_the_fields_make_empty_or_not_a_number_does_not_stop_a_frame() {
    let ranges = [
        (10.0, 5.0, 7.0, 10.0),
        (f64::NAN, 5.0, 7.0, 5.0),
        (2.0, f64::NAN, 7.0, 7.0),
        (f64::NAN, f64::NAN, 7.0, 7.0),
    ];
    for (min, max, value, shown) in ranges {
        let options = NumberOptions {
            min,
            max,
            ..NumberOptions::default()
        };
        assert_eq!(options.constrain(value), shown, "{min} {max}");
        let mut context = Context::new();
        context.run(ROOT, &mut MonospaceMeasurer, |ui: &mut Ui<'_, ()>| {
            ui.number_input("Count", value, options.clone(), |_| ());
        });
    }
    let options = NumberOptions::default().range(0.0, 10.0);
    assert_eq!(options.constrain(-3.0), 0.0);
    assert_eq!(options.constrain(4.0), 4.0);
    assert_eq!(options.constrain(30.0), 10.0);
}

#[test]
fn escape_in_a_field_that_is_not_composing_closes_the_dialog_around_it() {
    struct Rename {
        open: bool,
        name: String,
    }
    let mut app = Driven::new(
        ROOT,
        Rename {
            open: true,
            name: String::new(),
        },
        |state: &Rename, ui: &mut Ui<'_, Msg<Rename>>| {
            ui.dialog(
                "rename",
                state.open,
                glassmere_core::DialogOptions::new("Rename"),
                on(|s: &mut Rename, open: bool| s.open = open),
                |ui| {
                    ui.keyed("name", |ui| {
                        ui.text_input(
                            "Name",
                            &state.name,
                            on(|s: &mut Rename, name: String| s.name = name),
                        );
                    });
                },
            );
        },
    );
    let name = app
        .context
        .find(&["$dialog:rename", "$panel", "name"])
        .unwrap();
    app.context.action(name, Action::Focus);
    // The input method is composing: Escape is its to cancel.
    app.context.event(Event::Text(TextEdit::Preedit {
        text: "ni".into(),
        selection: None,
    }));
    assert!(key(&mut app.context, Key::Escape));
    app.frame();
    assert!(!app.context.composing_text());
    assert!(app.state().open);
    key(&mut app.context, Key::Escape);
    app.frame();
    assert!(!app.state().open);
}

#[test]
fn a_double_press_takes_the_word_of_a_field_and_a_triple_press_all_of_it() {
    let mut app = Driven::new(
        ROOT,
        City {
            text: "alpha beta gamma".into(),
        },
        |state: &City, ui: &mut Ui<'_, Msg<City>>| {
            ui.keyed("city", |ui| {
                ui.text_input(
                    "City",
                    &state.text,
                    on(|s: &mut City, text: String| s.text = text),
                );
            });
            ui.keyed("password", |ui| {
                ui.text_input(
                    TextInput::new("Password").password(),
                    &state.text,
                    on(|s: &mut City, text: String| s.text = text),
                );
            });
        },
    );
    // A press inside the second word, as a share of the text's width.
    let over_beta = |app: &Driven<City>, key: &str| {
        let id = app.context.find(&[key]).unwrap();
        let bounds = app.context.node(id).unwrap().bounds;
        let primitives = &app.context.scene().primitives;
        let (rect, style, text) = primitives
            .iter()
            .find_map(|primitive| match primitive {
                Primitive::StyledText {
                    rect, style, text, ..
                } if rect.y >= bounds.y && rect.y < bounds.y + bounds.height => {
                    Some((*rect, style.clone(), text.clone()))
                }
                _ => None,
            })
            .unwrap();
        let width = MonospaceMeasurer.measure_styled(&text, &style, None).width;
        Point {
            x: rect.x + width * 7.5 / 16.0,
            y: bounds.y + bounds.height / 2.0,
        }
    };
    let press = |context: &mut Context, at: Point| {
        context.event(Event::pointer_moved(at));
        context.event(Event::pointer_down());
        context.event(Event::pointer_up());
    };

    let at = over_beta(&app, "city");
    press(&mut app.context, at);
    assert_eq!(app.context.selected_text(), Some(""));
    app.frame();
    press(&mut app.context, at);
    assert_eq!(app.context.selected_text(), Some("beta"));
    app.frame();
    press(&mut app.context, at);
    assert_eq!(app.context.selected_text(), Some("alpha beta gamma"));

    // A password gives no word away: a double press takes all of it, which
    // typing then replaces.
    app.context.set_now(Duration::from_secs(2));
    let at = over_beta(&app, "password");
    press(&mut app.context, at);
    press(&mut app.context, at);
    app.context.event(Event::Text(TextEdit::Insert("x".into())));
    app.frame();
    assert_eq!(app.state().text, "x");
}

#[test]
fn a_press_while_composing_lands_on_the_character_under_the_pointer() {
    let mut app = pair();
    app.state_mut().first = "abcdefgh".into();
    app.frame();
    let first = app.context.find(&["first"]).unwrap();
    app.context.action(first, Action::Focus);
    let caret_at = |app: &mut Driven<Pair>, byte: usize| {
        app.context.event(Event::Text(TextEdit::Select {
            anchor: byte,
            cursor: byte,
        }));
        app.frame();
        app.context.ime_cursor_rect().unwrap()
    };
    let target = caret_at(&mut app, 6);
    let start = caret_at(&mut app, 1);
    let advance = (target.x - start.x) / 5.0;
    app.context.event(Event::Text(TextEdit::Preedit {
        text: "XY".into(),
        selection: None,
    }));
    app.frame();
    // What was at offset six is two composed characters further right.
    app.context.event(Event::pointer_moved(Point {
        x: target.x + 2.0 * advance,
        y: target.y + target.height / 2.0,
    }));
    app.context.event(Event::pointer_down());
    app.context.event(Event::pointer_up());
    app.frame();
    app.context.event(Event::Text(TextEdit::Insert("|".into())));
    app.frame();
    assert_eq!(app.state().first, "abcdef|gh");
}

#[test]
fn a_character_the_application_refuses_leaves_the_caret_where_it_was() {
    let mut app = Driven::new(
        ROOT,
        String::from("1234"),
        |value: &String, ui: &mut Ui<'_, Msg<String>>| {
            ui.keyed("digits", |ui| {
                ui.text_input(
                    "Digits",
                    value,
                    on(|s: &mut String, text: String| {
                        if text.chars().all(|c| c.is_ascii_digit()) {
                            *s = text;
                        }
                    }),
                );
            });
        },
    );
    app.frame();
    let field = app.context.find(&["digits"]).unwrap();
    app.context.action(field, Action::Focus);
    app.context.event(Event::Text(TextEdit::Select {
        anchor: 2,
        cursor: 2,
    }));
    for typed in ["x", "y"] {
        app.context
            .event(Event::Text(TextEdit::Insert(typed.into())));
    }
    app.frame();
    app.context.event(Event::Text(TextEdit::Insert("5".into())));
    app.frame();
    assert_eq!(app.state(), "12534");
}
