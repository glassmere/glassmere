//! A component that uses itself must not hang the view or be cut off without a
//! word: showing is bounded in work as well as in depth, and both limits are
//! reported through `Context::style_warnings`.
use glassmere_core::{App, Effects, Ui};
use glassmere_markup::{Markup, MarkupEvent, Values};
use glassmere_scene::Size;
use glassmere_testing::Harness;
use std::sync::mpsc;
use std::time::Duration;

struct View(Markup);

impl App for View {
    type Message = MarkupEvent;
    fn update(&mut self, _: MarkupEvent, _: &mut Effects<'_, MarkupEvent>) {}
    fn view(&self, ui: &mut Ui<'_, MarkupEvent>) {
        self.0.show(ui, &Values::new(), |event| event);
    }
}

/// Shows `source` once and returns what the frame shows and warns about.
/// The view runs on a thread with a 16 MiB stack, so that the test fails with a
/// message and not with a hang when showing has no bound.
fn show(source: &str) -> (Vec<String>, Vec<String>) {
    let source = source.to_owned();
    let (sender, receiver) = mpsc::channel();
    std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(move || {
            let markup = Markup::parse(&source).unwrap_or_else(|error| panic!("{error}"));
            let harness = Harness::app(Size::new(800.0, 600.0), View(markup));
            let context = harness.context();
            let labels = context
                .snapshots()
                .into_iter()
                .map(|node| node.semantics.label);
            drop(sender.send((labels.collect(), context.style_warnings().to_vec())));
        })
        .unwrap();
    receiver
        .recv_timeout(Duration::from_secs(20))
        .expect("showing did not finish: it has no bound on its work")
}

#[test]
fn a_component_that_uses_itself_twice_stops_and_says_so() {
    let (_, warnings) = show("component Tree {\n Tree\n Tree\n}\nTree\n");
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("markup stopped after 100000")),
        "{warnings:?}"
    );
}

#[test]
fn the_work_of_components_that_use_each_other_is_bounded_without_a_cycle() {
    // 18 distinct components, each using the next one twice: 2^19 expansions.
    let mut source = String::new();
    for level in 0..18 {
        let next = level + 1;
        source += &format!("component L{level} {{\n L{next}\n L{next}\n}}\n");
    }
    source += "component L18 { }\nL0\n";
    let (_, warnings) = show(&source);
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("markup stopped after")),
        "{warnings:?}"
    );
}

#[test]
fn a_component_left_out_at_the_depth_limit_is_named() {
    // `Chain` ends by data, 40 levels down: past the limit of 32.
    let (labels, warnings) = show(
        "component Chain(n) {\n if n > 0 {\n  Chain { n: n - 1 }\n } else {\n  label \"bottom\"\n }\n}\nChain { n: 40 }\n",
    );
    assert!(!labels.contains(&"bottom".to_owned()));
    assert_eq!(
        warnings,
        [
            "component `Chain` is used more than 32 levels deep and was left out; does it use itself?"
        ]
    );
}

#[test]
fn recursion_within_the_limits_shows_everything_and_warns_of_nothing() {
    let (labels, warnings) = show(
        "component Chain(n) {\n if n > 0 {\n  Chain { n: n - 1 }\n } else {\n  label \"bottom\"\n }\n}\nChain { n: 20 }\n\
         for i in [1, 2, 3, 4, 5, 6, 7, 8, 9, 10] {\n label \"item\"\n}\n",
    );
    assert!(labels.contains(&"bottom".to_owned()));
    assert_eq!(labels.iter().filter(|label| *label == "item").count(), 10);
    assert!(warnings.is_empty(), "{warnings:?}");
}
