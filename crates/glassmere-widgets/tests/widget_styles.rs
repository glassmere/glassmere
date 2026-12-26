//! A checkbox, a radio button and a tab strip that take a style of their own,
//! so they need not be as tall as the defaults.
#[path = "../../glassmere-core/tests/support/mod.rs"]
mod support;

use glassmere_core::app::Action;
use glassmere_core::{Context, Event, Length, MonospaceMeasurer, Style, Tab, TabStyle, Ui};
use glassmere_scene::{Primitive, Rect, Size};
use glassmere_widgets::{Checkbox, Radio, UiWidgets};
use support::{Driven, act, center};

const ROOT: Size = Size::new(500.0, 300.0);

#[derive(Default)]
struct Page {
    on: bool,
    mode: usize,
}

fn compact() -> Style {
    Style::default().padding(2.0)
}

fn view(styled: bool) -> impl Fn(&Page, &mut Ui<'_, Action<Page>>) {
    move |page, ui| {
        let flip = |on: bool| act(move |s: &mut Page| s.on = on);
        let pick = |option: usize| act(move |s: &mut Page| s.mode = option);
        ui.keyed("box", |ui| {
            if styled {
                ui.checkbox_with(Checkbox::new("Notify").style(compact()), page.on, flip);
            } else {
                ui.checkbox("Notify", page.on, flip);
            }
        });
        ui.keyed("radio", |ui| {
            if styled {
                ui.radio_with(Radio::new("Quiet").style(compact()), page.mode, 1, pick);
            } else {
                ui.radio("Quiet", page.mode, 1, pick);
            }
        });
    }
}

fn height(driven: &Driven<Page>, key: &str) -> f32 {
    driven
        .context
        .node(driven.context.find(&[key]).unwrap())
        .unwrap()
        .bounds
        .height
}

#[test]
fn a_styled_checkbox_and_radio_are_as_short_as_their_style_says() {
    let plain = Driven::new(ROOT, Page::default(), view(false));
    let styled = Driven::new(ROOT, Page::default(), view(true));
    for key in ["box", "radio"] {
        // The default is 44 tall, the height of a finger, where the style of
        // 2 px of padding is the text's 22.4 and 4.
        let difference = height(&plain, key) - height(&styled, key);
        assert!(
            (difference - 17.6).abs() < 0.01,
            "{key}: {} against {}",
            height(&plain, key),
            height(&styled, key)
        );
    }
}

#[test]
fn a_styled_checkbox_and_radio_still_send_their_messages() {
    let mut driven = Driven::new(ROOT, Page::default(), view(true));
    for key in ["box", "radio"] {
        let at = center(&driven.context, &[key]);
        driven.context.event(Event::pointer_moved(at));
        driven.context.event(Event::pointer_down());
        driven.context.event(Event::pointer_up());
        driven.frame();
    }
    assert!(driven.state().on);
    assert_eq!(driven.state().mode, 1);
}

#[test]
fn the_short_forms_are_the_default_look() {
    // `checkbox_with` and `radio_with` of a bare label are `checkbox` and `radio`.
    let with = Driven::new(ROOT, Page::default(), |page, ui| {
        ui.keyed("box", |ui| {
            ui.checkbox_with("Notify", page.on, |on| act(move |s: &mut Page| s.on = on));
        });
        ui.keyed("radio", |ui| {
            ui.radio_with("Quiet", page.mode, 1, |option| {
                act(move |s: &mut Page| s.mode = option)
            });
        });
    });
    let plain = Driven::new(ROOT, Page::default(), view(false));
    for key in ["box", "radio"] {
        let bounds = |driven: &Driven<Page>| {
            driven
                .context
                .node(driven.context.find(&[key]).unwrap())
                .unwrap()
                .bounds
        };
        assert_eq!(bounds(&with), bounds(&plain), "{key}");
    }
    assert!(with.context.scene().primitives == plain.context.scene().primitives);
}

fn tabs(styles: Option<TabStyle>) -> Context {
    let mut context = Context::new();
    context.run(ROOT, &mut MonospaceMeasurer, |ui: &mut Ui<'_, ()>| {
        let tabs = [Tab::new("One"), Tab::new("Two"), Tab::new("Three")];
        ui.keyed("tabs", |ui| match &styles {
            Some(styles) => ui.tabs_styled(1, &tabs, styles, |_| (), |_, _| {}),
            None => ui.tabs(1, &tabs, |_| (), |_, _| {}),
        });
    });
    context
}

fn tab_height(context: &Context, index: usize) -> f32 {
    context
        .node(
            context
                .find(&["tabs", "$strip", &index.to_string()])
                .unwrap(),
        )
        .unwrap()
        .bounds
        .height
}

#[test]
fn tabs_take_a_style_for_the_selected_tab_and_one_for_the_rest() {
    let default = tabs(None);
    assert!(
        tab_height(&default, 0) > 30.0,
        "{}",
        tab_height(&default, 0)
    );
    let styled = tabs(Some(TabStyle::new(
        Style::default().height(Length::Px(24.0)),
        Style::default().height(Length::Px(30.0)),
    )));
    assert_eq!(tab_height(&styled, 0), 24.0);
    assert_eq!(tab_height(&styled, 2), 24.0);
    // The strip's second tab is the selected one.
    assert_eq!(tab_height(&styled, 1), 30.0);
}

/// A check box of `size`, and its bounds, the side of the box drawn and where
/// the label starts.
fn sized(size: Option<f32>) -> (Rect, f32, f32) {
    let mut context = Context::new();
    context.run(ROOT, &mut MonospaceMeasurer, |ui: &mut Ui<'_, ()>| {
        let mut checkbox = Checkbox::new("Notify");
        if let Some(size) = size {
            checkbox = checkbox.size(size);
        }
        ui.keyed("box", |ui| ui.checkbox_with(checkbox, true, |_| ()));
    });
    let bounds = context
        .node(context.find(&["box"]).unwrap())
        .unwrap()
        .bounds;
    let primitives = &context.scene().primitives;
    let side = primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Quad { rect, .. } if rect.width == rect.height => Some(rect.width),
            _ => None,
        })
        .expect("the box of a set check box");
    let text = primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Text { rect, .. } | Primitive::StyledText { rect, .. } => Some(rect.x),
            _ => None,
        })
        .expect("the label");
    (bounds, side, text)
}

#[test]
fn a_check_box_is_as_big_as_asked_and_its_row_grows_for_a_big_one() {
    let (plain, side, text) = sized(None);
    assert_eq!((plain.height, side), (44.0, 18.0));
    for size in [14.0, 28.0] {
        let (bounds, drawn, label) = sized(Some(size));
        assert_eq!((bounds.height, drawn), (44.0, size));
        assert_eq!(label - text, size - 18.0, "the gap stays");
    }
    let (bounds, drawn, _) = sized(Some(60.0));
    // The box and the padding of 6 around it.
    assert_eq!((bounds.height, drawn), (72.0, 60.0));
}

#[test]
fn a_size_that_is_no_size_is_the_default() {
    for size in [0.0, -4.0, f32::NAN, f32::INFINITY] {
        assert_eq!(sized(Some(size)), sized(None), "{size}");
    }
}
