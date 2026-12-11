//! Pins that two markup views declared one after another under one parent do not share node keys,
//! for `Markup::show` and for `LiveMarkup::show`, and that the view adds no node of its own.
use glassmere_core::{App, AppDriver, Context, Effects, MonospaceMeasurer, Style, Ui};
use glassmere_markup::{LiveMarkup, Markup, MarkupEvent, Values};
use glassmere_scene::Size;
use glassmere_testing::Harness;
use std::path::Path;

struct Two {
    first: Markup,
    second: Markup,
    values: Values,
    inside: bool,
}

impl App for Two {
    type Message = MarkupEvent;
    fn update(&mut self, event: MarkupEvent, _: &mut Effects<'_, MarkupEvent>) {
        self.values.apply(&event);
    }
    fn view(&self, ui: &mut Ui<'_, MarkupEvent>) {
        let both = |ui: &mut Ui<'_, MarkupEvent>| {
            self.first.show(ui, &self.values, |event| event);
            ui.label("A widget declared in Rust");
            self.second.show(ui, &self.values, |event| event);
        };
        if self.inside {
            ui.column(Style::default(), both);
        } else {
            both(ui);
        }
    }
}

fn two(inside: bool) -> Harness<Two> {
    Harness::app(
        Size::new(400.0, 300.0),
        Two {
            first: Markup::parse("label \"first\"\nbutton \"first button\"").unwrap(),
            second: Markup::parse("label \"second\"\nbutton \"second button\"").unwrap(),
            values: Values::new(),
            inside,
        },
    )
}

/// Both views are shown, under the root and under a column, and each file's elements are children
/// of the parent itself.
#[test]
fn two_views_declared_one_after_another_share_a_parent() {
    for inside in [false, true] {
        let harness = two(inside);
        for label in ["first", "first button", "second", "second button"] {
            assert!(harness.query_label(label).is_some(), "{label}");
        }
        let parent = harness
            .context()
            .node(harness.by_label("first"))
            .unwrap()
            .parent;
        assert_eq!(
            harness
                .context()
                .node(parent.unwrap())
                .unwrap()
                .children
                .len(),
            5,
            "four elements of the files and the Rust label are siblings"
        );
        let first = harness.path(harness.by_label("first"));
        let second = harness.path(harness.by_label("second"));
        assert_ne!(first, second);
    }
}

/// A view keeps its focus when the other view above it changes.
#[test]
fn a_view_keeps_its_state_when_the_view_before_it_is_replaced() {
    let mut harness = two(false);
    let button = harness.by_label("second button");
    harness.focus(button);
    harness.app_mut().first = Markup::parse("label \"changed\"").unwrap();
    harness.send(MarkupEvent::default());
    assert_eq!(
        harness.context().focused(),
        Some(harness.by_label("second button"))
    );
}

struct Files {
    first: LiveMarkup,
    second: LiveMarkup,
}

impl App for Files {
    type Message = MarkupEvent;
    fn update(&mut self, _: MarkupEvent, _: &mut Effects<'_, MarkupEvent>) {}
    fn view(&self, ui: &mut Ui<'_, MarkupEvent>) {
        self.first.show(ui, &Values::new(), |event| event);
        self.second.show(ui, &Values::new(), |event| event);
    }
}

/// Two `LiveMarkup` files whose first elements are both `gm0` are declared under one parent.
#[test]
fn two_live_files_declared_one_after_another_share_a_parent() {
    let (one, other) = (Path::new("views-one.glass"), Path::new("views-other.glass"));
    let mut app = Files {
        first: LiveMarkup::new(one),
        second: LiveMarkup::new(other),
    };
    let mut context = Context::new();
    let mut driver = AppDriver::<MarkupEvent>::new(|| true);
    let size = Size::new(400.0, 300.0);
    let mut frame = |app: &mut Files, context: &mut Context| {
        driver.invalidate();
        driver.frame(app, context, size, &mut MonospaceMeasurer);
    };
    context.set_watched_file(one, Ok(b"label \"from one\"".to_vec()));
    context.set_watched_file(other, Ok(b"label \"from other\"".to_vec()));
    frame(&mut app, &mut context);
    frame(&mut app, &mut context);
    let labels: Vec<String> = context
        .snapshots()
        .into_iter()
        .map(|node| node.semantics.label)
        .collect();
    assert!(labels.contains(&"from one".to_owned()), "{labels:?}");
    assert!(labels.contains(&"from other".to_owned()), "{labels:?}");
}

struct Twice {
    view: Markup,
    inside: bool,
}

impl App for Twice {
    type Message = MarkupEvent;
    fn update(&mut self, _: MarkupEvent, _: &mut Effects<'_, MarkupEvent>) {}
    fn view(&self, ui: &mut Ui<'_, MarkupEvent>) {
        let show = |ui: &mut Ui<'_, MarkupEvent>| self.view.show(ui, &Values::new(), |e| e);
        for _ in 0..2 {
            if self.inside {
                ui.column(Style::default(), show);
            } else {
                show(ui);
            }
        }
    }
}

/// Views declared by one call twice under one parent share keys, which a debug build reports;
/// each in a container of its own they do not.
#[test]
fn views_declared_by_one_call_need_a_container_each() {
    let shown = |inside: bool| {
        std::panic::catch_unwind(move || {
            Harness::app(
                Size::new(400.0, 300.0),
                Twice {
                    view: Markup::parse("label \"x\"").unwrap(),
                    inside,
                },
            );
        })
    };
    assert!(shown(true).is_ok());
    #[cfg(debug_assertions)]
    assert!(shown(false).is_err());
}
