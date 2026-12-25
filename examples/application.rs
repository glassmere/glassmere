//! The application workbench: a ticket list, a data grid and an area tree
//! over data the application owns, tickets created by a worker thread,
//! commands with shortcuts, and drag and drop between windows and from the system.
//! Run it with `cargo run -p glassmere-examples --example application`.
#![expect(clippy::print_stdout, reason = "an example reports on standard output")]
use glassmere::{
    App, AppOptions, Command, DragPayload, DragSourceBuilder, DropKind, DropTargetBuilder, Effects,
    GridColumn, GridModel, GridMsg, GridState, ItemId, ItemOrder, Key, Label, Launch, Length,
    ListModel, ListState, RowHeights, Shortcut, ShortcutKey, Size, SortDirection, Style, TextWrap,
    TreeItem, TreeModel, Ui, VirtualListOptions, WindowId, WindowRequest, run,
};
use std::{sync::mpsc::TrySendError, thread, time::Duration};

/// Application-owned rows. Identity is the ticket number, not the row position,
/// so selection survives sorting and background inserts.
struct Tickets {
    count: u64,
    sort: Option<(usize, SortDirection)>,
    order: ItemOrder,
    /// Urgent tickets are taller in the list; the grid keeps one row height.
    heights: RowHeights,
    columns: Vec<GridColumn>,
}

impl Tickets {
    fn new(count: u64) -> Self {
        let column = |label: &str, width, sortable| GridColumn {
            label: label.into(),
            width,
            sortable,
            editor: None,
            filterable: false,
        };
        let mut tickets = Self {
            count,
            sort: None,
            order: ItemOrder::default(),
            heights: RowHeights::default(),
            columns: vec![
                column("Ticket", 110.0, true),
                column("Priority", 110.0, true),
                column("Status", 160.0, false),
            ],
        };
        tickets.rebuild();
        tickets
    }
    fn priority(id: ItemId) -> u64 {
        id.0 * 7919 % 5
    }
    fn status(id: ItemId) -> &'static str {
        ["open", "triaged", "in progress"][(id.0 % 3) as usize]
    }
    /// Lines of detail under an urgent ticket in the list.
    fn notes(id: ItemId) -> &'static [&'static str] {
        match Self::priority(id) {
            4 => &["Escalated to the on-call owner", "Waiting for a reply"],
            3 => &["Due this week"],
            _ => &[],
        }
    }
    // Full re-sort on every change; switch to incremental insertion if models grow past ~10^5 rows.
    fn rebuild(&mut self) {
        let mut ids: Vec<_> = (0..self.count).map(ItemId).collect();
        if let Some((column, direction)) = self.sort {
            if column == 1 {
                ids.sort_by_key(|id| (Self::priority(*id), id.0));
            }
            if direction == SortDirection::Descending {
                ids.reverse();
            }
        }
        // Three heights in one list: the rows with notes are taller than the
        // fixed row height. The index is rebuilt with the order it describes.
        self.heights = RowHeights::new(ids.iter().map(|id| match Self::notes(*id).len() {
            0 => None,
            lines => Some(14.0 + 18.0 * (lines + 1) as f32),
        }));
        self.order = ItemOrder::new(ids).expect("ticket numbers are unique");
    }
    fn append(&mut self) {
        self.count += 1;
        self.rebuild();
    }
}

impl ListModel for Tickets {
    fn len(&self) -> usize {
        self.order.ids().len()
    }
    fn item_id(&self, index: usize) -> ItemId {
        self.order.ids()[index]
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        self.order.index_of(id)
    }
    fn label(&self, index: usize) -> String {
        let id = self.item_id(index);
        format!(
            "Ticket #{}  ·  priority {}  ·  {}",
            id.0,
            Self::priority(id),
            Self::status(id)
        )
    }
    fn row_heights(&self) -> Option<&RowHeights> {
        Some(&self.heights)
    }
    // What a ticket shows follows from its number alone, so the grid keeps
    // the rows it has while they stay on screen.
    fn row_revision(&self, _index: usize) -> Option<u64> {
        Some(0)
    }
}

