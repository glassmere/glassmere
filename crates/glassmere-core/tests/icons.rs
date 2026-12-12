//! Icons in menus, tabs and tree rows, and check marks in menus: the room at the start of every row when
//! any row has one, the mark or the picture in it, and the state assistive
//! technology is told.
mod support;

use glassmere_core::app::Action as Msg;
use glassmere_core::{
    Action, Command, Icon, ImageTint, ItemId, ListModel, ListState, MenuItem, Role, Tab, TreeItem,
    TreeModel, Ui, VirtualListOptions,
};
use glassmere_scene::{Color, Image, Primitive, Rect, Size};
use support::{Driven, act, on};

const ROOT: Size = Size::new(500.0, 500.0);

fn red() -> Image {
    Image::from_rgba8(2, 2, [255, 0, 0, 255].repeat(4)).unwrap()
}

/// Whether rows have icons and marks, and whether "Wrap lines" is checked.
type State = (bool, bool);

fn items((icons, wrap): State) -> Vec<MenuItem> {
    if icons {
        vec![
            MenuItem::new("Plain"),
            MenuItem::new("Wrap lines").checked(wrap),
            MenuItem::new("Minimap").checked(false),
            MenuItem::new("Print").icon(Icon::new(red()).tint(ImageTint::None)),
        ]
    } else {
        vec![MenuItem::new("Plain")]
    }
}

fn view(state: &State, ui: &mut Ui<'_, Msg<State>>) {
    ui.keyed("menu", |ui| {
        ui.menu("View", &items(*state), on(|_: &mut State, _: usize| ()))
    });
}

/// Where a row's label is drawn, and the scene of the open menu.
fn open(state: State) -> (Driven<State>, f32) {
    let mut app = Driven::new(ROOT, state, view);
    let owner = app.context.find(&["menu"]).unwrap();
    assert!(app.context.action(owner, Action::Expand));
    app.frame();
    let x = text_x(&app, "Plain");
    (app, x)
}

fn text_x(app: &Driven<State>, needle: &str) -> f32 {
    app.context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Text { rect, text, .. } | Primitive::StyledText { rect, text, .. }
                if text == needle =>
            {
                Some(rect.x)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("{needle} is drawn"))
}

#[test]
fn rows_line_up_after_the_room_for_icons_only_when_a_row_has_one() {
    let (_, plain) = open((false, false));
    let (app, with_icons) = open((true, true));
    assert_eq!(with_icons - plain, 24.0, "16 for the icon and a gap of 8");
    for label in ["Wrap lines", "Minimap", "Print"] {
        assert_eq!(text_x(&app, label), with_icons, "{label} lines up");
    }
}

#[test]
fn a_checked_row_draws_a_mark_and_an_icon_row_its_picture() {
    let (app, _) = open((true, true));
    let print = app.context.find(&["menu", "$popup", "3"]).unwrap();
    let row = app.context.node(print).unwrap().bounds;
    let images: Vec<(Rect, Option<Color>)> = app
        .context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Image { rect, tint, .. } => Some((*rect, *tint)),
            _ => None,
        })
        .collect();
    assert_eq!(images.len(), 1, "only the icon row has a picture");
    let (icon, tint) = images[0];
    assert_eq!(tint, None, "its own colours were asked for");
    assert_eq!((icon.width, icon.height), (16.0, 16.0));
    assert!(icon.y >= row.y && icon.y + icon.height <= row.y + row.height);
    // Checking the row adds one stroke, its mark; an unchecked row has none.
    let strokes = |app: &Driven<State>| {
        app.context
            .scene()
            .primitives
            .iter()
            .filter(|primitive| {
                matches!(
                    primitive,
                    Primitive::Path {
                        stroke: Some(_),
                        ..
                    }
                )
            })
            .count()
    };
    let (unchecked, _) = open((true, false));
    assert_eq!(strokes(&app), strokes(&unchecked) + 1);
}

#[test]
fn check_items_tell_assistive_technology_their_state() {
    let (app, _) = open((true, true));
    let checked = |index: &str| {
        let id = app.context.find(&["menu", "$popup", index]).unwrap();
        app.context.node(id).unwrap().checked
    };
    assert_eq!(checked("0"), None);
    assert_eq!(checked("1"), Some(true));
    assert_eq!(checked("2"), Some(false));
    assert_eq!(checked("3"), None);
}

#[test]
fn a_command_brings_its_icon_and_state_to_its_menu_item() {
    let command = Command::with_id("wrap", "Wrap lines", None)
        .checked(true)
        .icon(Icon::new(red()));
    let item = MenuItem::command(&command);
    assert_eq!(item.checked, Some(true));
    assert_eq!(item.icon, command.icon);
}

