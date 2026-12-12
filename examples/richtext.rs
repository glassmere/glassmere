//! Rich text: a WYSIWYG `RichDocument` beside the read-only, highlighted
//! Markdown it converts to, which follows every edit. `--rtl` mirrors the window.
//! Run it with `cargo run -p glassmere-examples --example richtext`.
use glassmere::syntax::SyntectHighlighter;
use glassmere::{
    App, AppOptions, Axis, CodeEditorOptions, DirectionChoice, Effects, Label, Length,
    RichDocument, RichEditorOptions, RichOp, Size, SplitOptions, Style, TextDocument, TextOp, Ui,
    run,
};
use std::cell::RefCell;

const SAMPLE: &str = "# Release notes

This editor is **WYSIWYG**: *italic*, <u>underline</u>, ~~strikethrough~~, `inline code` \
and [links](https://example.test/docs) are edited in place, and long paragraphs wrap to the \
width of the pane while the caret follows the visual lines.

## Shortcuts

- **Ctrl+B**, **Ctrl+I** and **Ctrl+U** toggle marks for the selection or for what you type next
- Enter on an empty list item leaves the list
- Backspace at the start of a heading turns it back into a paragraph

1. Edit on the left
2. Watch the Markdown on the right

> Documents load from and save to a Markdown subset.

```
let document = RichDocument::from_markdown(text);
std::fs::write(path, document.to_markdown())?;
```
";

/// The least the editor's pane is wide: its toolbar is 464 px wide, and a
/// narrower pane would put the last buttons under the divider.
const MIN_EDITOR: f32 = 480.0;
const MIN_MARKDOWN: f32 = 240.0;
const DIVIDER: f32 = 6.0;
/// The least the panes are tall. A window smaller than the two panes at these
/// minimums scrolls the page instead of squeezing them.
const MIN_PANES_HEIGHT: f32 = 320.0;

#[derive(Clone)]
enum Msg {
    /// An edit, mark or block change made in the rich editor.
    Rich(RichOp),
    /// A caret move, selection or copy in the Markdown view.
    Markdown(TextOp),
    Split(f32),
}

struct RichTextApp {
    document: RichDocument,
    /// The Markdown view, kept in step with `document` by `update`.
    markdown: TextDocument,
    /// The highlighters of the Markdown view, light then dark, one for each
    /// window theme. The view reads the one that fits; the editor fills it
    /// as it declares.
    highlighters: [RefCell<SyntectHighlighter>; 2],
    share: f32,
}

impl RichTextApp {
    fn new() -> Self {
        let document = RichDocument::from_markdown(SAMPLE);
        let markdown = TextDocument::from_text(&document.to_markdown());
        Self {
            document,
            markdown,
            highlighters: [
                RefCell::new(SyntectHighlighter::new("md", false)),
                RefCell::new(SyntectHighlighter::new("md", true)),
            ],
            share: 0.55,
        }
    }
}

impl App for RichTextApp {
    type Message = Msg;

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        match message {
            // `apply_with`, not `apply`: only it puts a copy or cut on the clipboard.
            Msg::Rich(op) => {
                self.document.apply_with(op, effects);
                let markdown = self.document.to_markdown();
                if markdown != self.markdown.text() {
                    self.markdown.set_text(&markdown);
                }
            }
            Msg::Markdown(op) => self.markdown.apply_with(op, effects),
            Msg::Split(share) => self.share = share,
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let theme = ui.theme().clone();
        let dark = theme.is_dark();
        let page = Style::default()
            .width(Length::Percent(1.0))
            .height(Length::Percent(1.0))
            .padding(16.0)
            .gap(8.0);
        let fill = || {
            Style::default()
                .width(Length::Percent(1.0))
                .height(Length::Percent(1.0))
                .padding(12.0)
                .radius(8.0)
        };
        ui.scroll(page, |ui| {
            let mut link = None;
            ui.split(
                self.share,
                Axis::Horizontal,
                SplitOptions {
                    min_first: MIN_EDITOR,
                    min_second: MIN_MARKDOWN,
                    divider: DIVIDER,
                    style: Style {
                        min_width: Length::Px(MIN_EDITOR + DIVIDER + MIN_MARKDOWN),
                        min_height: Length::Px(MIN_PANES_HEIGHT),
                        ..Style::default()
                            .width(Length::Percent(1.0))
                            .grow(1.0)
                            .shrink(1.0)
                    },
                },
                Msg::Split,
                |ui| {
                    let response = ui.rich_editor(
                        &self.document,
                        RichEditorOptions {
                            label: "Release notes".into(),
                            style: fill(),
                            ..RichEditorOptions::default()
                        },
                        Msg::Rich,
                    );
                    link = response.link_at_cursor;
                },
                |ui| {
                    ui.code_editor(
                        &self.markdown,
                        CodeEditorOptions {
                            label: "Markdown output".into(),
                            style: fill(),
                            read_only: true,
                            line_numbers: false,
                            highlighter: Some(&self.highlighters[usize::from(dark)]),
                            ..CodeEditorOptions::default()
                        },
                        Msg::Markdown,
                    );
                },
            );
            let blocks = self.document.blocks().len();
            ui.label(
                Label::new(format!(
                    "{blocks} block{}  ·  link at cursor: {}",
                    if blocks == 1 { "" } else { "s" },
                    link.as_deref().unwrap_or("none"),
                ))
                .style(
                    Style::default()
                        .font_size(13.0)
                        .foreground(theme.text_muted),
                ),
            );
        });
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    // `--rtl` mirrors the window as a right-to-left locale would.
    let direction = if std::env::args().any(|arg| arg == "--rtl") {
        DirectionChoice::Rtl
    } else {
        DirectionChoice::Auto
    };
    run(
        AppOptions {
            title: "Glassmere / Rich text".into(),
            size: Size::new(1100.0, 720.0),
            frame_limit: smoke.then_some(3),
            direction,
            ..AppOptions::default()
        },
        RichTextApp::new(),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use glassmere::{Action, AppDriver, Context, Event, MonospaceMeasurer, Rect, TextEdit};

    /// The app in a context, driven the way a host drives it.
    struct Window {
        app: RichTextApp,
        driver: AppDriver<Msg>,
        context: Context,
        size: Size,
    }

    impl Window {
        fn new() -> Self {
            Self::sized(Size::new(1100.0, 720.0))
        }

        fn sized(size: Size) -> Self {
            let mut window = Self {
                app: RichTextApp::new(),
                driver: AppDriver::new(|| true),
                context: Context::new(),
                size,
            };
            window.frame();
            window.frame();
            window
        }

        fn frame(&mut self) {
            self.driver.frame(
                &mut self.app,
                &mut self.context,
                self.size,
                &mut MonospaceMeasurer,
            );
        }

        /// Where the node labelled `label` is, in window coordinates.
        fn bounds(&self, label: &str) -> Rect {
            self.context
                .snapshots()
                .into_iter()
                .find(|node| node.semantics.label == label)
                .unwrap_or_else(|| panic!("no node labelled {label:?}"))
                .bounds
        }

        /// Focuses the editor labelled `label`, selects all and asks for a
        /// copy, or a cut with `cut`, as the host does for Ctrl+A and Ctrl+C
        /// or Ctrl+X, and returns the text the host would write to the system
        /// clipboard. The keys themselves are `glassmere-winit`'s, whose tests
        /// press them at these two kinds of editor: Ctrl+X in the read-only
        /// pane is no cut there, so this asks for what the keys never do to
        /// show that the document would not take it.
        fn copy(&mut self, label: &str, cut: bool) -> Option<String> {
            let editor = self
                .context
                .snapshots()
                .into_iter()
                .find(|node| node.semantics.label == label)
                .unwrap_or_else(|| panic!("no node labelled {label:?}"))
                .id;
            self.context.action(editor, Action::Focus);
            self.context.event(Event::Text(TextEdit::SelectAll));
            self.frame();
            assert!(self.context.request_clipboard(cut));
            self.frame();
            self.context.take_clip().map(|clip| clip.text)
        }
    }

    /// The divider dragged as far as it goes leaves the whole toolbar in the
    /// editor's pane, and does not slide the Markdown pane under it.
    #[test]
    fn the_toolbar_stays_in_the_editors_pane_at_the_least_the_split_allows() {
        let mut window = Window::new();
        window.driver.send(Msg::Split(0.0));
        window.frame();
        assert_eq!(window.app.share, 0.0);
        let editor = window.bounds("Release notes");
        let markdown = window.bounds("Markdown output");
        let last = window.bounds("Code block");
        assert!(last.x + last.width <= editor.x + editor.width, "{last:?}");
        assert!(
            editor.x + editor.width < markdown.x,
            "{editor:?} {markdown:?}"
        );
    }

    #[test]
    fn the_status_line_counts_one_block_in_the_singular() {
        let mut window = Window::new();
        window.bounds("10 blocks  ·  link at cursor: none");
        window.app.document = RichDocument::from_markdown("just one");
        window.driver.send(Msg::Split(0.5));
        window.frame();
        window.bounds("1 block  ·  link at cursor: none");
    }

    /// A window smaller than the panes at their minimums scrolls the page: the
    /// panes keep their sizes, and the Markdown pane is reached by scrolling.
    #[test]
    fn a_small_window_scrolls_the_page_and_keeps_the_panes_at_their_minimums() {
        let window = Window::sized(Size::new(320.0, 240.0));
        let editor = window.bounds("Release notes");
        let markdown = window.bounds("Markdown output");
        assert!(editor.width >= MIN_EDITOR, "{editor:?}");
        assert!(markdown.width >= MIN_MARKDOWN, "{markdown:?}");
        assert!(markdown.height >= MIN_PANES_HEIGHT, "{markdown:?}");
        assert!(
            markdown.x >= editor.x + editor.width,
            "{editor:?} {markdown:?}"
        );
        let page = window
            .context
            .snapshots()
            .into_iter()
            .find(|node| node.semantics.role == glassmere::Role::ScrollView)
            .expect("the page scrolls");
        assert!(page.bounds.width <= 320.0 && page.bounds.height <= 240.0);
    }

    #[test]
    fn copying_in_the_rich_editor_puts_its_text_on_the_clipboard() {
        let mut window = Window::new();
        let text = window.app.document.plain_text();
        assert!(text.starts_with("Release notes\nThis editor is WYSIWYG: italic,"));

        assert_eq!(window.copy("Release notes", false), Some(text.clone()));
        assert_eq!(window.app.document.plain_text(), text);
    }

    #[test]
    fn cutting_in_the_rich_editor_removes_its_text_and_puts_it_on_the_clipboard() {
        let mut window = Window::new();
        let text = window.app.document.plain_text();

        assert_eq!(window.copy("Release notes", true), Some(text));
        assert_eq!(window.app.document.plain_text(), "");
    }

    #[test]
    fn copying_and_cutting_in_the_read_only_markdown_pane_only_copy() {
        let mut window = Window::new();
        let markdown = window.app.markdown.text();
        assert!(markdown.starts_with("# Release notes\n"));

        assert_eq!(
            window.copy("Markdown output", false),
            Some(markdown.clone())
        );
        assert_eq!(window.copy("Markdown output", true), Some(markdown.clone()));
        assert_eq!(window.app.markdown.text(), markdown);
        assert!(
            window
                .app
                .document
                .plain_text()
                .starts_with("Release notes")
        );
    }
}
