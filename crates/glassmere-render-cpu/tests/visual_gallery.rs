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
    Action, App, AppDriver, Button, CellEditor, CellStyle, Context, DialogOptions, Direction,
    DragPayload, DragSourceBuilder, DropKind, DropTargetBuilder, Effects, Event, GridColumn,
    GridModel, GridState, Icon, ItemId, Key, Label, Length, ListModel, ListState, Modifiers, Role,
    SortDirection, Style, Tab, Theme, TreeItem, TreeModel, Ui, VirtualListOptions,
};
use glassmere_core::{
    CodeEditorOptions, ComboBox, Date, DockLayout, DockNode, DockOptions, DockPanel, FindState,
    FormField, HighlightSpan, Highlighter, NumberOptions, PropertyGridOptions, PropertyGridState,
    RichDocument, RichEditorOptions, TextDocument, TextEdit, TextInput, Time,
};
use glassmere_render_cpu::CpuRenderer;
use glassmere_scene::{Color, Image, Point, Primitive, Rect, Size, TextAlign};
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

/// Money in and out: the amounts end where their heading and total do, a loss
/// is red on a red tint, and a late payment is red.
struct Ledger(Vec<GridColumn>);

const LEDGER: [(&str, f64, &str); 4] = [
    ("Salary", 3400.0, "paid"),
    ("Rent", -1200.0, "late"),
    ("Food", -310.5, "paid"),
    ("Refund", 45.0, "paid"),
];
const LOSS: Color = Color(220, 38, 38, 255);

impl ListModel for Ledger {
    fn len(&self) -> usize {
        LEDGER.len()
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(index as u64)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        Some(id.0 as usize).filter(|index| *index < LEDGER.len())
    }
    fn label(&self, index: usize) -> String {
        LEDGER[index].0.into()
    }
}

impl GridModel for Ledger {
    fn columns(&self) -> &[GridColumn] {
        &self.0
    }
    fn cell(&self, row: usize, column: usize) -> String {
        let (item, amount, status) = LEDGER[row];
        match column {
            0 => item.into(),
            1 => format!("{amount:.2}"),
            _ => status.into(),
        }
    }
    fn sort(&mut self, _: usize, _: SortDirection) -> bool {
        false
    }
    fn footer(&self) -> Vec<Vec<String>> {
        let total: f64 = LEDGER.iter().map(|row| row.1).sum();
        vec![vec!["Total".into(), format!("{total:.2}"), String::new()]]
    }
    fn column_align(&self, column: usize) -> TextAlign {
        if column == 1 {
            TextAlign::End
        } else {
            TextAlign::Start
        }
    }
    fn cell_style(&self, row: usize, column: usize) -> CellStyle {
        let style = CellStyle::default();
        match (column, LEDGER[row]) {
            (1, (_, amount, _)) if amount < 0.0 => style
                .foreground(LOSS)
                .background(Color(LOSS.0, LOSS.1, LOSS.2, 48)),
            (2, (_, _, "late")) => style.foreground(LOSS),
            _ => style,
        }
    }
}

/// The ledger with its second row selected, the amount heading sorted.
fn ledger_grid(ui: &mut Ui<'_, Msg>) {
    let ledger = Ledger(vec![
        GridColumn::new("Item", 110.0).sortable(true),
        GridColumn::new("Amount", 110.0).sortable(true),
        GridColumn::new("Status", 90.0),
    ]);
    let mut state = GridState::default();
    state.rows.select(Some(ItemId(1)));
    state.sort = Some((1, SortDirection::Descending));
    ui.keyed("grid", |ui| {
        ui.data_grid(&ledger, &state, rows_of(6, 330.0), |_| Msg::Ignored);
    });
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
            "grid-style" => ui.column(page, ledger_grid),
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
    let updating = std::env::var_os("UPDATE_SNAPSHOTS").is_some_and(|value| {
        !(value.is_empty() || value == "0" || value.eq_ignore_ascii_case("false"))
    });
    if updating || !path.exists() {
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

/// Whether the first whole pixel at the start edge of `bounds`, halfway down,
/// is `color`: the ring of a focused control, or the outline of one in error,
/// which are 2 px wide.
fn edge_is(pixels: &[u8], bounds: Rect, color: Color) -> bool {
    is(
        pixels,
        bounds.x.ceil() + 0.5,
        bounds.y + bounds.height / 2.0,
        color,
    )
}

/// How many pixels of `rect`, with `margin` px added to its every side (less
/// when negative), are `color`.
fn count(pixels: &[u8], rect: Rect, margin: i32, color: Color) -> usize {
    let (x0, y0) = (rect.x as i32 - margin, rect.y as i32 - margin);
    let (x1, y1) = (
        (rect.x + rect.width).ceil() as i32 + margin,
        (rect.y + rect.height).ceil() as i32 + margin,
    );
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x as f32, y as f32)))
        .filter(|&(x, y)| is(pixels, x, y, color))
        .count()
}

