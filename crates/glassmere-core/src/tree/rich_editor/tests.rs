//! Unit tests for the parent module, kept in their own file so the module itself stays short.

use super::*;
use crate::{
    Action, App, AppDriver, Block, Direction, Effects, Event, Length, MonospaceMeasurer,
    RichDocument, RichEditorOptions, Style, Ui,
};
use glassmere_scene::Size;

const ROOT: Size = Size::new(640.0, 480.0);

struct Notes {
    document: RichDocument,
    /// The width of the editor, which a test changes to reshape it.
    width: f32,
    /// The direction every block is laid out in, whatever the window's.
    direction: Option<Direction>,
}

impl App for Notes {
    type Message = RichOp;

    fn update(&mut self, op: RichOp, _: &mut Effects<'_, RichOp>) {
        self.document.apply(op);
    }

    fn view(&self, ui: &mut Ui<'_, RichOp>) {
        ui.keyed("editor", |ui| {
            let mut style = Style::default()
                .width(Length::Px(self.width))
                .height(Length::Px(300.0))
                .padding(12.0);
            style.base_direction = self.direction;
            ui.rich_editor(
                &self.document,
                RichEditorOptions {
                    label: "Notes".into(),
                    style,
                    toolbar: false,
                    ..RichEditorOptions::default()
                },
                |op| op,
            );
        });
    }
}

/// An editor in a window, driven the way a host drives it.
struct Window {
    notes: Notes,
    driver: AppDriver<RichOp>,
    context: Context,
}

impl Window {
    fn new(document: RichDocument) -> Self {
        Self::laid_out(document, None)
    }

    fn laid_out(document: RichDocument, direction: Option<Direction>) -> Self {
        let mut window = Self {
            notes: Notes {
                document,
                width: 400.0,
                direction,
            },
            driver: AppDriver::new(|| true),
            context: Context::new(),
        };
        window.frame();
        window.frame();
        window
    }

    /// Declares once more, which a change made outside `update` needs.
    fn frame(&mut self) {
        self.driver.invalidate();
        self.driver.frame(
            &mut self.notes,
            &mut self.context,
            ROOT,
            &mut MonospaceMeasurer,
        );
    }

    fn editor(&self) -> NodeId {
        self.context
            .nodes
            .iter()
            .find(|(_, node)| node.kind == Kind::RichEditor)
            .map(|(id, _)| *id)
            .expect("a rich editor")
    }

    fn state(&self) -> &RichEditorState {
        self.context.nodes[&self.editor()]
            .rich_editor
            .as_ref()
            .unwrap()
    }

    fn state_mut(&mut self) -> &mut RichEditorState {
        let id = self.editor();
        self.context
            .nodes
            .get_mut(&id)
            .unwrap()
            .rich_editor
            .as_mut()
            .unwrap()
    }

    /// The blocks as the editor has them declared, which a test changes
    /// to differ from the ones that were shaped.
    fn declared(&mut self) -> &mut Vec<RichBlockView> {
        let id = self.editor();
        match &mut self.context.nodes.get_mut(&id).unwrap().control {
            Control::RichEditor { blocks, .. } => blocks,
            _ => panic!("a rich editor"),
        }
    }

    /// How many blocks have been read since the editor was made.
    fn fills(&self) -> usize {
        self.state().fills.get()
    }

    fn scrolled(&self) -> f32 {
        self.context.nodes[&self.editor()].scroll.offset
    }

    /// What is read of the editor, which is what reading every block over
    /// again gives.
    fn read(&self) -> Option<crate::EditorText> {
        let id = self.editor();
        let read = self.context.editor_text(id);
        assert_eq!(read, self.context.rich_editor_text_uncached(id));
        read
    }

    fn text(&self) -> crate::EditorText {
        self.read().expect("the editor has been shaped")
    }

    /// Puts the caret at `position` and applies `op` there.
    fn edit(&mut self, position: RichPosition, op: RichOp) {
        self.notes.document.set_cursor(position, false);
        self.notes.document.apply(op);
        self.frame();
    }

