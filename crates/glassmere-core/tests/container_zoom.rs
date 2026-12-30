//! Containers with a scale of their own: `Ui::zoomed` and `Ui::scale_to_fit`.

mod support;

use glassmere_core::{
    App, AreaBuilder, Context, DialogOptions, Effects, Event, EventArea, Key, Label, Length,
    MenuItem, Modifiers, MonospaceMeasurer, ScaleToFit, Style, UiEvent,
};
use glassmere_scene::{Point, Primitive, Rect, Size};
use glassmere_widgets::UiWidgets;
use std::cell::RefCell;
use std::time::Duration;
use support::{Driven, Host, act, bounds, center, click, on};

type Ui<'a> = glassmere_core::Ui<'a, glassmere_core::app::Action<Page>>;

#[derive(Default)]
struct Page {
    scale: f32,
    volume: f64,
    text: String,
    choice: usize,
    picked: Option<usize>,
    heard: Vec<UiEvent>,
}

fn fill() -> Style {
    Style::default()
        .width(Length::Percent(1.0))
        .height(Length::Percent(1.0))
}

fn page(state: &Page, ui: &mut Ui<'_>) {
    let style = fill().padding(12.0).gap(8.0);
    ui.keyed("zoom", |ui| {
        ui.zoomed(style, state.scale, |ui| {
            ui.label("Title");
            ui.keyed("agree", |ui| {
                ui.checkbox("Agree", true, |_| act(|_| {}));
            });
            ui.keyed("volume", |ui| {
                ui.slider(
                    "Volume",
                    state.volume,
                    0.0..=100.0,
                    1.0,
                    on(|s: &mut Page, volume: f64| s.volume = volume),
                );
            });
            ui.keyed("name", |ui| {
                ui.text_input(
                    "Name",
                    &state.text,
                    on(|s: &mut Page, text: String| s.text = text),
                );
            });
            ui.keyed("order", |ui| {
                ui.label(Label::new("Order 4711 shipped").selectable());
            });
            ui.keyed("size", |ui| {
                ui.combo_box(
                    "Size",
                    state.choice,
                    &["Small", "Medium", "Large"],
                    on(|s: &mut Page, choice: usize| s.choice = choice),
                );
            });
            ui.keyed("area", |ui| {
                ui.context_menu(
                    &[
                        MenuItem::new("Copy"),
                        MenuItem::new("Remember this one for a later time"),
                    ],
                    Style::default()
                        .width(Length::Px(200.0))
                        .height(Length::Px(30.0)),
                    on(|s: &mut Page, index: usize| s.picked = Some(index)),
                    |ui| ui.label("Right-click"),
                );
            });
            ui.keyed("scroll", |ui| {
                ui.scroll(Style::default().height(Length::Px(60.0)), |ui| {
                    for row in 0..10 {
                        ui.keyed(format!("{row}"), |ui| ui.label(format!("Row {row}")));
                    }
                });
            });
        });
    });
}

/// The page 1:1 in a window, and at 2 in one of twice the size: all that is
/// done to one is done to the other, and they are to draw the same.
struct Twins {
    plain: Driven<Page>,
    double: Driven<Page>,
}

impl Twins {
    fn new() -> Self {
        let at = |scale: f32| {
            let state = Page {
                scale,
                volume: 40.0,
                text: "ada".into(),
                ..Page::default()
            };
            Driven::new(Size::new(400.0 * scale, 480.0 * scale), state, page)
        };
        Self {
            plain: at(1.0),
            double: at(2.0),
        }
    }

    fn each(&mut self, mut act: impl FnMut(&mut Driven<Page>, f32)) {
        act(&mut self.plain, 1.0);
        act(&mut self.double, 2.0);
        self.plain.frame();
        self.double.frame();
        self.same();
    }

    #[track_caller]
    fn same(&self) {
        let (plain, double) = (self.plain.context.scene(), self.double.context.scene());
        assert_eq!(plain.primitives.len(), double.primitives.len());
        for (one, two) in plain.primitives.iter().zip(&double.primitives) {
            assert_eq!(&one.scaled(2.0), two);
        }
    }

    fn click(&mut self, path: &[&str]) {
        self.each(|driven, _| {
            let at = center(&driven.context, path);
            click(&mut driven.context, at);
        });
    }
}

fn event(driven: &mut Driven<Page>, event: Event) {
    driven.context.event(event);
}

