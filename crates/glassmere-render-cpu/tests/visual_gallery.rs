//! Pixel snapshots of the built-in widgets in the states people see: a
//! slider under the pointer and disabled, switches on and off, a scroll area
//! with a border scrolled part way, an open drop-down list, a tooltip and a
//! dialog, in the dark and the light theme, and a selected list row, tree row
//! and tab, which also have the high-contrast themes, a right-to-left variant
//! and a focused list, and a long grid with a row under the pointer. They catch a change to how a widget looks that no
//! assertion about the scene names.
//!
//! Text is shaped with the bundled Fira Mono, so the pixels do not depend on
//! the fonts installed. A pixel may differ by a little between machines (the
//! rasterizer's float math), so a pixel counts as different when a channel is
//! more than `LEVELS` off, and a snapshot matches when at most `ALLOWED` of
//! its pixels differ. `UPDATE_SNAPSHOTS=1` writes the snapshots afresh; a
//! failed comparison writes what it drew next to the snapshot, as
//! `<name>.actual.png`, to look at.
use glassmere_core::{
    App, AppDriver, Button, CellEditor, Context, DialogOptions, Direction, DragPayload,
    DragSourceBuilder, DropKind, DropTargetBuilder, Effects, Event, GridColumn, GridModel,
    GridState, Icon, ItemId, Key, Label, Length, ListModel, ListState, Modifiers, Role,
    SortDirection, Style, Tab, Theme, TreeItem, TreeModel, Ui, VirtualListOptions,
};
use glassmere_core::{
    CodeEditorOptions, ComboBox, Date, DockLayout, DockNode, DockOptions, DockPanel, FindState,
    FormField, HighlightSpan, Highlighter, NumberOptions, PropertyGridOptions, PropertyGridState,
    RichDocument, RichEditorOptions, TextDocument, TextEdit, TextInput, Time,
};
use glassmere_render_cpu::CpuRenderer;
use glassmere_scene::{Color, Image, Point, Primitive, Rect, Size};
use glassmere_text::TextSystem;
use glassmere_widgets::{ColorPicker, DatePicker, TimeInput, UiWidgets};
use std::cell::RefCell;
use std::path::PathBuf;
use std::time::Duration;

const SIZE: Size = Size::new(480.0, 400.0);
/// A pixel counts as different when a channel is more than this many levels
/// off. The rasterizer gives the same bytes on Windows and on Linux, so this
/// is only room for rounding on another CPU.
const LEVELS: u8 = 8;
/// A snapshot matches when no more pixels than this differ: fewer than a
/// text caret, a check mark or a three-dot ellipsis, which are all that
/// changes when one of them is lost.
const ALLOWED: usize = 8;

fn fonts() -> TextSystem {
    TextSystem::with_fonts([include_bytes!("../fonts/FiraMono-Regular.ttf").to_vec()])
}

/// Nothing the gallery is sent changes it: each picture is one state.
#[derive(Clone)]
enum Msg {
    Ignored,
}

struct Gallery {
    page: &'static str,
    dialog: bool,
}

fn row() -> Style {
    Style::default().gap(8.0)
}

/// A list or tree of `rows` rows, `width` wide.
fn rows_of(rows: usize, width: f32) -> VirtualListOptions {
    VirtualListOptions {
        height: 32.0 * rows as f32,
        style: Style::default().width(Length::Px(width)),
        ..VirtualListOptions::default()
    }
}

/// A flat list of three rows with row `selected` selected, `width` wide.
fn selection_list(ui: &mut Ui<'_, Msg>, selected: u64, width: f32) {
    let model = TreeModel::new(
        ["Inbox", "Drafts", "Sent"]
            .iter()
            .zip(0..)
            .map(|(label, id)| TreeItem::new(ItemId(id), *label))
            .collect(),
    )
    .unwrap();
    let mut state = ListState::default();
    state.select(Some(ItemId(selected)));
    ui.virtual_list(&model, &state, rows_of(3, width), |_| Msg::Ignored);
}

/// A tree with its first folder open and its second file selected.
fn selection_tree(ui: &mut Ui<'_, Msg>) {
    let mut model = TreeModel::new(vec![
        TreeItem::new(ItemId(1), "src"),
        TreeItem::new(ItemId(2), "main.rs").parent(ItemId(1)),
        TreeItem::new(ItemId(3), "lib.rs").parent(ItemId(1)),
        TreeItem::new(ItemId(4), "Cargo.toml"),
    ])
    .unwrap();
    model.expand_many([ItemId(1)]);
    let mut state = ListState::default();
    state.select(Some(ItemId(3)));
    // The default row's folder mark is a glyph Fira Mono does not have.
    ui.tree_view_with(
        &model,
        &state,
        rows_of(4, 216.0),
        |_| Msg::Ignored,
        |ui, model, index, _| {
            ui.keyed("label", |ui| {
                ui.label(
                    Label::new(model.label(index))
                        .style(Style::default().width(Length::Percent(1.0)).padding(6.0)),
                );
            });
        },
    );
}

/// Three rows of two editable columns.
struct Sheet(TreeModel, Vec<GridColumn>);

impl ListModel for Sheet {
    fn len(&self) -> usize {
        self.0.len()
    }
    fn item_id(&self, index: usize) -> ItemId {
        self.0.item_id(index)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        self.0.index_of(id)
    }
    fn label(&self, index: usize) -> String {
        self.0.label(index)
    }
}

impl GridModel for Sheet {
    fn columns(&self) -> &[GridColumn] {
        &self.1
    }
    fn cell(&self, row: usize, column: usize) -> String {
        format!("{} {column}", self.0.label(row))
    }
    fn sort(&mut self, _: usize, _: SortDirection) -> bool {
        false
    }
}

/// A grid whose second row is selected, with both columns editable.
fn selection_grid(ui: &mut Ui<'_, Msg>) {
    let sheet = Sheet(
        TreeModel::new(
            ["Inbox", "Drafts", "Sent"]
                .iter()
                .zip(0..)
                .map(|(label, id)| TreeItem::new(ItemId(id), *label))
                .collect(),
        )
        .unwrap(),
        vec![
            GridColumn::new("From", 140.0).editor(CellEditor::Text),
            GridColumn::new("Subject", 140.0).editor(CellEditor::Text),
        ],
    );
    let mut state = GridState::default();
    state.rows.select(Some(ItemId(1)));
    ui.data_grid(&sheet, &state, rows_of(4, 300.0), |_| Msg::Ignored);
}

/// A grid of two thousand rows, wider than its view, sorted by its first
/// column; the others do not sort.
fn long_grid(ui: &mut Ui<'_, Msg>) {
    let sheet = Sheet(
        TreeModel::new(
            (0..2000)
                .map(|id| TreeItem::new(ItemId(id), format!("Item {id}")))
                .collect(),
        )
        .unwrap(),
        vec![
            GridColumn::new("From", 140.0).sortable(true),
            GridColumn::new("Subject", 140.0),
            GridColumn::new("Size", 100.0),
        ],
    );
    let mut state = GridState::default();
    state.rows.select(Some(ItemId(1)));
    state.sort = Some((0, SortDirection::Ascending));
    ui.data_grid(&sheet, &state, rows_of(6, 300.0), |_| Msg::Ignored);
}

