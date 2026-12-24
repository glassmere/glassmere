mod support;

use glassmere_core::{
    Context, Event, FontFamily, Key, Length, Modifiers, MonospaceMeasurer, RichRun, RichText, Role,
    Style, TextWrap,
};
use glassmere_scene::{Point, Primitive, Rect, Size};
use support::{Driven, click, on};

const ROOT: Size = Size::new(600.0, 400.0);
const ADVANCE: f32 = 16.0 * 0.6;
const LINE: f32 = 16.0 * 1.4;

fn sample() -> RichText {
    RichText::new()
        .text("See ")
        .link("docs", "https://example.test/docs")
        .text(" or ")
        .link("source", "https://example.test/src")
        .text(": ")
        .bold("bold")
        .italic(" slanted ")
        .code("code()")
        .run(RichRun::new(" gone").strikethrough())
}

/// Declares `text` at `width` with no message wired, for paint checks.
fn frame(context: &mut Context, text: &RichText, width: f32) {
    context.run(ROOT, &mut MonospaceMeasurer, |ui| {
        ui.keyed("text", |ui| {
            ui.rich_text(
                text,
                Style::default()
                    .width(Length::Px(width))
                    .wrap(TextWrap::Word),
                |_: String| (),
            );
        });
        ui.button("after");
    });
}

fn bounds(context: &Context) -> Rect {
    context
        .node(context.find(&["text"]).unwrap())
        .unwrap()
        .bounds
}

struct State {
    text: RichText,
    width: f32,
    /// Every link a click or Enter followed, in order.
    followed: Vec<String>,
}

fn driven(text: RichText) -> Driven<State> {
    Driven::new(
        ROOT,
        State {
            text,
            width: 580.0,
            followed: Vec::new(),
        },
        |state, ui| {
            ui.keyed("text", |ui| {
                ui.rich_text(
                    &state.text,
                    Style::default()
                        .width(Length::Px(state.width))
                        .wrap(TextWrap::Word),
                    on(|s: &mut State, url: String| s.followed.push(url)),
                );
            });
            ui.button("after");
        },
    )
}

#[test]
fn runs_become_styled_spans_with_backgrounds_and_rules_and_the_plain_text_is_the_label() {
    let mut context = Context::new();
    let text = sample();
    frame(&mut context, &text, 580.0);
    let node = context.node(context.find(&["text"]).unwrap()).unwrap();
    assert_eq!(node.semantics.role, Role::Label);
    assert_eq!(
        node.semantics.label,
        "See docs or source: bold slanted code() gone"
    );
    let primitives = &context.scene().primitives;
    let Some(Primitive::RichText { spans, .. }) = primitives
        .iter()
        .find(|primitive| matches!(primitive, Primitive::RichText { .. }))
    else {
        panic!("no rich block");
    };
    let shape: Vec<_> = spans
        .iter()
        .map(|span| {
            (
                span.text.as_str(),
                span.color.is_some(),
                span.weight,
                span.italic,
                span.family.clone(),
            )
        })
        .collect();
    assert_eq!(shape[1], ("docs", true, None, None, None));
    assert_eq!(shape[5], ("bold", false, Some(700), None, None));
    assert_eq!(shape[6], (" slanted ", false, None, Some(true), None));
    assert_eq!(
        shape[7],
        ("code()", false, None, None, Some(FontFamily::Monospace))
    );
    // One line: a code background, two link underlines and one strikethrough.
    let quads: Vec<Rect> = primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Quad { rect, .. } => Some(*rect),
            _ => None,
        })
        .collect();
    let code_x = "See docs or source: bold slanted ".len() as f32 * ADVANCE;
    assert!(quads.iter().any(|rect| (rect.x - code_x).abs() < 0.5
        && (rect.width - 6.0 * ADVANCE).abs() < 0.5
        && rect.height == LINE));
    let rules = quads.iter().filter(|rect| rect.height == 1.0).count();
    assert_eq!(rules, 3);
}

#[test]
fn rich_blocks_wrap_to_their_width_and_relayout_when_runs_change() {
    let mut context = Context::new();
    let text = sample();
    frame(&mut context, &text, 580.0);
    assert_eq!(bounds(&context).height, LINE);
    frame(&mut context, &text, 120.0);
    let wrapped = bounds(&context).height;
    assert!(wrapped >= LINE * 3.0, "{wrapped}");
    // A link that wraps is underlined on each line it takes, and a strikethrough
    // crosses each line it takes.
    let rules = |context: &Context, height: f32| -> Vec<f32> {
        let top = bounds(context).y;
        context
            .scene()
            .primitives
            .iter()
            .filter_map(|primitive| match primitive {
                Primitive::Quad { rect, .. } if rect.height == height => Some(rect.y - top),
                _ => None,
            })
            .collect()
    };
    let wrapping = RichText::new().link("a link that wraps over lines", "https://example.test");
    frame(&mut context, &wrapping, 120.0);
    let lines = (bounds(&context).height / LINE).round() as usize;
    assert!(lines >= 3, "{lines}");
    let underlines = rules(&context, 1.0);
    assert_eq!(underlines.len(), lines, "{underlines:?}");
    for (line, y) in underlines.iter().enumerate() {
        let expected = line as f32 * LINE + LINE - 3.0;
        assert!(
            (y - expected).abs() < 0.01,
            "line {line}: {y} is not {expected}"
        );
    }
    let crossed =
        RichText::new().run(RichRun::new("a struck run that wraps over lines").strikethrough());
    frame(&mut context, &crossed, 120.0);
    let strikes = rules(&context, 1.0);
    assert_eq!(
        strikes.len(),
        (bounds(&context).height / LINE).round() as usize
    );
    for (line, y) in strikes.iter().enumerate() {
        let line_top = line as f32 * LINE;
        assert!(
            *y > line_top + LINE * 0.25 && *y < line_top + LINE * 0.75,
            "line {line}: {y}"
        );
    }
    let longer = sample().text(" and a much longer tail that needs more lines");
    frame(&mut context, &longer, 120.0);
    assert!(bounds(&context).height > wrapped);
}