fn tabs_view(icon: &bool, ui: &mut Ui<'_, Msg<bool>>) {
    let mut tab = Tab::new("Files");
    if *icon {
        tab = tab.icon(Icon::new(red()));
    }
    ui.keyed("tabs", |ui| {
        ui.tabs(
            0,
            &[tab, Tab::new("Search")],
            |_| act(|_: &mut bool| ()),
            |_, _| (),
        );
    });
}

#[test]
fn a_tab_with_an_icon_is_wider_by_the_icon_and_draws_it_in_the_text_colour() {
    let width = |icon: bool| {
        let app = Driven::new(ROOT, icon, tabs_view);
        let tab = app.context.find(&["tabs", "$strip", "0"]).unwrap();
        (app.context.node(tab).unwrap().bounds.width, app)
    };
    let (plain, _) = width(false);
    let (with_icon, app) = width(true);
    assert_eq!(with_icon - plain, 24.0);
    let tints: Vec<Option<Color>> = app
        .context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Image { tint, .. } => Some(*tint),
            _ => None,
        })
        .collect();
    assert_eq!(tints.len(), 1);
    let label = app
        .context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Text { text, color, .. } | Primitive::StyledText { text, color, .. }
                if text == "Files" =>
            {
                Some(*color)
            }
            _ => None,
        })
        .expect("the tab's label is drawn");
    assert_eq!(
        tints[0],
        Some(label),
        "Icon::new tints with the text colour"
    );
}

fn tree_view(_: &(), ui: &mut Ui<'_, Msg<()>>) {
    let tree = TreeModel::new(vec![
        TreeItem::new(ItemId(1), "src").icon(Icon::new(red())),
        TreeItem::new(ItemId(2), "README.md"),
    ])
    .unwrap();
    ui.keyed("tree", |ui| {
        ui.tree_view(
            &tree,
            &ListState::default(),
            VirtualListOptions::default(),
            |_| act(|_: &mut ()| ()),
        );
    });
}

#[test]
fn a_tree_row_with_an_icon_draws_it_and_keeps_its_name() {
    let app = Driven::new(ROOT, (), tree_view);
    let images = app
        .context
        .scene()
        .primitives
        .iter()
        .filter(|primitive| matches!(primitive, Primitive::Image { .. }))
        .count();
    assert_eq!(images, 1, "only the row with an icon has a picture");
    assert!(support::shows(&app.context, "src"));
    // The picture is decoration: the row's name is its text alone.
    let nodes = app.context.snapshots();
    assert!(nodes.iter().all(|node| node.semantics.role != Role::Image));
    let named = |role, label: &str| {
        nodes
            .iter()
            .filter(|node| node.semantics.role == role && node.semantics.label == label)
            .count()
    };
    assert_eq!(named(Role::TreeItem, "src"), 1);
    assert_eq!(named(Role::Label, "src"), 1);
    // A row without one is drawn as before, its text in one label.
    assert!(support::shows(&app.context, "README.md"));
}

fn nested_tree(icons: &bool, ui: &mut Ui<'_, Msg<bool>>) {
    let item = |id, label: &str| {
        let item = TreeItem::new(ItemId(id), label);
        if *icons {
            item.icon(Icon::new(red()))
        } else {
            item
        }
    };
    let mut tree = TreeModel::new(vec![
        item(1, "src"),
        item(2, "main.rs").parent(ItemId(1)),
        item(3, "Cargo.toml"),
    ])
    .unwrap();
    tree.set_expanded(ItemId(1), true);
    ui.keyed("tree", |ui| {
        ui.tree_view(
            &tree,
            &ListState::default(),
            VirtualListOptions::default(),
            |_| act(|_: &mut bool| ()),
        );
    });
}

#[test]
fn a_file_at_the_top_of_a_tree_starts_where_a_folder_s_mark_does() {
    // Without icons: the file's name starts where the folder's mark does,
    // and a file in the folder one indent further in.
    let app = Driven::new(ROOT, false, nested_tree);
    let start = |item: &str| support::bounds(&app.context, &["tree", item, "$indent", "label"]).x;
    let indent = start("item-2") - start("item-3");
    assert_eq!(start("item-1"), start("item-3"));
    assert!(indent > 0.0, "a child is indented: {indent}");
    assert!(support::shows(&app.context, "Cargo.toml"));
    assert!(support::shows(&app.context, "main.rs"));
    // With icons: a file's picture starts where the folder's mark is drawn.
    let app = Driven::new(ROOT, true, nested_tree);
    let pictures: Vec<f32> = app
        .context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Image { rect, .. } => Some(rect.x),
            _ => None,
        })
        .collect();
    let mark = support::bounds(
        &app.context,
        &["tree", "item-1", "$indent", "$icon-row", "mark"],
    )
    .x + 6.0;
    // The folder's, its file's and the top-level file's, in row order.
    assert_eq!(pictures.len(), 3);
    assert_eq!(pictures[2], mark, "{pictures:?}");
    assert_eq!(pictures[1] - pictures[2], indent, "{pictures:?}");
}