/// A round dot, drawn in the text colour.
fn dot() -> Icon {
    let rgba = (0..16 * 16)
        .flat_map(|at| {
            let (x, y) = ((at % 16) as f32 - 7.5, (at / 16) as f32 - 7.5);
            [255, 255, 255, if x * x + y * y < 36.0 { 255 } else { 0 }]
        })
        .collect();
    Icon::new(Image::from_rgba8(16, 16, rgba).unwrap())
}

/// Tabs with an icon and with a close button, the first one selected.
fn selection_tabs(ui: &mut Ui<'_, Msg>) {
    ui.tabs(
        0,
        &[
            Tab::new("Files").icon(dot()),
            Tab::new("Search"),
            Tab::closable("Notes"),
        ],
        |_| Msg::Ignored,
        |ui, _| ui.label("The selected tab's panel."),
    );
}

/// The docking example's dock, too narrow for its strips: each shows its
/// selected tab, the last one of the left strip and the second of the bottom.
fn crowded_dock(ui: &mut Ui<'_, Msg>) {
    let mut layout = DockLayout::new(DockNode::row(
        0.3,
        DockNode::tabs(["files", "search", "outline", "history", "tasks"]),
        DockNode::column(
            0.6,
            DockNode::tabs(["editor", "preview"]),
            DockNode::tabs(["output", "problems"]),
        ),
    ));
    layout.activate("tasks");
    layout.activate("problems");
    let panels: Vec<DockPanel> = [
        "Files", "Search", "Outline", "History", "Tasks", "Editor", "Preview", "Output", "Problems",
    ]
    .into_iter()
    .map(|name| DockPanel::new(name.to_lowercase(), name))
    .collect();
    ui.dock(
        &layout,
        &panels,
        DockOptions::default(),
        |_| Msg::Ignored,
        |ui, id| ui.label(format!("The {id} panel.")),
    );
}

/// A card to pick up and a bin to drop it in, rounded as the application
/// example's panels are.
fn drag_panels(ui: &mut Ui<'_, Msg>) {
    let theme = ui.theme().clone();
    let panel = Style::default()
        .padding(12.0)
        .radius(8.0)
        .width(Length::Px(140.0))
        .height(Length::Px(72.0));
    ui.row(Style::default().gap(16.0), |ui| {
        let card = DragSourceBuilder::new("Card", DragPayload::Text("card".into()));
        ui.drag_source(panel.clone().background(theme.selection), card, |ui| {
            ui.label("Card");
        });
        let bin = DropTargetBuilder::new("Bin", DropKind::Text).on_drop(|_| Msg::Ignored);
        ui.drop_target(panel.background(theme.highlight), bin, |ui| {
            ui.label("Bin");
        });
    });
}

impl App for Gallery {
    type Message = Msg;

    fn update(&mut self, _: Msg, _: &mut Effects<'_, Msg>) {}

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let page = Style::default()
            .width(Length::Percent(1.0))
            .height(Length::Percent(1.0))
            .padding(16.0)
            .gap(8.0);
        match self.page {
            "selection" => ui.column(page, |ui| {
                ui.row(row(), |ui| {
                    // Row 1 stands between two rows of the row colour, row 2
                    // under one of the alternate colour.
                    ui.keyed("odd", |ui| selection_list(ui, 1, 216.0));
                    ui.keyed("even", |ui| selection_list(ui, 2, 216.0));
                });
                selection_tree(ui);
                selection_tabs(ui);
            }),
            "editing" => ui.column(page, selection_grid),
            "grid" => ui.column(page, long_grid),
            "controls" => ui.column(page, |ui| {
                ui.slider("Volume", 30.0, 0.0..=100.0, 1.0, |_| Msg::Ignored);
                ui.enabled(false, |ui| {
                    ui.slider("Muted", 60.0, 0.0..=100.0, 1.0, |_| Msg::Ignored);
                });
                ui.row(row(), |ui| {
                    ui.switch("Off", false, |_| Msg::Ignored);
                    ui.switch("On", true, |_| Msg::Ignored);
                    ui.checkbox("Box", true, |_| Msg::Ignored);
                });
                ui.row(row(), |ui| {
                    ui.combo_box("Theme", 0, &["Dark", "Light", "System"], |_| Msg::Ignored);
                    ui.button(Button::new("Tip"));
                    ui.tooltip("A tooltip");
                });
            }),
            "focus" => ui.column(page, |ui| {
                let theme = ui.theme().clone();
                // Each button on a row of its own, so that it starts on a whole
                // pixel.
                ui.row(row(), |ui| {
                    ui.button(
                        Button::new("Delete").style(
                            Style::button()
                                .background(theme.accent)
                                .foreground(theme.window),
                        ),
                    );
                });
                ui.row(row(), |ui| {
                    ui.button(Button::new("Cancel"));
                });
                ui.row(row(), |ui| {
                    ui.switch("Playing", true, |_| Msg::Ignored);
                    ui.checkbox("Notifications", true, |_| Msg::Ignored);
                });
            }),
            "fields" | "fields-disabled" => ui.column(page, |ui| {
                ui.enabled(self.page == "fields", fields);
            }),
            "drag" => ui.column(page, drag_panels),
            "find" => ui.column(page, find_bar),
            "caption" => ui.column(page, |ui| {
                // A bar of the page's own colour, whole pixels from the edge, so
                // that the glyphs start on a whole pixel.
                let bar = Style::default()
                    .width(Length::Percent(1.0))
                    .background(ui.theme().surface);
                ui.title_bar(bar, |ui| {
                    ui.label(Label::new("Title bar").style(Style::default().grow(1.0)));
                    ui.window_buttons(|_| Msg::Ignored);
                });
            }),
            "highlights" | "highlights-current" => ui.column(page, |ui| {
                highlights(ui, self.page == "highlights-current");
            }),
            "properties-name-min" => ui.column(page, |ui| property_grid(ui, 0.0)),
            "properties-value-min" => ui.column(page, |ui| property_grid(ui, 1.0)),
            "dock" => ui.column(page, crowded_dock),
            "colour" => ui.column(page, |ui| {
                let blue = glassmere_scene::Color::rgb(37, 99, 235);
                ui.color_picker(ColorPicker::new("Accent"), blue, |_| Msg::Ignored);
            }),
            _ => ui.column(page, |ui| {
                ui.scroll(
                    Style::default()
                        .width(Length::Px(200.0))
                        .height(Length::Px(140.0))
                        .border(2.0)
                        .radius(6.0),
                    |ui| {
                        for row in 0..20 {
                            ui.label(Label::new(format!("Row {row}")));
                        }
                    },
                );
                ui.dialog(
                    "ask",
                    self.dialog,
                    DialogOptions::new("Delete?"),
                    |_| Msg::Ignored,
                    |ui| ui.label("It cannot be undone."),
                );
            }),
        }
    }
}

