//! The rich editor widget and its optional toolbar, over a document the
//! application owns: the view declares what the document shows, and every
//! edit is sent to the application as a `RichOp`.

use crate::app::Handler;
use crate::controls::{Control, ControlUpdate};
use crate::rich_editor::{RichOp, views};
use crate::ui::*;
use crate::{
    Align, BlockKind, Length, Mark, RichDocument, RichEditorOptions, RichEditorResponse, Shortcut,
    Theme,
};
use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;

/// The outer style of a code or rich editor: it fills and grows, with the
/// padding, radius and background of `style`.
pub(super) fn editor_node_style(style: &Style) -> Style {
    let mut node = Style::default()
        .width(Length::Percent(1.0))
        .grow(1.0)
        .shrink(1.0)
        .padding(style.padding)
        .radius(style.radius);
    node.background = style.background;
    node
}

/// The mark buttons of the toolbar: the text, the message key of the tooltip,
/// the mark, and the key of its shortcut and whether Shift is held with it.
const MARKS: [(&str, &str, Mark, char, bool); 5] = [
    ("B", "glassmere-rich-bold", Mark::Bold, 'b', false),
    ("I", "glassmere-rich-italic", Mark::Italic, 'i', false),
    ("U", "glassmere-rich-underline", Mark::Underline, 'u', false),
    (
        "S",
        "glassmere-rich-strikethrough",
        Mark::Strikethrough,
        'x',
        true,
    ),
    ("<>", "glassmere-rich-code", Mark::Code, 'e', false),
];

/// The block-kind buttons of the toolbar, as `MARKS`.
const BLOCKS: [(&str, &str, BlockKind); 7] = [
    ("H1", "glassmere-rich-heading-1", BlockKind::Heading(1)),
    ("H2", "glassmere-rich-heading-2", BlockKind::Heading(2)),
    ("H3", "glassmere-rich-heading-3", BlockKind::Heading(3)),
    ("•", "glassmere-rich-bulleted-list", BlockKind::Bullet),
    ("1.", "glassmere-rich-numbered-list", BlockKind::Numbered),
    ("”", "glassmere-rich-quote", BlockKind::Quote),
    ("{ }", "glassmere-rich-code-block", BlockKind::Code),
];

fn toolbar_row() -> Style {
    Style::default().gap(4.0).align_items(Align::Center)
}

fn toolbar_style(theme: &Theme, active: bool) -> Style {
    let mut style = Style {
        padding: 6.0,
        radius: 6.0,
        min_width: Length::Px(34.0),
        // One or two letters, in the middle of a button wider than they are.
        justify_content: crate::Justify::Center,
        ..Style::button()
    };
    if active {
        style.background = Some(theme.accent);
        style.foreground = Some(theme.window);
    }
    style
}

impl<M: 'static> Ui<'_, M> {
    /// A WYSIWYG editor over an app-owned `RichDocument`: wrapped paragraphs,
    /// headings, lists, quotes and code blocks with bold, italic, underline,
    /// strikethrough, inline code and links. Each edit, mark or block change
    /// arrives as one `RichOp` through `on`, in order, and `update` applies it
    /// with `RichDocument::apply_with`, which also puts a copy or cut on the
    /// clipboard. Ctrl+B, Ctrl+I and Ctrl+U toggle marks; the optional toolbar
    /// sends its buttons' ops the same way, and hands the focus back to the
    /// text after each press.
    #[track_caller]
    pub fn rich_editor(
        &mut self,
        document: &RichDocument,
        options: RichEditorOptions,
        on: impl Fn(RichOp) -> M + 'static,
    ) -> RichEditorResponse {
        let mut outer = options.style.clone();
        outer.padding = 0.0;
        outer.radius = 0.0;
        outer.background = None;
        outer.gap = 6.0;
        let on: Rc<dyn Fn(RichOp) -> M> = Rc::new(on);
        let read_only = options.read_only;
        let key = self.next_key();
        self.group(key, Kind::CodeEditor, outer, |ui| {
            if options.toolbar && !read_only {
                ui.rich_toolbar(document, &*on);
            }
            ui.rich_editor_declare(document, options, Some(rich_handler(on, read_only)));
        });
        RichEditorResponse {
            link_at_cursor: document.marks().link,
            ..RichEditorResponse::default()
        }
    }

