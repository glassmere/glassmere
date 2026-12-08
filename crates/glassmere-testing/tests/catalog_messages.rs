//! The framework's own texts come from the message catalog: the find bar, the
//! rich editor's toolbar, the dock's panel menu and the default names of the
//! collection, editors and property grid. A test language changes every one of
//! them, and with no language installed they read as they always did.

use glassmere_core::{
    App, Block, BlockKind, CodeEditorOptions, Context, DockLayout, DockNode, DockOptions,
    DockPanel, Effects, FindState, ItemId, Length, ListState, MessageArg, Messages, NodeId,
    PropertyGridOptions, PropertyGridState, RichDocument, RichEditorOptions, Shortcut, Style,
    TextDocument, TreeItem, TreeModel, Ui, VirtualListOptions,
};
use glassmere_scene::Size;
use glassmere_testing::Harness;

/// A language that has a text for every key: the key in brackets, followed
/// by the arguments it was given.
struct Pseudo;

impl Messages for Pseudo {
    fn locale(&self) -> &str {
        "xx"
    }

    fn text(&self, key: &str, args: &[(&str, MessageArg)]) -> Option<String> {
        let mut text = format!("[{key}");
        for (name, value) in args {
            match value {
                MessageArg::Text(value) => text += &format!(" {name}={value}"),
                MessageArg::Number(value) => text += &format!(" {name}={value}"),
            }
        }
        text.push(']');
        Some(text)
    }
}

#[derive(Clone, Debug)]
enum Msg {
    Pseudo,
    /// Anything the controls send; the test only looks at what they say.
    Other,
}

struct Catalogued {
    /// A document and the find bar over it, for each of the three counts.
    finds: Vec<(TextDocument, FindState)>,
    rich: RichDocument,
    items: TreeModel,
    list: ListState,
    properties: PropertyGridState,
    layout: DockLayout,
}

impl Catalogued {
    fn new() -> Self {
        let find = |query: &str, selection: (usize, usize)| {
            let mut document = TextDocument::from_text("ab ab");
            document.set_selection(selection.0, selection.1);
            let mut find = FindState::default();
            find.open = true;
            find.replace = true;
            find.query = query.into();
            find.refresh(&document);
            (document, find)
        };
        Self {
            // The first match is selected, none matches, and none is selected.
            finds: vec![find("ab", (0, 2)), find("zzz", (5, 5)), find("ab", (5, 5))],
            rich: RichDocument::from_blocks(vec![Block::new(BlockKind::Paragraph, "Hi")]),
            items: TreeModel::new(vec![TreeItem::new(ItemId(1), "One")]).unwrap(),
            list: ListState::default(),
            properties: PropertyGridState::default(),
            layout: DockLayout::new(DockNode::tabs(["files"])),
        }
    }
}

impl App for Catalogued {
    type Message = Msg;

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        if matches!(message, Msg::Pseudo) {
            effects.set_messages(Some(Box::new(Pseudo)));
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.dock(
            &self.layout,
            &[DockPanel::new("files", "Files")],
            DockOptions {
                style: Style::default()
                    .width(Length::Percent(1.0))
                    .height(Length::Px(120.0)),
                ..DockOptions::default()
            },
            |_| Msg::Other,
            |ui, panel| {
                ui.label(format!("Content of {panel}"));
            },
        );
        for (document, find) in &self.finds {
            ui.code_editor(
                document,
                CodeEditorOptions {
                    find: Some(find),
                    ..CodeEditorOptions::default()
                },
                |_| Msg::Other,
            );
        }
        ui.rich_editor(&self.rich, RichEditorOptions::default(), |_| Msg::Other);
        ui.virtual_list(
            &self.items,
            &self.list,
            VirtualListOptions::default(),
            |_| Msg::Pseudo,
        );
        ui.property_grid(
            &self.properties,
            PropertyGridOptions::default(),
            |_| Msg::Other,
            |grid| {
                grid.group("Size", |_| ());
            },
        );
    }
}

/// Every name and description the accessibility tree has, one per node.
fn all_texts(context: &Context) -> Vec<String> {
    let mut texts = Vec::new();
    for node in context.snapshots() {
        texts.push(node.semantics.label);
        texts.extend(node.description);
    }
    texts
}

