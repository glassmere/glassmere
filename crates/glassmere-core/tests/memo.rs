mod support;

use glassmere_core::app::Action;
use glassmere_core::{
    Axis, Button, ComboBox, Command, Context, CustomWidget, DialogOptions, Event, FormField,
    GridColumn, GridModel, GridState, ItemId, Key, Length, ListModel, ListState, Menu, MenuEntry,
    MenuItem, Modifiers, MonospaceMeasurer, NumberOptions, PropertyGridOptions, PropertyGridState,
    Semantics, Shortcut, SortDirection, SplitOptions, Style, StyleSheet, Theme, Ui,
    VirtualListOptions, WidgetBuilder, WidgetInput, WindowInfo,
};
#[cfg(feature = "std")]
use glassmere_core::{CodeEditorOptions, TextDocument};
use glassmere_scene::{Color, Point, Size};
use std::cell::Cell;
use support::{Driven, act, on};

const ROOT: Size = Size::new(400.0, 400.0);

#[derive(Default)]
struct State {
    /// What the memoized subtree is declared from.
    items: Vec<String>,
    /// Bumped by a button inside the subtree.
    clicks: usize,
    heading: String,
    /// How often the memoized content actually ran.
    runs: Cell<usize>,
}

fn list(state: &State, ui: &mut Ui<'_, glassmere_core::app::Action<State>>) {
    ui.keyed("heading", |ui| ui.label(state.heading.clone()));
    ui.keyed("list", |ui| {
        ui.memo(
            &(&state.items, state.clicks),
            Style::default().width(Length::Percent(1.0)),
            |ui| {
                state.runs.set(state.runs.get() + 1);
                for (index, item) in state.items.iter().enumerate() {
                    ui.keyed(format!("item{index}"), |ui| ui.label(item.clone()));
                }
                ui.keyed("bump", |ui| {
                    ui.button(
                        Button::new("Bump")
                            .enabled(true)
                            .style(Style::button())
                            .on_click(act(|s: &mut State| s.clicks += 1)),
                    )
                });
            },
        )
    });
}

fn driven(state: State) -> Driven<State> {
    Driven::new(ROOT, state, list)
}

fn click(context: &mut glassmere_core::Context, path: &[&str]) {
    let bounds = context.node(context.find(path).unwrap()).unwrap().bounds;
    let centre = Point {
        x: bounds.x + bounds.width / 2.0,
        y: bounds.y + bounds.height / 2.0,
    };
    context.event(Event::pointer_moved(centre));
    context.event(Event::pointer_down());
    context.event(Event::pointer_up());
}

fn labels(context: &glassmere_core::Context) -> Vec<String> {
    context
        .snapshots()
        .into_iter()
        .map(|node| node.semantics.label)
        .filter(|label| !label.is_empty())
        .collect()
}

#[test]
fn an_unchanged_state_keeps_the_subtree_without_declaring_it() {
    let mut driven = driven(State {
        items: vec!["one".into(), "two".into()],
        ..State::default()
    });
    assert_eq!(driven.state().runs.get(), 1);
    let shown = labels(&driven.context);
    assert!(shown.contains(&"one".to_owned()) && shown.contains(&"two".to_owned()));
    let scene = driven.context.scene().clone();

    // The same state again: the view declares, the memo keeps the subtree.
    driven.state_mut();
    let stats = driven.frame();
    assert!(stats.declared);
    assert_eq!((driven.state().runs.get(), stats.skipped), (1, 1));
    assert_eq!(labels(&driven.context), shown, "the subtree is still there");
    assert_eq!(driven.context.scene(), &scene, "and paints the same");
    assert_eq!(stats.removed, 0, "nothing was taken for undeclared");

    // A different state declares it again.
    driven.state_mut().items.push("three".into());
    let stats = driven.frame();
    assert_eq!((driven.state().runs.get(), stats.skipped), (2, 0));
    assert!(labels(&driven.context).contains(&"three".to_owned()));
}

