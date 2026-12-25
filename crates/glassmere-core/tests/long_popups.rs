//! A menu or list of thousands of items has only the rows in view in the tree,
//! and works as one that has them all.
mod support;

use glassmere_core::app::Action as Message;
use glassmere_core::{
    Action, Command, Context, DiagnosticKind, Event, Key, Menu, MenuEntry, MenuItem, NodeId,
    NodeSnapshot, Role, Style, TextEdit, TouchPhase, Ui,
};
use glassmere_scene::{Point, Size};
use std::time::Duration;
use support::{Driven, act, center, key, on};

const WINDOW: Size = Size::new(500.0, 400.0);
const ITEMS: usize = 5000;

#[derive(Default)]
struct Page {
    items: usize,
    text: String,
    sent: Vec<String>,
}

fn label(index: usize) -> String {
    format!("Item {index}")
}

fn picked() -> impl Fn(usize) -> Message<Page> + 'static {
    on(|page: &mut Page, index: usize| page.sent.push(label(index)))
}

/// One of each: a menu, a list, a context menu, suggestions and a menu of
/// commands whose last entry is a submenu.
fn page(page: &Page, ui: &mut Ui<'_, Message<Page>>) {
    let labels: Vec<String> = (0..page.items).map(label).collect();
    let items: Vec<MenuItem> = labels.iter().map(MenuItem::new).collect();
    ui.keyed("menu", |ui| {
        ui.menu("Menu", &items, picked());
    });
    ui.keyed("list", |ui| {
        let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
        ui.combo_box("List", 0, &labels, picked());
    });
    ui.keyed("area", |ui| {
        ui.context_menu(&items, Style::default(), picked(), |ui| ui.label("Area"));
    });
    ui.keyed("field", |ui| {
        let typed = on(|page: &mut Page, text: String| page.text = text);
        ui.autocomplete("Field", &page.text, &labels, typed);
    });
    ui.keyed("commands", |ui| {
        let command = |text: &String| Command::with_id(text.clone(), text.clone(), None);
        let entries = labels.iter().map(|text| MenuEntry::Command(command(text)));
        let more = MenuEntry::submenu("More", labels.iter().map(command).map(MenuEntry::Command));
        ui.command_menu("Commands", &Menu::new(entries.chain([more])));
    });
    ui.keyed("last", |ui| {
        let last = Command::with_id(label(page.items - 1), "Last", None);
        ui.command_button(&last, act(|page: &mut Page| page.sent.push("last".into())));
    });
}

const KINDS: [&str; 5] = ["menu", "list", "area", "field", "commands"];

fn driven(items: usize) -> Driven<Page> {
    let state = Page {
        items,
        ..Page::default()
    };
    let mut driven = Driven::new(WINDOW, state, page);
    driven.context.set_diagnostics(true);
    driven
}

/// Opens the popup of `kind` and declares it.
fn open(driven: &mut Driven<Page>, kind: &str) {
    let at = center(&driven.context, &[kind]);
    match kind {
        "area" => {
            driven.context.event(Event::ContextMenu(at));
        }
        "field" => {
            driven.context.event(Event::pointer_moved(at));
            driven.context.event(Event::pointer_down());
            driven.context.event(Event::pointer_up());
            driven.frame();
            driven
                .context
                .event(Event::Text(TextEdit::Insert("I".into())));
        }
        _ => {
            let owner = driven.context.find(&[kind]).unwrap();
            assert!(driven.context.action(owner, Action::Expand));
        }
    }
    driven.frame();
    driven.frame();
}

fn panel(context: &Context, kind: &str) -> NodeSnapshot {
    context
        .node(context.find(&[kind, "$popup"]).unwrap())
        .unwrap()
}

/// The rows of `panel` that are in the tree, from the top.
fn rows(context: &Context, panel: &NodeSnapshot) -> Vec<NodeSnapshot> {
    let rows = panel.children.iter().map(|id| context.node(*id).unwrap());
    rows.filter(|row| matches!(row.semantics.role, Role::MenuItem | Role::Option))
        .collect()
}