#[test]
fn links_follow_by_click_and_keyboard_and_plain_blocks_take_no_focus() {
    let mut app = driven(sample());
    // "source" starts after "See docs or ".
    let point = Point {
        x: 13.0 * ADVANCE,
        y: LINE / 2.0,
    };
    app.context.event(Event::pointer_moved(point));
    app.context.event(Event::pointer_down());
    app.context.event(Event::pointer_up());
    app.frame();
    assert_eq!(app.state().followed, ["https://example.test/src"]);
    app.frame();
    assert_eq!(app.state().followed.len(), 1, "one click, one message");
    // A click beside the links follows nothing.
    app.context
        .event(Event::pointer_moved(Point { x: 2.0, y: 5.0 }));
    app.context.event(Event::pointer_down());
    app.context.event(Event::pointer_up());
    app.frame();
    assert_eq!(app.state().followed.len(), 1);

    let press = |app: &mut Driven<State>, key: Key| {
        app.context.event(Event::KeyDown {
            key,
            modifiers: Modifiers::default(),
            repeat: false,
        });
        app.context.event(Event::KeyUp(key));
    };
    // The block is focused from the click; the clicked link is the active one.
    assert_eq!(app.context.focused(), app.context.find(&["text"]));
    press(&mut app, Key::ArrowRight);
    press(&mut app, Key::Enter);
    app.frame();
    assert_eq!(
        app.state().followed.last().map(String::as_str),
        Some("https://example.test/docs")
    );
    assert_eq!(app.state().followed.len(), 2);

    let mut app = driven(RichText::new().text("no links ").bold("here"));
    press(&mut app, Key::Tab);
    assert_ne!(app.context.focused(), app.context.find(&["text"]));
}

#[test]
fn a_link_is_followed_only_by_a_press_that_began_on_it_and_by_one_key_press() {
    let mut app = driven(sample());
    app.frame();
    let rules: Vec<Rect> = app
        .context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Quad { rect, .. } if rect.height == 1.0 => Some(*rect),
            _ => None,
        })
        .collect();
    let on = |rect: Rect| Point {
        x: rect.x + rect.width / 2.0,
        y: rect.y - 5.0,
    };
    let plain = Point {
        x: rules[0].x - 10.0,
        y: rules[0].y - 5.0,
    };
    for from in [plain, on(rules[1])] {
        app.context.event(Event::pointer_moved(from));
        app.context.event(Event::pointer_down());
        app.context.event(Event::pointer_moved(on(rules[0])));
        app.context.event(Event::pointer_up());
        app.frame();
        assert!(
            app.state().followed.is_empty(),
            "{:?}",
            app.state().followed
        );
    }
    click(&mut app.context, on(rules[0]));
    app.frame();
    assert_eq!(app.state().followed.len(), 1);
    for repeat in [false, true, true] {
        app.context.event(Event::KeyDown {
            key: Key::Enter,
            modifiers: Modifiers::default(),
            repeat,
        });
    }
    app.frame();
    assert_eq!(app.state().followed.len(), 2);
}

#[test]
fn a_link_of_several_runs_is_one_link() {
    let text = RichText::new()
        .text("See ")
        .run(RichRun::new("the ").link("u"))
        .run(RichRun::new("bold").link("u").bold())
        .text(" and ")
        .link("more", "v");
    let mut app = driven(text);
    let at = |column: f32| Point {
        x: column * ADVANCE,
        y: LINE / 2.0,
    };
    // A press on one run of the link and a release on the other follows it.
    app.context.event(Event::pointer_moved(at(5.0)));
    app.context.event(Event::pointer_down());
    app.context.event(Event::pointer_moved(at(9.0)));
    app.context.event(Event::pointer_up());
    app.frame();
    assert_eq!(app.state().followed, ["u"]);
    // One arrow step goes to the next link.
    for key in [Key::ArrowRight, Key::Enter] {
        app.context.event(Event::KeyDown {
            key,
            modifiers: Modifiers::default(),
            repeat: false,
        });
        app.context.event(Event::KeyUp(key));
    }
    app.frame();
    assert_eq!(app.state().followed, ["u", "v"]);
}