struct Rig {
    app: Gallery,
    driver: AppDriver<Msg>,
    context: Context,
    text: TextSystem,
    now: Duration,
}

impl Rig {
    fn new(page: &'static str, theme: Theme) -> Self {
        let mut rig = Self {
            app: Gallery {
                page,
                dialog: false,
            },
            driver: AppDriver::new(|| true),
            context: Context::new(),
            text: fonts(),
            now: Duration::ZERO,
        };
        rig.context.set_theme(theme);
        rig.frame();
        rig
    }

    fn frame(&mut self) {
        self.context.set_now(self.now);
        self.driver
            .frame(&mut self.app, &mut self.context, SIZE, &mut self.text);
    }

    /// Frames until every transition and the tooltip delay are over.
    fn settle(&mut self) {
        for _ in 0..10 {
            self.now += Duration::from_millis(200);
            self.frame();
        }
    }

    fn event(&mut self, event: Event) {
        self.context.event(event);
        self.frame();
    }

    fn at(&self, role: Role, label: &str, fx: f32) -> Point {
        let node = self
            .context
            .snapshots()
            .into_iter()
            .find(|node| node.semantics.role == role && node.semantics.label == label)
            .unwrap_or_else(|| panic!("no {role:?} {label}"));
        let b = node.bounds;
        Point {
            x: b.x + b.width * fx,
            y: b.y + b.height - 15.0,
        }
    }

    /// The bounds of the node labelled `label` that is or is not selected: a
    /// row, or a tab.
    fn selectable(&self, label: &str, selected: bool) -> Rect {
        self.context
            .snapshots()
            .into_iter()
            .find(|node| node.semantics.label == label && node.selected == Some(selected))
            .unwrap_or_else(|| panic!("no {label} with selected {selected}"))
            .bounds
    }

    fn bounds(&self, role: Role, label: &str) -> Rect {
        self.context
            .snapshots()
            .into_iter()
            .find(|node| node.semantics.role == role && node.semantics.label == label)
            .unwrap_or_else(|| panic!("no {role:?} {label}"))
            .bounds
    }

    fn pixels(&mut self) -> Vec<u8> {
        self.settle();
        self.render()
    }

    fn render(&self) -> Vec<u8> {
        CpuRenderer::with_text_system(fonts())
            .render(
                [SIZE.width as u32, SIZE.height as u32],
                1.0,
                self.context.scene(),
                self.context.theme().window,
            )
            .to_vec()
    }
}

fn snapshot(name: &str, pixels: &[u8]) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots");
    let path = dir.join(format!("{name}.png"));
    let (width, height) = (SIZE.width as u32, SIZE.height as u32);
    let write = |path: &PathBuf| {
        let file = std::fs::File::create(path).unwrap();
        let mut encoder = png::Encoder::new(file, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(pixels)
            .unwrap();
    };
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() || !path.exists() {
        let missing = !path.exists();
        std::fs::create_dir_all(&dir).unwrap();
        write(&path);
        assert!(
            !missing,
            "{name}: wrote a new snapshot, review it and run again"
        );
        return;
    }
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut expected = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut expected).unwrap();
    expected.truncate(info.buffer_size());
    assert_eq!((info.width, info.height), (width, height), "{name}: size");
    let off = expected
        .as_chunks::<4>()
        .0
        .iter()
        .zip(pixels.as_chunks::<4>().0)
        .filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > LEVELS))
        .count();
    if off > ALLOWED {
        write(&dir.join(format!("{name}.actual.png")));
        panic!("{name}: {off} pixels differ (at most {ALLOWED}); see {name}.actual.png");
    }
}

/// Whether the pixel at (`x`, `y`) is `color`, to a level of rounding.
fn is(pixels: &[u8], x: f32, y: f32, color: Color) -> bool {
    let at = (y as usize * SIZE.width as usize + x as usize) * 4;
    pixels[at..at + 3]
        .iter()
        .zip([color.0, color.1, color.2])
        .all(|(a, b)| a.abs_diff(b) <= 2)
}

/// The x of the pixel in the bar's place at a row's start edge and of the one
/// in its place at the row's end edge.
fn bar_sides(row: Rect, rtl: bool) -> (f32, f32) {
    let (left, right) = (row.x + 3.5, row.x + row.width - 3.5);
    if rtl { (right, left) } else { (left, right) }
}

/// A snapshot tolerates a few hundred pixels, as many as the bars and the
/// underline have, so what it shows is also checked pixel by pixel: the
/// selected rows have the accent bar at the start edge and not at the end, the
/// other rows have none, and the selected tab has its underline and the others
/// none.
fn check_accent_edge(rig: &Rig, pixels: &[u8], rtl: bool) {
    let accent = rig.context.theme().accent;
    for label in ["Drafts", "Sent", "lib.rs"] {
        let row = rig.selectable(label, true);
        let (start, end) = bar_sides(row, rtl);
        let y = row.y + row.height / 2.0;
        assert!(is(pixels, start, y, accent), "{label}: no bar at the start");
        assert!(!is(pixels, end, y, accent), "{label}: a bar at the end");
    }
    for label in ["Inbox", "src"] {
        let row = rig.selectable(label, false);
        let y = row.y + row.height / 2.0;
        let x = bar_sides(row, rtl).0;
        assert!(!is(pixels, x, y, accent), "{label}: a bar, not selected");
    }
    for (label, selected) in [("Files", true), ("Search", false)] {
        let tab = rig.selectable(label, selected);
        let (x, y) = (tab.x + tab.width / 2.0, tab.y + tab.height - 1.5);
        assert_eq!(
            is(pixels, x, y, accent),
            selected,
            "the underline of {label}"
        );
    }
}

#[test]
fn the_selected_row_and_tab_have_an_accent_edge() {
    for (name, theme) in [
        ("dark", Theme::dark()),
        ("light", Theme::light()),
        ("high-contrast", Theme::high_contrast()),
        ("high-contrast-light", Theme::high_contrast_light()),
    ] {
        let mut rig = Rig::new("selection", theme);
        let pixels = rig.pixels();
        check_accent_edge(&rig, &pixels, false);
        snapshot(&format!("gallery-selection-{name}"), &pixels);
    }
}

#[test]
fn the_accent_edge_of_a_selected_row_and_tab_follows_right_to_left() {
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let mut rig = Rig::new("selection", theme);
        rig.context.set_direction(Direction::Rtl);
        rig.driver.invalidate();
        rig.frame();
        let pixels = rig.pixels();
        check_accent_edge(&rig, &pixels, true);
        snapshot(&format!("gallery-selection-rtl-{name}"), &pixels);
    }
}