    fn select(&mut self, from: RichPosition, to: RichPosition) {
        self.notes.document.set_cursor(from, false);
        self.notes.document.set_cursor(to, true);
    }
}

fn at(block: usize, offset: usize) -> RichPosition {
    RichPosition { block, offset }
}

/// Blocks that are a little over a line of text long, so that they wrap
/// to two lines in the editor and to more in a narrow one.
fn document(blocks: usize) -> RichDocument {
    RichDocument::from_blocks(
        (0..blocks)
            .map(|n| {
                let text = format!("paragraph {n} {}", "word ".repeat(8));
                Block::new(BlockKind::Paragraph, &text)
            })
            .collect(),
    )
}

fn lines_of(text: &crate::EditorText, block: usize) -> Vec<&crate::EditorLine> {
    text.lines
        .iter()
        .filter(|line| line.paragraph == block)
        .collect()
}

fn starts(text: &crate::EditorText, block: usize) -> Vec<usize> {
    lines_of(text, block)
        .iter()
        .map(|line| line.start)
        .collect()
}

#[test]
fn what_is_read_of_a_block_is_made_once_and_put_in_place_at_every_read() {
    let mut window = Window::new(document(200));
    assert_eq!(window.fills(), 0);
    window.read();
    assert_eq!(window.fills(), 200);
    window.read();
    assert_eq!(window.fills(), 200);

    // The pointer, the focus, the caret and a declaration of the same
    // blocks leave every reading as it is.
    window
        .context
        .event(Event::PointerMoved(Point { x: 100.0, y: 100.0 }));
    window.frame();
    window.read();
    let editor = window.editor();
    assert!(window.context.action(editor, Action::Focus));
    window.frame();
    window.read();
    window.notes.document.set_cursor(at(100, 3), false);
    window.frame();
    window.read();
    window.frame();
    window.read();
    assert_eq!(window.fills(), 200);

    // A letter makes one block's reading again.
    window.notes.document.apply(RichOp::Insert("x".into()));
    window.frame();
    let text = window.text();
    assert_eq!(window.fills(), 201);
    assert!(
        lines_of(&text, 100)
            .iter()
            .any(|line| line.text.contains('x'))
    );

    // Enter in the middle of a block makes two, and the blocks after it
    // are numbered by where they are now.
    let before = window.text();
    let filled = window.fills();
    window.notes.document.apply(RichOp::Newline);
    window.frame();
    let after = window.text();
    assert_eq!(window.notes.document.blocks().len(), 201);
    assert!(window.fills() <= filled + 2);
    for (block, view) in window.notes.document.blocks().iter().enumerate() {
        let joined: String = lines_of(&after, block)
            .iter()
            .map(|line| line.text.as_str())
            .collect();
        let end = if block == 200 { "" } else { "\n" };
        assert_eq!(joined, format!("{}{end}", view.text()), "block {block}");
    }
    for block in 0..100 {
        assert_eq!(starts(&before, block), starts(&after, block));
    }
    for block in 101..200 {
        assert_eq!(starts(&before, block), starts(&after, block + 1));
    }

    // A block added at the end ends the one before it with a line break,
    // which is put on at the read.
    let before = window.text();
    let filled = window.fills();
    let last = window.notes.document.blocks().len() - 1;
    let end = window.notes.document.blocks()[last].len();
    window.edit(at(last, end), RichOp::Newline);
    let after = window.text();
    assert_eq!(window.fills(), filled + 1);
    let (was, now) = (
        before.lines.last().unwrap(),
        &after.lines[before.lines.len() - 1],
    );
    assert_eq!(now.text, format!("{}\n", was.text));
    assert_eq!(now.characters.len(), was.characters.len() + 1);
    let added = now.characters.last().unwrap();
    assert_eq!((added.len, added.width), (1, 0.0));

    // And taking it away again takes the line break off with no reading.
    let filled = window.fills();
    window.edit(at(last + 1, 0), RichOp::Backspace { word: false });
    let again = window.text();
    assert_eq!(window.fills(), filled);
    assert_eq!(again.lines.len(), before.lines.len());
    for (was, now) in before.lines.iter().zip(&again.lines) {
        assert_eq!((&was.text, &was.characters), (&now.text, &now.characters));
    }
}