impl GridModel for Tickets {
    fn columns(&self) -> &[GridColumn] {
        &self.columns
    }
    fn cell(&self, row: usize, column: usize) -> String {
        let id = self.item_id(row);
        match column {
            0 => format!("#{}", id.0),
            1 => Self::priority(id).to_string(),
            _ => Self::status(id).into(),
        }
    }
    fn sort(&mut self, column: usize, direction: SortDirection) -> bool {
        self.sort = Some((column, direction));
        self.rebuild();
        true
    }
}

#[derive(Clone)]
enum Message {
    Save,
    NewTicket,
    OpenDetails,
    /// The Delete command: archives the selected ticket.
    Archive,
    /// The worker's tick: a ticket was created in the background.
    TicketCreated,
    /// The ticket list's selection.
    List(GridMsg),
    /// The ticket grid's sorting, filtering and selection.
    Grid(GridMsg),
    /// The area tree's selection and disclosure.
    Tree(GridMsg),
    /// A ticket dropped on the archive target.
    Archived(DragPayload),
    /// Files dropped on the file target.
    Files(DragPayload),
    /// A ticket dropped on the details window's link target.
    Linked(DragPayload),
}

struct Application {
    smoke: bool,
    tickets: Tickets,
    list: ListState,
    grid: GridState,
    tree: TreeModel,
    tree_state: ListState,
    archived: Vec<ItemId>,
    /// Tickets dragged from the main window into the details window.
    linked: Vec<ItemId>,
    files: Vec<String>,
    saves: u32,
    background: u32,
    details: Option<WindowId>,
}

/// `1 ticket`, `2 tickets`: the noun agrees with the number.
fn plural(number: usize, noun: &str) -> String {
    format!("{number} {noun}{}", if number == 1 { "" } else { "s" })
}

/// The names of `paths`, as the file target lists them.
fn file_names(paths: &[std::path::PathBuf]) -> Vec<String> {
    paths
        .iter()
        .map(|path| {
            path.file_name().map_or_else(
                || path.display().to_string(),
                |name| name.to_string_lossy().into_owned(),
            )
        })
        .collect()
}

impl Application {
    /// A ticket is archived once: archiving it again changes nothing.
    fn archive(&mut self, id: ItemId) {
        if !self.archived.contains(&id) {
            self.archived.push(id);
        }
    }

    fn open_details(&mut self, effects: &mut Effects<'_, Message>) {
        if self.details.is_some() {
            return;
        }
        self.details = Some(effects.open_window(WindowRequest {
            title: "Glassmere / Ticket details".into(),
            size: Some(Size::new(440.0, 460.0)),
            modal_owner: None,
        }));
    }
}

impl App for Application {
    type Message = Message;

    fn init(&mut self, effects: &mut Effects<'_, Message>) {
        let sender = effects.channel::<()>(64, |()| Message::TicketCreated);
        let smoke = self.smoke;
        thread::spawn(move || {
            for _ in 0..if smoke { 3 } else { u32::MAX } {
                thread::sleep(Duration::from_millis(if smoke { 100 } else { 2000 }));
                // A full mailbox drops this tick; a closed one ends the worker.
                if let Err(TrySendError::Disconnected(_)) = sender.try_send(()) {
                    break;
                }
            }
        });
        if self.smoke {
            self.open_details(effects);
        }
    }

    /// Started again with files, for example by double-clicking one: the
    /// files land in the file target, as a drop would.
    fn launched_again(&mut self, launch: Launch, _effects: &mut Effects<'_, Message>) {
        if !launch.files.is_empty() {
            self.files = file_names(&launch.files);
        }
    }