    /// Declares the editor's node with what the document shows now, and the
    /// handler its edits go to, if any.
    #[track_caller]
    fn rich_editor_declare(
        &mut self,
        document: &RichDocument,
        options: RichEditorOptions,
        handler: Option<Handler<M>>,
    ) {
        let font_size = if options.font_size.is_finite() {
            options.font_size.clamp(8.0, 72.0)
        } else {
            16.0
        };
        let accent = self.theme().accent;
        let mut style = editor_node_style(&options.style);
        // As the text area's: two lines tall rather than none.
        if options.style.height == Length::Auto {
            style.min_height = Length::Px(2.0 * (font_size * 1.4 + options.style.padding));
        }
        self.push(Element {
            style,
            enabled: self.enabled,
            control: Control::RichEditor {
                label: self.name_or(options.label, "glassmere-rich-editor"),
                blocks: views(document, accent),
                anchor: document.anchor(),
                cursor: document.cursor(),
                font_size,
                read_only: options.read_only,
            },
            ..Element::new(WidgetKey::Named("$area".into()), Kind::RichEditor)
        });
        if let Some(handler) = handler {
            self.set_handler(handler);
        }
    }

    /// The toolbar of [`Ui::rich_editor`]: each button sends its op.
    #[track_caller]
    fn rich_toolbar(&mut self, document: &RichDocument, on: &dyn Fn(RichOp) -> M) {
        let marks = document.marks();
        let kind = document.block_kind();
        self.row_at("$toolbar", toolbar_row(), |ui| {
            for (label, tip, mark, key, shift) in MARKS {
                // The primary modifier is Cmd on macOS, as the host binds it.
                let shortcut = Shortcut {
                    shift,
                    ..Shortcut::primary(key)
                };
                let tip = ui.tr_args(tip, &[("shortcut", shortcut.describe().into())]);
                ui.toolbar_button(format!("$mark-{label}"), label, tip, marks.has(mark));
                ui.set_handler(Handler::Refocus(on(RichOp::Toggle(mark))));
            }
            ui.spacer_at("$gap", Style::default().width(Length::Px(8.0)));
            for (label, tip, block) in BLOCKS {
                ui.toolbar_button(format!("$block-{tip}"), label, ui.tr(tip), kind == block);
                ui.set_handler(Handler::Refocus(on(RichOp::SetBlock(block))));
            }
        });
    }

    /// A button that shows `text` and is named by its tooltip.
    #[track_caller]
    fn toolbar_button(&mut self, key: String, text: &str, name: String, on: bool) {
        let style = toolbar_style(self.context.theme(), on);
        self.button_at(key, text, true, style);
        self.set_control(Control::Button {
            label: name.clone(),
            selected: Some(on),
            expanded: None,
            content: false,
        });
        self.tooltip(name);
    }
}

/// The handler of an editor that sends its edits. A read-only editor drops
/// the edits and turns a cut into a copy, as the kernel does.
fn rich_handler<M: 'static>(on: Rc<dyn Fn(RichOp) -> M>, read_only: bool) -> Handler<M> {
    Handler::Each(Box::new(move |update, out| {
        let ControlUpdate::RichOps(ops) = update else {
            return;
        };
        for op in ops {
            let op = match op {
                RichOp::Clipboard { cut } => RichOp::Clipboard {
                    cut: cut && !read_only,
                },
                op if read_only && op.is_edit() => continue,
                op => op,
            };
            out.push(on(op));
        }
    }))
}
