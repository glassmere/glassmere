//! What the code editor draws under its text, and the syntax colours drawn
//! over it: the current-line band, a selection, a matching bracket and the
//! find matches. Every colour a highlighter gives must still be readable
//! (4.5:1) on each of them, and the current find match must stand out from
//! the others.

use glassmere_core::app::Action;
use glassmere_core::{
    CodeEditorOptions, FindState, HighlightSpan, Highlighter, Length, MIN_NON_TEXT_CONTRAST,
    MIN_TEXT_CONTRAST, Style, TextDocument, TextOp, Theme, Ui,
};
use glassmere_scene::filter::encoded;
use glassmere_scene::{Color, Point, Primitive, Size};
use std::cell::RefCell;

mod support;

use support::{Driven, click, on};

const SIZE: f32 = 14.0;
const ADVANCE: f32 = SIZE * 0.6;
const PADDING: f32 = 8.0;
const TEXT: &str = "(a a a)";

/// Every foreground colour of the two syntect themes `SyntectHighlighter`
/// uses (`base16-ocean.dark` and `InspiredGitHub`), which were chosen for
/// their own backgrounds and not for Glassmere's.
const SYNTAX: [(u8, u8, u8); 31] = [
    (43, 48, 59),
    (79, 91, 102),
    (86, 86, 86),
    (101, 115, 126),
    (143, 161, 179),
    (150, 126, 251),
    (150, 181, 180),
    (163, 190, 140),
    (166, 226, 46),
    (171, 121, 103),
    (180, 142, 173),
    (191, 97, 106),
    (192, 197, 206),
    (208, 135, 112),
    (235, 203, 139),
    (239, 241, 245),
    (249, 38, 114),
    (0, 134, 179),
    (24, 54, 145),
    (50, 50, 50),
    (65, 131, 196),
    (85, 165, 50),
    (98, 163, 92),
    (121, 93, 163),
    (150, 152, 150),
    (167, 29, 93),
    (179, 179, 179),
    (181, 42, 29),
    (189, 44, 0),
    (237, 106, 67),
    (255, 255, 255),
];

/// Colours the whole line, the way a highlighter that has one colour for
/// everything does.
struct Paint(Color);

impl Highlighter for Paint {
    fn highlight(&mut self, document: &TextDocument, line: usize) -> Vec<HighlightSpan> {
        let len = document.line(line).len();
        vec![HighlightSpan {
            range: 0..len,
            color: self.0,
            weight: None,
            italic: false,
        }]
    }
}

struct State {
    document: TextDocument,
    find: FindState,
    highlighter: RefCell<Paint>,
    highlighted: bool,
}

fn view(state: &State, ui: &mut Ui<'_, Action<State>>) {
    ui.keyed("editor", |ui| {
        ui.code_editor(
            &state.document,
            CodeEditorOptions {
                label: "Source".into(),
                style: Style::default()
                    .width(Length::Px(600.0))
                    .height(Length::Px(120.0))
                    .padding(PADDING),
                font_size: SIZE,
                line_numbers: false,
                highlighter: if state.highlighted {
                    Some(&state.highlighter)
                } else {
                    None
                },
                find: Some(&state.find),
                ..CodeEditorOptions::default()
            },
            on(|s: &mut State, op: TextOp| s.document.apply(op)),
        );
    });
}

struct Rig {
    app: Driven<State>,
}

impl Rig {
    fn new(theme: &Theme, colour: Option<Color>) -> Self {
        let state = State {
            document: TextDocument::from_text(TEXT),
            find: FindState::default(),
            highlighter: RefCell::new(Paint(colour.unwrap_or(Color::WHITE))),
            highlighted: colour.is_some(),
        };
        let mut app = Driven::new(Size::new(800.0, 300.0), state, view);
        app.context.set_theme(theme.clone());
        app.frame();
        app.frame();
        Self { app }
    }

    fn frame(&mut self) {
        self.app.frame();
        self.app.frame();
    }

    fn document(&mut self) -> &mut TextDocument {
        &mut self.app.state_mut().document
    }

    /// Gives the editor the keyboard focus, as a click on its text does.
    fn focus(&mut self) {
        let at = Point {
            x: PADDING + 2.0,
            y: PADDING + 4.0,
        };
        click(&mut self.app.context, at);
        self.frame();
    }

    /// Opens the find bar on `a`, which is every word of the text.
    fn search(&mut self) {
        let state = self.app.state_mut();
        state.find.open = true;
        state.find.query = "a".into();
        state.find.refresh(&state.document);
        self.frame();
    }