#[test]
fn scrolling_moves_the_lines_that_are_kept_and_reads_no_block_again() {
    let mut window = Window::new(document(200));
    let before = window.text();
    let filled = window.fills();
    let from = window.scrolled();
    window
        .context
        .event(Event::PointerMoved(Point { x: 100.0, y: 100.0 }));
    window.context.event(Event::Scroll {
        delta_x: 0.0,
        delta_y: 140.0,
    });
    window.frame();
    let after = window.text();
    let moved = window.scrolled() - from;
    assert!(moved > 100.0, "scrolled by {moved}");
    assert_eq!(window.fills(), filled);
    assert_eq!(before.lines.len(), after.lines.len());
    for (was, now) in before.lines.iter().zip(&after.lines) {
        assert!((now.bounds.y - (was.bounds.y - moved)).abs() < 0.01);
        assert_eq!(now.bounds.x, was.bounds.x);
        assert_eq!(now.bounds.width, was.bounds.width);
        assert_eq!(now.bounds.height, was.bounds.height);
        assert_eq!(now.paragraph, was.paragraph);
        assert_eq!(now.start, was.start);
        assert_eq!(now.text, was.text);
        assert_eq!(now.characters, was.characters);
        assert_eq!(now.word_starts, was.word_starts);
    }
}

#[test]
fn a_new_width_and_an_edit_to_a_mark_make_the_readings_they_change_again() {
    let mut window = Window::new(document(200));
    let wide = window.text();
    assert_eq!(window.fills(), 200);

    // Every block is shaped again at another width.
    window.notes.width = 200.0;
    window.frame();
    let narrow = window.text();
    assert_eq!(window.fills(), 400);
    assert!(narrow.lines.len() > wide.lines.len());

    // Bold changes the spans of one block.
    window.select(at(50, 0), at(50, 5));
    window.notes.document.apply(RichOp::Toggle(Mark::Bold));
    window.frame();
    window.read();
    assert_eq!(window.fills(), 401);

    // Underline over a part of a block splits its spans, and over all of
    // it leaves them as they are: only the rules that are painted change,
    // and the block keeps what was read of it.
    window.select(at(60, 0), at(60, 5));
    window.notes.document.apply(RichOp::Toggle(Mark::Underline));
    window.frame();
    window.read();
    assert_eq!(window.fills(), 402);
    let all = window.notes.document.blocks()[70].len();
    window.select(at(70, 0), at(70, all));
    window.notes.document.apply(RichOp::Toggle(Mark::Underline));
    window.frame();
    window.read();
    assert_eq!(window.fills(), 402);
}

#[test]
fn renumbering_a_list_makes_no_reading_again() {
    let items = (0..50)
        .map(|n| Block::new(BlockKind::Numbered, &format!("item {n}")))
        .collect();
    let mut window = Window::new(RichDocument::from_blocks(items));
    window.read();
    assert_eq!(window.fills(), 50);
    // Enter at the end of an item adds one item, and those after it
    // change their numbers and nothing else.
    window.edit(at(20, 7), RichOp::Newline);
    assert_eq!(window.notes.document.blocks().len(), 51);
    window.read();
    assert_eq!(window.fills(), 51);
}