/// The rects of the quads of `color` and `radius` the scene has.
fn quads(rig: &Rig, color: Color, radius: f32) -> Vec<Rect> {
    rig.context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Quad {
                rect,
                color: c,
                radius: r,
            } if *c == color && *r == radius => Some(*rect),
            _ => None,
        })
        .collect()
}

/// Whether the check box that is checked shows its tick: its box is a square
/// of the accent with the window's colour drawn in it.
fn ticked(rig: &Rig, pixels: &[u8]) -> bool {
    let theme = rig.context.theme();
    quads(rig, theme.accent, 4.0)
        .into_iter()
        .any(|rect| rect.width == rect.height && count(pixels, rect, -3, theme.window) >= 6)
}

/// The x of the pixel in the bar's place at a row's start edge and of the one
/// in its place at the row's end edge.
fn bar_sides(row: Rect, rtl: bool) -> (f32, f32) {
    let (left, right) = (row.x + 3.5, row.x + row.width - 3.5);
    if rtl { (right, left) } else { (left, right) }
}

/// The snapshot says what the page looks like; this says what it is made of:
/// the selected rows have the accent bar at the start edge and not at the end,
/// the other rows have none, and the selected tab has its underline and the
/// others none.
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
/// the dark and light themes: it is on the one that has the focus and on none
/// of the others, and the check box, which is checked, has its tick.
#[test]
fn focused_buttons_and_toggles_look_as_they_did() {
    let stops = [
        (0, "button", Role::Button, "Delete"),
        (2, "switch", Role::Checkbox, "Playing"),
        (3, "checkbox", Role::Checkbox, "Notifications"),
    ];
    for (name, high_contrast) in &THEMES[..2] {
        for (stop, what, role, label) in stops {
            let (rig, pixels) = focused(theme_named(name), *high_contrast, stop);
            let theme = rig.context.theme();
            let bounds = rig.bounds(role, label);
            assert!(
                edge_is(&pixels, bounds, theme.focus),
                "{name} {label}: no ring"
            );
            if stop == 0 {
                // The accent fill is the ring's colour: a line of the window's
                // sets the two apart.
                let y = bounds.y + bounds.height / 2.0;
                let gap = is(&pixels, bounds.x.ceil() + 2.5, y, theme.window);
                assert!(gap, "{name} {label}: no gap after the ring");
            }
            for (role, other) in [
                (Role::Button, "Cancel"),
                (Role::Checkbox, "Playing"),
                (Role::Checkbox, "Notifications"),
            ] {
                let bounds = rig.bounds(role, other);
                let ringed = edge_is(&pixels, bounds, theme.focus);
                assert!(other == label || !ringed, "{name} {other}: a ring");
            }
            assert!(ticked(&rig, &pixels), "{name} {what}: no tick");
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
        let pixels = rig.pixels();
        let theme = rig.context.theme().clone();
        assert!(
            is(&pixels, thumb.x, thumb.y, theme.thumb),
            "{name}: the thumb"
        );
        assert!(ticked(&rig, &pixels), "{name}: the tick of the check box");
        snapshot(&format!("gallery-controls-{name}"), &pixels);
        let tip = rig.at(Role::Button, "Tip", 0.5);
        rig.event(Event::pointer_moved(tip));
        let pixels = rig.pixels();
        label_box(&rig, "A tooltip");
        snapshot(&format!("gallery-tooltip-{name}"), &pixels);
        // The drop-down list open.
        rig.event(Event::pointer_moved(rig.at(Role::ComboBox, "Theme", 0.5)));
        rig.event(Event::pointer_down());
        rig.event(Event::pointer_up());
        let pixels = rig.pixels();
        label_box(&rig, "System");
        snapshot(&format!("gallery-list-{name}"), &pixels);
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
        let pixels = rig.pixels();
        let theme = rig.context.theme();
        // The row under the pointer is in neither stripe's colour.
        let hovered = rig.selectable("Item 3", false);
        let fill = colour_at(&pixels, hovered.x + 280.0, hovered.y + 3.0);
        assert!(!alike(fill, theme.row), "{name}: no hover");
        assert!(!alike(fill, theme.row_alternate), "{name}: no hover");
        for header in ["From ↑", "Subject", "Size"] {
            label_box(&rig, header);
        }
        // Both scroll bars' thumbs, at the right and at the foot.
        let thumbs = quads(&rig, theme.scrollbar, 2.0);
        assert_eq!(thumbs.len(), 2, "{name}: the thumbs");
        for thumb in thumbs {
            let (x, y) = (thumb.x + thumb.width / 2.0, thumb.y + thumb.height / 2.0);
            assert!(is(&pixels, x, y, theme.scrollbar), "{name}: a thumb");
        }
        snapshot(&format!("gallery-grid-{name}"), &pixels);
    }
}

/// A grid whose amounts are right-aligned with their heading and total, whose
/// losses are coloured, and whose selected row keeps its bar and its current
/// cell over the colour.
#[test]
fn a_grid_aligns_and_colours_cells_under_the_selection_and_the_cursor() {
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let mut rig = Rig::new("grid-style", theme);
        let rows = rig
            .context
            .snapshots()
            .into_iter()
            .find(|node| node.collection.is_some_and(|rows| rows.total == 5))
            .expect("the rows")
            .id;
        rig.context.action(rows, Action::Focus);
        rig.frame();
        // The cursor goes to the amount of the selected row.
        rig.event(Event::KeyDown {
            key: Key::ArrowRight,
            modifiers: Modifiers::default(),
            repeat: false,
        });
        let pixels = rig.pixels();
        let theme = rig.context.theme();
        let row = rig.selectable("Rent", true);
        let y = row.y + row.height / 2.0;
        assert!(is(&pixels, row.x + 3.5, y, theme.accent), "{name}: the bar");
        // The losses are not in the colour of the row they are on.
        let amount = label_box(&rig, "-1200.00");
        assert!(!alike(
            colour_at(&pixels, amount.x - 4.0, y),
            theme.selection
        ));
        for text in ["↓ Amount", "-1200.00", "1934.50"] {
            label_box(&rig, text);
        }
        snapshot(&format!("gallery-grid-style-{name}"), &pixels);
    }
}

