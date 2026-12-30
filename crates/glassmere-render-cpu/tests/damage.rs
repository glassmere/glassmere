//! Whether the core's damage rectangles are complete: a window driven through
//! real input, painted once with damage and once in full, must agree pixel for
//! pixel. A rectangle the core forgets shows up here as a stale pixel.
use glassmere_core::{
    App, AppDriver, Button, Context, DialogOptions, Easing, Effect, Effects, Event, Key, Label,
    Length, MenuItem, Modifiers, MonospaceMeasurer, PopoverOptions, Style, StyleSheet,
    TOOLTIP_DELAY, TextEdit, Theme, Toast, Transition, Ui,
};
use glassmere_render_cpu::CpuRenderer;
use glassmere_scene::{Affine as Transform, Color, Point, Primitive, Rect, Scene, Size};
use glassmere_text::TextSystem;
use glassmere_widgets::{Progress, Switch, UiWidgets};
use std::time::Duration;

const SIZE: Size = Size::new(320.0, 360.0);
const CLEAR: Color = Color::rgb(16, 23, 34);

fn fonts() -> TextSystem {
    TextSystem::with_fonts([include_bytes!("../fonts/FiraMono-Regular.ttf").to_vec()])
}

#[derive(Default)]
struct Form {
    typed: String,
    checked: bool,
    volume: f64,
    picked: usize,
    rows: Vec<String>,
}

#[derive(Clone)]
enum Msg {
    Typed(String),
    Checked(bool),
    Volume(f64),
    Picked(usize),
    Add,
}

impl App for Form {
    type Message = Msg;

    fn update(&mut self, message: Msg, _effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Typed(text) => self.typed = text,
            Msg::Checked(checked) => self.checked = checked,
            Msg::Volume(volume) => self.volume = volume,
            Msg::Picked(index) => self.picked = index,
            Msg::Add => self.rows.push(format!("row {}", self.rows.len())),
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.keyed("page", |ui| {
            ui.column(Style::default().padding(8.0).gap(6.0), |ui| {
                // Follows the accent, so a new one damages something.
                let accent = Style::default().foreground(ui.theme().accent);
                ui.keyed("title", |ui| ui.label(Label::new("Damage").style(accent)));
                ui.keyed("field", |ui| ui.text_input("Name", &self.typed, Msg::Typed));
                ui.keyed("check", |ui| {
                    ui.checkbox("Ready", self.checked, Msg::Checked)
                });
                ui.keyed("volume", |ui| {
                    ui.slider("Volume", self.volume, 0.0..=100.0, 1.0, Msg::Volume)
                });
                ui.keyed("combo", |ui| {
                    ui.combo_box("Theme", self.picked, &["Dark", "Light"], Msg::Picked)
                });
                ui.keyed("add", |ui| ui.button(Button::new("Add").on_click(Msg::Add)));
                ui.keyed("list", |ui| {
                    ui.scroll(
                        Style::default()
                            .width(Length::Percent(1.0))
                            .height(Length::Px(80.0)),
                        |ui| {
                            for (index, row) in self.rows.iter().enumerate() {
                                ui.keyed(format!("row{index}"), |ui| ui.label(row.clone()));
                            }
                        },
                    );
                });
            });
        });
    }
}

/// Fails, naming the first differing pixels, unless both frames are the same.
fn assert_frames_match(partial: &[u8], full: &[u8], width: usize, step: &str) {
    let differing = partial
        .as_chunks::<4>()
        .0
        .iter()
        .zip(full.as_chunks::<4>().0)
        .enumerate()
        .filter(|(_, (left, right))| left != right)
        .map(|(at, (left, right))| {
            format!(
                "({}, {}) {left:?} against {right:?}",
                at % width,
                at / width
            )
        })
        .collect::<Vec<_>>();
    assert!(
        differing.is_empty(),
        "after {step}, {} pixels differ, first: {:?}",
        differing.len(),
        &differing[..differing.len().min(4)]
    );
}