#[test]
fn a_focused_list_shows_its_ring_and_the_accent_bar_apart() {
    for (name, theme) in [
        ("dark", Theme::dark()),
        ("light", Theme::light()),
        ("high-contrast", Theme::high_contrast()),
    ] {
        let mut rig = Rig::new("selection", theme);
        // The first list is the first stop of the Tab order.
        rig.event(Event::KeyDown {
            key: Key::Tab,
            modifiers: Modifiers::default(),
            repeat: false,
        });
        let pixels = rig.pixels();
        check_accent_edge(&rig, &pixels, false);
        // The ring is the first 2 px, the fill shows between it and the bar.
        let (theme, row) = (rig.context.theme(), rig.selectable("Drafts", true));
        let y = row.y + row.height / 2.0;
        assert!(is(&pixels, row.x + 0.5, y, theme.focus), "{name}: the ring");
        assert!(
            is(&pixels, row.x + 2.5, y, theme.selection),
            "{name}: the gap"
        );
        assert!(is(&pixels, row.x + 3.5, y, theme.accent), "{name}: the bar");
        snapshot(&format!("gallery-selection-focus-{name}"), &pixels);
    }
}

/// The pixels along the middle of the selected row of the grid page, from its
/// start edge: with the grid's cursor in the first cell the bar is over that
/// cell's fill, and with the editor open there it is not in the editor, which
/// has its ring and its own fill.
#[test]
fn an_open_cell_editor_at_the_start_of_a_selected_row_has_no_bar_in_it() {
    for (name, theme) in [
        ("dark", Theme::dark()),
        ("light", Theme::light()),
        ("high-contrast", Theme::high_contrast()),
    ] {
        let mut rig = Rig::new("editing", theme);
        // The grid's rows are the first stop of the Tab order.
        rig.event(Event::KeyDown {
            key: Key::Tab,
            modifiers: Modifiers::default(),
            repeat: false,
        });
        let pixels = rig.pixels();
        let (theme, row) = (rig.context.theme().clone(), rig.selectable("Drafts", true));
        let y = row.y + row.height / 2.0;
        assert!(is(&pixels, row.x + 3.5, y, theme.accent), "{name}: the bar");
        assert!(
            !is(&pixels, row.x + 3.5, y, theme.selection),
            "{name}: under it"
        );
        rig.event(Event::KeyDown {
            key: Key::F2,
            modifiers: Modifiers::default(),
            repeat: false,
        });
        let pixels = rig.pixels();
        assert!(is(&pixels, row.x + 0.5, y, theme.focus), "{name}: the ring");
        // The ring is the first 2 px; the accent is also the ring's colour in
        // the dark and light themes, so the field starts after it.
        for x in 2..12 {
            let at = row.x + x as f32 + 0.5;
            assert!(!is(&pixels, at, y, theme.accent), "{name}: accent at {x}");
        }
    }
}

/// The `stop`-th Tab stop of the focus page has focus: 0 is Delete (in the
/// accent), 1 Cancel, 2 the switch and 3 the check box.
fn focused(theme: Theme, high_contrast: bool, stop: usize) -> (Rig, Vec<u8>) {
    let mut rig = Rig::new("focus", theme);
    rig.context.set_high_contrast(high_contrast);
    for _ in 0..=stop {
        rig.event(Event::KeyDown {
            key: Key::Tab,
            modifiers: Modifiers::default(),
            repeat: false,
        });
    }
    let pixels = rig.pixels();
    (rig, pixels)
}

fn colour_at(pixels: &[u8], x: f32, y: f32) -> Color {
    let at = (y as usize * SIZE.width as usize + x as usize) * 4;
    Color::rgb(pixels[at], pixels[at + 1], pixels[at + 2])
}

const THEMES: [(&str, bool); 4] = [
    ("dark", false),
    ("light", false),
    ("high-contrast", true),
    ("high-contrast-light", true),
];

fn theme_named(name: &str) -> Theme {
    match name {
        "dark" => Theme::dark(),
        "light" => Theme::light(),
        "high-contrast" => Theme::high_contrast(),
        _ => Theme::high_contrast_light(),
    }
}

/// Whether the colours are one, to a level of rounding.
fn alike(a: Color, b: Color) -> bool {
    a.0.abs_diff(b.0) <= 2 && a.1.abs_diff(b.1) <= 2 && a.2.abs_diff(b.2) <= 2
}

/// The colours from the left edge of the button labelled `label`, along its
/// middle, to its fill: the ring, what sets it apart from the fill, the fill.
fn from_edge_to_fill(rig: &Rig, pixels: &[u8], label: &str) -> Vec<Color> {
    let bounds = rig.bounds(Role::Button, label);
    let y = bounds.y + bounds.height / 2.0;
    let mut runs: Vec<Color> = Vec::new();
    for x in 0..8 {
        let color = colour_at(pixels, bounds.x + x as f32 + 0.5, y);
        if runs.last().is_none_or(|last| !alike(*last, color)) {
            runs.push(color);
        }
    }
    runs
}

/// The ring of a focused button is told from the fill it is on: the colours
/// from its edge to its fill each stand 3:1 from the next, in every theme, for
/// the accent button, whose fill is the ring's own colour in two of them, and
/// the plain one.
#[test]
fn a_focused_button_shows_its_ring_apart_from_its_fill() {
    for (name, high_contrast) in THEMES {
        for (stop, label) in [(0, "Delete"), (1, "Cancel")] {
            let (rig, pixels) = focused(theme_named(name), high_contrast, stop);
            let theme = rig.context.theme();
            let runs = from_edge_to_fill(&rig, &pixels, label);
            let fill = if stop == 0 {
                theme.accent
            } else {
                theme.control
            };
            assert!(
                alike(runs[0], theme.focus),
                "{name} {label}: no ring: {runs:?}"
            );
            assert!(
                alike(runs[runs.len() - 1], fill),
                "{name} {label}: no fill: {runs:?}"
            );
            assert!(
                runs.len() >= 2,
                "{name} {label}: ring and fill alike: {runs:?}"
            );
            for pair in runs.windows(2) {
                let ratio = pair[0].contrast_ratio(pair[1]);
                assert!(ratio >= 3.0, "{name} {label}: {pair:?} are at {ratio:.2}:1");
            }
        }
    }
}

/// The box of the text drawn for `label`.
fn label_box(rig: &Rig, label: &str) -> Rect {
    rig.context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::StyledText { rect, text, .. } | Primitive::Text { rect, text, .. }
                if text == label =>
            {
                Some(*rect)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("no text {label}"))
}