#[test]
fn a_narrow_dock_shows_the_selected_tab_of_each_strip() {
    let mut rig = Rig::new("dock", Theme::dark());
    let pixels = rig.pixels();
    let accent = rig.context.theme().accent;
    for (label, selected) in [
        ("Tasks", true),
        ("Editor", true),
        ("Problems", true),
        ("Preview", false),
        ("Output", false),
    ] {
        let tab = rig.selectable(label, selected);
        let (x, y) = (tab.x + tab.width / 2.0, tab.y + tab.height - 1.5);
        assert_eq!(
            is(&pixels, x, y, accent),
            selected,
            "the underline of {label}"
        );
    }
    // The left strip is too narrow for its tabs and scrolls to the selected one.
    let tasks = rig.selectable("Tasks", true);
    let (earlier, later) = (
        rig.bounds(Role::Button, "Show earlier tabs"),
        rig.bounds(Role::Button, "Show later tabs"),
    );
    let middle = tasks.x + tasks.width / 2.0;
    assert!(
        earlier.x + earlier.width < middle && middle < later.x,
        "Tasks is out of view"
    );
    snapshot("gallery-dock-dark", &pixels);
}

#[test]
fn scroll_areas_and_dialogs_look_as_they_did() {
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let mut rig = Rig::new("surfaces", theme);
        rig.event(Event::pointer_moved(Point { x: 60.0, y: 60.0 }));
        for _ in 0..3 {
            rig.event(Event::scroll(0.0, 37.0));
        }
        let scrolled = rig.pixels();
        // The thumb has left the top: the area is scrolled part way.
        let scrollbar = rig.context.theme().scrollbar;
        let thumbs = quads(&rig, scrollbar, 2.0);
        assert_eq!(thumbs.len(), 1, "{name}: the thumb");
        let (x, y) = (thumbs[0].x + 2.0, thumbs[0].y + thumbs[0].height / 2.0);
        assert!(
            is(&scrolled, x, y, scrollbar) && thumbs[0].y > 24.0,
            "{name}: {thumbs:?}"
        );
        snapshot(&format!("gallery-scroll-{name}"), &scrolled);
        rig.app.dialog = true;
        rig.driver.invalidate();
        rig.frame();
        let pixels = rig.pixels();
        // The dialog is shown, in the window, over a scrim that dims the page.
        for text in ["Delete?", "It cannot be undone."] {
            let text = label_box(&rig, text);
            assert!(
                text.x >= 0.0 && text.x + text.width <= SIZE.width,
                "{name}: {text:?}"
            );
        }
        assert_ne!(colour_at(&pixels, 2.0, 2.0), colour_at(&scrolled, 2.0, 2.0));
        snapshot(&format!("gallery-dialog-{name}"), &pixels);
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
            let pixels = rig.pixels();
            if page == "fields" {
                // The field in error has its outline; one at rest has an edge
                // that is neither the window's colour nor its own fill.
                let email = rig.bounds(Role::TextInput, "Email");
                assert!(edge_is(&pixels, email, theme.danger), "{name}: no outline");
                let at_rest = rig.bounds(Role::TextInput, "Name");
                let y = at_rest.y + at_rest.height / 2.0;
                let edge = colour_at(&pixels, at_rest.x.ceil() + 0.5, y);
                assert!(!alike(edge, theme.window), "{name}: no edge");
                assert!(
                    !alike(edge, colour_at(&pixels, at_rest.x + 5.0, y)),
                    "{name}: an edge in the fill"
                );
            }
            snapshot(&format!("gallery-{page}-{name}"), &pixels);
        }
        // Focus on the first field: the ring takes the edge's place.
        let mut rig = Rig::new("fields", theme);
        rig.context.set_high_contrast(high_contrast);
        rig.frame();
        let name_field = rig.at(Role::TextInput, "Name", 0.5);
        rig.event(Event::pointer_moved(name_field));
        rig.event(Event::pointer_down());
        rig.event(Event::pointer_up());
        let pixels = rig.pixels();
        let focused = rig.bounds(Role::TextInput, "Name");
        assert!(
            edge_is(&pixels, focused, rig.context.theme().focus),
            "{name}: no ring"
        );
        // The caret is a thin bar inside the field.
        let caret = rig.context.scene().primitives.iter().any(|primitive| {
            matches!(primitive, Primitive::Quad { rect, .. } if rect.width <= 2.0
                && rect.height >= 10.0 && rect.x > focused.x
                && rect.x < focused.x + focused.width
                && rect.y > focused.y && rect.y < focused.y + focused.height)
        });
        assert!(caret, "{name}: no caret");
        snapshot(&format!("gallery-fields-focus-{name}"), &pixels);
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
        let theme = rig.context.theme();
        assert!(
            edge_is(&pixels, node.bounds, theme.danger),
            "{name}: not the error colour"
        );
        assert!(
            !edge_is(&pixels, node.bounds, theme.focus),
            "{name}: the focus colour"
        );
        snapshot(&format!("gallery-fields-refused-{name}"), &pixels);
    }
}