#[test]
fn text_being_composed_is_read_with_its_block_every_frame() {
    let mut window = Window::new(document(30));
    window.read();
    let editor = window.editor();
    assert!(window.context.action(editor, Action::Focus));
    let end = window.notes.document.blocks()[10].len();
    window.notes.document.set_cursor(at(10, end), false);
    window.frame();
    window.read();
    let filled = window.fills();

    window.context.event(Event::Text(TextEdit::Preedit {
        text: "ni".into(),
        selection: None,
    }));
    window.frame();
    let text = window.text();
    assert_eq!(window.fills(), filled + 1);
    let joined: String = lines_of(&text, 10)
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert!(joined.ends_with("ni\n"), "{joined:?}");
    // The caret is after what is composed, which the block's text does
    // not yet have.
    let caret = crate::EditorPoint {
        paragraph: 10,
        byte: end + 2,
    };
    assert_eq!(
        text.selection,
        Some(crate::EditorSelection {
            anchor: caret,
            focus: caret
        })
    );

    // A block with text being composed is shaped again by every frame.
    window.frame();
    window.read();
    assert_eq!(window.fills(), filled + 2);

    window
        .context
        .event(Event::Text(TextEdit::Commit("ni".into())));
    window.frame();
    let text = window.text();
    assert_eq!(window.fills(), filled + 3);
    let joined: String = lines_of(&text, 10)
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert!(joined.ends_with("ni\n"), "{joined:?}");
}

#[test]
fn geometry_that_does_not_cover_the_text_is_not_read_and_not_read_again() {
    let mut window = Window::new(document(10));
    let id = window.editor();
    // Nothing has been read yet, so the reading of the block is made from
    // what is changed here.
    let layouts = &mut window.state_mut().layouts;
    layouts[3].geometry.lines.last_mut().unwrap().bytes.end -= 1;
    assert_eq!(window.context.editor_text(id), None);
    assert_eq!(window.fills(), 4);
    assert_eq!(window.read(), None);
    assert_eq!(window.fills(), 4);

    // Editing the block shapes it again, and the editor can be read.
    window.edit(at(3, 0), RichOp::Insert("x".into()));
    assert!(window.read().is_some());
}

#[test]
fn blocks_that_are_not_the_ones_declared_are_not_read() {
    let mut window = Window::new(document(10));
    // A block that is not as declared is found before any block is read.
    window.state_mut().layouts[5].view.number += 1;
    assert_eq!(window.read(), None);
    assert_eq!(window.fills(), 0);
    window.state_mut().layouts[5].view.number -= 1;

    // So is a block declared that has not been shaped, and a block shaped
    // that is no longer declared.
    let last = window.declared().pop().unwrap();
    assert_eq!(window.read(), None);
    window.declared().push(last.clone());
    window.declared().push(last);
    assert_eq!(window.read(), None);
    window.declared().pop();
    assert_eq!(window.fills(), 0);
    assert!(window.read().is_some());
    assert_eq!(window.fills(), 10);

    // No block at all is not an editor with no lines.
    let id = window.editor();
    window.state_mut().layouts.clear();
    window.declared().clear();
    assert_eq!(window.context.editor_text(id), None);
    assert_eq!(window.read(), None);
}

#[test]
fn blocks_laid_out_from_the_right_are_read_where_their_text_is() {
    // Indented blocks, which a right-to-left editor indents on the right
    // and starts at its left edge.
    let kinds = [
        BlockKind::Paragraph,
        BlockKind::Heading(2),
        BlockKind::Bullet,
        BlockKind::Numbered,
        BlockKind::Quote,
        BlockKind::Code,
        BlockKind::Bullet,
        BlockKind::Paragraph,
    ];
    for direction in [Direction::Ltr, Direction::Rtl] {
        let rtl = direction == Direction::Rtl;
        let blocks = kinds
            .iter()
            .enumerate()
            .map(|(n, kind)| Block::new(*kind, &format!("\u{5d0}\u{5d1}\u{5d2} item {n}")))
            .collect();
        let mut window = Window::laid_out(RichDocument::from_blocks(blocks), Some(direction));
        let layouts = &window.state().layouts;
        assert!(layouts.iter().any(|layout| layout.indent > 0.0));
        for layout in layouts {
            assert_eq!(layout.left, if rtl { 0.0 } else { layout.indent });
        }
        let text = window.text();
        assert!(text.lines.iter().all(|line| line.rtl == rtl));
        window.read();

        // The readings that are kept sit beside the one that was made again.
        window.edit(at(2, 0), RichOp::Insert("x".into()));
        window.text();
        assert_eq!(window.fills(), kinds.len() + 1);
    }
}
