//! A code editor over a `TextDocument`: syntax highlighting, find and replace,
//! diagnostics from a stand-in lint, and editor commands on shortcuts. `--open`
//! starts with the find bar showing.
//! Run it with `cargo run -p glassmere-examples --example editor`.
use glassmere::syntax::SyntectHighlighter;
use glassmere::{
    App, AppOptions, CodeEditorOptions, Command, Diagnostic, EditorCommand, Effects, FindState,
    Highlighter, Length, RichRun, RichText, Severity, Shortcut, Size, Style, TextDocument,
    TextInput, TextOp, TextWrap, Ui, run,
};
use std::cell::RefCell;

/// The least the code editor is tall: a window shorter than the page needs
/// scrolls it, and the editor keeps room for a screenful of code.
const MIN_EDITOR_HEIGHT: f32 = 240.0;

const SAMPLE: &str = r#"use std::collections::HashMap;

/// Counts words, ignoring case.
// TODO: strip punctuation before counting.
fn count_words(text: &str) -> HashMap<String, usize> {
    let mut counts = HashMap::new();
    for word in text.split_whitespace() {
        *counts.entry(word.to_lowercase()).or_insert(0) += 1;
    }
    counts
}

fn main() {
    let text = "the quick brown fox jumps over the lazy dog";
    let mut counts: Vec<_> = count_words(text).into_iter().collect();
    counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    for (word, count) in counts {
        println!("{word}: {count}"); // FIXME: align the columns.
    }
}
"#;

/// A stand-in for a language server: every TODO warns, every FIXME is an error.
fn lint(document: &TextDocument) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for (marker, severity, message) in [
        ("TODO", Severity::Warning, "unfinished work"),
        ("FIXME", Severity::Error, "known defect"),
    ] {
        for range in document.find_all(marker, true, true) {
            diagnostics.push(Diagnostic {
                range,
                severity,
                message: format!("{marker}: {message}"),
            });
        }
    }
    diagnostics
}

/// `1 cursor`, `2 cursors`: the noun agrees with the number.
fn plural(number: usize, noun: &str) -> String {
    format!("{number} {noun}{}", if number == 1 { "" } else { "s" })
}

#[derive(Clone)]
enum Msg {
    /// An edit, a caret move or a find bar change in the code editor.
    Edit(TextOp),
    /// A link of the rich text block was followed.
    Link(String),
    Mixed(String),
    /// The "Line numbers" tool.
    LineNumbers,
}

struct Editor {
    document: TextDocument,
    find: FindState,
    diagnostics: Vec<Diagnostic>,
    /// One highlighter per window theme; the view reads the one that fits,
    /// and the editor fills it as it declares.
    dark: RefCell<SyntectHighlighter>,
    light: RefCell<SyntectHighlighter>,
    followed: String,
    mixed: String,
    line_numbers: bool,
}

impl Editor {
    /// The sample, with the find bar showing when `open`.
    fn new(open: bool) -> Self {
        let document = TextDocument::from_text(SAMPLE);
        let mut find = FindState::default();
        if open {
            find.open = true;
            find.query = "counts".into();
            find.refresh(&document);
        }
        let diagnostics = lint(&document);
        Self {
            document,
            find,
            diagnostics,
            dark: RefCell::new(SyntectHighlighter::new("rs", true)),
            light: RefCell::new(SyntectHighlighter::new("rs", false)),
            followed: String::from("none"),
            line_numbers: true,
            mixed: String::from(
                "name: \u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd} (\u{633}\u{644}\u{627}\u{645}) ok",
            ),
        }
    }
}