/// The label of a check box or switch ends 4 px short of its focus ring's
/// inner edge, which is 2 px in from the box's, at the end side in both
/// directions of writing; with less the last letter touches the ring.
#[test]
fn the_label_of_a_toggle_keeps_clear_of_the_focus_ring() {
    for rtl in [false, true] {
        let mut rig = Rig::new("focus", Theme::dark());
        if rtl {
            rig.context.set_direction(Direction::Rtl);
            rig.driver.invalidate();
            rig.frame();
        }
        for label in ["Playing", "Notifications"] {
            let (bounds, text) = (rig.bounds(Role::Checkbox, label), label_box(&rig, label));
            let room = if rtl {
                text.x - bounds.x
            } else {
                bounds.x + bounds.width - (text.x + text.width)
            };
            assert!(
                room >= 2.0 + 4.0,
                "rtl {rtl} {label}: {room} px to the ring"
            );
        }
    }
}

/// The focus ring on the accent button and on the switch and check box, in
/// the dark and light themes.
#[test]
fn focused_buttons_and_toggles_look_as_they_did() {
    for (name, high_contrast) in &THEMES[..2] {
        for (stop, what) in [(0, "button"), (2, "switch"), (3, "checkbox")] {
            let (_, pixels) = focused(theme_named(name), *high_contrast, stop);
            snapshot(&format!("gallery-focus-{what}-{name}"), &pixels);
        }
    }
}

#[test]
fn controls_look_as_they_did() {
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let mut rig = Rig::new("controls", theme);
        // The pointer on the first slider's thumb, then the tooltip shown.
        let thumb = rig.at(Role::Slider, "Volume", 0.31);
        rig.event(Event::pointer_moved(thumb));
        snapshot(&format!("gallery-controls-{name}"), &rig.pixels());
        let tip = rig.at(Role::Button, "Tip", 0.5);
        rig.event(Event::pointer_moved(tip));
        snapshot(&format!("gallery-tooltip-{name}"), &rig.pixels());
        // The drop-down list open.
        rig.event(Event::pointer_moved(rig.at(Role::ComboBox, "Theme", 0.5)));
        rig.event(Event::pointer_down());
        rig.event(Event::pointer_up());
        snapshot(&format!("gallery-list-{name}"), &rig.pixels());
        rig.event(Event::KeyDown {
            key: Key::Escape,
            modifiers: Modifiers::default(),
            repeat: false,
        });
    }
}

#[test]
fn a_grid_shows_the_row_under_the_pointer_its_headers_and_its_thumbs() {
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let mut rig = Rig::new("grid", theme);
        let row = rig.selectable("Item 3", false);
        rig.event(Event::pointer_moved(Point {
            x: row.x + 40.0,
            y: row.y + row.height / 2.0,
        }));
        snapshot(&format!("gallery-grid-{name}"), &rig.pixels());
    }
}

#[test]
fn a_narrow_dock_shows_the_selected_tab_of_each_strip() {
    let mut rig = Rig::new("dock", Theme::dark());
    snapshot("gallery-dock-dark", &rig.pixels());
}

#[test]
fn scroll_areas_and_dialogs_look_as_they_did() {
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let mut rig = Rig::new("surfaces", theme);
        rig.event(Event::pointer_moved(Point { x: 60.0, y: 60.0 }));
        for _ in 0..3 {
            rig.event(Event::scroll(0.0, 37.0));
        }
        snapshot(&format!("gallery-scroll-{name}"), &rig.pixels());
        rig.app.dialog = true;
        rig.driver.invalidate();
        rig.frame();
        snapshot(&format!("gallery-dialog-{name}"), &rig.pixels());
    }
}

/// Where the 10 by 10 glyph of the caption button labelled `label` is drawn,
/// and the colour behind it.
fn caption_glyph(rig: &Rig, pixels: &[u8], label: &str) -> (f32, f32, Color) {
    let button = rig.bounds(Role::Button, label);
    (
        button.x + (button.width - 10.0) / 2.0,
        button.y + (button.height - 10.0) / 2.0,
        colour_at(pixels, button.x + 2.0, button.y + 2.0),
    )
}

/// Whether the pixel `dx`, `dy` from the glyph's corner is `ink` and not the
/// ground, whole.
fn inked(
    pixels: &[u8],
    (x, y, ground): (f32, f32, Color),
    (dx, dy): (f32, f32),
    ink: Color,
) -> bool {
    is(pixels, x + dx, y + dy, ink) && !is(pixels, x + dx, y + dy, ground)
}

/// Whether any ink is at the pixel, more or less: it differs from the ground.
fn marked(pixels: &[u8], (x, y, ground): (f32, f32, Color), (dx, dy): (f32, f32)) -> bool {
    !alike(colour_at(pixels, x + dx, y + dy), ground)
}

/// A snapshot tolerates more pixels than three small glyphs have, so what is
/// drawn is also checked pixel by pixel: the minimize line is one whole pixel
/// row, the square a one pixel outline with an empty inside, the restore
/// glyph two overlapping outlines, and the cross has its diagonals and
/// corners.
#[test]
fn the_caption_buttons_look_as_they_did() {
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let ink = theme.text;
        let mut rig = Rig::new("caption", theme);
        let pixels = rig.pixels();
        snapshot(&format!("gallery-caption-{name}"), &pixels);
        let minimize = caption_glyph(&rig, &pixels, "Minimize");
        for dx in [0.0, 5.0, 9.0] {
            assert!(
                inked(&pixels, minimize, (dx, 5.0), ink),
                "{name}: line at {dx}"
            );
            assert!(!marked(&pixels, minimize, (dx, 4.0)), "{name}: above {dx}");
            assert!(!marked(&pixels, minimize, (dx, 6.0)), "{name}: below {dx}");
        }
        assert!(
            !marked(&pixels, minimize, (-1.0, 5.0)),
            "{name}: left of it"
        );
        assert!(
            !marked(&pixels, minimize, (10.0, 5.0)),
            "{name}: right of it"
        );
        let maximize = caption_glyph(&rig, &pixels, "Maximize");
        for at in [(0.0, 5.0), (9.0, 5.0), (5.0, 0.0), (5.0, 9.0)] {
            assert!(
                inked(&pixels, maximize, at, ink),
                "{name}: square edge {at:?}"
            );
        }
        for at in [(1.0, 5.0), (5.0, 5.0), (8.0, 5.0), (5.0, 1.0), (5.0, 8.0)] {
            assert!(
                !marked(&pixels, maximize, at),
                "{name}: inside the square {at:?}"
            );
        }
        let cross = caption_glyph(&rig, &pixels, "Close");
        for at in [
            (2.0, 2.0),
            (7.0, 2.0),
            (2.0, 7.0),
            (7.0, 7.0),
            (4.0, 4.0),
            (5.0, 5.0),
        ] {
            assert!(marked(&pixels, cross, at), "{name}: cross diagonal {at:?}");
        }
        for at in [(5.0, 1.0), (1.0, 5.0), (8.0, 5.0), (5.0, 8.0)] {
            assert!(!marked(&pixels, cross, at), "{name}: cross gap {at:?}");
        }

        // Maximized, the middle button is the restore glyph; the pointer on
        // the close button turns it white on red.
        rig.context.set_window_info(glassmere_core::WindowInfo {
            maximized: true,
            focused: true,
        });
        rig.frame();
        let close = rig.bounds(Role::Button, "Close");
        rig.event(Event::pointer_moved(Point {
            x: close.x + close.width / 2.0,
            y: close.y + close.height / 2.0,
        }));
        // Not settled: past the tooltip delay Linux shows one over a caption
        // button, where Windows shows its own, outside the scene.
        rig.now += Duration::from_millis(200);
        rig.frame();
        let pixels = rig.render();
        snapshot(&format!("gallery-caption-restore-{name}"), &pixels);
        let restore = caption_glyph(&rig, &pixels, "Restore");
        // The front square at the bottom left, the back one's top and right
        // edges behind it, and the gap between them.
        for at in [
            (0.0, 5.0),
            (4.0, 2.0),
            (4.0, 9.0),
            (7.0, 5.0),
            (4.0, 0.0),
            (9.0, 4.0),
        ] {
            assert!(
                inked(&pixels, restore, at, ink),
                "{name}: restore edge {at:?}"
            );
        }
        for at in [(4.0, 5.0), (9.0, 8.0), (1.0, 0.0)] {
            assert!(!marked(&pixels, restore, at), "{name}: restore gap {at:?}");
        }
        let cross = caption_glyph(&rig, &pixels, "Close");
        assert!(
            is(
                &pixels,
                cross.0 + 5.0,
                cross.1 - 8.0,
                Color::rgb(196, 43, 28)
            ),
            "{name}: red"
        );
        for at in [(2.0, 2.0), (7.0, 7.0)] {
            assert!(marked(&pixels, cross, at), "{name}: hovered cross {at:?}");
            assert!(
                colour_at(&pixels, cross.0 + at.0, cross.1 + at.1).0 > 200,
                "{name}: white on the red {at:?}"
            );
        }
    }
}

