//! Keys that come faster than the frames, as a barcode scanner types them or
//! anyone while a frame takes long: each one goes to what the key before it
//! led to, as it does with a frame between them.

mod support;

use glassmere_core::app::Action as Message;
use glassmere_core::{
    Action, Autocomplete, Button, Command, CommandPalette, Context, Date, DateRange, DialogOptions,
    Event, Key, Menu, MenuEntry, Modifiers, NumberOptions, Style, Tab, TextEdit, TextInput, Time,
    TouchPhase, Ui, suggest,
};
use glassmere_scene::{Point, Size};
use glassmere_widgets::{DatePicker, RangeCalendar, UiWidgets};
use std::mem::take;
use support::{Driven, act, center, click, key, on, types};

const CITIES: [&str; 5] = ["Amsterdam", "Berlin", "Bern", "Bergen", "Brno"];
const COMMANDS: [&str; 4] = ["Copy file", "Move line", "Move file", "Copy line"];

#[derive(Default)]
struct Page {
    code: String,
    amount: f64,
    city: String,
    dialog: bool,
    reason: String,
    palette: bool,
    query: String,
    due: Option<Date>,
    day: Option<Date>,
    /// A day of the month that the calendar of `day` shows.
    month: Option<Date>,
    span: Option<DateRange>,
    leaves: Option<Time>,
    size: usize,
    tab: usize,
    /// What the widgets sent, but for what is typed.
    sent: Vec<String>,
}

fn says(what: &'static str) -> Message<Page> {
    act(move |page: &mut Page| page.sent.push(what.to_owned()))
}

fn page(page: &Page, ui: &mut Ui<'_, Message<Page>>) {
    ui.keyed("code", |ui| {
        let scan = act(|page: &mut Page| {
            let code = take(&mut page.code);
            page.sent.push(code);
        });
        ui.text_input(
            TextInput::new("Code").on_submit(scan),
            &page.code,
            on(|page: &mut Page, code: String| page.code = code),
        );
    });
    ui.keyed("amount", |ui| {
        ui.number_input(
            "Amount",
            page.amount,
            NumberOptions::default().range(0.0, 100.0),
            on(|page: &mut Page, amount: f64| {
                page.amount = amount;
                page.sent.push(amount.to_string());
            }),
        );
    });
    ui.keyed("city", |ui| {
        ui.autocomplete_with(
            "City",
            &page.city,
            &suggest(&page.city, &CITIES, 8),
            on(|page: &mut Page, city: String| page.city = city),
            Autocomplete::new().on_submit(act(|page: &mut Page| {
                page.sent.push(page.city.clone());
            })),
        );
    });
    dates(page, ui);
    files(ui);
    ui.keyed("size", |ui| {
        ui.combo_box(
            "Size",
            page.size,
            &["S", "M", "L", "XL"],
            on(|page: &mut Page, size| page.size = size),
        );
    });
    ui.keyed("tabs", |ui| {
        let tabs = ["One", "Two", "Three"].map(Tab::new);
        let show = on(|page: &mut Page, tab| page.tab = tab);
        ui.tabs(page.tab, &tabs, show, |ui, _| {
            ui.keyed("inside", |ui| {
                ui.button(Button::new("Inside").on_click(says("inside")));
            });
        });
    });
    ui.keyed("remove", |ui| {
        ui.button(Button::new("Remove…").on_click(act(|page: &mut Page| page.dialog = true)));
    });
    ui.dialog(
        "dialog",
        page.dialog,
        DialogOptions::new("Remove it?"),
        on(|page: &mut Page, open: bool| page.dialog = open),
        |ui| {
            ui.keyed("remove", |ui| {
                ui.button(Button::new("Remove").on_click(says("removed")));
            });
            ui.keyed("reason", |ui| {
                ui.autocomplete(
                    "Reason",
                    &page.reason,
                    &suggest(&page.reason, &["Moved away", "Closed"], 8),
                    on(|page: &mut Page, reason: String| page.reason = reason),
                );
            });
        },
    );
    let commands = COMMANDS.map(|label| Command::with_id(label, label, None));
    ui.keyed("palette", |ui| {
        ui.command_palette(
            page.palette,
            &page.query,
            &commands,
            CommandPalette::new(on(|page: &mut Page, query: String| page.query = query))
                .on_open(on(|page: &mut Page, open: bool| page.palette = open))
                .on_pick(on(|page: &mut Page, index: usize| {
                    page.sent.push(COMMANDS[index].to_owned());
                })),
        );
    });
}

