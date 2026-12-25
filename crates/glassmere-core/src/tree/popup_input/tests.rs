//! Unit tests for the parent module, kept in their own file so the module itself stays short.

use super::*;
use crate::testing_rng::next_random;
use crate::{
    Action, App, AppDriver, Command, Direction, Effects, Event, Menu, MenuEntry, MonospaceMeasurer,
    Style, TextEdit, TouchPhase, Ui,
};
use alloc::string::String;
use glassmere_scene::Size;

/// A random number below `below`.
fn below(state: &mut u64, below: usize) -> usize {
    (next_random(state) >> 16) as usize % below
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Picked(usize),
    Chosen(usize),
    Typed(String),
    Command(usize),
}

/// One of everything that opens a menu or a list, over the entries of `menu`.
struct Page {
    menu: Menu,
    bar: Menu,
    chosen: usize,
    typed: String,
    sent: Vec<Msg>,
}

fn label(index: usize) -> String {
    format!("Item {index}")
}

/// `count` entries: every seventh is a separator, some cannot be chosen, and
/// some open the next of `levels`, which has its number of entries.
fn entries(count: usize, levels: &[usize]) -> Vec<MenuEntry> {
    (0..count)
        .map(|index| match (index % 14, levels) {
            (3 | 10, _) => MenuEntry::Separator,
            (2 | 5 | 9, [next, levels @ ..]) => {
                MenuEntry::submenu(label(index), entries(*next, levels))
            }
            _ => MenuEntry::Command(Command {
                enabled: index % 11 != 0,
                ..Command::with_id(label(index), label(index), None)
            }),
        })
        .collect()
}

impl App for Page {
    type Message = Msg;

    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        match &message {
            Msg::Chosen(index) => self.chosen = *index,
            Msg::Typed(text) => self.typed.clone_from(text),
            Msg::Picked(_) | Msg::Command(_) => {}
        }
        self.sent.push(message);
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        // As a view does that has much else to declare.
        ui.keyed("page", |ui| {
            let state = (self.menu.entries.len(), self.chosen, &self.typed);
            ui.memo(&state, Style::default().gap(4.0), |ui| self.widgets(ui));
        });
    }
}

impl Page {
    /// Has the menus and lists go over `count` items.
    fn fill(&mut self, count: usize) {
        self.menu = Menu::new(entries(count, &[130, 5]));
        let heading = |name| MenuEntry::submenu(name, entries(count, &[110]));
        self.bar = Menu::new([heading("File"), heading("Edit")]);
    }

    fn widgets(&self, ui: &mut Ui<'_, Msg>) {
        let count = self.menu.entries.len();
        let items = crate::platform::level_items(&self.menu.entries);
        let labels: Vec<String> = (0..count).map(label).collect();
        ui.keyed("menu", |ui| {
            ui.menu("Menu", &items, Msg::Picked);
        });
        ui.keyed("list", |ui| {
            let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
            ui.combo_box("List", self.chosen, &labels, Msg::Chosen);
        });
        ui.keyed("area", |ui| {
            ui.context_menu(&items, Style::default(), Msg::Picked, |ui| ui.label("Area"));
        });
        ui.keyed("field", |ui| {
            let suggested = labels.iter().filter(|label| label.contains(&self.typed));
            let suggested: Vec<&String> = suggested.collect();
            ui.autocomplete("Field", &self.typed, &suggested, Msg::Typed);
        });
        ui.keyed("commands", |ui| ui.command_menu("Commands", &self.menu));
        ui.keyed("bar", |ui| ui.menu_bar(&self.bar));
        for index in [1, count - 1] {
            ui.keyed(format!("command{index}"), |ui| {
                let command = Command::with_id(label(index), label(index), None);
                ui.command_button(&command, Msg::Command(index));
            });
        }
    }
}

struct Window {
    page: Page,
    driver: AppDriver<Msg>,
    context: Context,
}