/// The strings the framework used to write itself, each with the key it is
/// now looked up by: the find bar, the toolbars, the dock and the default names.
const MOVED: [(&str, &str); 18] = [
    ("glassmere-find", "Find"),
    ("glassmere-find-previous", "Previous"),
    ("glassmere-find-next", "Next"),
    ("glassmere-find-match-case", "Match case"),
    ("glassmere-find-whole-word", "Whole word"),
    ("glassmere-find-regex", "Regular expression"),
    ("glassmere-find-none", "No results"),
    ("glassmere-replace-with", "Replace with"),
    ("glassmere-replace", "Replace"),
    ("glassmere-replace-all", "Replace all"),
    ("glassmere-editor", "Editor"),
    ("glassmere-rich-editor", "Rich text"),
    ("glassmere-rich-heading-1", "Heading 1"),
    ("glassmere-rich-bulleted-list", "Bulleted list"),
    ("glassmere-rich-code-block", "Code block"),
    ("glassmere-list-items", "Items"),
    ("glassmere-dock-options", "Panel options"),
    ("glassmere-find-close", "Close the find bar"),
];

fn harness() -> Harness<Catalogued> {
    Harness::app(Size::new(900.0, 1600.0), Catalogued::new())
}

#[test]
fn without_a_language_the_framework_writes_the_english_it_always_did() {
    let harness = harness();
    let texts = all_texts(harness.context());
    for (key, english) in MOVED {
        assert!(texts.iter().any(|text| text == english), "{key}: {english}");
    }
    for count in ["1 of 2", "2 results"] {
        assert!(texts.iter().any(|text| text == count), "{count}");
    }
    assert!(texts.iter().any(|text| text == "Filter Properties"));
    // A toolbar tooltip names the shortcut the host binds on this platform.
    let bold = format!("Bold ({})", Shortcut::primary('b').describe());
    assert!(texts.contains(&bold), "{bold}");
    let strikethrough = Shortcut {
        shift: true,
        ..Shortcut::primary('x')
    };
    let strikethrough = format!("Strikethrough ({})", strikethrough.describe());
    assert!(texts.contains(&strikethrough), "{strikethrough}");
    if cfg!(not(target_os = "macos")) {
        assert!(texts.iter().any(|text| text == "Bold (Ctrl+B)"));
        assert!(
            texts
                .iter()
                .any(|text| text == "Strikethrough (Ctrl+Shift+X)")
        );
    }
}

#[test]
fn a_test_language_changes_every_text_that_moved_into_the_catalog() {
    let mut harness = harness();
    harness.send(Msg::Pseudo);
    let texts = all_texts(harness.context());
    for (key, english) in MOVED {
        let changed = format!("[{key}]");
        assert!(texts.contains(&changed), "{key} stays {english:?}");
        assert!(!texts.iter().any(|text| text == english), "{english:?}");
    }
    // A toolbar tooltip takes the shortcut as an argument.
    let bold = format!(
        "[glassmere-rich-bold shortcut={}]",
        Shortcut::primary('b').describe()
    );
    assert!(texts.contains(&bold), "{bold}");
    assert!(!texts.iter().any(|text| text.starts_with("Bold")));
    // The counts take their numbers as arguments.
    for count in [
        "[glassmere-find-position index=1 total=2]",
        "[glassmere-find-total total=2]",
    ] {
        assert!(texts.iter().any(|text| text == count), "{count}");
    }
    // The grid's filter box is named by the grid's default name.
    assert!(
        texts
            .iter()
            .any(|text| text == "[glassmere-grid-filter name=[glassmere-properties]]")
    );

    // The panel menu's items are in the catalog too.
    let menu = menu_button(harness.context());
    harness.click(menu);
    let texts = all_texts(harness.context());
    for key in [
        "glassmere-dock-float",
        "glassmere-dock-left",
        "glassmere-dock-right",
        "glassmere-dock-top",
        "glassmere-dock-bottom",
        "glassmere-close",
    ] {
        assert!(texts.contains(&format!("[{key}]")), "{key}");
    }
    for english in [
        "Float",
        "Dock left",
        "Dock right",
        "Dock top",
        "Dock bottom",
    ] {
        assert!(!texts.iter().any(|text| text == english), "{english:?}");
    }
}

/// The panel menu of the only dock group.
fn menu_button(context: &Context) -> NodeId {
    let mut stack = vec![context.root()];
    while let Some(id) = stack.pop() {
        if context
            .details(id)
            .is_some_and(|details| details.key == "$menu")
        {
            return id;
        }
        stack.extend(context.node(id).unwrap().children.iter().rev());
    }
    panic!("the dock has no panel menu");
}