#[test]
fn a_skipped_frame_still_repaints_and_lays_out_the_rest() {
    let mut driven = driven(State {
        items: vec!["one".into()],
        heading: "first".into(),
        ..State::default()
    });
    let inside = driven.context.find(&["list", "item0"]).unwrap();
    let before = driven.context.node(inside).unwrap().bounds;

    // Only the heading changes, and it is longer, so the subtree moves down.
    driven.state_mut().heading = "first\nsecond\nthird".into();
    let stats = driven.frame();
    assert_eq!((stats.skipped, driven.state().runs.get()), (1, 1));
    let after = driven.context.node(inside).unwrap().bounds;
    assert!(after.y > before.y, "{before:?} then {after:?}");
    assert_eq!(
        driven.context.find(&["list", "item0"]),
        Some(inside),
        "kept its id"
    );
}

#[test]
fn a_click_inside_a_skipped_subtree_still_fires_its_handler() {
    let mut driven = driven(State {
        items: vec!["one".into()],
        ..State::default()
    });
    // A frame with nothing to do declares nothing.
    let stats = driven.frame();
    assert!(!stats.declared);
    assert_eq!(driven.state().runs.get(), 1);

    // The click belongs to a button inside the memoized subtree. It is
    // resolved against the tree declared last time, so its action runs, and
    // the state it changes is what the subtree is declared from.
    click(&mut driven.context, &["list", "bump"]);
    let stats = driven.frame();
    assert_eq!(driven.state().clicks, 1);
    assert!(stats.declared);
    assert_eq!((driven.state().runs.get(), stats.skipped), (2, 0));

    // Nothing changed since: the subtree is kept again.
    let stats = {
        driven.state_mut();
        driven.frame()
    };
    assert_eq!(
        (
            driven.state().clicks,
            driven.state().runs.get(),
            stats.skipped
        ),
        (1, 2, 1)
    );
}

#[test]
fn memos_nest_and_hold_the_state_of_the_widgets_inside() {
    let mut driven = Driven::new(
        ROOT,
        NestState {
            typed: "start".into(),
            ..NestState::default()
        },
        nest,
    );
    assert_eq!(driven.state().runs.get(), (1, 1));
    let field = driven.context.find(&["outer", "field"]).unwrap();
    let deep = driven.context.find(&["outer", "inner", "deep"]).unwrap();

    // Typing reaches the field: the edit is an action that changes `typed`,
    // which the outer memo is keyed on, so the containers above it declare
    // again, but not the inner one, which holds nothing that changed.
    driven.context.action(field, glassmere_core::Action::Focus);
    driven
        .context
        .action(field, glassmere_core::Action::SetText("edited".into()));
    let stats = driven.frame();
    assert_eq!(driven.state().typed, "edited");
    assert_eq!((driven.state().runs.get(), stats.skipped), ((2, 1), 1));

    // Nothing changed: the outer one is kept, so the inner one is not reached.
    let stats = {
        driven.state_mut();
        driven.frame()
    };
    assert_eq!((driven.state().runs.get(), stats.skipped), ((2, 1), 1));
    assert_eq!(driven.context.find(&["outer", "inner", "deep"]), Some(deep));

    // Changing one state declares that container alone.
    driven.state_mut().outer += 1;
    driven.frame();
    assert_eq!(
        driven.state().runs.get(),
        (3, 1),
        "the inner subtree was kept"
    );

    driven.state_mut().inner += 1;
    driven.state_mut().outer += 1;
    let stats = driven.frame();
    assert_eq!((driven.state().runs.get(), stats.skipped), ((4, 2), 0));
    assert_eq!(
        driven.context.find(&["outer", "field"]),
        Some(field),
        "kept its id"
    );
    assert_eq!(driven.state().typed, "edited", "and what was typed into it");
}