impl Window {
    fn new(whole: bool) -> Self {
        let mut context = Context::new();
        context.overlays.whole_popups = whole;
        let mut page = Page {
            menu: Menu::default(),
            bar: Menu::default(),
            chosen: 120,
            typed: String::new(),
            sent: Vec::new(),
        };
        page.fill(150);
        Self {
            page,
            driver: AppDriver::new(|| true),
            context,
        }
    }

    fn frame(&mut self, size: Size) {
        let measurer = &mut MonospaceMeasurer;
        self.driver
            .frame(&mut self.page, &mut self.context, size, measurer);
    }

    /// What of the window can be seen or acted on, but for the scene. Nodes
    /// are named by their keys: a row that was out of view is another node.
    fn state(&self) -> Vec<String> {
        let context = &self.context;
        let path = |id: NodeId| {
            let path = context.path_to(id).into_iter();
            path.map(|id| context.nodes[&id].key.describe())
                .collect::<Vec<_>>()
                .join("/")
        };
        let mut all = vec![
            format!("focus {:?}", context.focused().map(path)),
            format!("hover {:?}", context.hovered().map(path)),
            format!("sent {:?}", self.page.sent),
        ];
        let panels = context.popup_panels();
        for (level, panel) in context.popup_levels().zip(panels) {
            let row = context.highlighted_row(level);
            all.push(format!(
                "{} {} {:?} {:?} {:?}",
                path(level.owner),
                level.highlighted,
                context.nodes[&panel].bounds,
                context.nodes[&panel].scroll,
                row.map(|row| (path(row), context.nodes[&row].bounds)),
            ));
        }
        all
    }
}

/// Any input, as it comes to an open menu most of the time.
fn event(state: &mut u64, window: &Window, size: Size) -> Vec<Event> {
    let context = &window.context;
    let panels = context.popup_panels();
    let anywhere = Point {
        x: below(state, size.width as usize) as f32,
        y: below(state, size.height as usize) as f32,
    };
    let inside = panels.get(below(state, 3)).map_or(anywhere, |panel| {
        let at = context.nodes[panel].bounds;
        Point {
            x: at.x + below(state, at.width as usize) as f32,
            y: at.y + below(state, at.height as usize) as f32,
        }
    });
    let key = |key| {
        let down = Event::KeyDown {
            key,
            modifiers: Modifiers::default(),
            repeat: false,
        };
        vec![down, Event::KeyUp(key)]
    };
    // Into the submenu of the row that is lit, more often than by chance.
    let lit = context.overlays.popup;
    let lit = lit.and_then(|popup| context.highlighted_row(popup));
    if lit.is_some_and(|row| context.is_submenu(row)) && below(state, 4) == 0 {
        return key(Key::Enter);
    }
    match below(state, 24) {
        0..5 => {
            let arrow = [Key::ArrowUp, Key::ArrowDown][below(state, 2)];
            (0..1 + below(state, 14)).flat_map(|_| key(arrow)).collect()
        }
        5 => key(Key::Home),
        6 => key(Key::End),
        7..10 => key([Key::ArrowLeft, Key::ArrowRight][below(state, 2)]),
        10 => key([Key::Enter, Key::Space, Key::Escape, Key::Tab][below(state, 4)]),
        11..15 => vec![Event::pointer_moved(inside)],
        15 => vec![Event::pointer_moved(anywhere)],
        16 => vec![
            Event::pointer_moved(inside),
            Event::pointer_down(),
            Event::pointer_up(),
        ],
        17..21 => {
            let far = [20.0, 150.0, 2500.0, 60_000.0][below(state, 4)];
            let by = (below(state, 200) as f32 / 100.0 - 1.0) * far;
            vec![Event::pointer_moved(inside), Event::scroll(0.0, by)]
        }
        21 => {
            let touch = |phase, y| Event::Touch {
                id: 1,
                phase,
                position: Point { y, ..inside },
                force: None,
                pen: None,
            };
            let to = inside.y + below(state, 300) as f32 - 150.0;
            vec![
                touch(TouchPhase::Started, inside.y),
                touch(TouchPhase::Moved, to),
                touch(TouchPhase::Ended, to),
            ]
        }
        // The scrollbar at the panel's edge, dragged.
        22 => {
            let panel = panels.last().map(|panel| context.nodes[panel].bounds);
            let at = panel.map_or(anywhere, |panel| Point {
                x: panel.x + panel.width - 3.0,
                y: inside.y,
            });
            let to = Point {
                y: anywhere.y,
                ..at
            };
            vec![
                Event::pointer_moved(at),
                Event::pointer_down(),
                Event::pointer_moved(to),
                Event::pointer_up(),
            ]
        }
        _ => vec![Event::Text(match below(state, 3) {
            0 => TextEdit::Backspace { word: false },
            _ => TextEdit::Insert(["1", "2", "Item 1"][below(state, 3)].into()),
        })],
    }
}