#[test]
fn a_frame_painted_from_damage_is_the_frame_painted_in_full() {
    let mut context = Context::new();
    let mut app = Form {
        rows: (0..8).map(|index| format!("row {index}")).collect(),
        ..Form::default()
    };
    // One renderer keeps its frames and is told what changed; the other is
    // told nothing and paints everything, every time.
    let mut incremental = CpuRenderer::with_text_system(fonts());
    let mut whole = CpuRenderer::with_text_system(fonts());
    let physical = [SIZE.width as u32, SIZE.height as u32];
    let mut driver = AppDriver::new(|| true);
    let mut frame = |context: &mut Context, app: &mut Form, step: &str| {
        driver.frame(app, context, SIZE, &mut MonospaceMeasurer);
        let damage: Vec<_> = context.damage_regions().to_vec();
        let scene = context.scene();
        let partial = incremental
            .render_damaged(physical, 1.0, scene, CLEAR, &damage)
            .to_vec();
        let full = whole.render(physical, 1.0, scene, CLEAR).to_vec();
        assert_frames_match(&partial, &full, physical[0] as usize, step);
        // The point of it all: most steps touch a small part of the window.
        incremental.stats().redrawn
    };
    let area = u64::from(physical[0]) * u64::from(physical[1]);
    assert_eq!(frame(&mut context, &mut app, "the first frame"), area);

    let at = |context: &Context, path: &[&str]| {
        let bounds = context.node(context.find(path).unwrap()).unwrap().bounds;
        Point {
            x: bounds.x + bounds.width / 2.0,
            y: bounds.y + bounds.height / 2.0,
        }
    };
    // Hovering repaints one control.
    let check = at(&context, &["page", "check"]);
    context.event(Event::pointer_moved(check));
    let hover = frame(&mut context, &mut app, "hovering the checkbox");
    assert!(hover < area / 4, "hovering repainted {hover} of {area}");

    // Pressing, releasing and so toggling it.
    context.event(Event::pointer_down());
    frame(&mut context, &mut app, "pressing the checkbox");
    context.event(Event::pointer_up());
    frame(&mut context, &mut app, "releasing on the checkbox");
    assert!(app.checked);

    // Focus and a caret, then typing into the field.
    let field = at(&context, &["page", "field"]);
    context.event(Event::pointer_moved(field));
    context.event(Event::pointer_down());
    context.event(Event::pointer_up());
    frame(&mut context, &mut app, "clicking the field");
    for letter in ["a", "b", "c"] {
        context.event(Event::Text(TextEdit::Insert(letter.into())));
        let typing = frame(&mut context, &mut app, "typing");
        assert!(typing < area / 3, "typing repainted {typing} of {area}");
    }
    assert_eq!(app.typed, "abc");

    // Dragging the slider, which moves a thumb across the window.
    let volume = at(&context, &["page", "volume"]);
    context.event(Event::pointer_moved(volume));
    context.event(Event::pointer_down());
    for step in 1..4 {
        context.event(Event::pointer_moved(Point {
            x: volume.x + 20.0 * step as f32,
            y: volume.y,
        }));
        frame(&mut context, &mut app, "dragging the slider");
    }
    context.event(Event::pointer_up());
    frame(&mut context, &mut app, "letting the slider go");
    assert!(app.volume > 50.0);

    // A popup that appears over the page and then closes.
    let combo = at(&context, &["page", "combo"]);
    context.event(Event::pointer_moved(combo));
    context.event(Event::pointer_down());
    context.event(Event::pointer_up());
    frame(&mut context, &mut app, "opening the combo");
    context.event(Event::KeyDown {
        key: Key::ArrowDown,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    frame(&mut context, &mut app, "moving in the combo");
    context.event(Event::KeyDown {
        key: Key::Enter,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    frame(&mut context, &mut app, "choosing in the combo");
    assert_eq!(app.picked, 1);

    // Scrolling the list, which moves its content under a clip.
    let list = at(&context, &["page", "list"]);
    context.event(Event::pointer_moved(list));
    context.event(Event::scroll(0.0, 30.0));
    let scrolled = frame(&mut context, &mut app, "scrolling the list");
    assert!(scrolled < area, "scrolling repainted the window");

    // Adding a row, which moves everything below it.
    let add = at(&context, &["page", "add"]);
    context.event(Event::pointer_moved(add));
    context.event(Event::pointer_down());
    context.event(Event::pointer_up());
    frame(&mut context, &mut app, "adding a row");
    assert_eq!(app.rows.len(), 9);

    // And the window losing focus, which drops hover and the caret.
    context.event(Event::FocusLost);
    frame(&mut context, &mut app, "losing focus");
}

/// A new theme, or a style sheet reloaded with another token, changes colours
/// that no node's own state shows: the controls drawn from tokens, and the
/// window around them, which only the clear colour paints.
#[test]
fn a_new_theme_or_token_repaints_the_whole_window() {
    let mut context = Context::new();
    let mut app = Form {
        checked: true,
        volume: 60.0,
        ..Form::default()
    };
    let mut incremental = CpuRenderer::with_text_system(fonts());
    let mut whole = CpuRenderer::with_text_system(fonts());
    let physical = [SIZE.width as u32, SIZE.height as u32];
    let mut driver = AppDriver::new(|| true);
    let mut frame = |context: &mut Context, step: &str| {
        driver.frame(&mut app, context, SIZE, &mut MonospaceMeasurer);
        let damage: Vec<_> = context.damage_regions().to_vec();
        let (scene, clear) = (context.scene(), context.theme().window);
        let partial = incremental
            .render_damaged(physical, 1.0, scene, clear, &damage)
            .to_vec();
        let full = whole.render(physical, 1.0, scene, clear).to_vec();
        assert_frames_match(&partial, &full, physical[0] as usize, step);
    };
    frame(&mut context, "the first frame");
    context.set_stylesheet(StyleSheet::parse("token accent #ff0000").unwrap());
    frame(&mut context, "reloading the accent");
    context.set_theme(Theme::light());
    frame(&mut context, "switching the theme");
    context.set_direction(glassmere_core::Direction::Rtl);
    frame(&mut context, "turning right to left");
}

/// A menu in a title bar: opened by a click, closed by another on the same
/// button. What the popup covered has to be painted again when it goes.
#[test]
fn closing_a_menu_by_its_own_button_leaves_nothing_of_it_behind() {
    use glassmere_core::{Command, Menu, MenuEntry};

    let mut context = Context::new();
    let menu = Menu::new([MenuEntry::submenu(
        "File",
        [
            MenuEntry::Command(Command::with_id("open", "Open...", None)),
            MenuEntry::Separator,
            MenuEntry::Command(Command::with_id("save", "Save as...", None)),
        ],
    )]);
    let mut incremental = CpuRenderer::with_text_system(fonts());
    let mut whole = CpuRenderer::with_text_system(fonts());
    let physical = [SIZE.width as u32, SIZE.height as u32];
    let mut frame = |context: &mut Context, step: &str| {
        // One declaration per frame: what a click changed is in this one.
        context.run(SIZE, &mut MonospaceMeasurer, |ui| {
            ui.keyed("bar", |ui| {
                ui.title_bar(Style::default().padding(6.0).gap(8.0), |ui| {
                    ui.keyed("name", |ui| ui.label("Title bar"));
                    ui.keyed("menu", |ui| ui.menu_bar(&menu));
                });
            });
            ui.keyed("page", |ui| {
                ui.column(Style::default().padding(8.0).gap(6.0), |ui| {
                    for row in 0..6 {
                        ui.keyed(format!("row{row}"), |ui| {
                            ui.label(format!("A line of text {row}"));
                        });
                    }
                });
            });
        });
        let damage: Vec<_> = context.damage_regions().to_vec();
        let scene = context.scene();
        let partial = incremental
            .render_damaged(physical, 1.0, scene, CLEAR, &damage)
            .to_vec();
        let full = whole.render(physical, 1.0, scene, CLEAR).to_vec();
        assert_frames_match(&partial, &full, physical[0] as usize, step);
    };
    frame(&mut context, "the first frame");

    let button = context
        .node(context.find(&["bar", "menu", "menu0"]).unwrap())
        .unwrap()
        .bounds;
    let at = Point {
        x: button.x + button.width / 2.0,
        y: button.y + button.height / 2.0,
    };
    let click = |context: &mut Context| {
        context.event(Event::pointer_moved(at));
        context.event(Event::pointer_down());
        context.event(Event::pointer_up());
    };
    click(&mut context);
    frame(&mut context, "opening the menu");
    assert!(
        context.find(&["bar", "menu", "menu0", "$popup"]).is_some(),
        "the menu is open"
    );
    click(&mut context);
    frame(&mut context, "closing it with the same button");
    assert!(
        context.find(&["bar", "menu", "menu0", "$popup"]).is_none(),
        "the menu is closed"
    );
}

/// The overlays the test opens and closes, and the toast it raises once.
#[derive(Default)]
struct Over {
    dialog: bool,
    popover: bool,
}

#[derive(Clone)]
enum OverMsg {
    Dialog(bool),
    Popover(bool),
    Pick,
}

impl App for Over {
    type Message = OverMsg;

    fn init(&mut self, effects: &mut Effects<'_, OverMsg>) {
        effects.toast(Toast::new("Saved").duration(Duration::from_millis(600)));
    }

    fn update(&mut self, message: OverMsg, _effects: &mut Effects<'_, OverMsg>) {
        match message {
            OverMsg::Dialog(open) => self.dialog = open,
            OverMsg::Popover(open) => self.popover = open,
            OverMsg::Pick => {}
        }
    }

    fn view(&self, ui: &mut Ui<'_, OverMsg>) {
        ui.keyed("page", |ui| {
            ui.column(Style::default().padding(8.0).gap(6.0), |ui| {
                ui.keyed("title", |ui| ui.label("Overlays"));
                ui.keyed("hover", |ui| ui.button("Hover me"));
                ui.tooltip("What this button does");
                ui.keyed("area", |ui| {
                    ui.context_menu(
                        &[MenuItem::new("Cut"), MenuItem::new("Copy")],
                        Style::default()
                            .width(Length::Percent(1.0))
                            .height(Length::Px(60.0)),
                        |_| OverMsg::Pick,
                        |ui| ui.keyed("inside", |ui| ui.label("Right click here")),
                    );
                });
                ui.keyed("popover", |ui| {
                    ui.popover(
                        self.popover,
                        PopoverOptions::default(),
                        OverMsg::Popover,
                        |ui| {
                            ui.keyed("note", |ui| ui.label("A popover over the page"));
                        },
                    );
                });
                for row in 0..4 {
                    ui.keyed(format!("row{row}"), |ui| {
                        ui.label(format!("A line of text {row}"));
                    });
                }
                ui.dialog(
                    "dialog",
                    self.dialog,
                    DialogOptions::new("A dialog"),
                    OverMsg::Dialog,
                    |ui| ui.keyed("body", |ui| ui.label("Over everything")),
                );
            });
        });
    }
}

/// Runs a frame after a tick and checks it painted from damage against whole.
type Frame<'a> = dyn FnMut(&mut Context, &mut AppDriver<OverMsg>, &mut Over, Duration, &str) + 'a;

/// Everything the examples draw over their content: a tooltip on a dwell, a
/// context menu, a popover, a modal dialog with its scrim, and a toast that
/// expires on its own. Each covers part of the window and then goes, which
/// is where stale pixels come from.
#[test]
fn every_overlay_leaves_the_window_as_it_found_it() {
    let mut context = Context::new();
    let mut app = Over::default();
    let mut incremental = CpuRenderer::with_text_system(fonts());
    let mut whole = CpuRenderer::with_text_system(fonts());
    let physical = [SIZE.width as u32, SIZE.height as u32];
    let mut clock = Duration::ZERO;
    let mut driver = AppDriver::new(|| true);
    let mut frame = |context: &mut Context,
                     driver: &mut AppDriver<OverMsg>,
                     app: &mut Over,
                     tick: Duration,
                     step: &str| {
        clock += tick;
        context.set_now(clock);
        driver.frame(app, context, SIZE, &mut MonospaceMeasurer);
        let damage: Vec<_> = context.damage_regions().to_vec();
        let scene = context.scene();
        let partial = incremental
            .render_damaged(physical, 1.0, scene, CLEAR, &damage)
            .to_vec();
        let full = whole.render(physical, 1.0, scene, CLEAR).to_vec();
        assert_frames_match(&partial, &full, physical[0] as usize, step);
    };
    let tick = Duration::from_millis(16);
    frame(&mut context, &mut driver, &mut app, tick, "the first frame");
    // The toast is raised on the first frame and expires on its own.
    for step in 0..60 {
        frame(
            &mut context,
            &mut driver,
            &mut app,
            tick,
            &format!("toast frame {step}"),
        );
    }
    tooltip_and_context_menu(&mut context, &mut driver, &mut app, tick, &mut frame);
    popover_and_dialog(&mut context, &mut driver, &mut app, tick, &mut frame);
}

/// A tooltip after the dwell and a context menu, each gone again.
fn tooltip_and_context_menu(
    context: &mut Context,
    driver: &mut AppDriver<OverMsg>,
    app: &mut Over,
    tick: Duration,
    frame: &mut Frame<'_>,
) {
    let at = |context: &Context, path: &[&str]| {
        let bounds = context.node(context.find(path).unwrap()).unwrap().bounds;
        Point {
            x: bounds.x + bounds.width / 2.0,
            y: bounds.y + bounds.height / 2.0,
        }
    };
    // A tooltip appears after the dwell and goes when the pointer leaves.
    let hover = at(context, &["page", "hover"]);
    context.event(Event::pointer_moved(hover));
    frame(context, driver, app, tick, "hovering");
    frame(context, driver, app, TOOLTIP_DELAY, "the tooltip appearing");
    frame(context, driver, app, tick, "the tooltip settling");
    context.event(Event::pointer_moved(Point { x: 4.0, y: 4.0 }));
    frame(context, driver, app, tick, "the tooltip going");

    // A context menu over the page, then dismissed with Escape.
    let area = at(context, &["page", "area"]);
    context.event(Event::ContextMenu(area));
    frame(context, driver, app, tick, "the context menu");
    context.event(Event::KeyDown {
        key: Key::Escape,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    frame(context, driver, app, tick, "dismissing the context menu");
}

/// A popover and a modal dialog, one after the other and both at once, opened
/// and closed by the application.
fn popover_and_dialog(
    context: &mut Context,
    driver: &mut AppDriver<OverMsg>,
    app: &mut Over,
    tick: Duration,
    frame: &mut Frame<'_>,
) {
    // A popover, opened and closed by the application.
    driver.send(OverMsg::Popover(true));
    frame(context, driver, app, tick, "the popover");
    driver.send(OverMsg::Popover(false));
    frame(context, driver, app, tick, "closing the popover");

    // A modal dialog, with the scrim over everything.
    driver.send(OverMsg::Dialog(true));
    frame(context, driver, app, tick, "the dialog");
    frame(context, driver, app, tick, "the dialog settling");
    driver.send(OverMsg::Dialog(false));
    frame(context, driver, app, tick, "closing the dialog");
    frame(context, driver, app, tick, "after the dialog");

    // Both: the popover is on top of the window or beneath the dialog.
    for (message, step) in [
        (OverMsg::Popover(true), "the popover again"),
        (OverMsg::Dialog(true), "the dialog over the popover"),
        (OverMsg::Popover(false), "closing the popover beneath it"),
        (OverMsg::Popover(true), "the popover beneath the dialog"),
        (OverMsg::Dialog(false), "the popover on top again"),
        (OverMsg::Popover(false), "after both"),
    ] {
        driver.send(message);
        frame(context, driver, app, tick, step);
    }
}

/// A change at the top of the window and one at the bottom: two rectangles
/// are painted, not the box around them and the page between.
#[test]
fn changes_far_apart_repaint_two_regions_and_not_the_page_between_them() {
    let view = |ui: &mut Ui<'_>, color: Color| {
        ui.keyed("page", |ui| {
            ui.column(Style::default().padding(8.0), |ui| {
                for (key, height, color) in [
                    ("top", 16.0, Some(color)),
                    ("middle", 240.0, None),
                    ("bottom", 16.0, Some(color)),
                ] {
                    ui.keyed(key, |ui| {
                        ui.label(Label::new(key).style(Style {
                            foreground: color,
                            height: Length::Px(height),
                            ..Style::default()
                        }));
                    });
                }
            });
        });
    };
    let mut context = Context::new();
    let mut incremental = CpuRenderer::with_text_system(fonts());
    let mut whole = CpuRenderer::with_text_system(fonts());
    let physical = [SIZE.width as u32, SIZE.height as u32];
    let mut frame = |context: &mut Context, color: Color| {
        context.run(SIZE, &mut MonospaceMeasurer, |ui| view(ui, color));
        let damage: Vec<_> = context.damage_regions().to_vec();
        let scene = context.scene();
        let partial = incremental
            .render_damaged(physical, 1.0, scene, CLEAR, &damage)
            .to_vec();
        let full = whole.render(physical, 1.0, scene, CLEAR).to_vec();
        assert_frames_match(&partial, &full, physical[0] as usize, "a change");
        (damage, incremental.stats().redrawn)
    };
    frame(&mut context, Color::WHITE);
    let (damage, redrawn) = frame(&mut context, Color::rgb(200, 0, 0));
    assert_eq!(damage.len(), 2, "{damage:?}");
    let enclosing = damage[0].union(damage[1]);
    let between = (enclosing.width * enclosing.height) as u64;
    assert!(
        redrawn * 4 < between,
        "repainted {redrawn} pixels, the box around both is {between}"
    );
}

/// Whatever lies in the damage is painted, however many rectangles name it:
/// thirty scattered ones become a few regions, and none of them is lost.
#[test]
fn many_scattered_and_overlapping_rectangles_still_repaint_what_they_name() {
    let squares = |color: Color| Scene {
        size: SIZE,
        primitives: (0..30)
            .map(|index| Primitive::Quad {
                rect: Rect {
                    x: (index % 6) as f32 * 50.0,
                    y: (index / 6) as f32 * 60.0,
                    width: 6.0,
                    height: 6.0,
                },
                color,
                radius: 0.0,
            })
            .collect(),
    };
    let (before, after) = (
        squares(Color::rgb(200, 0, 0)),
        squares(Color::rgb(0, 0, 200)),
    );
    let mut incremental = CpuRenderer::with_text_system(fonts());
    let mut whole = CpuRenderer::with_text_system(fonts());
    let physical = [SIZE.width as u32, SIZE.height as u32];
    incremental.render_damaged(physical, 1.0, &before, CLEAR, &[]);
    let mut damage: Vec<Rect> = after
        .primitives
        .iter()
        .map(|primitive| match primitive {
            Primitive::Quad { rect, .. } => *rect,
            _ => unreachable!(),
        })
        .collect();
    // Two that overlap, and one that is empty.
    damage.push(Rect {
        x: 3.0,
        y: 3.0,
        width: 20.0,
        height: 20.0,
    });
    damage.push(Rect::default());
    let partial = incremental
        .render_damaged(physical, 1.0, &after, CLEAR, &damage)
        .to_vec();
    let redrawn = incremental.stats().redrawn;
    let full = whole.render(physical, 1.0, &after, CLEAR).to_vec();
    assert_frames_match(&partial, &full, physical[0] as usize, "thirty squares");
    assert!(redrawn < u64::from(physical[0]) * u64::from(physical[1]) / 4);
}

/// Damage that cuts through square quads between pixels: the part of each
/// that is painted again is covered as the whole quad was, so that it joins
/// what was kept without a seam.
#[test]
fn damage_cutting_through_square_quads_between_pixels_leaves_no_seam() {
    let quad = |x: f32, y: f32, width: f32, height: f32, color: Color| Primitive::Quad {
        rect: Rect {
            x,
            y,
            width,
            height,
        },
        color,
        radius: 0.0,
    };
    // Two quads with every edge between pixels, one of them translucent, and
    // a small one over both, which is the one that changes.
    let quads = |small: Color| Scene {
        size: SIZE,
        primitives: vec![
            quad(8.25, 6.5, 40.5, 20.25, Color::rgb(200, 40, 0)),
            quad(10.75, 9.3, 30.4, 30.6, Color(0, 60, 220, 128)),
            quad(14.5, 12.25, 6.25, 3.5, small),
        ],
    };
    let (before, after) = (
        quads(Color(240, 240, 0, 128)),
        quads(Color(0, 200, 120, 200)),
    );
    // Around the small quad, through the middle of the other two.
    let damage = [Rect {
        x: 13.5,
        y: 11.25,
        width: 9.0,
        height: 5.5,
    }];
    for scale in [1.0, 1.5] {
        let physical = [(SIZE.width * scale) as u32, (SIZE.height * scale) as u32];
        let mut incremental = CpuRenderer::with_text_system(fonts());
        incremental.render(physical, scale, &before, CLEAR);
        let partial = incremental
            .render_damaged(physical, scale, &after, CLEAR, &damage)
            .to_vec();
        let redrawn = incremental.stats().redrawn;
        let full = CpuRenderer::with_text_system(fonts())
            .render(physical, scale, &after, CLEAR)
            .to_vec();
        assert_frames_match(
            &partial,
            &full,
            physical[0] as usize,
            &format!("damage at scale {scale}"),
        );
        assert!(redrawn > 0 && redrawn < 400, "repainted {redrawn} pixels");
    }
}

/// At a fractional scale a damaged rectangle ends inside a pixel that a
/// neighbour outside it covers too. The pixel is cleared, so the neighbour
/// has to be painted again.
#[test]
fn a_neighbour_that_shares_a_pixel_with_the_damage_is_painted_again() {
    let row = |x: f32, color: Color| Primitive::Quad {
        rect: Rect {
            x,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        },
        color,
        radius: 0.0,
    };
    let rows = |left: Color| Scene {
        size: SIZE,
        primitives: vec![row(0.0, left), row(10.0, Color::rgb(0, 200, 0))],
    };
    let (before, after) = (rows(Color::rgb(200, 0, 0)), rows(Color::rgb(0, 0, 200)));
    let damage = [Rect {
        x: 0.0,
        y: 0.0,
        width: 10.0,
        height: 10.0,
    }];
    for scale in [1.25, 1.5, 1.75] {
        let physical = [(SIZE.width * scale) as u32, (SIZE.height * scale) as u32];
        let mut incremental = CpuRenderer::with_text_system(fonts());
        incremental.render(physical, scale, &before, CLEAR);
        let partial = incremental
            .render_damaged(physical, scale, &after, CLEAR, &damage)
            .to_vec();
        let full = CpuRenderer::with_text_system(fonts())
            .render(physical, scale, &after, CLEAR)
            .to_vec();
        assert_frames_match(
            &partial,
            &full,
            physical[0] as usize,
            &format!("damage at scale {scale}"),
        );
    }
}

/// Damage that cuts through curves, and through a turned layer, leaves them
/// covered and resampled as a whole frame has them.
#[test]
fn damage_cutting_through_curves_and_turned_layers_changes_no_pixel() {
    let shape = |color: Color| {
        let rect = Rect {
            x: 20.3,
            y: 20.7,
            width: 90.0,
            height: 60.0,
        };
        let turned = Transform::rotate(17.0).about(Point { x: 200.0, y: 60.0 });
        let inside = Rect {
            x: 160.0,
            y: 30.0,
            width: 80.0,
            height: 60.0,
        };
        Scene {
            size: SIZE,
            primitives: vec![
                Primitive::Quad {
                    rect,
                    color,
                    radius: 23.0,
                },
                Primitive::PushLayer {
                    bounds: inside,
                    opacity: 0.8,
                    transform: turned,
                },
                Primitive::Quad {
                    rect: inside,
                    color,
                    radius: 19.0,
                },
                Primitive::PopLayer,
            ],
        }
    };
    let (before, after) = (shape(Color::rgb(200, 0, 0)), shape(Color::rgb(0, 0, 200)));
    let physical = [SIZE.width as u32, SIZE.height as u32];
    // Strips of every height and width across both, so that the edges of the
    // damage fall across the corners in many places.
    let strips: Vec<Rect> = (0..24)
        .map(|at| Rect {
            x: 0.0,
            y: 18.0 + 3.0 * at as f32,
            width: SIZE.width,
            height: 1.0 + (at % 5) as f32,
        })
        .chain((0..40).map(|at| Rect {
            x: 18.0 + 6.0 * at as f32,
            y: 0.0,
            width: 1.0 + (at % 7) as f32,
            height: 120.0,
        }))
        .collect();
    let full = CpuRenderer::with_text_system(fonts())
        .render(physical, 1.0, &after, CLEAR)
        .to_vec();
    let mut incremental = CpuRenderer::with_text_system(fonts());
    for strip in strips {
        incremental.render(physical, 1.0, &before, CLEAR);
        let partial = incremental
            .render_damaged(physical, 1.0, &after, CLEAR, &[strip])
            .to_vec();
        incremental.render(physical, 1.0, &after, CLEAR);
        let cleared = |x: usize, y: usize| {
            let (x, y) = (x as f32, y as f32);
            x >= strip.x && x < strip.x + strip.width && y >= strip.y && y < strip.y + strip.height
        };
        let mut expected = CpuRenderer::with_text_system(fonts())
            .render(physical, 1.0, &before, CLEAR)
            .to_vec();
        for (at, pixel) in expected.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if cleared(at % physical[0] as usize, at / physical[0] as usize) {
                pixel.copy_from_slice(&full[at * 4..][..4]);
            }
        }
        assert_frames_match(
            &partial,
            &expected,
            physical[0] as usize,
            &format!("{strip:?}"),
        );
    }
}

/// A node that leaves with an effect is repainted where its ghost is, frame
/// by frame, and the window around it is kept.
#[test]
fn an_exiting_node_repaints_its_ghost_and_not_the_window() {
    use std::time::Duration;

    let view = |ui: &mut Ui<'_>, shown: bool| {
        ui.keyed("page", |ui| {
            ui.column(Style::default().padding(8.0).gap(6.0), |ui| {
                ui.keyed("title", |ui| ui.label("Exit"));
                if shown {
                    ui.keyed("toast", |ui| {
                        ui.label(Label::new("Saved").style(Style {
                            background: Some(Color::rgb(40, 120, 60)),
                            exit: Some(Box::new(Effect {
                                transition: Transition::new(200).easing(Easing::Linear),
                                ..Effect::slide(0.0, 12.0, 200)
                            })),
                            ..Style::default()
                        }));
                    });
                }
                ui.keyed("rest", |ui| ui.label(Label::new("The rest of the page")));
            });
        });
    };
    let mut context = Context::new();
    let mut incremental = CpuRenderer::with_text_system(fonts());
    let mut whole = CpuRenderer::with_text_system(fonts());
    let physical = [SIZE.width as u32, SIZE.height as u32];
    let area = u64::from(physical[0]) * u64::from(physical[1]);
    let mut frame = |context: &mut Context, at: u64, shown: bool| {
        context.set_now(Duration::from_millis(at));
        context.run(SIZE, &mut MonospaceMeasurer, |ui| view(ui, shown));
        let damage: Vec<_> = context.damage_regions().to_vec();
        let scene = context.scene();
        let partial = incremental
            .render_damaged(physical, 1.0, scene, CLEAR, &damage)
            .to_vec();
        let full = whole.render(physical, 1.0, scene, CLEAR).to_vec();
        assert_frames_match(&partial, &full, physical[0] as usize, &format!("{at} ms"));
        incremental.stats().redrawn
    };
    frame(&mut context, 0, true);
    frame(&mut context, 16, true);
    // Removed at 1000, gone at 1200: every frame up to there draws the ghost.
    for at in (1000..1200).step_by(16).chain([1200]) {
        let redrawn = frame(&mut context, at, false);
        assert!(redrawn < area / 4, "{at} ms repainted {redrawn} of {area}");
    }
    assert!(!context.animating());
}

/// What fades out under a dialog, or under a sibling in a translucent box,
/// never shows through what covers it, and what is repainted for it is the
/// same as the whole window painted again.
#[test]
fn a_node_that_exits_under_others_repaints_them_as_they_were() {
    let sheet = |ui: &mut Ui<'_>, name: &str, side: f32, color: Color, style: Style| {
        let style = Style {
            offset: Some((20.0, 20.0)),
            width: Length::Px(side),
            height: Length::Px(side),
            background: Some(color),
            ..style
        };
        ui.keyed(name, |ui| ui.container(style, |_| {}));
    };
    let view = |ui: &mut Ui<'_>, shown: bool, dialog: bool| {
        let page = Style {
            width: Length::Px(300.0),
            height: Length::Px(340.0),
            background: Some(Color::rgb(60, 60, 90)),
            ..Style::default().opacity(if dialog { 1.0 } else { 0.6 })
        };
        ui.keyed("page", |ui| {
            ui.container(page, |ui| {
                if shown {
                    let leaving = Style::default().exit(Effect::fade(200));
                    sheet(ui, "gone", 250.0, Color::rgb(255, 0, 0), leaving);
                }
                if !dialog {
                    sheet(ui, "cover", 200.0, Color::rgb(0, 90, 0), Style::default());
                }
            });
        });
        let options = DialogOptions::new("On top");
        ui.dialog("dialog", dialog, options, |_| (), |ui| ui.label("Body"));
    };
    for (dialog, scale) in [(true, 1.0), (true, 1.5), (false, 1.0), (false, 1.5)] {
        let mut context = Context::new();
        let mut incremental = CpuRenderer::with_text_system(fonts());
        let mut whole = CpuRenderer::with_text_system(fonts());
        let physical = [SIZE.width, SIZE.height].map(|side| (side * scale) as u32);
        let mut frame = |at: u64, shown: bool| {
            context.set_now(Duration::from_millis(at));
            context.run(SIZE, &mut MonospaceMeasurer, |ui| view(ui, shown, dialog));
            let damage = context.damage_regions().to_vec();
            let scene = context.scene();
            let partial = incremental
                .render_damaged(physical, scale, scene, CLEAR, &damage)
                .to_vec();
            let full = whole.render(physical, scale, scene, CLEAR).to_vec();
            let name = format!("dialog {dialog}, scale {scale}, {at} ms");
            assert_frames_match(&partial, &full, physical[0] as usize, &name);
            // Inside the dialog's panel, or the sibling that covers it.
            let (x, y) = if dialog { (160.0, 170.0) } else { (60.0, 60.0) };
            let at = (y * scale) as usize * physical[0] as usize + (x * scale) as usize;
            full.as_chunks::<4>().0[at]
        };
        let covered = frame(0, true);
        for at in (1000..1200).step_by(16).chain([1200]) {
            assert_eq!(frame(at, false), covered, "dialog {dialog}, {at} ms");
        }
        assert!(!context.animating());
    }
}

/// A progress bar of unknown length and a spinner move by themselves, and
/// what they need from the window is their own boxes and nothing around them.
#[test]
fn busy_indicators_repaint_their_own_boxes_and_not_the_window() {
    use std::time::Duration;

    let view = |ui: &mut Ui<'_>| {
        ui.keyed("page", |ui| {
            ui.column(Style::default().padding(8.0).gap(6.0), |ui| {
                ui.keyed("title", |ui| ui.label("Progress"));
                ui.keyed("bar", |ui| ui.progress(Progress::new("Sync"), None));
                ui.keyed("spinner", |ui| ui.spinner("Loading"));
                ui.keyed("rest", |ui| ui.label(Label::new("The rest of the page")));
            });
        });
    };
    let mut context = Context::new();
    let mut incremental = CpuRenderer::with_text_system(fonts());
    let mut whole = CpuRenderer::with_text_system(fonts());
    let physical = [SIZE.width as u32, SIZE.height as u32];
    let area = u64::from(physical[0]) * u64::from(physical[1]);
    let mut frame = |context: &mut Context, at: u64| {
        context.set_now(Duration::from_millis(at));
        context.run(SIZE, &mut MonospaceMeasurer, view);
        let damage: Vec<_> = context.damage_regions().to_vec();
        let scene = context.scene();
        let partial = incremental
            .render_damaged(physical, 1.0, scene, CLEAR, &damage)
            .to_vec();
        let full = whole.render(physical, 1.0, scene, CLEAR).to_vec();
        assert_frames_match(&partial, &full, physical[0] as usize, &format!("{at} ms"));
        incremental.stats().redrawn
    };
    frame(&mut context, 0);
    for at in (100..1500).step_by(100) {
        let redrawn = frame(&mut context, at);
        assert!(redrawn > 0, "{at} ms: the bar moved");
        assert!(redrawn < area / 8, "{at} ms repainted {redrawn} of {area}");
    }
    assert!(context.animating());
}