    fn update(&mut self, message: Message, effects: &mut Effects<'_, Message>) {
        match message {
            Message::Save => self.saves += 1,
            Message::NewTicket => self.tickets.append(),
            Message::OpenDetails => self.open_details(effects),
            Message::Archive => {
                if let Some(id) = self.list.selected() {
                    self.archive(id);
                }
            }
            Message::TicketCreated => {
                self.tickets.append();
                self.background += 1;
            }
            Message::List(message) => match message {
                GridMsg::Select(id) => self.list.select(Some(id)),
                GridMsg::Deselect => self.list.select(None),
                GridMsg::Activate(_) => self.open_details(effects),
                _ => {}
            },
            Message::Grid(message) => {
                self.grid.apply(&message);
                match message {
                    GridMsg::Sort(column, direction) => {
                        self.tickets.sort(column, direction);
                    }
                    GridMsg::FiltersApplied => {
                        let filters: Vec<(usize, &str)> = self
                            .grid
                            .applied_filters()
                            .iter()
                            .map(|(column, text)| (*column, text.as_str()))
                            .collect();
                        self.tickets.filter(&filters);
                    }
                    _ => {}
                }
            }
            Message::Tree(message) => match message {
                GridMsg::Select(id) => self.tree_state.select(Some(id)),
                GridMsg::Deselect => self.tree_state.select(None),
                GridMsg::Expand { row, open } => {
                    self.tree.set_expanded(row, open);
                }
                _ => {}
            },
            Message::Archived(payload) => {
                if let DragPayload::Item { id, .. } = payload {
                    self.archive(id);
                }
            }
            Message::Files(payload) => {
                if let DragPayload::Files(paths) = payload {
                    self.files = file_names(&paths);
                }
            }
            Message::Linked(payload) => {
                if let DragPayload::Item { id, .. } = payload
                    && !self.linked.contains(&id)
                {
                    self.linked.push(id);
                }
            }
        }
    }

    fn view(&self, ui: &mut Ui<'_, Message>) {
        let muted = Style {
            font_size: Some(13.0),
            foreground: Some(ui.theme().text_muted),
            ..Style::default()
        };
        let heading = Style {
            font_weight: Some(700),
            ..Style::default()
        };
        let page = Style {
            width: Length::Percent(1.0),
            height: Length::Percent(1.0),
            padding: 24.0,
            gap: 14.0,
            ..Style::default()
        };
        let wrapped = Style {
            width: Length::Percent(1.0),
            wrap: TextWrap::Word,
            ..muted.clone()
        };
        ui.scroll(page, |ui| {
            ui.label(Label::new("Application workbench").style(Style {
                font_size: Some(28.0),
                font_weight: Some(700),
                ..Style::default()
            }));
            ui.label(
                Label::new(
                    "Virtualized list, tree and grid over 50,000 application-owned rows, commands \
                     with shortcuts, drag and drop, a worker mailbox and a second window.",
                )
                .style(wrapped.clone()),
            );
            self.commands(ui);
            ui.row(
                Style::default().gap(24.0).width(Length::Percent(1.0)),
                |ui| {
                    ui.column(Style::default().width(Length::Px(480.0)).gap(10.0), |ui| {
                        self.tickets(ui, &heading);
                        self.areas(ui, &heading);
                    });
                    ui.column(Style::default().gap(10.0), |ui| {
                        self.grid(ui, &heading);
                        self.drag_and_drop(ui, &heading);
                    });
                },
            );
            ui.label(
                Label::new(
                    "Space picks up the focused source, Enter drops on the focused target, Escape \
                     cancels. Both windows share one GPU device, font system and clipboard.",
                )
                .style(wrapped),
            );
        });
    }

    fn window_closed(&mut self, window: WindowId, _effects: &mut Effects<'_, Message>) {
        if self.details == Some(window) {
            self.details = None;
        }
    }