fn dates(page: &Page, ui: &mut Ui<'_, Message<Page>>) {
    let today = Date::new(2026, 12, 24).unwrap();
    ui.keyed("due", |ui| {
        ui.date_picker(
            DatePicker::new("Due").today(today),
            page.due,
            on(|page: &mut Page, due| page.due = Some(due)),
        );
    });
    ui.keyed("leaves", |ui| {
        ui.time_input(
            "Leaves",
            page.leaves,
            on(|page: &mut Page, leaves| page.leaves = leaves),
        );
    });
    ui.keyed("day", |ui| {
        ui.calendar_month(
            "Day",
            page.day.or(Some(today)),
            page.month.unwrap_or(today),
            on(|page: &mut Page, day: Date| {
                page.day = Some(day);
                page.sent.push(format!("day {}", day.day));
            }),
            on(|page: &mut Page, month| page.month = Some(month)),
        );
    });
    ui.keyed("span", |ui| {
        ui.range_calendar(
            RangeCalendar::new("Span").today(today),
            page.span,
            on(|page: &mut Page, span| page.span = Some(span)),
        );
    });
}

/// Buttons and menus of the same commands, one with a submenu and one around a
/// button.
fn files(ui: &mut Ui<'_, Message<Page>>) {
    ui.keyed("files", |ui| {
        let files = ["a.txt", "b.txt"].map(|name| Command::with_id(name, name, None));
        for (file, picked) in files.iter().zip(["a.txt", "b.txt"]) {
            ui.keyed(picked, |ui| ui.command_button(file, says(picked)));
        }
        let files = files.map(MenuEntry::Command);
        let recent = MenuEntry::submenu("Recent", files.clone());
        ui.keyed("menu", |ui| ui.command_menu("File", &Menu::new([recent])));
        let open = Menu::new(files);
        ui.keyed("open", |ui| ui.command_menu("Open", &open));
        ui.keyed("area", |ui| {
            ui.command_context_menu(&open, Style::default(), |ui| {
                ui.keyed("new", |ui| {
                    ui.button(Button::new("New").on_click(says("new")));
                });
            });
        });
    });
}

/// Frames until nothing asks for another.
fn settle(driven: &mut Driven<Page>) {
    for _ in 0..40 {
        driven.frame();
        if !driven.context.animating() {
            return;
        }
    }
    panic!("the page does not come to rest");
}

/// The page after `keys` have gone to the widget at `path`, or to what has
/// the keyboard without one: one after the other, then all within one frame.
fn typed(state: fn() -> Page, path: &[&str], keys: &str) -> [Driven<Page>; 2] {
    [true, false].map(|paced| {
        let mut driven = Driven::new(Size::new(600.0, 600.0), state(), page);
        settle(&mut driven);
        if !path.is_empty() {
            let target = driven.context.find(path).unwrap();
            driven.context.action(target, Action::Focus);
            settle(&mut driven);
        }
        for key in keys.chars() {
            types(&mut driven.context, key.encode_utf8(&mut [0; 4]));
            if paced {
                settle(&mut driven);
            }
        }
        settle(&mut driven);
        driven
    })
}

/// As a barcode scanner does with one code after the other.
#[test]
fn each_line_typed_into_a_field_is_submitted_by_its_own_enter() {
    for driven in typed(Page::default, &["code"], "A 1⏎B 2⏎C 3⏎D") {
        assert_eq!(driven.state().sent, ["A 1", "B 2", "C 3"]);
        assert_eq!(driven.state().code, "D");
    }
}

/// So that what a key means is decided by what has the keyboard then.
#[test]
fn a_host_can_wait_for_the_input_before_a_key() {
    let mut driven = Driven::new(Size::new(600.0, 600.0), Page::default(), page);
    settle(&mut driven);
    let code = driven.context.find(&["code"]).unwrap();
    driven.context.action(code, Action::Focus);
    settle(&mut driven);
    let letter = Event::Text(TextEdit::Insert("x".into()));
    types(&mut driven.context, "A");
    assert!(!driven.context.event_waits(&letter), "it is more text");
    types(&mut driven.context, "⏎⇥");
    let mut turns = 0;
    while driven.context.event_waits(&letter) {
        driven.frame();
        turns += 1;
    }
    let amount = driven.context.find(&["amount", "$field"]);
    assert_eq!((driven.context.focused(), turns), (amount, 2));
    assert_eq!(driven.state().sent, ["A"]);
}