/// A switch eases its thumb across for a moment after it is toggled; every
/// frame of that is painted from damage as it is in full, and none of it
/// repaints much of the window.
#[test]
fn a_switch_easing_repaints_its_own_box_and_not_the_window() {
    use std::time::Duration;

    let view = |ui: &mut Ui<'_>, on: bool| {
        ui.keyed("page", |ui| {
            ui.column(Style::default().padding(8.0).gap(6.0), |ui| {
                ui.keyed("title", |ui| ui.label("Switch"));
                ui.keyed("wifi", |ui| ui.switch(Switch::new("Wi-Fi"), on, |_| ()));
                ui.keyed("rest", |ui| ui.label(Label::new("The rest of the page")));
            });
        });
    };
    let mut context = Context::new();
    let mut incremental = CpuRenderer::with_text_system(fonts());
    let mut whole = CpuRenderer::with_text_system(fonts());
    let physical = [SIZE.width as u32, SIZE.height as u32];
    let area = u64::from(physical[0]) * u64::from(physical[1]);
    let mut frame = |context: &mut Context, at: u64, on: bool| {
        context.set_now(Duration::from_millis(at));
        context.run(SIZE, &mut MonospaceMeasurer, |ui| view(ui, on));
        let damage: Vec<_> = context.damage_regions().to_vec();
        let scene = context.scene();
        let partial = incremental
            .render_damaged(physical, 1.0, scene, CLEAR, &damage)
            .to_vec();
        let full = whole.render(physical, 1.0, scene, CLEAR).to_vec();
        assert_frames_match(&partial, &full, physical[0] as usize, &format!("{at} ms"));
        incremental.stats().redrawn
    };
    frame(&mut context, 0, false);
    // The frame that declares the new value, then each one until it settles.
    let mut at = 1000;
    let mut frames = 0;
    loop {
        let redrawn = frame(&mut context, at, true);
        assert!(redrawn < area / 4, "{at} ms repainted {redrawn} of {area}");
        frames += 1;
        if !context.animating() {
            break;
        }
        at += 20;
        assert!(frames < 20, "the thumb never settled");
    }
    assert!(frames > 2, "the thumb moved over several frames");
    // And back, which is the same in the other direction.
    at += 500;
    loop {
        let redrawn = frame(&mut context, at, false);
        assert!(redrawn < area / 4, "{at} ms repainted {redrawn} of {area}");
        if !context.animating() {
            break;
        }
        at += 20;
    }
}

