//! The multi-line text area and the code editor with its find bar, over a
//! document the application owns: the view declares the lines near the
//! viewport, and every edit is sent to the application as a `TextOp`.

use super::rich_editor::editor_node_style;
use crate::app::Handler;
use crate::controls::{Control, ControlUpdate};
use crate::text_area::{
    AreaLine, AreaMark, AreaSelection, FindEdit, MarkKind, TextOp, line_spans, marks_for,
};
use crate::ui::*;
use crate::{
    Align, Button, CodeEditorOptions, Edges, EditorCommand, FindState, FocusScope, Length,
    Severity, TextDocument, TextInput,
};
use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

/// Lines declared beyond the viewport on each side, so small scrolls and the
/// first frame after a resize already have their text.
const OVERSCAN: usize = 8;

fn compact() -> Style {
    Style {
        padding: 6.0,
        radius: 6.0,
        ..Style::button()
    }
}

/// The find bar: query, options, match count and, optionally, replacement.
/// Every change is sent as a `TextOp` that `FindState::apply` handles.
/// A check box of the find bar: `on_toggle(!checked)` on a click.
#[track_caller]
fn find_option<M: 'static>(
    ui: &mut Ui<'_, M>,
    label: &str,
    checked: bool,
    on_toggle: impl Fn(bool) -> M,
) {
    ui.checkbox_shown(label, label, checked, None);
    ui.set_handler(Handler::Message(on_toggle(!checked)));
}

/// The find bar's check boxes: match case, whole word and regular expression.
fn find_options<M: 'static>(ui: &mut Ui<'_, M>, find: &FindState, on: &Rc<dyn Fn(TextOp) -> M>) {
    let edit = |edit: FindEdit| on(TextOp::Find(edit));
    let case = ui.tr("glassmere-find-match-case");
    find_option(ui.at("$case"), &case, find.case_sensitive, |on| {
        edit(FindEdit::CaseSensitive(on))
    });
    let word = ui.tr("glassmere-find-whole-word");
    ui.enabled(!find.regex, |ui| {
        find_option(ui.at("$word"), &word, find.whole_word, |on| {
            edit(FindEdit::WholeWord(on))
        });
    });
    let regex = ui.tr("glassmere-find-regex");
    find_option(ui.at("$regex"), &regex, find.regex, |on| {
        edit(FindEdit::Regex(on))
    });
}

/// The count's words for `total` matches, with the caret on the match at
/// `position` when there is one.
fn count_text<M: 'static>(ui: &Ui<'_, M>, total: usize, position: Option<usize>) -> String {
    match (total, position) {
        (0, _) => ui.tr("glassmere-find-none"),
        (total, Some(index)) => ui.tr_args(
            "glassmere-find-position",
            &[("index", (index + 1).into()), ("total", total.into())],
        ),
        (total, None) => ui.tr_args("glassmere-find-total", &[("total", total.into())]),
    }
}

/// The count that follows the find bar's buttons, or the reason the pattern
/// cannot be used.
fn find_count<M: 'static>(ui: &mut Ui<'_, M>, find: &FindState, document: &TextDocument) {
    let (matches, error) = find.found(document);
    let current = document.primary().range();
    let position = matches.iter().position(|range| *range == current);
    let muted = ui.theme().text_muted;
    let count = if matches.is_empty() && find.query.is_empty() {
        String::new()
    } else {
        count_text(ui, matches.len(), position)
    };
    // The count keeps the room of the longest of its forms, so that stepping
    // from "2 of 12" to "12 results" or "No results" never wraps what comes
    // after it onto another line, and the bar never changes its height under
    // the pointer. Two digits stand for the number of matches until there
    // are more.
    let most = matches.len().max(99);
    let mut text_style = ui.text_style();
    text_style.font_size = 13.0;
    let reserved = [
        count_text(ui, 0, None),
        count_text(ui, most, Some(most - 1)),
        count_text(ui, most, None),
    ]
    .iter()
    .map(|text| ui.measure_text(text, &text_style).width)
    .fold(0.0, f32::max);
    // A pattern that cannot be used says so where the count would be.
    // No token means trouble, so the accent stands in for one.
    let (text, colour) = match error {
        Some(error) => (error.into_owned(), ui.theme().accent),
        None => (count, muted),
    };
    ui.label_at(
        "$count",
        text,
        Style::default()
            .font_size(13.0)
            .foreground(colour)
            .min_width(Length::Px(reserved.ceil())),
    );
}