/// Checks that wherever `panel` is not between two rows there is the row that
/// belongs there.
fn assert_filled(context: &Context, panel: &NodeSnapshot) {
    let scroll = panel.scroll.unwrap();
    let rows = rows(context, panel);
    let mut y = panel.bounds.y + 5.0;
    while y < panel.bounds.y + panel.bounds.height - 5.0 {
        let into = y - panel.bounds.y - 4.0 + scroll.offset;
        let index = (into / 34.0) as usize;
        if into % 34.0 < 32.0 && index < ITEMS {
            let at = Point {
                x: panel.bounds.x + 20.0,
                y,
            };
            let hit = context.hit_test(at).and_then(|id| context.node(id));
            let hit = hit.map(|node| node.semantics.label);
            assert_eq!(hit, Some(label(index)), "{y} of {} rows", rows.len());
        }
        y += 3.0;
    }
}

#[test]
fn only_the_rows_in_view_are_declared() {
    for kind in KINDS {
        let mut driven = driven(ITEMS);
        open(&mut driven, kind);
        let context = &driven.context;
        let panel = panel(context, kind);
        let shown = rows(context, &panel).len();
        assert!((5..40).contains(&shown), "{kind}: {shown} rows");
        // It scrolls as far as with every row in it.
        let count = ITEMS + usize::from(kind == "commands");
        let all = count as f32 * 34.0 + 6.0;
        assert_eq!(
            panel.scroll.unwrap().maximum,
            all - panel.bounds.height,
            "{kind}"
        );
        assert_filled(context, &panel);
        let huge = |entry: &&glassmere_core::FrameDiagnostic| {
            matches!(
                entry.kind,
                DiagnosticKind::HugeCollection | DiagnosticKind::UnstableIds
            )
        };
        assert_eq!(
            context.diagnostics().iter().filter(huge).count(),
            0,
            "{kind}"
        );
    }
}

#[test]
fn a_scrolled_menu_has_the_rows_it_came_to() {
    for kind in KINDS {
        let mut driven = driven(ITEMS);
        open(&mut driven, kind);
        let at = center(&driven.context, &[kind, "$popup"]);
        driven.context.event(Event::pointer_moved(at));
        for step in [
            30.0, 30.0, 30.0, 700.0, 5.0, 90_000.0, -40.0, 1e6, -300.0, -680.0,
        ] {
            // A step a frame for a while, which is not a view with unstable
            // keys. The last is of 20 rows, all of them others each time.
            for _ in 0..12 {
                driven.context.event(Event::scroll(0.0, step));
                driven.frame();
                assert_filled(&driven.context, &panel(&driven.context, kind));
            }
        }
        let unstable = driven.context.diagnostics();
        let unstable = unstable
            .iter()
            .filter(|entry| entry.kind == DiagnosticKind::UnstableIds);
        assert_eq!(unstable.count(), 0, "{kind}");
    }
}

#[test]
fn a_row_far_down_is_picked_with_the_keys_and_the_pointer() {
    for kind in KINDS {
        let mut driven = driven(ITEMS);
        open(&mut driven, kind);
        let end = if kind == "field" {
            Key::ArrowUp
        } else {
            Key::End
        };
        // The last entry of the commands is the submenu, so one row up.
        let keys = if kind == "commands" {
            vec![end, Key::ArrowUp]
        } else {
            vec![end]
        };
        for press in keys {
            key(&mut driven.context, press);
            driven.frame();
        }
        let panel = panel(&driven.context, kind);
        assert_filled(&driven.context, &panel);
        key(&mut driven.context, Key::Enter);
        driven.frame();
        driven.frame();
        let last = label(ITEMS - 1);
        match kind {
            "field" => assert_eq!(driven.state().text, last),
            "commands" => assert_eq!(driven.state().sent, ["last"]),
            _ => assert_eq!(driven.state().sent, [last], "{kind}"),
        }
    }
}