/// Runs `view` for as many frames as show whether what is in a memo stays.
fn frames(view: impl Fn(&mut Ui<'_, ()>)) -> Context {
    let mut context = Context::new();
    for _ in 0..3 {
        context.run(ROOT, &mut MonospaceMeasurer, &view);
    }
    context
}

#[test]
fn a_dialog_in_a_memo_stays_open() {
    let context = frames(|ui| {
        ui.memo(&(), Style::default(), |ui| {
            ui.dialog("sure", true, DialogOptions::new("Sure?"), |_| (), |_| {});
        });
    });
    assert!(context.find(&["$dialog:sure"]).is_some());
}

#[test]
fn a_title_bar_and_the_menu_in_it_stay_the_windows_in_a_memo() {
    let menu = Menu::new([MenuEntry::submenu("File", [])]);
    let context = frames(|ui| {
        ui.set_menu(menu.clone());
        ui.memo(&(), Style::default(), |ui| {
            ui.title_bar(Style::default(), |ui| ui.menu_bar(&menu));
        });
    });
    assert!(context.wants_frameless(), "the system's title bar is back");
    assert!(context.menu_drawn(), "the system shows the menu as well");
}

#[test]
fn the_edges_of_the_window_stay_in_a_memo() {
    let mut context = frames(|ui| {
        ui.memo(&(), Style::default(), |ui| ui.resize_frame(6.0));
    });
    context.event(Event::pointer_moved(Point { x: 2.0, y: 200.0 }));
    let grip = context.hovered().and_then(|id| context.resize_grip(id));
    assert_eq!(grip, Some(glassmere_core::ResizeEdge::West));
}

#[cfg(feature = "std")]
#[test]
fn a_file_in_a_memo_is_asked_for_until_it_comes_and_then_shown() {
    use glassmere_core::{BackgroundImage, ImageOptions};
    use glassmere_scene::{Image, Primitive};

    type Ask = fn(&mut Ui<'_, ()>);
    let asks: [(&str, Ask); 3] = [
        ("an image", |ui| {
            ui.image_file("file", ImageOptions::default());
        }),
        ("a background", |ui| {
            let mut style = Style::default()
                .width(Length::Px(40.0))
                .height(Length::Px(40.0));
            style.background_image = Some(Box::new(BackgroundImage::file("file")));
            ui.container(style, |_| {});
        }),
        ("a text", |ui| {
            let text = ui.watched_text("file");
            ui.label(text.as_deref().unwrap_or("nothing yet"));
        }),
    ];
    for (name, ask) in asks {
        // Asked for before the memo as well, the file is on the host's list
        // whether the memo asks for it or not.
        for before in [false, true] {
            let view = |ui: &mut Ui<'_, ()>| {
                if before {
                    ui.keyed("before", |ui| ui.column(Style::default(), ask));
                }
                ui.keyed("memo", |ui| ui.memo(&(), Style::default(), ask));
            };
            let mut context = frames(view);
            let asked = context.image_paths().len() + context.watched_paths().len();
            assert_eq!(asked, 1, "{name}, asked for before the memo: {before}");

            let file = std::path::Path::new("file");
            if context.image_paths().is_empty() {
                context.set_watched_file(file, Ok(b"hello".to_vec()));
            } else {
                context.set_image_file(file, Ok(Image::from_rgba8(1, 1, vec![9; 4]).unwrap()));
            }
            context.run(ROOT, &mut MonospaceMeasurer, view);
            let shown = context.scene().primitives.iter().filter(|primitive| {
                matches!(primitive, Primitive::Image { .. })
                    || matches!(primitive, Primitive::Text { text, .. } if text == "hello")
            });
            assert_eq!(
                shown.count(),
                1 + usize::from(before),
                "{name}, asked for before the memo: {before}"
            );
        }
    }
}

/// The style of a memo is declared by every frame, skipped or not.
#[cfg(feature = "std")]
#[test]
fn a_file_behind_a_memo_neither_empties_it_nor_declares_it_again() {
    let runs = Cell::new(0);
    let mut context = Context::new();
    for file in [false, true, true] {
        context.run(ROOT, &mut MonospaceMeasurer, |ui: &mut Ui<'_, ()>| {
            let mut style = Style::default();
            if file {
                let picture = glassmere_core::BackgroundImage::file("file");
                style.background_image = Some(Box::new(picture));
            }
            ui.memo(&(), style, |ui| {
                runs.set(runs.get() + 1);
                ui.label("kept");
            });
        });
        assert_eq!(labels(&context), ["kept"], "with a file: {file}");
        assert_eq!(context.image_paths().len(), usize::from(file));
        assert_eq!(runs.get(), 1, "with a file: {file}");
    }
}