/// A field as wide as a column of the fields page.
fn field() -> Style {
    Style {
        padding: 10.0,
        ..Style::button()
    }
    .width(Length::Px(216.0))
    .height(Length::Px(44.0))
}

/// An editor 60 tall, as wide as a column.
fn editor() -> Style {
    Style::default()
        .width(Length::Px(216.0))
        .height(Length::Px(60.0))
        .padding(8.0)
        .radius(8.0)
}

/// Every kind of field, in two columns: a text field with a value, one
/// empty with its placeholder, one with an error, a combo box and a number
/// field on the left; the date picker, the typed date and time fields, a
/// text area, a rich editor and a code editor on the right.
fn fields(ui: &mut Ui<'_, Msg>) {
    let column = Style::default().width(Length::Px(216.0)).gap(8.0);
    ui.row(Style::default().gap(16.0), |ui| {
        ui.column(column.clone(), |ui| {
            ui.text_input(
                TextInput::<Msg>::new("Name").style(field()),
                "Ada Lovelace",
                |_| Msg::Ignored,
            );
            ui.text_input(
                TextInput::<Msg>::new("Search")
                    .placeholder("Type to filter")
                    .style(field()),
                "",
                |_| Msg::Ignored,
            );
            ui.form_field(
                FormField::new("Email").error("Not an address".to_owned()),
                |ui| {
                    ui.text_input(
                        TextInput::<Msg>::new("Email").style(field()),
                        "ada@",
                        |_| Msg::Ignored,
                    );
                },
            );
            ui.combo_box(
                ComboBox::new("Theme").style(field()),
                1,
                &["Dark", "Light", "System"],
                |_| Msg::Ignored,
            );
            ui.number_input(
                "Count",
                12.0,
                NumberOptions::default()
                    .style(Style::default().width(Length::Px(216.0)))
                    .field_style(field()),
                |_| Msg::Ignored,
            );
        });
        ui.column(column, |ui| {
            ui.date_picker(
                DatePicker::new("Date").style(field()),
                Date::new(2026, 9, 21),
                |_| Msg::Ignored,
            );
            ui.date_input(
                DatePicker::new("Typed date").style(field()),
                Date::new(2026, 9, 21),
                |_| Msg::Ignored,
            );
            ui.time_input(
                TimeInput::new("Time").style(field()),
                Time::new(7, 30, 0),
                |_| Msg::Ignored,
            );
            let area = TextDocument::from_text("A text area\nof two lines");
            ui.text_area(
                &area,
                CodeEditorOptions {
                    style: editor(),
                    line_numbers: false,
                    ..CodeEditorOptions::default()
                },
                |_| Msg::Ignored,
            );
            ui.rich_editor(
                &RichDocument::from_markdown("- A **rich** `bullet`\n\n```\nlet code = 1;\n```"),
                RichEditorOptions {
                    style: editor().height(Length::Px(76.0)),
                    toolbar: false,
                    ..RichEditorOptions::default()
                },
                |_| Msg::Ignored,
            );
            let code = TextDocument::from_text("fn main() {}");
            ui.code_editor(
                &code,
                CodeEditorOptions {
                    style: editor(),
                    line_numbers: false,
                    ..CodeEditorOptions::default()
                },
                |_| Msg::Ignored,
            );
        });
    });
}

/// The edge a field has at rest, the focus ring over it, the error outline
/// and the greyed-out look of a disabled field, in all four themes. A
/// high-contrast theme is shown with the host's border on, as the system's
/// contrast theme is.
#[test]
fn fields_look_as_they_did() {
    for (name, theme, high_contrast) in [
        ("dark", Theme::dark(), false),
        ("light", Theme::light(), false),
        ("high-contrast", Theme::high_contrast(), true),
        ("high-contrast-light", Theme::high_contrast_light(), true),
    ] {
        for page in ["fields", "fields-disabled"] {
            let mut rig = Rig::new(page, theme.clone());
            rig.context.set_high_contrast(high_contrast);
            snapshot(&format!("gallery-{page}-{name}"), &rig.pixels());
        }
        // Focus on the first field: the ring takes the edge's place.
        let mut rig = Rig::new("fields", theme);
        rig.context.set_high_contrast(high_contrast);
        rig.frame();
        let name_field = rig.at(Role::TextInput, "Name", 0.5);
        rig.event(Event::pointer_moved(name_field));
        rig.event(Event::pointer_down());
        rig.event(Event::pointer_up());
        snapshot(&format!("gallery-fields-focus-{name}"), &rig.pixels());
    }
}