fn find_bar<M: 'static>(
    ui: &mut Ui<'_, M>,
    find: &FindState,
    document: &TextDocument,
    read_only: bool,
    on: &Rc<dyn Fn(TextOp) -> M>,
) {
    // A field starts at this width and takes what is left of its line, so a
    // line that wraps shorter does not leave a gap at its end.
    let input = Style {
        width: Length::Px(140.0),
        height: Length::Px(32.0),
        grow: 1.0,
        shrink: 1.0,
        ..compact()
    };
    // The query field and the close button are as tall as a check box's
    // 44 px target with their margins, so the first line is 44 px whatever
    // wraps onto it and the close button lines up with it.
    let first_line = |style: Style| Style {
        height: Length::Px(32.0),
        margin: Edges::xy(0.0, 6.0),
        ..style
    };
    let command = |command: EditorCommand| on(TextOp::Command(command));
    let edit = |edit: FindEdit| on(TextOp::Find(edit));
    ui.focus_scope_at(
        "$find",
        FocusScope {
            restore: true,
            autofocus: true,
            ..FocusScope::default()
        },
        Style::default()
            .gap(6.0)
            .align_self(Align::Stretch)
            .align_items(Align::Stretch),
        |ui| {
            // The close button keeps the end of the first line; what does
            // not fit next to it wraps onto further lines, the replace
            // controls as one group after the search ones, so the bar takes
            // the lines its controls need and no more.
            let search = Style::default().gap(6.0).align_items(Align::Start);
            let fields = Style::default()
                .gap(6.0)
                .align_items(Align::Center)
                .wrap_items(true)
                .grow(1.0)
                .shrink(1.0);
            ui.row_at("$search", search, |ui| {
                ui.row_at("$fields", fields.clone(), |ui| {
                    let typed = on.clone();
                    let find_text = ui.tr("glassmere-find");
                    ui.at("$query").text_input(
                        TextInput::new(find_text.as_str())
                            .placeholder(find_text.as_str())
                            .style(first_line(input.clone()))
                            .on_submit(command(EditorCommand::FindNext)),
                        &find.query,
                        move |query| typed(TextOp::Find(FindEdit::Query(query))),
                    );
                    let previous = ui.tr("glassmere-find-previous");
                    ui.at("$previous").button(
                        Button::new(previous)
                            .style(compact())
                            .on_click(command(EditorCommand::FindPrevious)),
                    );
                    let next = ui.tr("glassmere-find-next");
                    ui.at("$next").button(
                        Button::new(next)
                            .style(compact())
                            .on_click(command(EditorCommand::FindNext)),
                    );
                    find_count(ui, find, document);
                    find_options(ui, find, on);
                    if find.replace {
                        ui.row_at("$replace", fields.clone(), |ui| {
                            let typed = on.clone();
                            let replace = ui.tr("glassmere-replace");
                            let replace_with = ui.tr("glassmere-replace-with");
                            ui.at("$replacement").text_input(
                                TextInput::new(replace_with)
                                    .placeholder(replace.as_str())
                                    .style(input.clone()),
                                &find.replacement,
                                move |text| typed(TextOp::Find(FindEdit::Replacement(text))),
                            );
                            ui.at("$one").button(
                                Button::new(replace)
                                    .enabled(!read_only)
                                    .style(compact())
                                    .on_click(edit(FindEdit::ReplaceOne)),
                            );
                            let replace_all = ui.tr("glassmere-replace-all");
                            ui.at("$all").button(
                                Button::new(replace_all)
                                    .enabled(!read_only)
                                    .style(compact())
                                    .on_click(edit(FindEdit::ReplaceAll)),
                            );
                        });
                    }
                });
                ui.at("$close").button(
                    Button::new("×")
                        .style(first_line(compact()))
                        .on_click(command(EditorCommand::CloseFind)),
                );
                ui.tooltip(ui.context.tr("glassmere-find-close", &[]));
            });
        },
    );
}