/// The hex field of the colour picker is a text field like the others.
#[test]
fn the_colour_picker_hex_field_has_the_edge() {
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let mut rig = Rig::new("colour", theme);
        let pixels = rig.pixels();
        label_box(&rig, "#2563eb");
        // The edge is the colour the other fields' have at rest.
        let hex = rig.bounds(Role::TextInput, "Hex code");
        let edge = colour_at(&pixels, hex.x.ceil() + 0.5, hex.y + hex.height / 2.0);
        let track = rig.context.theme().track;
        assert!(alike(edge, track), "{name}: {edge:?} is not {track:?}");
        snapshot(&format!("gallery-colour-{name}"), &pixels);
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
        let mut rig = Rig::new("find", theme);
        let pixels = rig.pixels();
        let editor = rig.bounds(Role::MultilineTextInput, "Editor");
        let find = rig.bounds(Role::TextInput, "Find");
        let close = rig.bounds(Role::Button, "Close the find bar");
        let case = rig.bounds(Role::Checkbox, "Match case");
        let regex = rig.bounds(Role::Checkbox, "Regular expression");
        let with = rig.bounds(Role::TextInput, "Replace with");
        // The close button ends the first line, and the options and the
        // replace controls follow on lines of their own.
        assert!(
            close.x > find.x + find.width && close.y < case.y,
            "{name}: close"
        );
        assert!(
            regex.y > case.y + case.height - 1.0,
            "{name}: the options do not wrap"
        );
        assert!(
            with.y > regex.y + regex.height - 1.0,
            "{name}: replace does not wrap"
        );
        for (role, label) in [
            (Role::Button, "Previous"),
            (Role::Button, "Next"),
            (Role::Checkbox, "Whole word"),
            (Role::Button, "Replace all"),
            (Role::Button, "Close the find bar"),
        ] {
            let bounds = rig.bounds(role, label);
            assert!(
                bounds.x + bounds.width <= editor.x + editor.width + 0.01,
                "{name}: {label} sticks out"
            );
        }
        snapshot(&format!("gallery-find-{name}"), &pixels);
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
        let pixels = rig.pixels();
        let (theme, accent) = (rig.context.theme().clone(), rig.context.theme().accent);
        // The matches are the text's colour, faint: each has no outline, and
        // the text on it stands out from it.
        let matches = rig
            .context
            .scene()
            .primitives
            .iter()
            .filter_map(|primitive| match primitive {
                Primitive::Quad {
                    rect,
                    color,
                    radius: 2.0,
                } if (color.0, color.1, color.2) == (theme.text.0, theme.text.1, theme.text.2) => {
                    Some(*rect)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        assert!(matches.len() >= 5, "{name}: {} marks", matches.len());
        for rect in &matches {
            assert_eq!(
                count(&pixels, *rect, 1, accent),
                0,
                "{name}: an outline on {rect:?}"
            );
        }
        snapshot(&format!("gallery-highlights-{name}"), &pixels);
        let mut rig = Rig::new("highlights-current", theme.clone());
        let pixels = rig.pixels();
        // The current match is the selection's fill, with an outline of the
        // accent along its edge, which the selection would hide.
        let current = quads(&rig, theme.selection, 2.0);
        assert_eq!(current.len(), 1, "{name}: {current:?}");
        let outline = count(&pixels, current[0], 0, accent);
        assert!(
            outline as f32 >= current[0].width,
            "{name}: {outline} outline pixels"
        );
        snapshot(&format!("gallery-highlights-current-{name}"), &pixels);
    }
}

/// The divider of a property grid at either end of its range leaves the name
/// column room for a few letters and an ellipsis, and the value column room
/// for the widest editor: the box, the field with both steppers, and the
/// reset button.
#[test]
fn a_property_grid_keeps_both_columns_at_the_ends_of_its_divider() {
    for page in ["properties-name-min", "properties-value-min"] {
        let mut rig = Rig::new(page, Theme::dark());
        let pixels = rig.pixels();
        let right = rig.bounds(Role::TextInput, "Filter Card");
        let right = right.x + right.width;
        let divider = rig.bounds(Role::Splitter, "Splitter");
        let nodes = rig.context.snapshots();
        let (names, values): (Vec<_>, Vec<_>) = nodes
            .iter()
            .filter(|node| !node.semantics.label.is_empty())
            .filter(|node| node.bounds.y > divider.y + divider.height)
            .partition(|node| node.bounds.x < divider.x);
        // The names stay on their side of the divider and have a few letters.
        for node in &names {
            let bounds = node.bounds;
            assert!(
                bounds.x + bounds.width <= divider.x + 0.01,
                "{page}: {}",
                node.semantics.label
            );
            assert!(
                bounds.width >= 60.0,
                "{page}: {} is {} wide",
                node.semantics.label,
                bounds.width
            );
        }
        assert_eq!(names.len(), 6, "{page}: the six names");
        // Each row's editors, the box, the field, its steppers and the reset
        // button, follow each other on the other side, inside the grid.
        let mut rows: Vec<Vec<Rect>> = Vec::new();
        for node in &values {
            let bounds = node.bounds;
            assert!(
                bounds.x >= divider.x + divider.width - 0.01,
                "{page}: {}",
                node.semantics.label
            );
            assert!(
                bounds.x + bounds.width <= right + 0.01,
                "{page}: {} sticks out",
                node.semantics.label
            );
            match rows.last_mut() {
                Some(row)
                    if row[0].y < bounds.y + bounds.height
                        && bounds.y < row[0].y + row[0].height =>
                {
                    let end = row.last().map_or(0.0, |last| last.x + last.width);
                    assert!(
                        bounds.x >= end - 0.01,
                        "{page}: {} overlaps",
                        node.semantics.label
                    );
                    row.push(bounds);
                }
                _ => rows.push(vec![bounds]),
            }
        }
        assert_eq!(rows.len(), 6, "{page}: the six rows");
        assert_eq!(
            rows[0].len(),
            5,
            "{page}: box, field, two steppers and reset"
        );
        snapshot(&format!("gallery-{page}-dark"), &pixels);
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