/// What assistive technology is told of `row`: its name and its place.
fn told(context: &Context, row: NodeId) -> (String, Option<(usize, usize)>) {
    let row = context.node(row).unwrap();
    let place = row.collection.map(|place| (place.index, place.total));
    (row.semantics.label, place)
}

#[test]
fn assistive_technology_is_told_where_a_row_is_among_all_of_them() {
    for kind in ["menu", "list", "area", "field"] {
        let mut driven = driven(ITEMS);
        open(&mut driven, kind);
        for _ in 0..3 {
            key(&mut driven.context, Key::ArrowUp);
            driven.frame();
        }
        let context = &driven.context;
        let owner = context.node(context.find(&[kind]).unwrap()).unwrap();
        let row = owner.active_descendant.expect("the highlighted row");
        let (name, place) = told(context, row);
        let index: usize = name.strip_prefix("Item ").unwrap().parse().unwrap();
        assert!(index > ITEMS - 5, "{kind}: {name}");
        assert_eq!(place, Some((index, ITEMS)), "{kind}");
    }
    // So is one of few, which are all in the tree.
    let mut driven = driven(20);
    open(&mut driven, "menu");
    let panel = panel(&driven.context, "menu");
    let rows = rows(&driven.context, &panel);
    let places = rows.iter().map(|row| told(&driven.context, row.id));
    assert!(places.eq((0..20).map(|index| (label(index), Some((index, 20))))));
}

#[test]
fn a_place_does_not_count_the_separators() {
    let items: Vec<MenuItem> = (0..600)
        .map(|index| match index % 3 {
            0 => MenuItem::separator(),
            _ => MenuItem::new(label(index)),
        })
        .collect();
    let mut driven = Driven::new(WINDOW, (), move |(), ui| {
        ui.keyed("menu", |ui| {
            ui.menu("Menu", &items, |_| act(|&mut ()| {}));
        });
    });
    let owner = driven.context.find(&["menu"]).unwrap();
    driven.context.action(owner, Action::Expand);
    driven.frame();
    key(&mut driven.context, Key::End);
    driven.frame();
    let owner = driven.context.node(owner).unwrap();
    let last = told(&driven.context, owner.active_descendant.unwrap());
    assert_eq!(last, (label(599), Some((399, 400))));
}

#[test]
fn a_menu_with_a_hundred_items_has_them_all_in_the_tree() {
    for (items, all) in [(100, true), (101, false)] {
        let mut driven = driven(items);
        open(&mut driven, "menu");
        let panel = panel(&driven.context, "menu");
        let shown = rows(&driven.context, &panel).len();
        assert_eq!(shown == items, all, "{shown} rows of {items}");
    }
}

#[test]
fn a_submenu_stays_open_when_its_row_is_scrolled_out_of_view() {
    let mut driven = driven(ITEMS);
    open(&mut driven, "commands");
    key(&mut driven.context, Key::End);
    driven.frame();
    key(&mut driven.context, Key::ArrowRight);
    driven.frame();
    driven.frame();
    let last = ITEMS.to_string();
    let submenu = ["commands", "$popup", &last, "$popup"];
    assert!(driven.context.find(&submenu).is_some());
    let outer = panel(&driven.context, "commands");
    driven.context.event(Event::pointer_moved(Point {
        x: outer.bounds.x + 20.0,
        y: 200.0,
    }));
    for _ in 0..5 {
        driven.context.event(Event::scroll(0.0, -2000.0));
        driven.frame();
        assert!(driven.context.find(&submenu).is_some());
        assert_filled(&driven.context, &panel(&driven.context, "commands"));
    }
}