/// Assistive technology moves the keyboard, and Down is asked about with
/// nothing more to come.
#[test]
fn a_host_waits_for_no_suggestions_that_will_not_come() {
    let down = Event::KeyDown {
        key: Key::ArrowDown,
        modifiers: Modifiers::default(),
        repeat: false,
    };
    for field in ["leaves", "city"] {
        let state = Page {
            city: "Nowhere".to_owned(),
            ..Page::default()
        };
        let mut driven = Driven::new(Size::new(600.0, 600.0), state, page);
        settle(&mut driven);
        let id = driven.context.find(&[field]).unwrap();
        driven.context.action(id, Action::Focus);
        settle(&mut driven);
        assert!(!driven.context.event_waits(&down), "{field}");
    }
}

fn tap(context: &mut Context, position: Point) {
    for phase in [TouchPhase::Started, TouchPhase::Ended] {
        context.event(Event::Touch {
            id: 1,
            phase,
            position,
            force: None,
            pen: None,
        });
    }
}

/// Both are right of the text, so they put the caret at its end.
#[test]
fn a_press_into_a_field_goes_by_the_text_typed_before_it() {
    for (press, paced) in [(click as fn(&mut _, _), true), (click, false), (tap, false)] {
        let mut driven = Driven::new(Size::new(600.0, 600.0), Page::default(), page);
        settle(&mut driven);
        let code = driven.context.find(&["code"]).unwrap();
        driven.context.action(code, Action::Focus);
        types(&mut driven.context, "ab");
        if paced {
            settle(&mut driven);
        }
        let middle = center(&driven.context, &["code"]);
        press(&mut driven.context, middle);
        types(&mut driven.context, "c");
        settle(&mut driven);
        assert_eq!(driven.state().code, "abc");
    }
}

/// The buttons beside it leave the keyboard with the field.
#[test]
fn what_is_typed_after_a_step_button_of_a_number_goes_on_from_the_number() {
    for (press, paced) in [(click as fn(&mut _, _), true), (click, false), (tap, false)] {
        let mut driven = Driven::new(Size::new(600.0, 600.0), Page::default(), page);
        settle(&mut driven);
        let more = center(&driven.context, &["amount", "$more"]);
        press(&mut driven.context, more);
        if paced {
            settle(&mut driven);
        }
        types(&mut driven.context, "7⏎");
        settle(&mut driven);
        assert_eq!(driven.state().sent, ["1", "17"], "{paced}");
    }
}

#[test]
fn what_is_typed_after_the_enter_of_a_number_goes_on_from_the_number() {
    for driven in typed(Page::default, &["amount", "$field"], "⌫5⏎7⏎") {
        assert_eq!(driven.state().sent, ["5", "57"]);
    }
}

#[test]
fn what_is_typed_after_the_steps_of_a_number_goes_on_from_the_number() {
    for driven in typed(Page::default, &["amount", "$field"], "↑↑↑7⏎") {
        assert_eq!(driven.state().sent.last().unwrap(), "37");
    }
    // The first one has nowhere to go.
    for driven in typed(Page::default, &["amount", "$field"], "↓↑") {
        assert_eq!(driven.state().sent, ["1"]);
    }
}

#[test]
fn an_arrow_after_typed_text_goes_to_the_suggestions_for_it() {
    for driven in typed(Page::default, &["city"], "Ber↓↓⏎⏎") {
        assert_eq!(driven.state().sent, ["Bern"]);
    }
    // Without any it has nothing to wait for.
    for driven in typed(Page::default, &["city"], "x↓⏎") {
        assert_eq!(driven.state().sent, ["x"]);
    }
}

#[test]
fn an_arrow_after_typed_text_goes_to_the_commands_for_it() {
    let open = || Page {
        palette: true,
        ..Page::default()
    };
    for driven in typed(open, &[], "Mo↓⏎") {
        assert_eq!(driven.state().sent, ["Move file"]);
    }
}

#[test]
fn enter_on_the_heading_of_a_submenu_opens_it_before_the_menu_is_on_screen() {
    for driven in typed(Page::default, &["menu"], "↓⏎↓⏎") {
        assert_eq!(driven.state().sent, ["b.txt"]);
    }
}

#[test]
fn each_command_picked_from_a_menu_runs() {
    for driven in typed(Page::default, &["open"], "↓⏎↓↓⏎↓⏎") {
        assert_eq!(driven.state().sent, ["a.txt", "b.txt", "a.txt"]);
    }
}