/// A long menu or list, which declares only its rows in view, goes on as one
/// that declares them all, whatever the input: it draws the same and scrolls,
/// highlights, opens and picks the same.
#[test]
fn a_long_popup_is_as_one_with_every_row_declared() {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut windows = [Window::new(false), Window::new(true)];
    let mut size = Size::new(460.0, 420.0);
    let mut now = Duration::ZERO;
    for window in &mut windows {
        window.frame(size);
    }
    // How many steps ended with a menu of which only a part is declared, with
    // one deeper than the first, and with a row far down highlighted.
    let (mut parts, mut deep, mut far) = (0, 0, 0);
    for step in 0..600 {
        let mut events = Vec::new();
        if !windows[0].context.any_popup() && below(&mut state, 2) == 0 {
            // Opened by the keyboard, or by the pointer with nothing lit.
            let kind = ["menu", "list", "area", "field", "commands", "bar"][below(&mut state, 6)];
            for window in &mut windows {
                let context = &mut window.context;
                let mut owner = context.find(&["page", kind]).unwrap();
                if kind == "bar" {
                    owner = context.nodes[&owner].children[0];
                }
                context.action(owner, Action::Focus);
                context.action(owner, Action::Expand);
                if kind == "area" {
                    let at = context.nodes[&owner].bounds;
                    context.event(Event::ContextMenu(Point { x: at.x, y: at.y }));
                }
            }
        } else {
            match below(&mut state, 40) {
                0 => {
                    size = Size::new(
                        300.0 + below(&mut state, 300) as f32,
                        120.0 + below(&mut state, 1500) as f32 / 2.0,
                    );
                }
                1 => {
                    let count = [40, 101, 130, 250][below(&mut state, 4)];
                    let chosen = below(&mut state, count);
                    for window in &mut windows {
                        window.page.fill(count);
                        window.page.chosen = chosen;
                        window.driver.invalidate();
                    }
                }
                2 => {
                    let direction = [Direction::Ltr, Direction::Rtl][below(&mut state, 2)];
                    for window in &mut windows {
                        window.context.set_direction(direction);
                    }
                }
                _ => events = event(&mut state, &windows[0], size),
            }
        }
        now += Duration::from_millis(below(&mut state, 300) as u64);
        for window in &mut windows {
            window.context.set_now(now);
            for event in &events {
                window.context.event(event.clone());
                // A finger that scrolls is at a row the next frame declares.
                if matches!(event, Event::Touch { .. }) {
                    window.frame(size);
                }
            }
            window.frame(size);
        }
        let [part, whole] = &windows;
        assert_eq!(part.state(), whole.state(), "step {step}: {events:?}");
        assert!(
            part.context.scene() == whole.context.scene(),
            "step {step}: {events:?}: {:?}",
            part.state()
        );
        let nodes = |window: &Window| window.context.nodes.len();
        parts += usize::from(nodes(part) < nodes(whole));
        deep += usize::from(part.context.popup_levels().count() > 1);
        let lit = part.context.overlays.popup.map(|popup| popup.highlighted);
        far += usize::from(lit.is_some_and(|lit| lit > 50 && lit < usize::MAX));
    }
    let sent = windows[0].page.sent.len();
    assert!(
        parts > 200 && deep > 50 && far > 50 && sent > 10,
        "{parts} {deep} {far} {sent}"
    );
}