/// A date typed that cannot be picked stays in its field, which has focus, and
/// the ring that shows it is in the error colour.
#[test]
fn a_typed_date_that_cannot_be_picked_rings_its_field_in_the_error_colour() {
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let mut rig = Rig::new("fields", theme);
        let field = rig.at(Role::TextInput, "Typed date", 0.5);
        rig.event(Event::pointer_moved(field));
        rig.event(Event::pointer_down());
        rig.event(Event::pointer_up());
        rig.event(Event::Text(TextEdit::SelectAll));
        rig.event(Event::Text(TextEdit::Insert("2026-02-30".into())));
        rig.event(Event::KeyDown {
            key: Key::Enter,
            modifiers: Modifiers::default(),
            repeat: false,
        });
        let node = rig
            .context
            .snapshots()
            .into_iter()
            .find(|node| node.semantics.label == "Typed date")
            .unwrap();
        assert!(node.invalid && node.focused);
        assert_eq!(node.value.as_deref(), Some("2026-02-30"));
        let pixels = rig.pixels();
        let node = rig
            .context
            .snapshots()
            .into_iter()
            .find(|node| node.semantics.label == "Typed date")
            .unwrap();
        assert!(node.invalid && node.focused, "after settle");
        snapshot(&format!("gallery-fields-refused-{name}"), &pixels);
    }
}

/// The hex field of the colour picker is a text field like the others.
#[test]
fn the_colour_picker_hex_field_has_the_edge() {
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        snapshot(
            &format!("gallery-colour-{name}"),
            &Rig::new("colour", theme).pixels(),
        );
    }
}

/// A property grid with the widest editors in it, whose name column was saved
/// at `share`: the extremes of its divider.
fn property_grid(ui: &mut Ui<'_, Msg>, share: f32) {
    let state = PropertyGridState {
        name_share: share,
        ..PropertyGridState::default()
    };
    ui.property_grid(
        &state,
        PropertyGridOptions::new("Card"),
        |_| Msg::Ignored,
        |grid| {
            grid.optional(true, |_| Msg::Ignored).default(18.0).number(
                "Size",
                24.0,
                NumberOptions::default().range(10.0, 40.0).suffix(" px"),
            );
            grid.default(260.0).number(
                "Width",
                260.0,
                NumberOptions::default().range(80.0, 420.0).suffix(" px"),
            );
            grid.choice("Typeface", 1, &["Sans", "Serif", "Mono"]);
            grid.color("Background fill", Color::rgb(22, 105, 99));
            grid.text("Heading", "Hello, properties");
            grid.custom("Preset", |ui, label| {
                ui.button(Button::new(format!("{label}: sunset")));
            });
        },
    );
}

/// A code editor narrower than its find bar's one line, with the replace controls.
fn find_bar(ui: &mut Ui<'_, Msg>) {
    let document = TextDocument::from_text("let counts = 1;\ncounts += 1;");
    let mut find = FindState::default();
    find.open = true;
    find.replace = true;
    find.query = "counts".into();
    find.replacement = "tally".into();
    find.refresh(&document);
    ui.code_editor(
        &document,
        CodeEditorOptions {
            style: editor()
                .width(Length::Percent(1.0))
                .height(Length::Px(360.0)),
            find: Some(&find),
            ..CodeEditorOptions::default()
        },
        |_| Msg::Ignored,
    );
}

/// The find bar wraps what does not fit onto further lines and keeps its
/// close button at the end of the first.
#[test]
fn a_narrow_find_bar_wraps_its_options() {
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        snapshot(
            &format!("gallery-find-{name}"),
            &Rig::new("find", theme).pixels(),
        );
    }
}

/// Colours the comment, strings, numbers and keywords of a few lines of Rust
/// in the colours `SyntectHighlighter` has from its bundled dark and light
/// themes, which the gallery does not depend on.
struct Sample {
    comment: Color,
    string: Color,
    number: Color,
    keyword: Color,
}

impl Highlighter for Sample {
    fn highlight(&mut self, document: &TextDocument, line: usize) -> Vec<HighlightSpan> {
        let text = document.line(line);
        let mut spans = Vec::new();
        let mut at = 0;
        while at < text.len() {
            let rest = &text[at..];
            let word = |keep: fn(char) -> bool| rest.find(|c| !keep(c)).unwrap_or(rest.len());
            let first = rest.chars().next().unwrap_or(' ');
            let (len, color) = if rest.starts_with("//") {
                (rest.len(), Some(self.comment))
            } else if first == '"' {
                let close = rest[1..].find('"').map_or(rest.len(), |n| n + 2);
                (close, Some(self.string))
            } else if first.is_ascii_digit() {
                (word(|c| c.is_ascii_digit()), Some(self.number))
            } else if first.is_ascii_alphabetic() {
                let len = word(|c| c.is_ascii_alphanumeric() || c == '_');
                (
                    len,
                    ["fn", "let"]
                        .contains(&&rest[..len])
                        .then_some(self.keyword),
                )
            } else {
                (first.len_utf8(), None)
            };
            if let Some(color) = color {
                spans.push(HighlightSpan {
                    range: at..at + len,
                    color,
                    weight: None,
                    italic: false,
                });
            }
            at += len;
        }
        spans
    }
}

/// A code editor with the find bar open on `counts`: with the caret between
/// the brackets of the third line, which has a comment, so that the band, the
/// bracket marks and the matches lie under syntax colours, or with the second
/// match selected, which is the current one.
fn highlights(ui: &mut Ui<'_, Msg>, current: bool) {
    let mut document = TextDocument::from_text(
        "// edited counts\nfn tally(counts: &[u32]) -> u32 {\n    let total = counts.len(); // counts\n    println!(\"{counts}\", 42)\n}",
    );
    let line = |n: usize, needle: &str| document.line(n).find(needle).unwrap();
    let (anchor, cursor) = if current {
        let start = document.offset(1, line(1, "counts"));
        (start, start + "counts".len())
    } else {
        let inside = document.offset(2, line(2, "len(") + "len(".len());
        (inside, inside)
    };
    document.set_selection(anchor, cursor);
    let mut find = FindState::default();
    find.open = true;
    find.query = "counts".into();
    find.refresh(&document);
    let dark = ui.theme().is_dark();
    // base16-ocean.dark, or InspiredGitHub.
    let sample = RefCell::new(if dark {
        Sample {
            comment: Color::rgb(101, 115, 126),
            string: Color::rgb(163, 190, 140),
            number: Color::rgb(208, 135, 112),
            keyword: Color::rgb(180, 142, 173),
        }
    } else {
        Sample {
            comment: Color::rgb(150, 152, 150),
            string: Color::rgb(24, 54, 145),
            number: Color::rgb(0, 134, 179),
            keyword: Color::rgb(167, 29, 93),
        }
    });
    ui.code_editor(
        &document,
        CodeEditorOptions {
            label: "Source".into(),
            style: editor()
                .width(Length::Percent(1.0))
                .height(Length::Px(340.0)),
            highlighter: Some(&sample),
            find: Some(&find),
            ..CodeEditorOptions::default()
        },
        |_| Msg::Ignored,
    );
}