/// It runs with the declaration after the pick, and still comes first.
#[test]
fn a_command_picked_from_a_menu_runs_before_what_comes_after_it() {
    for driven in typed(Page::default, &["open"], "↓⏎⇥⏎") {
        assert_eq!(driven.state().sent, ["a.txt", "new"]);
    }
    let presses: [fn(&mut Context, Point); 3] = [click, tap, |context, _| types(context, "⏎")];
    for (press, paced) in presses
        .into_iter()
        .flat_map(|press| [(press, true), (press, false)])
    {
        let mut driven = Driven::new(Size::new(600.0, 1600.0), Page::default(), page);
        settle(&mut driven);
        let new = driven.context.find(&["area", "new"]).unwrap();
        driven.context.action(new, Action::Focus);
        let new = center(&driven.context, &["area", "new"]);
        driven.context.event(Event::ContextMenu(new));
        settle(&mut driven);
        types(&mut driven.context, "↓⏎");
        if paced {
            settle(&mut driven);
        }
        press(&mut driven.context, new);
        settle(&mut driven);
        assert_eq!(driven.state().sent, ["a.txt", "new"], "{paced}");
    }
}

#[test]
fn tab_after_an_arrow_in_a_tab_strip_goes_into_the_panel() {
    for driven in typed(Page::default, &["tabs", "$strip", "0"], "→→⇥⏎") {
        assert_eq!(driven.state().tab, 2);
        assert_eq!(driven.state().sent, ["inside"]);
    }
}

#[test]
fn a_list_that_opens_again_after_a_pick_shows_what_was_picked() {
    for driven in typed(Page::default, &["size"], "↓↓⏎↓↓⏎") {
        assert_eq!(driven.state().size, 2);
    }
}

#[test]
fn the_keys_after_the_one_that_opens_a_calendar_move_in_it() {
    for driven in typed(Page::default, &["due"], "⏎→→↓⏎") {
        assert_eq!(driven.state().due, Date::new(2027, 1, 2));
    }
    // Escape needs no calendar to close it.
    for driven in typed(Page::default, &["due"], "⏎⎋→⏎") {
        assert_eq!(driven.state().due, None);
        assert!(driven.context.find(&["due", "$popup"]).is_some());
    }
}

/// Not on the one that the closed one was on.
#[test]
fn a_calendar_that_opens_again_starts_on_the_day_it_would_with_a_frame_between() {
    for (keys, day) in [("⏎→⎋⏎⏎", 24), ("⏎→⏎⏎→⏎", 26)] {
        for driven in typed(Page::default, &["due"], keys) {
            assert_eq!(driven.state().due, Date::new(2026, 12, day), "{keys}");
        }
    }
}

#[test]
fn keys_after_a_pick_in_a_calendar_go_on_from_it() {
    let december = |from, to| {
        let day = |day| Date::new(2026, 12, day).unwrap();
        Some(DateRange::new(day(from), day(to)))
    };
    for (keys, then, span) in [
        ("⏎⏎→", "⏎⏎", december(25, 25)),
        ("⏎⏎⏎", "→⏎", december(24, 25)),
    ] {
        for mut driven in typed(Page::default, &["span", "$grid"], keys) {
            types(&mut driven.context, then);
            settle(&mut driven);
            assert_eq!(driven.state().span, span, "{keys}");
        }
    }
}

#[test]
fn a_calendar_sends_what_is_picked_and_each_month_it_asks_for() {
    let january = Date::new(2027, 1, 1);
    for (keys, day, month) in [
        ("↓↓⏎", Date::new(2027, 1, 7), january),
        ("⏎↓↓", Date::new(2026, 12, 24), january),
        ("↓↓↑", None, Date::new(2026, 12, 1)),
    ] {
        for driven in typed(Page::default, &["day", "$grid"], keys) {
            let state = driven.state();
            assert_eq!((state.day, state.month), (day, month), "{keys}");
        }
    }
}

const NEXT: &[&str] = &["$header", "$next"];
const PREVIOUS: &[&str] = &["$header", "$previous"];

/// The page after `parts` of `calendar` were pressed: one after the other,
/// then all within one frame, with the mouse and with a finger.
fn pressed(calendar: &str, parts: &[&[&str]]) -> [Driven<Page>; 3] {
    [(click as fn(&mut _, _), true), (click, false), (tap, false)].map(|(press, paced)| {
        let mut driven = Driven::new(Size::new(600.0, 1600.0), Page::default(), page);
        settle(&mut driven);
        for part in parts {
            let middle = center(&driven.context, &[&[calendar], *part].concat());
            press(&mut driven.context, middle);
            if paced {
                settle(&mut driven);
            }
        }
        settle(&mut driven);
        driven
    })
}