/// Dragging a thumb of a range slider moves it, the fill between the thumbs
/// and its ring; every frame is painted from damage as it is in full, and
/// none of it repaints much of the window.
#[test]
fn dragging_a_range_slider_thumb_repaints_the_slider_and_not_the_window() {
    let view = |ui: &mut Ui<'_>, low: f64, high: f64| {
        ui.keyed("page", |ui| {
            ui.column(Style::default().padding(8.0).gap(6.0), |ui| {
                ui.keyed("title", |ui| ui.label("Range"));
                ui.keyed("price", |ui| {
                    ui.range_slider("Price", low..=high, 0.0..=100.0, 10.0, |_| ())
                });
                ui.keyed("rest", |ui| ui.label(Label::new("The rest of the page")));
            });
        });
    };
    let mut context = Context::new();
    let mut incremental = CpuRenderer::with_text_system(fonts());
    let mut whole = CpuRenderer::with_text_system(fonts());
    let physical = [SIZE.width as u32, SIZE.height as u32];
    let area = u64::from(physical[0]) * u64::from(physical[1]);
    let mut frame = |context: &mut Context, low: f64, high: f64| {
        context.run(SIZE, &mut MonospaceMeasurer, |ui| view(ui, low, high));
        let damage: Vec<_> = context.damage_regions().to_vec();
        let scene = context.scene();
        let partial = incremental
            .render_damaged(physical, 1.0, scene, CLEAR, &damage)
            .to_vec();
        let full = whole.render(physical, 1.0, scene, CLEAR).to_vec();
        assert_frames_match(&partial, &full, physical[0] as usize, "range slider");
        incremental.stats().redrawn
    };
    let values = |context: &Context| {
        let value = |name: &str| {
            let id = context.find(&["page", "price", name]).unwrap();
            context.node(id).unwrap().numeric.unwrap().value
        };
        (value("$minimum"), value("$maximum"))
    };
    let (mut low, mut high) = (20.0, 80.0);
    frame(&mut context, low, high);
    let bounds = context
        .node(context.find(&["page", "price"]).unwrap())
        .unwrap()
        .bounds;
    let at = |fraction: f32| Point {
        x: bounds.x + 12.0 + (bounds.width - 24.0) * fraction,
        y: bounds.y + bounds.height - 15.0,
    };
    context.event(Event::pointer_moved(at(0.2)));
    context.event(Event::pointer_down());
    for step in [0.3, 0.4, 0.55, 0.9] {
        context.event(Event::pointer_moved(at(step)));
        (low, high) = values(&context);
        let redrawn = frame(&mut context, low, high);
        assert!(redrawn < area / 4, "repainted {redrawn} of {area}");
    }
    context.event(Event::pointer_up());
    assert_eq!((low, high), (80.0, 80.0), "stopped at the other thumb");
    // The other thumb, and the ring that follows the keyboard.
    context.event(Event::pointer_moved(at(0.8)));
    context.event(Event::pointer_down());
    context.event(Event::pointer_moved(at(0.4)));
    (low, high) = values(&context);
    frame(&mut context, low, high);
    context.event(Event::pointer_up());
    context.event(Event::KeyDown {
        key: Key::Tab,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    context.event(Event::KeyUp(Key::Tab));
    let redrawn = frame(&mut context, low, high);
    assert!(redrawn < area / 4, "repainted {redrawn} of {area}");
}

/// Selecting text of a selectable label moves its highlight from frame to
/// frame; every frame is painted from damage as it is in full, and none of
/// it repaints much of the window.
#[test]
fn selecting_label_text_repaints_the_label_and_not_the_window() {
    let view = |ui: &mut Ui<'_>| {
        ui.keyed("page", |ui| {
            ui.column(Style::default().padding(8.0).gap(6.0), |ui| {
                ui.keyed("title", |ui| ui.label("Selectable"));
                ui.keyed("note", |ui| {
                    ui.label(Label::new("Order 4711 shipped on Monday").selectable());
                });
                ui.keyed("rest", |ui| ui.label(Label::new("The rest of the page")));
            });
        });
    };
    let mut context = Context::new();
    let mut incremental = CpuRenderer::with_text_system(fonts());
    let mut whole = CpuRenderer::with_text_system(fonts());
    let physical = [SIZE.width as u32, SIZE.height as u32];
    let area = u64::from(physical[0]) * u64::from(physical[1]);
    let mut frame = |context: &mut Context| {
        context.run(SIZE, &mut MonospaceMeasurer, view);
        let damage: Vec<_> = context.damage_regions().to_vec();
        let scene = context.scene();
        let partial = incremental
            .render_damaged(physical, 1.0, scene, CLEAR, &damage)
            .to_vec();
        let full = whole.render(physical, 1.0, scene, CLEAR).to_vec();
        assert_frames_match(&partial, &full, physical[0] as usize, "selection");
        incremental.stats().redrawn
    };
    frame(&mut context);
    let bounds = context
        .node(context.find(&["page", "note"]).unwrap())
        .unwrap()
        .bounds;
    let at = |column: f32| Point {
        x: bounds.x + column * 9.6 + 1.0,
        y: bounds.y + bounds.height / 2.0,
    };
    context.event(Event::pointer_moved(at(0.0)));
    context.event(Event::pointer_down());
    for column in [2.0, 6.0, 11.0, 5.0] {
        context.event(Event::pointer_moved(at(column)));
        let redrawn = frame(&mut context);
        assert!(redrawn < area / 4, "repainted {redrawn} of {area}");
    }
    context.event(Event::pointer_up());
    // Tab moves on, and the selection it leaves is drawn dimmed.
    context.event(Event::KeyDown {
        key: Key::Tab,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    context.event(Event::KeyUp(Key::Tab));
    let redrawn = frame(&mut context);
    assert!(redrawn < area / 4, "repainted {redrawn} of {area}");
}

/// The box the transformed node in `transformed_view` is drawn in.
const CANVAS: Rect = Rect {
    x: 8.0,
    y: 8.0,
    width: 240.0,
    height: 200.0,
};

/// A photo-like box with `transform` in a canvas that clips it, as the
/// gestures example draws one, holding a label that says `note`. Without a
/// transform there is no box.
fn transformed_view(ui: &mut Ui<'_>, transform: Option<glassmere_core::Transform>, note: &str) {
    ui.keyed("page", |ui| {
        ui.column(Style::default().padding(CANVAS.x), |ui| {
            ui.keyed("canvas", |ui| {
                let canvas = Style {
                    width: Length::Px(CANVAS.width),
                    height: Length::Px(CANVAS.height),
                    background: Some(Color::rgb(30, 40, 60)),
                    align_items: glassmere_core::Align::Center,
                    justify_content: glassmere_core::Justify::Center,
                    ..Style::default()
                };
                ui.column(canvas, |ui| {
                    let Some(transform) = transform else {
                        return;
                    };
                    let photo = Style {
                        width: Length::Px(80.0),
                        height: Length::Px(50.0),
                        radius: 6.0,
                        background: Some(Color::rgb(230, 140, 90)),
                        transform,
                        ..Style::default()
                    };
                    ui.keyed("photo", |ui| {
                        ui.column(photo, |ui| ui.keyed("note", |ui| ui.label(note)));
                    });
                });
            });
            ui.keyed("rest", |ui| ui.label("The rest of the page"));
        });
    });
}

/// A transformed node is drawn where its transform puts it, not in its box:
/// zooming, panning and turning it repaints where it was drawn and where it
/// is drawn now, cut to the canvas that clips it, and so does a change inside
/// it and its transform going away.
#[test]
fn a_transformed_node_repaints_where_it_was_drawn_and_where_it_is() {
    use glassmere_core::Transform;

    let mut context = Context::new();
    let mut incremental = CpuRenderer::with_text_system(fonts());
    let mut whole = CpuRenderer::with_text_system(fonts());
    let physical = [SIZE.width as u32, SIZE.height as u32];
    let mut frame =
        |context: &mut Context, transform: Option<Transform>, note: &str, step: &str| {
            context.run(SIZE, &mut MonospaceMeasurer, |ui| {
                transformed_view(ui, transform, note);
            });
            let damage: Vec<_> = context.damage_regions().to_vec();
            let scene = context.scene();
            let partial = incremental
                .render_damaged(physical, 1.0, scene, CLEAR, &damage)
                .to_vec();
            let full = whole.render(physical, 1.0, scene, CLEAR).to_vec();
            assert_frames_match(&partial, &full, physical[0] as usize, step);
            damage
        };
    let at = |zoom: f32, x: f32, y: f32, turn: f32| {
        Some(Transform {
            translate: (x, y),
            scale: (zoom, zoom),
            rotate: turn,
        })
    };
    frame(
        &mut context,
        Some(Transform::IDENTITY),
        "a",
        "the first frame",
    );
    // A fast zoom in from 1.35, as a wheel's notches give it, then out.
    let mut zoom = 1.35;
    frame(&mut context, at(zoom, 0.0, 0.0, 0.0), "a", "zoom 1.35");
    for notch in 0..15 {
        zoom *= 1.15;
        let damage = frame(
            &mut context,
            at(zoom, 0.0, 0.0, 0.0),
            "a",
            &format!("zooming in, notch {notch}"),
        );
        // Nothing past the canvas, which clips the photo, is repainted.
        for rect in damage {
            assert_eq!(rect.intersect(CANVAS), rect, "notch {notch}");
        }
    }
    for notch in 0..20 {
        zoom = (zoom / 1.3).max(0.3);
        frame(
            &mut context,
            at(zoom, 0.0, 0.0, 0.0),
            "a",
            &format!("zooming out, notch {notch}"),
        );
    }
    for step in 0..6 {
        let offset = step as f32 * 17.0;
        frame(
            &mut context,
            at(1.2, offset, -offset / 2.0, 0.0),
            "a",
            &format!("panning, step {step}"),
        );
    }
    for step in 0..6 {
        frame(
            &mut context,
            at(1.5, 20.0, 10.0, step as f32 * 25.0),
            "a",
            &format!("turning, step {step}"),
        );
    }
    // What is inside the node changes while its transform does not.
    frame(
        &mut context,
        at(1.5, 20.0, 10.0, 125.0),
        "bbb",
        "its label changing",
    );
    frame(
        &mut context,
        Some(Transform::IDENTITY),
        "bbb",
        "the transform going",
    );
    frame(
        &mut context,
        at(3.0, -30.0, 20.0, 10.0),
        "bbb",
        "zoomed again",
    );
    frame(&mut context, None, "bbb", "the node going");
}

/// A button that lifts and grows on hover, eased, as the Lift button of the
/// animations example does: every frame of the lift and of the drop is
/// painted from damage as in full, and none repaints the whole window.
#[test]
fn a_button_lifting_on_hover_repaints_where_it_is_drawn_and_not_the_window() {
    use glassmere_core::{Paint, Transform};

    let view = |ui: &mut Ui<'_>| {
        ui.keyed("page", |ui| {
            ui.column(Style::default().padding(12.0).gap(6.0), |ui| {
                ui.keyed("title", |ui| ui.label("Lift"));
                ui.keyed("lift", |ui| {
                    ui.button(Button::new("Lift").style(
                        Style::button().transition(Transition::new(160)).on_hover(
                            Paint::transform(Transform {
                                translate: (0.0, -3.0),
                                scale: (1.06, 1.06),
                                rotate: 0.0,
                            }),
                        ),
                    ))
                });
                ui.keyed("rest", |ui| ui.label("The rest of the page"));
            });
        });
    };
    let mut context = Context::new();
    let mut incremental = CpuRenderer::with_text_system(fonts());
    let mut whole = CpuRenderer::with_text_system(fonts());
    let physical = [SIZE.width as u32, SIZE.height as u32];
    let area = u64::from(physical[0]) * u64::from(physical[1]);
    let mut clock = 0;
    let mut frame = |context: &mut Context, step: &str| {
        clock += 16;
        context.set_now(Duration::from_millis(clock));
        context.run(SIZE, &mut MonospaceMeasurer, view);
        let damage: Vec<_> = context.damage_regions().to_vec();
        let scene = context.scene();
        let partial = incremental
            .render_damaged(physical, 1.0, scene, CLEAR, &damage)
            .to_vec();
        let full = whole.render(physical, 1.0, scene, CLEAR).to_vec();
        assert_frames_match(&partial, &full, physical[0] as usize, step);
        incremental.stats().redrawn
    };
    frame(&mut context, "the first frame");
    let bounds = context
        .node(context.find(&["page", "lift"]).unwrap())
        .unwrap()
        .bounds;
    for (pointer, what) in [
        (
            Point {
                x: bounds.x + bounds.width / 2.0,
                y: bounds.y + bounds.height / 2.0,
            },
            "lifting",
        ),
        (Point { x: 300.0, y: 340.0 }, "dropping"),
    ] {
        context.event(Event::pointer_moved(pointer));
        let mut frames = 0;
        loop {
            let redrawn = frame(&mut context, &format!("{what}, frame {frames}"));
            assert!(redrawn < area / 4, "{what} repainted {redrawn} of {area}");
            frames += 1;
            if !context.animating() {
                break;
            }
            assert!(frames < 30, "{what} never settled");
        }
        assert!(frames > 2, "{what} took several frames");
    }
}

/// What a log view shows at `tick`: about `bytes` bytes of lines, the last of
/// which no other tick has.
fn log_tail(tick: usize, bytes: usize) -> String {
    let mut text = String::new();
    let mut line = tick;
    while text.len() < bytes {
        text.insert_str(
            0,
            &format!("[{line:06}] request served in {} ms\n", line % 97),
        );
        line = line.wrapping_sub(1);
    }
    text
}

const LOG_AREA: Rect = Rect {
    x: 8.0,
    y: 8.0,
    width: 300.0,
    height: 200.0,
};

fn log_scene(text: String) -> Scene {
    Scene {
        size: Size::new(320.0, 240.0),
        primitives: vec![Primitive::Text {
            rect: LOG_AREA,
            text,
            font_size: 11.0,
            color: Color(20, 20, 20, 255),
        }],
    }
}

/// Paints `text` of each frame over the last one with the text's own
/// rectangle as damage, as a whole frame beside it, and returns the most
/// shaped blocks the renderer held.
fn paint_changing_text(texts: impl Iterator<Item = String>) -> usize {
    let physical = [320, 240];
    let mut incremental = CpuRenderer::with_text_system(fonts());
    let mut whole = CpuRenderer::with_text_system(fonts());
    let mut most = 0;
    for (frame, text) in texts.enumerate() {
        let scene = log_scene(text);
        let damage: &[Rect] = if frame == 0 { &[] } else { &[LOG_AREA] };
        let partial = incremental
            .render_damaged(physical, 1.0, &scene, CLEAR, damage)
            .to_vec();
        let full = whole.render(physical, 1.0, &scene, CLEAR).to_vec();
        assert_frames_match(
            &partial,
            &full,
            physical[0] as usize,
            &format!("frame {frame}"),
        );
        most = most.max(incremental.text_system().buffers.len());
    }
    most
}

#[test]
fn a_text_that_grows_by_a_line_each_frame_is_not_kept_shaped_forever() {
    let mut text = log_tail(0, 8_000);
    let grown = (0..40).map(|frame| {
        text.push_str(&format!("[{:06}] streamed line\n", 1000 + frame));
        text.clone()
    });
    let most = paint_changing_text(grown);
    // The text is 8 KB at least; the last whole frame held up to 16 KB.
    let bound = 2 + (64 * 1024usize + 16_000).div_ceil(8_000);
    assert!(
        most <= bound,
        "{most} shaped blocks held, at most {bound} wanted"
    );
}

/// Frames painted in part keep the text they shaped until a whole frame lets
/// it go, so a big text that differs on every frame is held once per frame
/// until the bytes of stale text pass the last whole frame's text plus 64 KiB:
/// the one block of the scene, and at most one more per frame that fits in
/// 64 KiB plus the frame that passes it.
#[test]
fn a_label_that_changes_every_frame_is_not_kept_shaped_forever() {
    let bytes = 10_000;
    let mut renderer = CpuRenderer::with_text_system(fonts());
    let mut whole = CpuRenderer::with_text_system(fonts());
    let mut context = Context::new();
    let physical = [320, 240];
    let mut most = 0;
    for frame in 0..40 {
        let text = log_tail(frame, bytes);
        context.run(Size::new(320.0, 240.0), renderer.text_system(), |ui| {
            ui.label(text.as_str());
        });
        let damage: Vec<Rect> = if frame == 0 {
            Vec::new()
        } else {
            context.damage_regions().to_vec()
        };
        let scene = context.scene();
        let partial = renderer
            .render_damaged(physical, 1.0, scene, CLEAR, &damage)
            .to_vec();
        let full = whole.render(physical, 1.0, scene, CLEAR).to_vec();
        assert_frames_match(&partial, &full, 320, &format!("frame {frame}"));
        most = most.max(renderer.text_system().buffers.len());
    }
    let bound = 2 + (64 * 1024usize).div_ceil(bytes);
    assert!(
        most <= bound,
        "{most} shaped blocks held, at most {bound} wanted"
    );
}

/// The saving of frames painted in part is kept for small texts: a clock
/// holds a block of 40 bytes per frame, far from the budget.
#[test]
fn a_small_text_that_changes_every_frame_is_still_painted_in_part() {
    let physical = [320, 240];
    let area = u64::from(physical[0]) * u64::from(physical[1]);
    let mut renderer = CpuRenderer::with_text_system(fonts());
    for frame in 0..=200 {
        let scene = log_scene(format!("{frame:>40}"));
        let damage: &[Rect] = if frame == 0 { &[] } else { &[LOG_AREA] };
        renderer.render_damaged(physical, 1.0, &scene, CLEAR, damage);
        if frame > 0 {
            let redrawn = renderer.stats().redrawn;
            assert!(redrawn < area, "frame {frame} was painted whole");
        }
    }
}

/// What a mask smaller than the shape could cover differently: the edge a fill
/// closes by itself, a curve the surface cuts and a curve that turns back.
#[test]
fn repainting_a_part_of_an_awkward_shape_changes_no_pixel() {
    use glassmere_scene::{GradientStop, Path, Point};
    let at = |x, y| Point { x, y };
    let paint = Color(150, 31, 25, 231);
    let mut open = Path::new();
    open.move_to(at(53.295, 88.92))
        .line_to(at(57.915, 24.072))
        .cubic_to(at(116.265, 64.08), at(42.975, 48.78), at(124.785, 44.4));
    let open = Primitive::Path {
        path: open,
        fill: Some(paint.into()),
        stroke: None,
    };
    let cut_by_the_surface = Primitive::Gradient {
        rect: Rect {
            x: 94.0,
            y: 76.0,
            width: 60.0,
            height: 35.0,
        },
        radius: 10.03,
        from: at(0.0, 0.0),
        to: at(1.0, 1.0),
        stops: vec![
            GradientStop {
                at: 0.0,
                color: paint,
            },
            GradientStop {
                at: 1.0,
                color: Color(5, 189, 132, 130),
            },
        ],
        radial: false,
    };
    let mut turning = Path::new();
    turning
        .move_to(at(10.0, 60.0))
        .cubic_to(at(190.0, -30.0), at(-60.0, 10.0), at(120.0, 110.0));
    let turning = Primitive::Path {
        path: turning,
        fill: Some(paint.into()),
        stroke: None,
    };
    for (name, shape) in [
        ("open", open),
        ("cut", cut_by_the_surface),
        ("turning", turning),
    ] {
        for scale in [1.0, 1.25, 1.5] {
            let scene = Scene {
                size: Size::new(150.0, 120.0),
                primitives: vec![shape.clone()],
            };
            let size = [(150.0 * scale) as u32, (120.0 * scale) as u32];
            let mut renderer = CpuRenderer::new();
            let full = renderer.render(size, scale, &scene, Color::WHITE).to_vec();
            for tile in 0..120_u16 {
                let damage = [Rect {
                    x: f32::from(tile % 12) * 12.5,
                    y: f32::from(tile / 12) * 12.0,
                    width: 12.5,
                    height: 12.0,
                }];
                let part = renderer.render_damaged(size, scale, &scene, Color::WHITE, &damage);
                assert!(part == full, "{name} at {scale}, tile {tile}");
            }
        }
    }
}

/// With reduced motion an animated node holds its last frame. Switching the
/// setting off draws it where the animation is, and that has to be painted.
#[test]
fn an_animation_resuming_after_reduced_motion_is_painted() {
    use glassmere_core::{Animation, Keyframe, Repeat};

    let mut context = Context::new();
    let mut incremental = CpuRenderer::with_text_system(fonts());
    let mut whole = CpuRenderer::with_text_system(fonts());
    let physical = [SIZE.width as u32, SIZE.height as u32];
    let mut frame = |context: &mut Context, step: &str| {
        context.run(SIZE, &mut MonospaceMeasurer, |ui| {
            let mut style = Style::default();
            let keyframes = vec![
                Keyframe::at(0.0).background(Color::rgb(200, 60, 60)),
                Keyframe::at(1.0).background(Color::rgb(60, 60, 200)),
            ];
            style.animation = Some(Box::new(
                Animation::new(keyframes, 400).repeat(Repeat::Forever),
            ));
            style.width = Length::Px(120.0);
            style.height = Length::Px(20.0);
            ui.keyed("bar", |ui| ui.container(style, |_| {}));
            // Damage of its own in every frame: a frame with none is painted
            // whole, which would hide what the animation left.
            ui.keyed("step", |ui| ui.label(step));
        });
        let damage = context.damage_regions().to_vec();
        let partial = incremental
            .render_damaged(physical, 1.0, context.scene(), CLEAR, &damage)
            .to_vec();
        let full = whole.render(physical, 1.0, context.scene(), CLEAR).to_vec();
        assert_frames_match(&partial, &full, physical[0] as usize, step);
    };
    frame(&mut context, "the first frame");
    context.set_reduced_motion(true);
    frame(&mut context, "holding still");
    context.set_now(Duration::from_millis(600));
    context.set_reduced_motion(false);
    frame(&mut context, "turning motion on");
}

/// A faded box more than twice as wide as the window, or than 8192 pixels, is
/// drawn at a lower resolution, so what changes inside it smears past its own
/// pixels.
#[test]
fn a_change_inside_an_oversized_faded_box_repaints_what_it_smears_into() {
    for (window, scale, wide) in [
        (320.0, 1.0, 900.0),
        (4200.0, 1.0, 8300.0),
        (2100.0, 2.0, 4150.0),
        (700.0, 6.0, 1390.0),
    ] {
        change_in_a_faded_box(window, scale, wide);
    }
}

/// One that fills the window is drawn as it is, however large, so a change in
/// it costs what has changed.
#[test]
fn a_change_inside_a_faded_box_as_wide_as_a_large_window_repaints_only_itself() {
    for wide in [2560.0, 8300.0] {
        let damage = change_in_a_faded_box(wide, 1.0, wide);
        assert!(damage.iter().all(|rect| rect.height < 20.0), "{damage:?}");
    }
}

/// Paints a faded box and then a new colour for the row in it, and returns
/// the damage of the second frame, which gives what a whole frame does.
fn change_in_a_faded_box(window: f32, scale: f32, wide: f32) -> Vec<Rect> {
    let size = Size::new(window, 60.0);
    let mut context = Context::new();
    // A display of 200 % at most; the rest of the scale is the zoom.
    context.set_zoom((scale / 2.0).max(1.0));
    let mut incremental = CpuRenderer::with_text_system(fonts());
    let mut whole = CpuRenderer::with_text_system(fonts());
    let physical = [(size.width * scale) as u32, (size.height * scale) as u32];
    let mut frame = |context: &mut Context, color: Color, step: &str| {
        context.run(size, &mut MonospaceMeasurer, |ui| {
            ui.keyed("page", |ui| {
                ui.column(Style::default(), |ui| {
                    let mut faded = Style::default().width(Length::Px(wide)).padding(9.0);
                    faded.opacity = 0.5;
                    ui.keyed("faded", |ui| {
                        ui.column(faded, |ui| {
                            let mut row = Style::default()
                                .width(Length::Percent(1.0))
                                .height(Length::Px(17.0));
                            row.background = Some(color);
                            ui.keyed("row", |ui| ui.container(row, |_| {}));
                        });
                    });
                });
            });
        });
        let damage = context.damage_regions().to_vec();
        let partial = incremental
            .render_damaged(physical, scale, context.scene(), CLEAR, &damage)
            .to_vec();
        let full = whole
            .render(physical, scale, context.scene(), CLEAR)
            .to_vec();
        let step = format!("{step}, a window {window} wide at {scale}");
        assert_frames_match(&partial, &full, physical[0] as usize, &step);
        damage
    };
    frame(&mut context, Color::rgb(200, 60, 60), "the first frame");
    frame(&mut context, Color::rgb(60, 200, 60), "a new row colour")
}
