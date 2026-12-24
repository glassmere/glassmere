//! What assistive technology reads of an editor that the real text shaper lays
//! out, which leaves the spaces a line wraps at out of every line.
use glassmere_core::{
    Block, BlockKind, Context, Length, NodeId, RichDocument, RichEditorOptions, Role, Style,
};
use glassmere_scene::Size;
use glassmere_text::TextSystem;

fn editor_in(context: &Context) -> NodeId {
    let mut open = vec![context.root()];
    while let Some(id) = open.pop() {
        let node = context.node(id).unwrap();
        if node.semantics.role == Role::MultilineTextInput {
            return id;
        }
        open.extend(&node.children);
    }
    panic!("no editor");
}

#[test]
fn the_spaces_a_line_wraps_at_are_read_at_its_end() {
    let paragraphs = ["one two   three four", "ends in more spaces than fit      "];
    let document = RichDocument::from_blocks(
        paragraphs
            .iter()
            .map(|text| Block::new(BlockKind::Paragraph, text))
            .collect(),
    );
    let mut text =
        TextSystem::with_fonts([include_bytes!("../fonts/FiraMono-Regular.ttf").to_vec()]);
    let mut wrapped = 0;
    for width in (60..400).step_by(10) {
        let mut context = Context::new();
        context.run(Size::new(500.0, 900.0), &mut text, |ui| {
            let options = RichEditorOptions {
                style: Style::default()
                    .width(Length::Px(width as f32))
                    .height(Length::Px(800.0)),
                ..RichEditorOptions::default()
            };
            ui.rich_editor(&document, options, |_| ());
        });
        let read = context
            .editor_text(editor_in(&context))
            .unwrap_or_else(|| panic!("nothing is read {width} px wide"));
        let whole: String = read.lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(whole, paragraphs.join("\n"), "{width} px wide");
        for line in &read.lines {
            let length: usize = line.characters.iter().map(|c| c.len).sum();
            assert_eq!(length, line.text.len(), "{line:?}");
        }
        wrapped += usize::from(read.lines.len() > paragraphs.len());
    }
    assert!(wrapped > 5, "{wrapped}");
}