#[test]
fn a_page_at_twice_the_scale_is_drawn_and_used_as_at_one_in_half_the_window() {
    let mut twins = Twins::new();
    twins.same();
    let [one, two] =
        [&twins.plain, &twins.double].map(|driven| bounds(&driven.context, &["zoom", "volume"]));
    assert_eq!(one.scaled(2.0), two);

    twins.click(&["zoom", "volume"]);
    assert_eq!(twins.plain.state().volume, twins.double.state().volume);
    assert_eq!(twins.double.state().volume, 50.0);

    twins.click(&["zoom", "name"]);
    twins.each(|driven, _| support::types(&mut driven.context, "xy"));
    assert_eq!(twins.double.state().text, twins.plain.state().text);
    assert_ne!(twins.double.state().text, "ada");

    // A drag over a few letters of a text selects the same ones.
    let order = ["zoom", "order"];
    twins.each(|driven, scale| {
        let text = bounds(&driven.context, &order);
        let across = |x: f32| Point {
            x: text.x + x * scale,
            y: text.y + 10.0 * scale,
        };
        event(driven, Event::pointer_moved(across(58.0)));
        event(driven, Event::pointer_down());
        event(driven, Event::pointer_moved(across(97.0)));
        event(driven, Event::pointer_up());
    });
    for driven in [&twins.plain, &twins.double] {
        let id = driven.context.find(&order).unwrap();
        let selection = driven.context.node(id).unwrap().text_selection.unwrap();
        assert_eq!((selection.anchor, selection.cursor), (6, 10));
    }

    // The wheel is the pointer's, so it scrolls as far on the screen.
    twins.each(|driven, scale| {
        let over = center(&driven.context, &["zoom", "scroll"]);
        event(driven, Event::pointer_moved(over));
        event(
            driven,
            Event::Scroll {
                delta_x: 0.0,
                delta_y: 20.0 * scale,
                modifiers: Modifiers::default(),
            },
        );
    });
}

#[test]
fn menus_and_lists_opened_inside_have_the_scale() {
    let mut twins = Twins::new();
    twins.click(&["zoom", "size"]);
    twins.each(|driven, _| support::key(&mut driven.context, Key::ArrowDown));
    twins.each(|driven, _| support::key(&mut driven.context, Key::Enter));
    assert_eq!(twins.double.state().choice, 1);

    let menu = ["zoom", "area", "$popup"];
    twins.each(|driven, _| {
        let over = center(&driven.context, &["zoom", "area"]);
        event(driven, Event::ContextMenu(over));
    });
    // The width follows what is in it once that has been measured.
    twins.each(|_, _| {});
    let [one, two] = [&twins.plain, &twins.double].map(|driven| bounds(&driven.context, &menu));
    assert!(one.width > 220.0, "{one:?}");
    assert_eq!(one.scaled(2.0), two);
    twins.click(&["zoom", "area", "$popup", "0"]);
    assert_eq!(twins.double.state().picked, Some(0));
}

fn show(context: &mut Context, size: Size, view: impl FnOnce(&mut glassmere_core::Ui<'_>)) {
    context.run(size, &mut MonospaceMeasurer, view);
}

fn text_size(context: &Context, wanted: &str) -> f32 {
    context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Text {
                text, font_size, ..
            } if text == wanted => Some(*font_size),
            Primitive::StyledText { text, style, .. } if text == wanted => Some(style.font_size),
            _ => None,
        })
        .unwrap()
}

const WINDOW: Size = Size::new(400.0, 300.0);

#[test]
fn lengths_and_text_are_in_the_containers_pixels_and_scales_multiply() {
    let mut context = Context::new();
    show(&mut context, WINDOW, |ui| {
        ui.keyed("half", |ui| {
            ui.zoomed(Style::default().width(Length::Px(200.0)), 0.5, |ui| {
                ui.keyed("whole", |ui| {
                    ui.container(fill().height(Length::Px(40.0)), |_| {});
                });
                ui.label("inner");
                ui.keyed("again", |ui| {
                    ui.zoomed(Style::default().width(Length::Px(100.0)), 0.5, |ui| {
                        ui.label("innermost");
                    });
                });
            });
        });
        ui.label("outer");
    });
    let half = bounds(&context, &["half"]);
    assert_eq!(half.width, 100.0);
    let whole = bounds(&context, &["half", "whole"]);
    assert_eq!((whole.width, whole.height), (100.0, 20.0));
    assert_eq!(bounds(&context, &["half", "again"]).width, 25.0);
    let size = text_size(&context, "outer");
    assert_eq!(text_size(&context, "inner"), size / 2.0);
    assert_eq!(text_size(&context, "innermost"), size / 4.0);
}