impl<M: 'static> Ui<'_, M> {
    /// Declares the editor's node with what the document shows now.
    /// `handler` is what the node sends when the user edits it.
    #[track_caller]
    fn editor_view(
        &mut self,
        key: WidgetKey,
        document: &TextDocument,
        options: CodeEditorOptions<'_>,
        handler: Option<Handler<M>>,
        framed: bool,
    ) {
        // Its lines follow its scroll and caret, which no `Ui::memo` state
        // names.
        self.host.outside += 1;
        let id = self.context.child(self.parent, &key, Kind::TextArea);
        let view = id.and_then(|id| self.context.area_view(id));
        // What it shows depends on its width too, by the bar along the bottom.
        id.and_then(|id| self.context.read_size(id));

        let font_size = if options.font_size.is_finite() {
            options.font_size.clamp(6.0, 96.0)
        } else {
            14.0
        };
        let line_height = font_size * 1.4;
        let total = document.len_lines();
        let primary = document.position(document.primary().cursor);
        // Before the first layout, guess the viewport from the style.
        let viewport = view.map_or(
            match options.style.height {
                Length::Px(height) => height,
                _ => 800.0,
            },
            |view| view.viewport,
        );
        let mut scroll_y = view.map_or(0.0, |view| view.scroll_y);
        // The caret is scrolled into view when it is not where the last layout
        // saw it, which is what an edit or a find step does to it. A drag puts
        // it where the pointer is and needs no scrolling.
        let moved = view.is_none_or(|view| ![view.primary, view.dragged].contains(&Some(primary)));
        if moved && view.is_some() {
            let top = primary.0 as f32 * line_height;
            scroll_y = scroll_y.min(top).max(top + line_height - viewport);
        }
        scroll_y = scroll_y.clamp(0.0, (total as f32 * line_height - viewport).max(0.0));

        let first = ((scroll_y / line_height) as usize).saturating_sub(OVERSCAN);
        // Saturating, for a height of no bound: every line is near it then.
        let shown = (viewport / line_height).ceil() as usize;
        let last = first
            .saturating_add(shown)
            .saturating_add(2 * OVERSCAN + 1)
            .min(total);
        // The guess may fall short of what the layout gives, which nothing
        // notes for an editor that has no node yet.
        if id.is_none() && last < total {
            self.await_layout();
        }
        let lines = self.editor_lines(document, &options, first, last);

        let (marks, gutter_marks) = editor_marks(document, &options, first, last);

        let selections = area_selections(document, first, last);
        let mut style = editor_node_style(&options.style);
        // With no height of its own and nothing to grow into, it is two
        // lines tall rather than none.
        if !framed || options.style.height == Length::Auto {
            style.min_height = Length::Px(2.0 * (line_height + options.style.padding));
        }
        // Source code reads left to right whatever the UI direction is.
        style.direction = Some(crate::Direction::Ltr);
        style.base_direction = options.style.base_direction;
        self.push(Element {
            style,
            enabled: self.enabled,
            control: Control::TextArea {
                label: self.name_or(options.label, "glassmere-editor"),
                lines,
                first_line: first,
                total_lines: total,
                widest: document.line(document.widest_line()),
                selections,
                selection_count: document.selections().len(),
                primary,
                font_size,
                line_numbers: options.line_numbers,
                read_only: options.read_only,
                scroll_y,
                marks,
                gutter_marks,
            },
            ..Element::new(key, Kind::TextArea)
        });
        if let Some(handler) = handler {
            self.set_handler(handler);
        }
    }