#[derive(Default)]
struct NestState {
    outer: usize,
    inner: usize,
    typed: String,
    /// How often the outer and the inner content ran.
    runs: Cell<(usize, usize)>,
}

fn nest(state: &NestState, ui: &mut Ui<'_, glassmere_core::app::Action<NestState>>) {
    ui.keyed("outer", |ui| {
        ui.memo(&(state.outer, &state.typed), Style::default(), |ui| {
            let (outer, inner) = state.runs.get();
            state.runs.set((outer + 1, inner));
            ui.keyed("field", |ui| {
                ui.text_input(
                    "Field",
                    &state.typed,
                    on(|s: &mut NestState, text: String| s.typed = text),
                )
            });
            ui.keyed("inner", |ui| {
                ui.memo(&state.inner, Style::default(), |ui| {
                    let (outer, inner) = state.runs.get();
                    state.runs.set((outer, inner + 1));
                    ui.keyed("deep", |ui| ui.label("deep"));
                })
            });
        })
    });
}

/// A view in a memo whose state never changes: only what the framework knows
/// of can have it declared again.
fn memo_of(ui: &mut Ui<'_, Action<()>>, content: impl FnOnce(&mut Ui<'_, Action<()>>)) {
    ui.keyed("m", |ui| {
        ui.memo(&(), Style::default().width(Length::Percent(1.0)), content);
    });
}

#[test]
fn a_menu_and_a_drop_down_in_a_memo_open_and_close() {
    let mut driven = Driven::new(ROOT, (), |(), ui| {
        memo_of(ui, |ui| {
            ui.keyed("theme", |ui| {
                ui.combo_box(ComboBox::new("Theme"), 0, &["Dark", "Light"], |_| {
                    act(|()| {})
                });
            });
            ui.keyed("area", |ui| {
                ui.context_menu(
                    &[MenuItem::new("Delete")],
                    Style::default(),
                    |_| act(|()| {}),
                    |ui| ui.label("right click me"),
                );
            });
        });
    });
    let escape = |driven: &mut Driven<()>| {
        driven.context.event(Event::KeyDown {
            key: Key::Escape,
            modifiers: Modifiers::default(),
            repeat: false,
        });
        driven.frame();
    };
    click(&mut driven.context, &["m", "theme"]);
    driven.frame();
    let list = ["m", "theme", "$popup"];
    assert!(driven.context.find(&list).is_some(), "the list opened");
    escape(&mut driven);
    assert!(driven.context.find(&list).is_none(), "and closed");

    let area = driven.context.find(&["m", "area"]).unwrap();
    let bounds = driven.context.node(area).unwrap().bounds;
    driven.context.event(Event::ContextMenu(Point {
        x: bounds.x + 5.0,
        y: bounds.y + 5.0,
    }));
    driven.frame();
    let menu = ["m", "area", "$popup"];
    assert!(driven.context.find(&menu).is_some(), "the menu opened");
    escape(&mut driven);
    assert!(driven.context.find(&menu).is_none(), "and closed");
}

#[test]
fn a_memo_in_a_disabled_part_disables_what_it_holds() {
    let mut driven = Driven::new(ROOT, true, |on: &bool, ui| {
        ui.enabled(*on, |ui| {
            ui.keyed("m", |ui| {
                ui.memo(&(), Style::default(), |ui| {
                    ui.keyed("go", |ui| ui.button(Button::new("Go")));
                });
            });
        });
    });
    for on in [false, true] {
        *driven.state_mut() = on;
        driven.frame();
        let go = driven.context.find(&["m", "go"]).unwrap();
        assert_eq!(driven.context.node(go).unwrap().semantics.disabled, !on);
    }
}