#[test]
fn a_dialog_declared_inside_keeps_the_scale_of_the_window() {
    let show_at = |scale: f32| {
        let mut context = Context::new();
        for _ in 0..2 {
            show(&mut context, WINDOW, |ui| {
                ui.zoomed(fill(), scale, |ui| {
                    ui.dialog(
                        "ask",
                        true,
                        DialogOptions::new("Ask"),
                        |_| (),
                        |ui| {
                            ui.label("Sure?");
                        },
                    );
                });
            });
        }
        text_size(&context, "Sure?")
    };
    assert_eq!(show_at(0.5), show_at(1.0));
}

#[test]
fn an_event_area_is_told_the_pointer_and_the_wheel_in_its_own_pixels() {
    let mut driven = Driven::new(WINDOW, Page::default(), |_: &Page, ui: &mut Ui<'_>| {
        ui.zoomed(fill(), 0.5, |ui| {
            let area = AreaBuilder::new(EventArea {
                scroll: true,
                ..EventArea::pointer()
            })
            .on_event(|event| Some(act(move |s: &mut Page| s.heard.push(event.clone()))));
            ui.keyed("area", |ui| ui.event_area(fill(), area, |_| {}));
        });
    });
    event(
        &mut driven,
        Event::pointer_moved(Point { x: 30.0, y: 20.0 }),
    );
    driven.frame();
    event(
        &mut driven,
        Event::Scroll {
            delta_x: 0.0,
            delta_y: 12.0,
            modifiers: Modifiers::default(),
        },
    );
    driven.frame();
    assert_eq!(
        driven.state().heard,
        [
            support::heard_moved(Point { x: 60.0, y: 40.0 }),
            UiEvent::Scroll {
                delta_x: 0.0,
                delta_y: 24.0,
                modifiers: Modifiers::default(),
            }
        ]
    );
}

#[test]
fn a_memo_is_declared_again_for_another_scale() {
    let mut context = Context::new();
    let mut declared = |scale: f32| {
        let mut ran = false;
        show(&mut context, WINDOW, |ui| {
            ui.zoomed(fill(), scale, |ui| {
                ran = ui.memo(&1, Style::default(), |ui| ui.label("kept"));
            });
        });
        (ran, text_size(&context, "kept"))
    };
    let (_, size) = declared(1.0);
    assert_eq!(declared(1.0), (false, size));
    assert_eq!(declared(0.5), (true, size / 2.0));
    assert_eq!(declared(0.5), (false, size / 2.0));
}

/// A bar of a fixed height over a page that is scaled to fit.
struct Shrinking {
    page: ScaleToFit,
    views: RefCell<Vec<f32>>,
}

const DESIGN: Size = Size::new(1000.0, 500.0);