#[test]
fn each_press_on_an_arrow_of_a_calendar_turns_it() {
    for (parts, month) in [
        (&[NEXT, NEXT][..], Date::new(2027, 2, 1)),
        (&[NEXT, PREVIOUS], Date::new(2026, 12, 1)),
        (&[NEXT, PREVIOUS, NEXT], Date::new(2027, 1, 1)),
    ] {
        for driven in pressed("day", parts) {
            assert_eq!(driven.state().month, month, "{parts:?}");
        }
    }
}

/// An application may switch each day on and off.
#[test]
fn each_day_pressed_within_a_frame_is_sent() {
    let days: [&[&str]; 2] = [&["$grid", "w2", "d2"], &["$grid", "w2", "d4"]];
    for driven in pressed("day", &days) {
        assert_eq!(driven.state().sent, ["day 16", "day 18"]);
    }
}

#[test]
fn a_day_and_a_month_pressed_within_a_frame_are_both_sent() {
    let january = Date::new(2027, 1, 1);
    let day: &[&str] = &["$grid", "w2", "d2"];
    for driven in pressed("day", &[day, NEXT]) {
        let state = driven.state();
        assert_eq!((state.day, state.month), (Date::new(2026, 12, 16), january));
    }
    // It is the day that was on screen when it was pressed.
    let days = [(2027, 1, 13), (2026, 12, 16), (2026, 12, 16)];
    for (driven, (year, month, day_of)) in pressed("day", &[NEXT, day]).iter().zip(days) {
        let state = driven.state();
        let picked = Date::new(year, month, day_of);
        assert_eq!((state.day, state.month), (picked, january));
    }
}

#[test]
fn keys_and_presses_on_the_arrows_of_a_calendar_go_on_from_each_other() {
    for paced in [true, false] {
        let mut driven = Driven::new(Size::new(600.0, 1600.0), Page::default(), page);
        settle(&mut driven);
        let next = center(&driven.context, &["day", "$header", "$next"]);
        let page_down = |context: &mut Context| key(context, Key::PageDown);
        let steps: [&dyn Fn(&mut Context); 5] = [
            &|context| click(context, next),
            &page_down,
            &|context| click(context, next),
            &|context| types(context, "→"),
            &|context| types(context, "⏎"),
        ];
        for step in steps {
            step(&mut driven.context);
            if paced {
                settle(&mut driven);
            }
        }
        settle(&mut driven);
        let state = driven.state();
        assert_eq!(state.month, Date::new(2027, 3, 1), "{paced}");
        assert_eq!(state.day, Date::new(2027, 3, 25), "{paced}");
    }
}

/// The third press begins another range, which would take the place of it.
#[test]
fn a_range_is_sent_when_another_is_begun_within_the_frame() {
    let days: [&[&str]; 3] = [
        &["$grid", "w1", "d0"],
        &["$grid", "w1", "d3"],
        &["$grid", "w2", "d2"],
    ];
    let december = |day| Date::new(2026, 12, day).unwrap();
    for driven in pressed("span", &days) {
        let span = DateRange::new(december(7), december(10));
        assert_eq!(driven.state().span, Some(span));
        let grid = driven.context.find(&["span", "$grid"]).unwrap();
        let value = driven.context.node(grid).unwrap().value.unwrap();
        assert!(value.contains("2026-12-16"), "{value}");
    }
}

/// It has its times only while it has the keyboard.
#[test]
fn down_right_after_the_tab_into_a_time_field_lists_the_times() {
    for driven in typed(Page::default, &["due"], "⇥↓⏎") {
        assert_eq!(driven.state().leaves, Time::new(0, 0, 0));
    }
}

#[test]
fn escape_after_typed_text_closes_the_suggestions_for_it_and_not_the_dialog() {
    let open = || Page {
        dialog: true,
        ..Page::default()
    };
    let reason = ["$dialog:dialog", "$panel", "reason"];
    for driven in typed(open, &reason, "M⎋") {
        assert!(driven.state().dialog);
        let list = [&reason[..], &["$popup"]].concat();
        assert_eq!(driven.context.find(&list), None);
    }
}

#[test]
fn a_key_after_the_escape_of_a_dialog_is_not_for_the_dialog() {
    let open = || Page {
        dialog: true,
        ..Page::default()
    };
    for driven in typed(open, &[], "⎋⏎") {
        assert_eq!(driven.state().sent, [""; 0]);
    }
}