/// The syntax colours stay readable on the band under the caret's line, the
/// matching brackets and the find matches, and the current match shows as one
/// over the selection that is on it.
#[test]
fn syntax_colours_are_readable_on_the_highlights_and_the_current_match_is_outlined() {
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let mut rig = Rig::new("highlights", theme.clone());
        // A click gives the editor the focus; the document keeps the caret
        // it was declared with.
        let editor = rig.at(Role::MultilineTextInput, "Source", 0.5);
        rig.event(Event::pointer_moved(editor));
        rig.event(Event::pointer_down());
        rig.event(Event::pointer_up());
        snapshot(&format!("gallery-highlights-{name}"), &rig.pixels());
        let mut rig = Rig::new("highlights-current", theme);
        snapshot(&format!("gallery-highlights-current-{name}"), &rig.pixels());
    }
}

/// The divider of a property grid at either end of its range leaves the name
/// column room for a few letters and an ellipsis, and the value column room
/// for the widest editor: the box, the field with both steppers, and the
/// reset button.
#[test]
fn a_property_grid_keeps_both_columns_at_the_ends_of_its_divider() {
    for page in ["properties-name-min", "properties-value-min"] {
        snapshot(
            &format!("gallery-{page}-dark"),
            &Rig::new(page, Theme::dark()).pixels(),
        );
    }
}

fn press(rig: &mut Rig, key: Key) {
    rig.event(Event::KeyDown {
        key,
        modifiers: Modifiers::default(),
        repeat: false,
    });
}

/// The box of the node labelled `label`, whatever it is.
fn labelled(rig: &Rig, label: &str) -> Rect {
    rig.context
        .snapshots()
        .into_iter()
        .find(|node| node.semantics.label == label)
        .unwrap_or_else(|| panic!("no node {label}"))
        .bounds
}

/// The drag page with the card picked up by the pointer and held over the bin.
fn pointer_drag(theme: Theme) -> (Rig, Vec<u8>) {
    let mut rig = Rig::new("drag", theme);
    let (card, bin) = (labelled(&rig, "Card"), labelled(&rig, "Bin"));
    let middle = |rect: Rect| Point {
        x: rect.x + rect.width / 2.0,
        y: rect.y + rect.height / 2.0,
    };
    rig.event(Event::pointer_moved(middle(card)));
    rig.event(Event::pointer_down());
    rig.event(Event::pointer_moved(middle(bin)));
    let pixels = rig.pixels();
    (rig, pixels)
}

/// The drag page with the card picked up with Space and the bin focused.
fn keyboard_drag(theme: Theme) -> (Rig, Vec<u8>) {
    let mut rig = Rig::new("drag", theme);
    press(&mut rig, Key::Tab);
    press(&mut rig, Key::Space);
    press(&mut rig, Key::Tab);
    let pixels = rig.pixels();
    (rig, pixels)
}

/// The colour of the middle of the end of `rect`, away from its text.
fn fill_of(pixels: &[u8], rect: Rect) -> Color {
    colour_at(
        pixels,
        rect.x + rect.width - 20.0,
        rect.y + rect.height / 2.0,
    )
}

/// What a drop target shows under a drag is an outline along its rounded
/// edge, not two bars across its top and bottom.
#[test]
fn a_drop_target_under_a_drag_is_outlined_along_its_rounded_edge() {
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let (rig, pixels) = pointer_drag(theme);
        let (accent, bin) = (rig.context.theme().accent, labelled(&rig, "Bin"));
        let (mid_x, mid_y) = (bin.x + bin.width / 2.0, bin.y + bin.height / 2.0);
        let (right, bottom) = (bin.x + bin.width, bin.y + bin.height);
        for (x, y) in [
            (mid_x, bin.y + 0.5),
            (mid_x, bin.y + 1.5),
            (mid_x, bottom - 0.5),
            (mid_x, bottom - 1.5),
            (bin.x + 0.5, mid_y),
            (bin.x + 1.5, mid_y),
            (right - 0.5, mid_y),
            (right - 1.5, mid_y),
        ] {
            assert!(is(&pixels, x, y, accent), "{name}: no outline at {x} {y}");
        }
        // The corners are cut by the radius of 8 px, and the inside is the fill.
        for (x, y) in [
            (bin.x + 0.5, bin.y + 0.5),
            (right - 0.5, bin.y + 0.5),
            (bin.x + 0.5, bottom - 0.5),
            (right - 0.5, bottom - 0.5),
            (mid_x, mid_y),
        ] {
            assert!(!is(&pixels, x, y, accent), "{name}: outline at {x} {y}");
        }
        snapshot(&format!("gallery-drag-pointer-{name}"), &pixels);
    }
}

/// With the keyboard the bin has its focus ring too: the outline is the
/// outermost 2 px, the fill shows for 1 px, and the ring follows.
#[test]
fn a_focused_drop_target_keeps_its_ring_inside_the_outline() {
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let (rig, pixels) = keyboard_drag(theme);
        let (theme, bin) = (rig.context.theme(), labelled(&rig, "Bin"));
        let y = bin.y + bin.height / 2.0;
        let at = |inset: f32| colour_at(&pixels, bin.x + inset, y);
        assert!(alike(at(0.5), theme.accent), "{name}: the outline");
        assert!(alike(at(1.5), theme.accent), "{name}: the outline");
        assert!(alike(at(2.5), fill_of(&pixels, bin)), "{name}: the gap");
        assert!(alike(at(3.5), theme.focus), "{name}: the ring");
        assert!(alike(at(4.5), theme.focus), "{name}: the ring");
        snapshot(&format!("gallery-drag-keyboard-{name}"), &pixels);
    }
}

/// A card that is held is dimmed, so that it reads as picked up, with the
/// pointer and with the keyboard, until it is dropped or the drag is cancelled.
#[test]
fn a_picked_up_card_is_dimmed_until_the_drag_ends() {
    let rest = Rig::new("drag", Theme::dark()).pixels();
    let card = labelled(&Rig::new("drag", Theme::dark()), "Card");
    let at_rest = fill_of(&rest, card);
    for (how, (mut rig, held)) in [
        ("pointer", pointer_drag(Theme::dark())),
        ("keyboard", keyboard_drag(Theme::dark())),
    ] {
        assert!(
            !alike(fill_of(&held, card), at_rest),
            "{how}: the card is not dimmed"
        );
        press(&mut rig, Key::Escape);
        assert!(
            alike(fill_of(&rig.pixels(), card), at_rest),
            "{how}: the card stays dimmed after Escape"
        );
    }
}

/// The bin that has focus is outlined for as long as the drag lasts, and
/// Escape takes the outline away with it, not at the next repaint.
#[test]
fn escape_takes_the_outline_off_the_focused_bin() {
    let (mut rig, _) = keyboard_drag(Theme::dark());
    press(&mut rig, Key::Escape);
    let cancelled = rig.pixels();
    let mut resting = Rig::new("drag", Theme::dark());
    press(&mut resting, Key::Tab);
    press(&mut resting, Key::Tab);
    assert!(
        cancelled == resting.pixels(),
        "the bin is not as it is with focus alone"
    );
}