    /// The lines first..last of `document` with their highlighting.
    fn editor_lines(
        &mut self,
        document: &TextDocument,
        options: &CodeEditorOptions<'_>,
        first: usize,
        last: usize,
    ) -> Vec<AreaLine> {
        let mut highlighter = options.highlighter.map(|cell| cell.borrow_mut());
        if let Some(highlighter) = highlighter.as_mut() {
            highlighter.begin(document);
        }
        let lines = (first..last)
            .zip(document.lines_in(first..last))
            .map(|(line, text)| {
                let highlights = highlighter.as_mut().map_or_else(Vec::new, |highlighter| {
                    highlighter.highlight(document, line)
                });
                AreaLine {
                    spans: line_spans(&text, &highlights),
                    text,
                }
            })
            .collect::<Vec<_>>();
        if highlighter
            .as_ref()
            .is_some_and(|highlighter| highlighter.pending())
        {
            self.request_redraw();
        }
        drop(highlighter);
        lines
    }
}

/// The marks of the find matches, the matching brackets and the diagnostics
/// inside the lines `first..last`, and the worst severity of each gutter line.
fn editor_marks(
    document: &TextDocument,
    options: &CodeEditorOptions<'_>,
    first: usize,
    last: usize,
) -> (Vec<AreaMark>, Vec<(usize, Severity)>) {
    // Decorations inside the declared window of lines.
    let window = document.line_range(first).start
        ..document.line_range(last.saturating_sub(1).max(first)).end;
    let inside =
        |range: &core::ops::Range<usize>| range.start <= window.end && range.end >= window.start;
    let mut marks: Vec<AreaMark> = Vec::new();
    if let Some(find) = options.find
        && find.open
    {
        let (matches, _) = find.found(document);
        let current = document.primary().range();
        let from = matches.partition_point(|range| range.end < window.start);
        for range in matches[from..]
            .iter()
            .take_while(|range| range.start <= window.end)
        {
            let kind = if *range == current {
                MarkKind::CurrentMatch
            } else {
                MarkKind::Match
            };
            marks_for(document, range.clone(), &kind, first..last, &mut marks);
        }
    }
    if options.match_brackets
        && document.primary().is_caret()
        && let Some((here, partner)) = {
            let mut highlighter = options.highlighter.map(|cell| cell.borrow_mut());
            document.matching_bracket_in(document.primary().cursor, &mut |line| {
                highlighter.as_mut().map_or_else(Vec::new, |highlighter| {
                    highlighter.strings_and_comments(document, line)
                })
            })
        }
    {
        for at in [here, partner] {
            marks_for(
                document,
                at..at + 1,
                &MarkKind::Bracket,
                first..last,
                &mut marks,
            );
        }
    }
    let mut gutter_marks: Vec<(usize, Severity)> = Vec::new();
    for diagnostic in options.diagnostics.iter().filter(|d| inside(&d.range)) {
        let len = document.len_chars();
        let mut range = diagnostic.range.start.min(len)..diagnostic.range.end.min(len);
        // An empty range still underlines one character.
        if range.is_empty() {
            range.end = (range.start + 1).min(len);
        }
        let kind = MarkKind::Diagnostic(diagnostic.severity, diagnostic.message.clone());
        marks_for(document, range.clone(), &kind, first..last, &mut marks);
        let line = document.position(range.start).0;
        match gutter_marks.iter_mut().find(|mark| mark.0 == line) {
            Some(mark) => mark.1 = mark.1.max(diagnostic.severity),
            None => gutter_marks.push((line, diagnostic.severity)),
        }
    }
    (marks, gutter_marks)
}

/// The selections of `document` that reach the lines `first..last`.
fn area_selections(document: &TextDocument, first: usize, last: usize) -> Vec<AreaSelection> {
    document
        .selections()
        .iter()
        .filter_map(|selection| {
            let start = document.position(selection.range().start);
            let end = document.position(selection.range().end);
            (end.0 >= first && start.0 < last).then(|| AreaSelection {
                start,
                end,
                cursor: document.position(selection.cursor),
                primary: *selection == document.primary(),
            })
        })
        .collect()
}