impl App for Shrinking {
    type Message = ();
    fn update(&mut self, (): (), _: &mut Effects<'_, ()>) {}
    fn view(&self, ui: &mut glassmere_core::Ui<'_>) {
        ui.keyed("window", |ui| {
            ui.column(fill().gap(0.0), |ui| {
                ui.keyed("bar", |ui| {
                    ui.container(
                        Style::default().height(Length::Px(50.0)).shrink(0.0),
                        |_| {},
                    );
                });
                ui.keyed("page", |ui| {
                    let scale = ui.scale_to_fit(
                        Style::default().width(Length::Percent(1.0)).flex(1.0),
                        self.page,
                        |ui| {
                            ui.keyed("content", |ui| ui.container(fill(), |_| {}));
                        },
                    );
                    self.views.borrow_mut().push(scale);
                });
            });
        });
    }
}

fn shrinking(page: ScaleToFit, size: Size) -> Host<Shrinking> {
    let views = RefCell::default();
    let mut host = Host::new(Shrinking { page, views }, size);
    host.frame();
    host
}

/// The scale the page was declared with last, the box of its content, and
/// how far the area around it scrolls.
fn fitted(host: &Host<Shrinking>) -> (f32, Rect, (f32, f32)) {
    let scale = *host.app.views.borrow().last().unwrap();
    let page = host.context.find(&["window", "page"]).unwrap();
    let scroll = host.context.node(page).unwrap().scroll.unwrap();
    let content = bounds(&host.context, &["window", "page", "$page", "content"]);
    (scale, content, (scroll.maximum_x, scroll.maximum))
}

#[test]
fn a_page_is_scaled_to_the_room_from_the_first_frame_and_in_the_frame_of_a_resize() {
    let mut host = shrinking(ScaleToFit::new(DESIGN), Size::new(500.0, 450.0));
    let (scale, content, scrolls) = fitted(&host);
    assert_eq!(scale, 0.5, "as wide as the window");
    // What is left over at that scale is the page's.
    assert_eq!(
        (content.y, content.width, content.height),
        (50.0, 500.0, 400.0)
    );
    assert_eq!(scrolls, (0.0, 0.0));

    for (size, wanted) in [
        (Size::new(500.0, 175.0), 0.25),
        (Size::new(777.0, 450.0), 0.777),
        (Size::new(613.0, 337.0), 0.574),
        (Size::new(1600.0, 900.0), 1.0),
    ] {
        host.size = size;
        host.frame();
        let (scale, content, scrolls) = fitted(&host);
        assert!((scale - wanted).abs() < 1e-4, "{size:?}: {scale}");
        assert!(
            (content.width - size.width).abs() < 0.01,
            "{size:?}: {content:?}"
        );
        assert!(
            (content.height - (size.height - 50.0)).abs() < 0.01,
            "{size:?}: {content:?}"
        );
        assert_eq!(scrolls, (0.0, 0.0), "{size:?}");
    }
    // Nothing more is asked for once it fits.
    let views = host.app.views.borrow().len();
    host.frame();
    assert_eq!(host.app.views.borrow().len(), views);
}

#[test]
fn a_page_stays_at_its_least_scale_and_scrolls() {
    let page = ScaleToFit::new(DESIGN).min_scale(0.8);
    let host = shrinking(page, Size::new(500.0, 250.0));
    let (scale, content, scrolls) = fitted(&host);
    assert_eq!(scale, 0.8);
    assert_eq!((content.width, content.height), (800.0, 400.0));
    assert_eq!(scrolls, (300.0, 200.0));
}

fn quiet() -> Context {
    let mut context = Context::new();
    context.set_misuse_panics(false);
    context
}

#[test]
fn a_scale_that_is_none_is_reported_and_drawn_at_one() {
    for scale in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        let mut context = quiet();
        show(&mut context, WINDOW, |ui| {
            ui.zoomed(Style::default(), scale, |ui| ui.label("text"));
            ui.label("outside");
        });
        assert_eq!(text_size(&context, "text"), text_size(&context, "outside"));
        assert!(support::misuse_reported(&context, "a scale must be finite"));
    }
    let bad = [
        ScaleToFit::new(Size::new(0.0, 100.0)),
        ScaleToFit::new(DESIGN).min_scale(1.5),
    ];
    for page in bad {
        let mut context = quiet();
        show(&mut context, WINDOW, |ui| {
            assert_eq!(ui.scale_to_fit(fill(), page, |_| {}), 1.0);
        });
        assert!(support::misuse_reported(
            &context,
            "cannot be scaled to fit"
        ));
    }
}

#[test]
fn a_tooltip_inside_has_the_scale() {
    let tip = |scale: f32| {
        let mut context = Context::new();
        let at = |millis: u64, context: &mut Context| {
            context.set_now(Duration::from_millis(millis));
            let window = Size::new(400.0 * scale, 300.0 * scale);
            show(context, window, |ui| {
                ui.keyed("zoom", |ui| {
                    ui.zoomed(fill(), scale, |ui| {
                        ui.keyed("save", |ui| {
                            ui.button("Save");
                            ui.tooltip("Writes the file");
                        });
                    });
                });
            });
        };
        at(0, &mut context);
        let over = center(&context, &["zoom", "save"]);
        context.event(Event::pointer_moved(over));
        at(10, &mut context);
        at(3000, &mut context);
        at(3010, &mut context);
        assert!(support::shows(&context, "Writes the file"));
        context.scene().primitives.clone()
    };
    let doubled: Vec<_> = tip(1.0).iter().map(|one| one.scaled(2.0)).collect();
    assert_eq!(doubled, tip(2.0));
}