    fn view_window(&self, _window: WindowId, ui: &mut Ui<'_, Message>) {
        // The only window besides the main one is the ticket details.
        ui.column(Style::default().padding(24.0).gap(12.0), |ui| {
            ui.label(Label::new("Ticket details").style(Style {
                font_size: Some(22.0),
                font_weight: Some(700),
                ..Style::default()
            }));
            match self.list.selected() {
                Some(id) => {
                    ui.label(format!("Ticket #{}", id.0));
                    ui.label(format!("Priority {}", Tickets::priority(id)));
                    ui.label(format!("Status: {}", Tickets::status(id)));
                }
                None => ui.label("No ticket selected in the main window."),
            }
            // A drag that starts in the main window and ends here: the desktop
            // carries the payload across.
            let linked = if self.linked.is_empty() {
                "Drag a ticket here to link it".to_owned()
            } else {
                format!(
                    "Linked: {}",
                    self.linked
                        .iter()
                        .map(|id| format!("#{}", id.0))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            };
            let target = Style {
                padding: 12.0,
                radius: 8.0,
                width: Length::Px(380.0),
                height: Length::Px(64.0),
                background: Some(ui.theme().highlight),
                ..Style::default()
            };
            let link =
                DropTargetBuilder::new("Link ticket", DropKind::Item).on_drop(Message::Linked);
            ui.drop_target(target, link, |ui| {
                ui.label(linked);
            });
            ui.label(
                Label::new(
                    "Selection changes in the main window redraw this one. Close it from the \
                     title bar.",
                )
                .style(Style {
                    font_size: Some(13.0),
                    foreground: Some(ui.theme().text_muted),
                    width: Length::Px(380.0),
                    wrap: TextWrap::Word,
                    ..Style::default()
                }),
            );
        });
    }
}

impl Application {
    fn commands(&self, ui: &mut Ui<'_, Message>) {
        let delete = Shortcut {
            key: ShortcutKey::Named(Key::Delete),
            control: false,
            alt: false,
            shift: false,
            super_key: false,
        };
        ui.row(Style::default().gap(8.0), |ui| {
            let save = Command::new("Save", Some(Shortcut::primary('s')));
            let new = Command::new("New ticket", Some(Shortcut::primary('n')));
            // A function key as the shortcut.
            let f4 = Shortcut {
                key: ShortcutKey::Named(Key::F(4)),
                ..delete.clone()
            };
            let details = Command::new("Details window", Some(f4));
            let archive = Command::new("Archive selected", None)
                .shortcut(delete)
                .enabled(
                    self.list
                        .selected()
                        .is_some_and(|id| !self.archived.contains(&id)),
                );
            // The shortcut is announced beside the name; the tooltip shows it,
            // and `Display` writes it.
            for (command, message) in [
                (&save, Message::Save),
                (&new, Message::NewTicket),
                (&details, Message::OpenDetails),
                (&archive, Message::Archive),
            ] {
                ui.command_button(command, message);
                if let Some(shortcut) = &ui.command(command).shortcut {
                    ui.tooltip(shortcut.to_string());
                }
            }
        });
        ui.label(format!(
            "Saved {}  ·  {} created by the worker  ·  {} archived",
            plural(self.saves as usize, "time"),
            plural(self.background as usize, "ticket"),
            self.archived.len()
        ));
    }

    fn tickets(&self, ui: &mut Ui<'_, Message>, heading: &Style) {
        let list_options = VirtualListOptions {
            label: "Tickets".into(),
            height: 280.0,
            row_height: 30.0,
            ..VirtualListOptions::default()
        };
        ui.label(
            Label::new(format!(
                "Tickets ({})  ·  Enter or a double click opens details",
                self.tickets.len()
            ))
            .style(heading.clone()),
        );
        ui.virtual_list_with(
            &self.tickets,
            &self.list,
            list_options,
            Message::List,
            |ui, tickets, index, _| {
                let line = Style {
                    width: Length::Percent(1.0),
                    ..Style::default()
                };
                ui.column(
                    Style {
                        padding: 6.0,
                        gap: 0.0,
                        ..line.clone()
                    },
                    |ui| {
                        ui.label(Label::new(tickets.label(index)).style(line.clone()));
                        let notes = Tickets::notes(tickets.item_id(index));
                        for (at, note) in notes.iter().enumerate() {
                            ui.keyed(format!("note-{at}"), |ui| {
                                ui.label(Label::new(*note).style(Style {
                                    font_size: Some(12.0),
                                    foreground: Some(ui.theme().text_muted),
                                    ..line.clone()
                                }));
                            });
                        }
                    },
                );
            },
        );
    }