impl<M: 'static> Ui<'_, M> {
    /// A multi-line editor over an app-owned document, without the frame of
    /// [`Ui::code_editor`]. Each edit arrives as one `TextOp` through
    /// `on`, in order; `update` applies it with `TextDocument::apply_with`, and
    /// the view declares the document as it is then.
    ///
    /// # Panics
    ///
    /// In a debug build, if `options.find` is set, since a text area has no
    /// find bar; [`Ui::code_editor`] has. A release build leaves the text
    /// area out and reports a [`DiagnosticKind::Misuse`](crate::DiagnosticKind::Misuse)
    /// diagnostic.
    #[track_caller]
    pub fn text_area(
        &mut self,
        document: &TextDocument,
        options: CodeEditorOptions<'_>,
        on: impl Fn(TextOp) -> M + 'static,
    ) {
        if options.find.is_some() {
            self.misuse("a text area has no find bar; use code_editor for it".into());
            return;
        }
        let handler = text_handler(Rc::new(on), options.read_only, options.auto_close);
        let key = self.next_key();
        self.editor_view(key, document, options, Some(handler), false);
    }

    /// A code editor over a document the view only reads: each edit arrives
    /// as one `TextOp` through `on`, in order, and `update` applies it with
    /// `TextDocument::apply_with`. Undo, the caret, the selection and IME
    /// composition stay in the document and the editor, so they survive the
    /// declaration that follows. A copy or cut is a `TextOp::Clipboard`, which
    /// `apply_with` puts on the clipboard in the batch that carries it.
    ///
    /// With `options.find`, Ctrl+F and Ctrl+H open a find bar above the text.
    /// The application owns the `FindState` and applies every `TextOp` with
    /// `FindState::apply` instead, which also handles the bar's own edits;
    /// the view reads it. The highlighter, if any, lives in a `RefCell`.
    /// Tab indents; Escape followed by Tab leaves the editor.
    #[track_caller]
    pub fn code_editor(
        &mut self,
        document: &TextDocument,
        options: CodeEditorOptions<'_>,
        on: impl Fn(TextOp) -> M + 'static,
    ) {
        let mut outer = options.style.clone();
        outer.padding = 0.0;
        outer.radius = 0.0;
        outer.background = None;
        outer.gap = 6.0;
        let on: Rc<dyn Fn(TextOp) -> M> = Rc::new(on);
        let mut handler = Some(text_handler(
            on.clone(),
            options.read_only,
            options.auto_close,
        ));
        let key = self.next_key();
        self.group(key, Kind::CodeEditor, outer, |ui| {
            if let Some(find) = options.find
                && find.open
            {
                find_bar(ui, find, document, options.read_only, &on);
            }
            ui.editor_view(
                WidgetKey::Named("$area".into()),
                document,
                options,
                handler.take(),
                true,
            );
        });
    }
}

/// The handler of an editor that sends its edits. A read-only editor drops
/// the edits and turns a cut into a copy, as the kernel does; auto-close
/// turns a typed bracket or quote, and a backspace, into their paired ops.
fn text_handler<M: 'static>(
    on: Rc<dyn Fn(TextOp) -> M>,
    read_only: bool,
    auto_close: bool,
) -> Handler<M> {
    Handler::Each(Box::new(move |update, out| {
        let ControlUpdate::TextOps(ops) = update else {
            return;
        };
        for op in ops {
            let op = match op {
                TextOp::Clipboard { cut } => TextOp::Clipboard {
                    cut: cut && !read_only,
                },
                op if read_only && op.is_edit() => continue,
                TextOp::Insert(text) if auto_close => TextOp::InsertPaired(text),
                TextOp::Backspace { word: false } if auto_close => TextOp::BackspacePaired,
                op => op,
            };
            out.push(on(op));
        }
    }))
}
