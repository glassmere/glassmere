//! Scratch: where a forced right-to-left paragraph starts in a code editor and a text area.
mod support;

use glassmere_core::app::Action;
use glassmere_core::{CodeEditorOptions, Direction, Length, Style, TextDocument, TextOp, Ui};
use glassmere_scene::Size;
use support::{Driven, on};

const ROOT: Size = Size::new(640.0, 400.0);

fn code(direction: Option<Direction>) -> impl Fn(&TextDocument, &mut Ui<'_, Action<TextDocument>>) {
    move |document, ui| {
        ui.keyed("code", |ui| {
            ui.code_editor(
                document,
                CodeEditorOptions {
                    line_numbers: false,
                    style: Style {
                        base_direction: direction,
                        ..Style::default()
                    }
                    .width(Length::Px(600.0))
                    .height(Length::Px(200.0))
                    .padding(8.0),
                    ..CodeEditorOptions::default()
                },
                on(|s: &mut TextDocument, op: TextOp| s.apply(op)),
            );
        });
    }
}

fn area(direction: Option<Direction>) -> impl Fn(&TextDocument, &mut Ui<'_, Action<TextDocument>>) {
    move |document, ui| {
        ui.keyed("area", |ui| {
            ui.text_area(
                document,
                CodeEditorOptions {
                    style: Style {
                        base_direction: direction,
                        ..Style::default()
                    }
                    .width(Length::Px(600.0))
                    .height(Length::Px(200.0))
                    .padding(8.0),
                    ..CodeEditorOptions::default()
                },
                on(|s: &mut TextDocument, op: TextOp| s.apply(op)),
            );
        });
    }
}

#[test]
fn start_of_a_forced_line() {
    for direction in [None, Some(Direction::Rtl)] {
        let mut app = Driven::new(ROOT, TextDocument::from_text("plain"), code(direction));
        app.frame();
        app.state_mut().set_selection(0, 0);
        app.frame();
        let at = app.context.ime_cursor_rect().map(|r| r.x);
        println!("code {direction:?}: caret at 0 x = {at:?}");
        let mut app = Driven::new(ROOT, TextDocument::from_text("plain"), area(direction));
        app.frame();
        app.state_mut().set_selection(0, 0);
        app.frame();
        let at = app.context.ime_cursor_rect().map(|r| r.x);
        println!("area {direction:?}: caret at 0 x = {at:?}");
    }
}