    fn areas(&self, ui: &mut Ui<'_, Message>, heading: &Style) {
        let tree_options = VirtualListOptions {
            label: "Areas".into(),
            height: 180.0,
            row_height: 30.0,
            ..VirtualListOptions::default()
        };
        ui.label(Label::new("Areas  ·  arrows expand and collapse").style(heading.clone()));
        ui.tree_view(&self.tree, &self.tree_state, tree_options, Message::Tree);
    }

    fn grid(&self, ui: &mut Ui<'_, Message>, heading: &Style) {
        let grid_options = VirtualListOptions {
            label: "Ticket grid".into(),
            height: 300.0,
            row_height: 30.0,
            style: Style {
                width: Length::Px(380.0),
                ..Style::default()
            },
            ..VirtualListOptions::default()
        };
        ui.label(Label::new("Grid  ·  click a header to sort").style(heading.clone()));
        ui.data_grid(&self.tickets, &self.grid, grid_options, Message::Grid);
    }

    fn drag_and_drop(&self, ui: &mut Ui<'_, Message>, heading: &Style) {
        let panel = Style {
            padding: 12.0,
            radius: 8.0,
            width: Length::Px(165.0),
            height: Length::Px(72.0),
            ..Style::default()
        };
        ui.label(Label::new("Drag and drop").style(heading.clone()));
        ui.row(Style::default().gap(12.0), |ui| {
            let selected = self.list.selected();
            let source = DragSourceBuilder::new(
                "Selected ticket",
                DragPayload::Item {
                    domain: "ticket".into(),
                    id: selected.unwrap_or(ItemId(0)),
                },
            );
            ui.enabled(selected.is_some(), |ui| {
                let style = Style {
                    background: Some(ui.theme().selection),
                    ..panel.clone()
                };
                ui.drag_source(style, source, |ui| {
                    ui.label(selected.map_or("Select a ticket".into(), |id| {
                        format!("Drag ticket #{}", id.0)
                    }));
                });
            });
            let archive =
                DropTargetBuilder::new("Archive", DropKind::Item).on_drop(Message::Archived);
            let style = Style {
                background: Some(ui.theme().highlight),
                ..panel.clone()
            };
            ui.drop_target(style, archive, |ui| {
                ui.label(format!(
                    "Archive: {}",
                    plural(self.archived.len(), "ticket")
                ));
            });
            let files =
                DropTargetBuilder::new("Drop files", DropKind::Files).on_drop(Message::Files);
            let style = Style {
                background: Some(ui.theme().control),
                ..panel.clone()
            };
            ui.drop_target(style, files, |ui| {
                ui.label(if self.files.is_empty() {
                    "Drop files here".into()
                } else {
                    self.files.join(", ")
                });
            });
        });
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    let node = |id, parent: Option<u64>, label: &str| TreeItem {
        id: ItemId(id),
        parent: parent.map(ItemId),
        label: label.into(),
        ..TreeItem::default()
    };
    let tree = TreeModel::new(vec![
        node(1, None, "Backlog"),
        node(2, Some(1), "Bugs"),
        node(3, Some(2), "Crash on resize"),
        node(4, Some(2), "Slow sort"),
        node(5, Some(1), "Features"),
        node(6, Some(5), "Dark theme"),
        node(7, None, "Done"),
        node(8, Some(7), "Virtual lists"),
    ])?;
    run(
        AppOptions {
            title: "Glassmere / Application workbench".into(),
            size: Size::new(1080.0, 840.0),
            frame_limit: smoke.then_some(4),
            // `scripts/test-inspector.ps1` drives the inspector of a release
            // build of this example, and by default only a debug build has one.
            devtools: true,
            // Opens where it was closed the last time. An application keeps
            // this in its configuration directory; the example uses the
            // temporary one so as to leave nothing behind elsewhere.
            window_state: Some(std::env::temp_dir().join("glassmere-application-window")),
            // Starting it again brings this window forward instead of opening
            // a second one. Smoke runs may overlap, so they each run.
            single_instance: !smoke,
            ..AppOptions::default()
        },
        Application {
            smoke,
            tickets: Tickets::new(50_000),
            list: ListState::default(),
            grid: GridState::default(),
            tree,
            tree_state: ListState::default(),
            archived: Vec::new(),
            linked: Vec::new(),
            files: Vec::new(),
            saves: 0,
            background: 0,
            details: None,
        },
    )?;
    if smoke {
        println!("APPLICATION_SMOKE_OK");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use glassmere_testing::Harness;

    fn application() -> Harness<Application> {
        Harness::app(
            Size::new(1080.0, 840.0),
            Application {
                smoke: false,
                tickets: Tickets::new(100),
                list: ListState::default(),
                grid: GridState::default(),
                tree: TreeModel::new(Vec::new()).expect("an empty tree"),
                tree_state: ListState::default(),
                archived: Vec::new(),
                linked: Vec::new(),
                files: Vec::new(),
                saves: 0,
                background: 0,
                details: None,
            },
        )
    }

    fn ticket(id: u64) -> DragPayload {
        DragPayload::Item {
            domain: "ticket".into(),
            id: ItemId(id),
        }
    }

    #[test]
    fn a_ticket_is_archived_once_by_the_command_and_by_a_drop() {
        let mut harness = application();
        harness.send(Message::List(GridMsg::Select(ItemId(3))));
        harness.send(Message::Archive);
        harness.send(Message::Archive);
        harness.send(Message::Archived(ticket(3)));
        assert_eq!(harness.state().archived, [ItemId(3)]);
        harness.send(Message::Archived(ticket(4)));
        assert_eq!(harness.state().archived, [ItemId(3), ItemId(4)]);
        harness.by_label("Saved 0 times  ·  0 tickets created by the worker  ·  2 archived");
    }

    #[test]
    fn the_archive_command_waits_for_a_ticket_that_is_not_archived() {
        let mut harness = application();
        let disabled = |harness: &Harness<Application>| {
            let command = harness.by_label("Archive selected");
            harness.context().node(command).unwrap().semantics.disabled
        };
        assert!(disabled(&harness), "nothing is selected");
        harness.send(Message::List(GridMsg::Select(ItemId(3))));
        assert!(!disabled(&harness));
        harness.send(Message::Archive);
        assert!(disabled(&harness), "the selected ticket is archived");
        harness.send(Message::List(GridMsg::Select(ItemId(4))));
        assert!(!disabled(&harness));
    }

    #[test]
    fn the_shortcuts_run_the_commands() {
        let mut harness = application();
        harness.press_shortcut(&Shortcut::primary('s'));
        assert_eq!(harness.state().saves, 1);
        harness.send(Message::List(GridMsg::Select(ItemId(3))));
        harness.press(Key::Delete);
        assert_eq!(harness.state().archived, [ItemId(3)]);
    }

    #[test]
    fn a_ticket_is_linked_once() {
        let mut harness = application();
        harness.send(Message::Linked(ticket(3)));
        harness.send(Message::Linked(ticket(3)));
        assert_eq!(harness.state().linked, [ItemId(3)]);
    }
}