    /// The colour under the middle of the glyph at char `at` of the text's
    /// line, by blending what is drawn before the line, and the colour the
    /// glyph is drawn in.
    fn glyph(&self, at: usize) -> (Color, Color) {
        let theme = self.app.context.theme();
        let primitives = &self.app.context.scene().primitives;
        let (index, rect, spans, ink) = primitives
            .iter()
            .enumerate()
            .find_map(|(index, primitive)| match primitive {
                Primitive::RichText {
                    rect, spans, color, ..
                } if spans
                    .iter()
                    .map(|span| span.text.as_str())
                    .collect::<String>()
                    == TEXT =>
                {
                    Some((index, *rect, spans, *color))
                }
                _ => None,
            })
            .expect("the line is drawn");
        let point = Point {
            x: rect.x + (at as f32 + 0.5) * ADVANCE,
            y: rect.y + rect.height / 2.0,
        };
        let mut under = theme.window;
        for primitive in &primitives[..index] {
            if let Primitive::Quad { rect, color, .. } = primitive
                && rect.contains(point)
            {
                under = over(*color, under);
            }
        }
        let mut start = 0;
        for span in spans {
            let end = start + span.text.len();
            if (start..end).contains(&at) {
                return (under, span.color.unwrap_or(ink));
            }
            start = end;
        }
        panic!("no span at {at}");
    }

    /// The colour of the strokes round things, with their width.
    fn strokes(&self) -> Vec<(f32, Color)> {
        self.app
            .context
            .scene()
            .primitives
            .iter()
            .filter_map(|primitive| match primitive {
                Primitive::Path {
                    stroke: Some(stroke),
                    ..
                } => Some((stroke.width, stroke.color)),
                _ => None,
            })
            .collect()
    }
}

/// `top` drawn over `under`, blended in linear light as the renderers do.
fn over(top: Color, under: Color) -> Color {
    let (top, under) = (top.linear(), under.linear());
    let mix = |top_light: f32, under_light: f32| {
        encoded(top_light * top[3] + under_light * (1.0 - top[3]))
    };
    Color(
        mix(top[0], under[0]),
        mix(top[1], under[1]),
        mix(top[2], under[2]),
        255,
    )
}

fn themes() -> [Theme; 4] {
    [
        Theme::dark(),
        Theme::light(),
        Theme::high_contrast(),
        Theme::high_contrast_light(),
    ]
}

/// What one thing the editor draws under text is called, and how to set it up.
type Setup = (&'static str, fn(&mut Rig));

/// Each of the things the editor draws under text, set up on a rig.
fn underlays() -> [Setup; 7] {
    [
        ("plain", |_| ()),
        ("the current line", Rig::focus),
        ("a selection", |rig| {
            rig.focus();
            rig.document().select_all();
            rig.frame();
        }),
        ("a selection of an editor without the focus", |rig| {
            rig.document().select_all();
            rig.frame();
        }),
        ("a matching bracket", |rig| {
            rig.focus();
            rig.document().set_selection(1, 1);
            rig.frame();
        }),
        ("the find matches", |rig| rig.search()),
        ("the current find match", |rig| {
            rig.search();
            rig.document().set_selection(1, 2);
            rig.frame();
        }),
    ]
}

#[test]
fn syntax_colours_and_text_are_readable_on_every_highlight() {
    let mut failures = Vec::new();
    for theme in themes() {
        let colours = SYNTAX
            .iter()
            .map(|&(r, g, b)| Some(Color::rgb(r, g, b)))
            .chain([None]);
        for colour in colours {
            for (name, set_up) in underlays() {
                let mut rig = Rig::new(&theme, colour);
                set_up(&mut rig);
                for at in TEXT
                    .char_indices()
                    .filter(|(_, c)| *c != ' ')
                    .map(|(i, _)| i)
                {
                    let (under, ink) = rig.glyph(at);
                    let ratio = ink.contrast_ratio(under);
                    if ratio < MIN_TEXT_CONTRAST {
                        failures.push(format!(
                            "{} {:?} on {name}, char {at}: {ratio:.2}",
                            theme.name, colour
                        ));
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} unreadable:\n{}",
        failures.len(),
        failures[..failures.len().min(25)].join("\n")
    );
}

#[test]
fn find_matches_show_on_the_editor_and_the_current_one_stands_out_from_them() {
    for theme in themes() {
        for focused in [false, true] {
            let mut rig = Rig::new(&theme, None);
            if focused {
                rig.focus();
            }
            rig.search();
            let others = rig.strokes();
            let (editor, _) = rig.glyph(2);
            // The second word is a match among others; a space is not one.
            let (match_under, _) = rig.glyph(3);
            assert!(
                match_under.contrast_ratio(editor) >= 1.2,
                "{}: a match is {:.2} against the editor",
                theme.name,
                match_under.contrast_ratio(editor)
            );

            rig.document().set_selection(1, 2);
            rig.frame();
            let mut added = rig.strokes();
            for stroke in others {
                let at = added.iter().position(|s| *s == stroke);
                added.remove(at.expect("the strokes it had are kept"));
            }
            let [(_, outline)] = added[..] else {
                panic!(
                    "{}: the current match has one outline: {added:?}",
                    theme.name
                );
            };
            let (current, _) = rig.glyph(1);
            assert_ne!(current, match_under, "{}: same fill", theme.name);
            for (what, under) in [("another match", match_under), ("the editor", editor)] {
                let ratio = outline.contrast_ratio(under);
                assert!(
                    ratio >= MIN_NON_TEXT_CONTRAST,
                    "{}: the outline is {ratio:.2} against {what}",
                    theme.name
                );
            }
        }
    }
}