#[test]
fn a_memo_is_declared_again_for_a_new_theme_or_style_sheet() {
    let mut context = Context::new();
    let view = |ui: &mut Ui<'_, ()>| {
        ui.keyed("m", |ui| {
            ui.memo(&(), Style::default(), |ui| {
                let style = ui.class("box").background(ui.theme().accent);
                ui.keyed("box", |ui| ui.column(style, |_| {}));
            });
        });
    };
    let style = |context: &Context| {
        let id = context.find(&["m", "box"]).unwrap();
        context.details(id).unwrap().style
    };
    context.run(ROOT, &mut MonospaceMeasurer, view);
    let mut theme = Theme::light();
    theme.accent = Color(1, 2, 3, 255);
    context.set_theme(theme);
    context.run(ROOT, &mut MonospaceMeasurer, view);
    assert_eq!(style(&context).background, Some(Color(1, 2, 3, 255)));
    let mut sheet = StyleSheet::default();
    sheet.insert("box", Style::default().height(Length::Px(7.0)));
    context.set_stylesheet(sheet);
    context.run(ROOT, &mut MonospaceMeasurer, view);
    assert_eq!(style(&context).height, Length::Px(7.0));
}

struct Thousand;

impl ListModel for Thousand {
    fn len(&self) -> usize {
        1000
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

#[test]
fn a_virtual_list_in_a_memo_shows_the_rows_it_is_scrolled_to() {
    let mut driven = Driven::new(ROOT, (), |(), ui| {
        memo_of(ui, |ui| {
            ui.keyed("list", |ui| {
                let options = VirtualListOptions {
                    height: 300.0,
                    row_height: 30.0,
                    ..Default::default()
                };
                ui.virtual_list(&Thousand, &ListState::default(), options, |_| act(|()| {}));
            });
        });
    });
    driven
        .context
        .event(Event::pointer_moved(Point { x: 50.0, y: 50.0 }));
    driven.context.event(Event::scroll(0.0, 3000.0));
    driven.frame();
    assert!(driven.context.find(&["m", "list", "item-100"]).is_some());
}

#[test]
fn what_is_responsive_in_a_memo_learns_its_width() {
    let context = frames(|ui| {
        ui.keyed("m", |ui| {
            ui.memo(&(), Style::default().width(Length::Px(300.0)), |ui| {
                let style = Style::default().width(Length::Percent(1.0));
                ui.responsive(style, |ui, width| ui.label(format!("width {width}")));
            });
        });
    });
    assert!(labels(&context).contains(&"width 300".to_owned()));
}

struct Names(Vec<GridColumn>);

impl ListModel for Names {
    fn len(&self) -> usize {
        1000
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

impl GridModel for Names {
    fn columns(&self) -> &[GridColumn] {
        &self.0
    }
    fn cell(&self, row: usize, _: usize) -> String {
        format!("Cell {row}")
    }
    fn sort(&mut self, _: usize, _: SortDirection) -> bool {
        false
    }
}

#[test]
fn a_data_grid_in_a_memo_shows_the_rows_it_is_scrolled_to() {
    let names = Names(vec![GridColumn {
        label: "Name".into(),
        width: 100.0,
        sortable: false,
        editor: None,
        filterable: false,
    }]);
    let mut driven = Driven::new(ROOT, (), move |(), ui| {
        memo_of(ui, |ui| {
            ui.keyed("grid", |ui| {
                let options = VirtualListOptions::default();
                ui.data_grid(&names, &GridState::default(), options, |_| act(|()| {}));
            });
        });
    });
    driven
        .context
        .event(Event::pointer_moved(Point { x: 50.0, y: 100.0 }));
    driven.context.event(Event::scroll(0.0, 3000.0));
    driven.frame();
    assert!(
        driven
            .context
            .find(&["m", "grid", "$rows", "item-100"])
            .is_some()
    );
}

/// Frames a view in one memo until it has what it needs to settle.
fn settled(view: impl Fn(&mut Ui<'_, Action<()>>) + 'static) -> Driven<()> {
    let mut driven = Driven::new(ROOT, (), move |(), ui| memo_of(ui, |ui| view(ui)));
    driven.frame();
    driven.frame();
    driven
}

fn says(driven: &Driven<()>, label: &str) -> bool {
    labels(&driven.context).contains(&label.to_owned())
}

#[test]
fn a_memo_that_read_a_hover_is_declared_again_when_it_changes() {
    let mut driven = settled(|ui| {
        let hovered = ui.keyed("b", |ui| {
            ui.button(Button::new("b").style(Style::button().width(Length::Px(100.0))))
                .hovered()
        });
        ui.label(if hovered { "over" } else { "away" });
    });
    let at = support::center(&driven.context, &["m", "b"]);
    driven.context.event(Event::pointer_moved(at));
    driven.frame();
    assert!(says(&driven, "over"));
    driven
        .context
        .event(Event::pointer_moved(Point { x: 390.0, y: 390.0 }));
    driven.frame();
    assert!(says(&driven, "away"));
}

#[test]
fn a_memo_follows_what_the_host_says_about_the_window() {
    let mut driven = settled(|ui| {
        ui.keyed("buttons", |ui| ui.window_buttons(|_| act(|()| {})));
        ui.resize_frame(4.0);
    });
    let glyph = |context: &Context| {
        let path = ["m", "buttons", "maximize"];
        context.details(context.find(&path).unwrap()).unwrap().text
    };
    let restored = glyph(&driven.context);
    driven.context.set_window_info(WindowInfo {
        maximized: true,
        focused: true,
    });
    driven.frame();
    assert_ne!(glyph(&driven.context), restored);
    assert!(driven.context.stats().removed >= 8, "the edges went");
    driven.context.set_window_info(WindowInfo::default());
    driven.frame();
    assert_eq!(glyph(&driven.context), restored);
    assert!(driven.context.stats().created >= 8, "and came back");
}

#[test]
fn a_memo_shows_the_shortcut_a_command_was_bound_to() {
    let mut driven = settled(|ui| {
        let save = Command::new("Save", Some(Shortcut::primary('s')));
        let hint = ui.command(&save).shortcut.unwrap().to_string();
        ui.label(hint);
    });
    driven
        .context
        .set_binding("Save", Some(Shortcut::primary('e')));
    driven.frame();
    assert!(says(&driven, &Shortcut::primary('e').to_string()));
}

#[test]
fn a_memo_that_asked_for_another_frame_is_declared_in_it() {
    let frames = std::rc::Rc::new(std::cell::Cell::new(0));
    let seen = frames.clone();
    let _driven = settled(move |ui| {
        seen.set(seen.get() + 1);
        ui.request_redraw();
    });
    assert_eq!(frames.get(), 3);
}

#[cfg(feature = "std")]
#[test]
fn a_code_editor_in_a_memo_declares_the_lines_it_is_scrolled_to() {
    let text: String = (0..500).map(|line| format!("line{line}\n")).collect();
    let document = TextDocument::from_text(&text);
    let mut driven = settled(move |ui| {
        let options = CodeEditorOptions {
            style: Style::default()
                .width(Length::Px(300.0))
                .height(Length::Px(200.0)),
            ..CodeEditorOptions::default()
        };
        ui.keyed("code", |ui| {
            ui.code_editor(&document, options, |_| act(|()| {}));
        });
    });
    driven
        .context
        .event(Event::pointer_moved(Point { x: 100.0, y: 100.0 }));
    driven.context.event(Event::scroll(0.0, 4000.0));
    driven.frame();
    driven.frame();
    assert!(
        driven
            .context
            .scene()
            .primitives
            .iter()
            .any(|p| format!("{p:?}").contains("line210"))
    );
}

#[test]
fn a_memo_in_a_form_field_takes_the_fields_error() {
    let mut driven = Driven::new(ROOT, None::<String>, |error, ui| {
        ui.keyed("field", |ui| {
            let field = FormField::new("Name").error(error.clone());
            ui.form_field(field, |ui| {
                ui.keyed("m", |ui| {
                    ui.memo(&(), Style::default(), |ui| {
                        ui.keyed("input", |ui| {
                            ui.text_input("", "", |_| act(|_: &mut Option<String>| {}));
                        });
                    });
                });
            });
        });
    });
    driven.frame();
    driven.send(|error| *error = Some("Enter a name".into()));
    driven.frame();
    let input = driven.context.find(&["field", "m", "input"]).unwrap();
    let described = driven.context.node(input).unwrap().description;
    assert_eq!(described.as_deref(), Some("Enter a name"));
}

#[test]
fn a_property_grid_in_a_memo_declares_the_rows_it_is_scrolled_to() {
    let mut driven = settled(|ui| {
        let options = PropertyGridOptions::new("Many").height(200.0);
        ui.keyed("grid", |ui| {
            let state = PropertyGridState::default();
            ui.property_grid(
                &state,
                options,
                |_| act(|()| {}),
                |grid| {
                    for index in 0..200 {
                        grid.number(&format!("Value {index}"), 1.0, NumberOptions::default());
                    }
                },
            );
        });
    });
    driven
        .context
        .event(Event::pointer_moved(Point { x: 100.0, y: 100.0 }));
    driven.context.event(Event::scroll(0.0, 3000.0));
    driven.frame();
    driven.frame();
    assert!(says(&driven, "Value 60"));
}

#[test]
fn a_memo_is_not_declared_again_for_a_resize() {
    let mut context = Context::new();
    let mut declare = |width: f32| {
        context.run(Size::new(width, 200.0), &mut MonospaceMeasurer, |ui| {
            ui.keyed("m", |ui| {
                ui.memo(&(), Style::default(), |ui| {
                    ui.label("kept");
                });
            });
        })
    };
    declare(400.0);
    assert_eq!(declare(500.0).skipped, 1);
}

/// A custom widget that fills its row and says how wide it was told it is.
fn ruler(ui: &mut Ui<'_, Action<()>>) {
    let style = Style::default().width(Length::Percent(1.0));
    ui.keyed("ruler", |ui| {
        ui.widget(
            style,
            WidgetBuilder::new(|input: &WidgetInput| CustomWidget {
                size: Size::new(10.0, 10.0),
                semantics: Semantics {
                    label: format!("{} wide", input.size.width),
                    ..Semantics::default()
                },
                ..CustomWidget::default()
            }),
        );
    });
}

/// The ruler, memoized or not, in a column whose width is the state's.
fn told_size(memoized: bool) {
    let wider = std::rc::Rc::new(Cell::new(false));
    let shown = wider.clone();
    let mut driven = Driven::new(ROOT, (), move |(), ui| {
        let width = if shown.get() { 300.0 } else { 200.0 };
        ui.column(Style::default().width(Length::Px(width)), |ui| {
            if memoized {
                memo_of(ui, ruler);
            } else {
                ruler(ui);
            }
        });
    });
    for (wide, label) in [(false, "200 wide"), (true, "300 wide")] {
        if wide {
            wider.set(true);
            driven.state_mut();
        }
        driven.frame();
        driven.frame();
        assert!(says(&driven, label), "memoized: {memoized}, {label}");
    }
    assert!(!driven.frame().declared, "and it is settled");
}

#[test]
fn a_custom_widget_learns_the_size_layout_gives_it_without_input() {
    told_size(false);
    told_size(true);
}

/// Its minimums are lowered while it is too small for them, and the memo is
/// kept while they are not.
#[test]
fn a_split_in_a_memo_follows_the_size_layout_gives_it() {
    let ran = std::rc::Rc::new(Cell::new(false));
    let runs = ran.clone();
    let mut driven = Driven::new(ROOT, 400.0, move |width: &f32, ui| {
        let full = Style::default().width(Length::Percent(1.0));
        let split = |ui: &mut Ui<'_, Action<f32>>| {
            let options = SplitOptions {
                min_first: 200.0,
                min_second: 100.0,
                style: full.clone().height(Length::Px(50.0)),
                ..SplitOptions::default()
            };
            ui.keyed("split", |ui| {
                ui.split(
                    0.0,
                    Axis::Horizontal,
                    options,
                    on(|_, _| {}),
                    |_| {},
                    |_| {},
                );
            });
        };
        ui.keyed("page", |ui| {
            ui.column(Style::default().width(Length::Px(*width)), |ui| {
                ui.keyed("m", |ui| runs.set(ui.memo(&(), full.clone(), split)));
            });
        });
    });
    for (width, first) in [(400.0, 200.0), (156.0, 100.0), (350.0, 200.0)] {
        *driven.state_mut() = width;
        while driven.frame().declared {}
        let pane = support::bounds(&driven.context, &["page", "m", "split", "$first"]);
        assert_eq!(pane.width, first, "in {width}");
    }
    driven.state_mut();
    driven.frame();
    assert!(!ran.get());
}