#[test]
fn keys_that_come_in_one_frame_open_the_submenu_of_a_row_far_down() {
    for open_with in [Key::Enter, Key::ArrowRight, Key::Space] {
        let mut driven = driven(ITEMS);
        open(&mut driven, "commands");
        key(&mut driven.context, Key::End);
        key(&mut driven.context, open_with);
        for _ in 0..3 {
            driven.frame();
        }
        let last = ITEMS.to_string();
        let submenu = driven
            .context
            .find(&["commands", "$popup", &last, "$popup"]);
        assert!(submenu.is_some(), "{open_with:?}");
    }
}

/// The commands with their submenu open, the point of a row in view of the
/// outer menu, and the submenu's place in the tree.
fn beside_a_submenu(items: usize) -> (Driven<Page>, Point, [String; 4]) {
    let mut driven = driven(items);
    open(&mut driven, "commands");
    for press in [Key::End, Key::ArrowRight] {
        key(&mut driven.context, press);
        driven.frame();
    }
    driven.frame();
    let outer = panel(&driven.context, "commands");
    let submenu = ["commands", "$popup", &items.to_string(), "$popup"].map(String::from);
    let row = Point {
        x: outer.bounds.x + 20.0,
        y: 200.0,
    };
    (driven, row, submenu)
}

fn is_open(driven: &Driven<Page>, path: &[String; 4]) -> bool {
    let path = path.each_ref().map(String::as_str);
    driven.context.find(&path).is_some()
}

fn wait(driven: &mut Driven<Page>, millis: u64) {
    let now = driven.context.now() + Duration::from_millis(millis);
    driven.context.set_now(now);
    driven.frame();
    driven.frame();
}

#[test]
fn a_row_the_wheel_took_from_under_the_pointer_does_not_close_a_submenu() {
    for items in [60, ITEMS] {
        let (mut driven, row, submenu) = beside_a_submenu(items);
        driven.context.event(Event::pointer_moved(row));
        driven.context.event(Event::scroll(0.0, -900.0));
        wait(&mut driven, 300);
        assert!(is_open(&driven, &submenu), "{items} items");
        // The one that is there now does, once the pointer has moved on it.
        driven.context.event(Event::pointer_moved(row));
        wait(&mut driven, 300);
        assert!(!is_open(&driven, &submenu), "{items} items");
    }
}

#[test]
fn a_row_a_finger_rests_on_closes_the_submenu_of_another() {
    for items in [60, ITEMS] {
        let (mut driven, row, submenu) = beside_a_submenu(items);
        driven.context.event(Event::Touch {
            id: 1,
            phase: TouchPhase::Started,
            position: row,
            force: None,
            pen: None,
        });
        wait(&mut driven, 100);
        assert!(is_open(&driven, &submenu), "{items} items");
        wait(&mut driven, 100);
        assert!(!is_open(&driven, &submenu), "{items} items");
    }
}

/// Labels of 5000 items, of which the longest is far below what is in view.
fn uneven(_: &(), ui: &mut Ui<'_, Message<()>>) {
    let items: Vec<MenuItem> = (0..ITEMS)
        .map(|index| match index {
            4000 => MenuItem::new("A much longer label than any other item here has"),
            _ => MenuItem::new(label(index)),
        })
        .collect();
    ui.keyed("area", |ui| {
        ui.context_menu(
            &items,
            Style::default(),
            |_| act(|(): &mut ()| ()),
            |ui| {
                ui.label("Area");
            },
        );
    });
}

#[test]
fn a_long_menu_finds_its_widest_item_without_measuring_them_all() {
    let mut driven = Driven::new(WINDOW, (), uneven);
    let at = center(&driven.context, &["area"]);
    let before = driven.styled_measurements();
    driven.context.event(Event::ContextMenu(at));
    driven.frame();
    let measured = driven.styled_measurements() - before;
    assert!(measured < 300, "{measured} texts for a menu of {ITEMS}");
    let panel = driven.context.find(&["area", "$popup"]).unwrap();
    let width = driven.context.node(panel).unwrap().bounds.width;
    assert!(width > 300.0, "as wide as item 4000 needs: {width}");
}