impl App for Editor {
    type Message = Msg;

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Edit(op) => {
                let revision = self.document.revision();
                self.find.apply(&mut self.document, op, effects);
                if self.document.revision() != revision {
                    self.diagnostics = lint(&self.document);
                }
            }
            Msg::Link(target) => self.followed = target,
            Msg::Mixed(text) => self.mixed = text,
            Msg::LineNumbers => self.line_numbers = !self.line_numbers,
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let theme = ui.theme().clone();
        let dark = theme.is_dark();
        let highlighter: &RefCell<dyn Highlighter> = if dark { &self.dark } else { &self.light };
        let window = Style::default()
            .width(Length::Percent(1.0))
            .height(Length::Percent(1.0));
        let page = Style::default()
            .width(Length::Percent(1.0))
            .grow(1.0)
            .shrink(1.0)
            .padding(20.0)
            .gap(12.0);
        ui.column(window, |ui| {
            ui.toolbar(|ui| {
                // The editor takes Ctrl+F itself while it has the keyboard; the
                // shortcut here shows in the tooltip and works from elsewhere.
                let find = Command::with_id("find", "Find", Some(Shortcut::primary('f')))
                    .icon(glassmere::icons::search());
                ui.tool_button(&find, Msg::Edit(TextOp::Command(EditorCommand::Find)));
                ui.tool_separator();
                let numbers = Command::with_id("line-numbers", "Line numbers", None)
                    .checked(self.line_numbers);
                ui.tool_button(&numbers, Msg::LineNumbers);
            });
            ui.scroll(page, |ui| {
                let intro = RichText::new()
                    .text("A ")
                    .bold("rich text")
                    .text(" block mixes ")
                    .italic("styles")
                    .text(", ")
                    .code("inline code")
                    .text(", ")
                    .run(RichRun::new("decorations").underline())
                    .text(" and links such as ")
                    .link("the architecture notes", "docs/architecture.md")
                    .text(" or ")
                    .link("the widget guide", "docs/widgets.md")
                    .text(
                        ". In the editor: Ctrl+F and Ctrl+H search and replace, F3 steps, Ctrl+D \
                     selects the next occurrence, Alt+click and Ctrl+Alt+Up/Down add cursors.",
                    );
                ui.rich_text(
                    &intro,
                    Style::default()
                        .width(Length::Percent(1.0))
                        .wrap(TextWrap::Word),
                    Msg::Link,
                );
                // Latin, Hebrew and Arabic in one field: arrows move on screen, and the
                // caret carries a small flag showing the direction of the text it is in.
                ui.text_input(
                    TextInput::new("Bidirectional text")
                        .placeholder("")
                        .style(Style {
                            width: Length::Percent(1.0),
                            max_width: Length::Px(420.0),
                            height: Length::Px(40.0),
                            padding: 10.0,
                            ..Style::button()
                        }),
                    &self.mixed,
                    Msg::Mixed,
                );
                ui.code_editor(
                    &self.document,
                    CodeEditorOptions {
                        label: "Rust source".into(),
                        style: Style {
                            min_height: Length::Px(MIN_EDITOR_HEIGHT),
                            ..Style::default()
                                .width(Length::Percent(1.0))
                                .grow(1.0)
                                .shrink(1.0)
                                .padding(8.0)
                                .radius(8.0)
                        },
                        highlighter: Some(highlighter),
                        find: Some(&self.find),
                        diagnostics: &self.diagnostics,
                        line_numbers: self.line_numbers,
                        ..CodeEditorOptions::default()
                    },
                    Msg::Edit,
                );
            });
            let (line, byte) = self.document.position(self.document.primary().cursor);
            ui.status_bar(|ui| {
                ui.label(format!("Ln {}, byte {}", line + 1, byte));
                ui.label(plural(self.document.selections().len(), "cursor"));
                ui.label(plural(self.diagnostics.len(), "problem"));
                ui.label(if self.document.is_modified() {
                    "modified"
                } else {
                    "saved"
                });
                ui.label(format!("last link: {}", self.followed));
            });
        });
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    let open = std::env::args().any(|arg| arg == "--open");
    run(
        AppOptions {
            title: "Glassmere / Editor".into(),
            size: Size::new(900.0, 700.0),
            frame_limit: smoke.then_some(3),
            ..AppOptions::default()
        },
        Editor::new(open),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use glassmere_testing::Harness;

    fn editor(width: f32, height: f32) -> Harness<Editor> {
        Harness::app(Size::new(width, height), Editor::new(false))
    }

    #[test]
    fn undoing_back_to_the_sample_reads_saved_again() {
        let mut harness = editor(900.0, 700.0);
        harness.by_label("saved");
        harness.send(Msg::Edit(TextOp::Insert("// note\n".into())));
        harness.by_label("modified");
        harness.send(Msg::Edit(TextOp::Undo));
        harness.by_label("saved");
        harness.send(Msg::Edit(TextOp::Redo));
        harness.by_label("modified");
    }

    #[test]
    fn the_status_bar_agrees_the_nouns_with_the_numbers() {
        let mut harness = editor(900.0, 700.0);
        harness.by_label("1 cursor");
        harness.by_label("2 problems");
        harness.send(Msg::Edit(TextOp::Command(EditorCommand::AddCursorBelow)));
        harness.by_label("2 cursors");
    }

    /// The code editor is where a short window scrolls to, not a sliver at the
    /// end of the page.
    #[test]
    fn a_short_window_scrolls_the_page_and_keeps_the_code_editor_tall() {
        for (width, height) in [(320.0, 240.0), (900.0, 300.0)] {
            let harness = editor(width, height);
            let area = harness.bounds(harness.by_label("Rust source"));
            assert!(
                area.height >= 200.0,
                "{width}x{height}: the code editor is {} px tall",
                area.height
            );
        }
        // A tall window still gives it the room that is left.
        let harness = editor(900.0, 700.0);
        let area = harness.bounds(harness.by_label("Rust source"));
        assert!(area.height > 300.0, "{}", area.height);
    }
}
