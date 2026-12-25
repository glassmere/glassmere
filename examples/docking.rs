//! Docking: panels as tabs in a layout that is dragged, split and floated into
//! windows of their own, and saved to a file for the next run; `--reset`
//! starts from the default layout.
//! Run it with `cargo run -p glassmere-examples --example docking`.
use glassmere::UiWidgets;
use glassmere::{
    App, AppOptions, AreaBuilder, Button, DockAction, DockLayout, DockNode, DockOptions, DockPanel,
    DockTabs, DockTarget, DockWindowId, Effects, EventArea, Label, Length, Size, Style, TextInput,
    TextWrap, Ui, UiEvent, WindowId, WindowRequest, run,
};
use std::path::PathBuf;

#[derive(Clone)]
enum Msg {
    Dock(DockAction),
    /// The pointer went down (true) or up (false) inside the dock.
    Held(bool),
    Reset,
    ShowAll,
    Notes(String),
    Wrap(bool),
}

struct Docking {
    layout: DockLayout,
    notes: String,
    wrap: bool,
    saves: u32,
    save_to: Option<PathBuf>,
    /// Whether the pointer is down in the dock: a divider or float being
    /// dragged changes the layout on every move, and it is saved on release.
    held: bool,
    /// A change made while `held`, not saved yet.
    unsaved: bool,
    /// Why the last save failed, until one succeeds.
    save_error: Option<String>,
    /// The OS window shown for each detached dock window of the layout.
    windows: Vec<(DockWindowId, WindowId)>,
}

fn default_layout() -> DockLayout {
    DockLayout::new(DockNode::row(
        0.22,
        DockNode::tabs(["files", "search", "outline", "history", "tasks"]),
        DockNode::row(
            0.72,
            DockNode::column(
                0.7,
                DockNode::tabs(["editor", "preview"]),
                DockNode::tabs(["output", "problems"]),
            ),
            DockNode::tabs(["inspector"]),
        ),
    ))
}

fn panels() -> Vec<DockPanel> {
    vec![
        DockPanel::pinned("editor", "Editor"),
        DockPanel::new("files", "Files"),
        DockPanel::new("search", "Search"),
        DockPanel::new("outline", "Outline"),
        DockPanel::new("history", "History"),
        DockPanel::new("tasks", "Tasks"),
        DockPanel::new("preview", "Preview"),
        DockPanel::new("output", "Output"),
        DockPanel::new("problems", "Problems"),
        DockPanel::new("inspector", "Inspector"),
    ]
}

/// The first group of a tree, where `DockLayout::show` adds a panel.
fn first_group(node: &DockNode) -> Option<&DockTabs> {
    match node {
        DockNode::Tabs(tabs) => Some(tabs),
        DockNode::Split { first, .. } => first_group(first),
        _ => None,
    }
}

impl Docking {
    fn new(layout: DockLayout, save_to: Option<PathBuf>) -> Self {
        Self {
            layout,
            notes: String::from("Docking keeps this text while panels move."),
            wrap: true,
            saves: 0,
            save_to,
            held: false,
            unsaved: false,
            save_error: None,
            windows: Vec::new(),
        }
    }

    /// Adds the panels the layout does not have, each group keeping the tab
    /// it shows.
    fn show_all(&mut self) {
        let shown = self
            .layout
            .root
            .as_ref()
            .and_then(first_group)
            .and_then(|tabs| tabs.panels.get(tabs.active).cloned());
        for panel in panels() {
            if !self.layout.contains(&panel.id) {
                self.layout.show(&panel.id);
            }
        }
        if let Some(shown) = shown {
            self.layout.activate(&shown);
        }
    }

    fn panel(&self, ui: &mut Ui<'_, Msg>, id: &str) {
        let muted = ui.theme().text_muted;
        let wrap = if self.wrap {
            TextWrap::Word
        } else {
            TextWrap::None
        };
        let text = |body: &str| {
            (
                body.to_owned(),
                Style::default()
                    .wrap(wrap)
                    .width(Length::Percent(1.0))
                    .foreground(muted),
            )
        };
        match id {
            "editor" => {
                ui.label("Notes");
                ui.text_input(
                    TextInput::new("Notes").style(
                        Style::button()
                            .width(Length::Percent(1.0))
                            .height(Length::Px(44.0)),
                    ),
                    &self.notes,
                    Msg::Notes,
                );
                let (body, style) = text(
                    "Drag a tab onto a drop indicator, another tab strip or empty space. \
                     Right-click a tab, press Shift+F10 on it or use the ▾ button for the same moves.",
                );
                ui.label(Label::new(body).style(style));
            }
            "files" => {
                for name in ["Cargo.toml", "README.md", "src/main.rs", "src/lib.rs"] {
                    ui.keyed(name, |ui| ui.button(name));
                }
            }
            "inspector" => {
                ui.checkbox("Wrap long lines", self.wrap, Msg::Wrap);
                let times = if self.saves == 1 { "time" } else { "times" };
                ui.label(format!("Layout saved {} {times}", self.saves));
                if let Some(error) = &self.save_error {
                    ui.label(format!("The last save failed: {error}"));
                }
            }
            other => {
                let (body, style) = text(&format!("The {other} panel."));
                ui.label(Label::new(body).style(style));
            }
        }
    }

    fn options() -> DockOptions {
        DockOptions {
            native_windows: true,
            ..DockOptions::default()
        }
    }

    /// Saves a changed layout, and opens and closes the OS windows to match
    /// the layout's detached ones. Windows closed here are not reported back
    /// through `window_closed`.
    fn layout_changed(&mut self, effects: &mut Effects<'_, Msg>) {
        if self.held {
            self.unsaved = true;
        } else {
            self.save();
        }
        self.sync_windows(effects);
    }

    fn save(&mut self) {
        self.unsaved = false;
        if let Some(path) = &self.save_to {
            match std::fs::write(path, self.layout.to_text()) {
                Ok(()) => {
                    self.saves += 1;
                    self.save_error = None;
                }
                Err(error) => self.save_error = Some(error.to_string()),
            }
        }
    }

    fn sync_windows(&mut self, effects: &mut Effects<'_, Msg>) {
        let layout = &self.layout;
        self.windows.retain(|(id, window)| {
            let keep = layout.window(*id).is_some();
            if !keep {
                effects.close_window(*window);
            }
            keep
        });
        for dock in &self.layout.windows {
            if self.windows.iter().any(|(id, _)| *id == dock.id) {
                continue;
            }
            let window = effects.open_window(WindowRequest {
                title: "Glassmere / Docking (detached)".into(),
                size: Some(Size::new(dock.width, dock.height)),
                modal_owner: None,
            });
            self.windows.push((dock.id, window));
        }
    }
}

impl App for Docking {
    type Message = Msg;

    fn init(&mut self, effects: &mut Effects<'_, Msg>) {
        self.sync_windows(effects);
    }

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        let changed = match message {
            Msg::Dock(action) => self.layout.apply(action),
            Msg::Held(held) => {
                self.held = held;
                if !held && self.unsaved {
                    self.save();
                }
                false
            }
            Msg::Reset => {
                self.layout = default_layout();
                true
            }
            Msg::ShowAll => {
                self.show_all();
                true
            }
            Msg::Notes(notes) => {
                self.notes = notes;
                false
            }
            Msg::Wrap(wrap) => {
                self.wrap = wrap;
                false
            }
        };
        if changed {
            self.layout_changed(effects);
        }
    }

    // Closing a detached window returns its panels to the main window.
    fn window_closed(&mut self, window: WindowId, effects: &mut Effects<'_, Msg>) {
        let Some(at) = self.windows.iter().position(|(_, shown)| *shown == window) else {
            return;
        };
        let (id, _) = self.windows.remove(at);
        if self.layout.redock(id) {
            self.layout_changed(effects);
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let page = Style::default()
            .width(Length::Percent(1.0))
            .height(Length::Percent(1.0))
            .padding(12.0)
            .gap(8.0);
        ui.column(page, |ui| {
            ui.row(Style::default().gap(8.0), |ui| {
                ui.button(Button::new("Reset layout").on_click(Msg::Reset));
                ui.button(Button::new("Show all panels").on_click(Msg::ShowAll));
            });
            // Sees the presses and releases before the dock does, to save
            // a drag's layout once, when it is let go.
            let watch = EventArea {
                capture: true,
                ..EventArea::pointer()
            };
            ui.event_area(
                Style::default()
                    .width(Length::Percent(1.0))
                    .grow(1.0)
                    .shrink(1.0),
                AreaBuilder::new(watch).on_event(|event| match event {
                    UiEvent::PointerDown { .. } => Some(Msg::Held(true)),
                    UiEvent::PointerUp { .. } => Some(Msg::Held(false)),
                    _ => None,
                }),
                |ui| {
                    ui.dock(
                        &self.layout,
                        &panels(),
                        Self::options(),
                        Msg::Dock,
                        |ui, id| self.panel(ui, id),
                    );
                },
            );
        });
    }

    fn view_window(&self, window: WindowId, ui: &mut Ui<'_, Msg>) {
        let Some((id, _)) = self.windows.iter().find(|(_, shown)| *shown == window) else {
            return;
        };
        ui.dock_window(
            &self.layout,
            *id,
            &panels(),
            Self::options(),
            Msg::Dock,
            |ui, panel| self.panel(ui, panel),
        );
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    let reset = std::env::args().any(|arg| arg == "--reset");
    let open = std::env::args().any(|arg| arg == "--open");
    let path = std::env::temp_dir().join("glassmere-docking.layout");
    let mut layout = std::fs::read_to_string(&path)
        .ok()
        .filter(|_| !reset && !smoke && !open)
        .and_then(|text| DockLayout::parse(&text).ok())
        .unwrap_or_else(default_layout);
    if open {
        layout.move_panel(
            "preview",
            DockTarget::Float {
                x: 300.0,
                y: 140.0,
                width: 320.0,
                height: 220.0,
            },
        );
    }
    run(
        AppOptions {
            title: "Glassmere / Docking".into(),
            size: Size::new(1100.0, 760.0),
            frame_limit: smoke.then_some(3),
            ..AppOptions::default()
        },
        Docking::new(layout, (!smoke && !open).then_some(path)),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use glassmere::{Event, Key, NodeId, Point, Role};
    use glassmere_testing::Harness;

    /// The layout file a test saves to, removed when the test ends.
    struct LayoutFile(PathBuf);

    impl Drop for LayoutFile {
        fn drop(&mut self) {
            // A test that saves nothing leaves no file to remove.
            std::fs::remove_file(&self.0).ok();
        }
    }

    fn docking(name: &str) -> (Harness<Docking>, LayoutFile) {
        let path = std::env::temp_dir().join(format!(
            "glassmere-docking-test-{name}-{}.layout",
            std::process::id()
        ));
        let harness = Harness::app(
            Size::new(1100.0, 760.0),
            Docking::new(default_layout(), Some(path.clone())),
        );
        (harness, LayoutFile(path))
    }

    /// The splitters, the outermost first.
    fn splitters(harness: &Harness<Docking>) -> Vec<NodeId> {
        harness
            .context()
            .snapshots()
            .into_iter()
            .filter(|node| node.semantics.role == Role::Splitter)
            .map(|node| node.id)
            .collect()
    }

    /// The active panel of each group, in the layout's order.
    fn selected(layout: &DockLayout) -> Vec<String> {
        fn walk(node: &DockNode, out: &mut Vec<String>) {
            match node {
                DockNode::Tabs(tabs) => out.push(tabs.panels[tabs.active].clone()),
                DockNode::Split { first, second, .. } => {
                    walk(first, out);
                    walk(second, out);
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        walk(layout.root.as_ref().unwrap(), &mut out);
        out
    }

    #[test]
    fn a_divider_drag_saves_the_layout_once_when_let_go() {
        let (mut harness, _file) = docking("drag");
        let divider = splitters(&harness)[0];
        let start = harness.center(divider);
        harness.event(Event::pointer_moved(start));
        harness.event(Event::pointer_down());
        harness.run();
        for step in 1..=12 {
            harness.event(Event::pointer_moved(Point {
                x: start.x + 5.0 * step as f32,
                y: start.y,
            }));
            harness.run();
        }
        assert_eq!(harness.state().saves, 0, "nothing is saved mid-drag");
        harness.event(Event::pointer_up());
        harness.run();
        assert_eq!(harness.state().saves, 1);
        assert!(
            harness.center(divider).x > start.x + 50.0,
            "the divider moved"
        );
    }

    #[test]
    fn each_arrow_key_moves_a_divider_by_the_same_step_and_saves() {
        let (mut harness, _file) = docking("keys");
        let divider = splitters(&harness)[0];
        harness.focus(divider);
        let mut x = harness.bounds(divider).x;
        for press in 1..=6 {
            harness.press(Key::ArrowRight);
            let moved = harness.bounds(divider).x;
            assert!(
                (moved - x - 10.0).abs() < 0.01,
                "press {press} moves {}",
                moved - x
            );
            assert_eq!(harness.state().saves, press);
            x = moved;
        }
    }

    #[test]
    fn show_all_panels_restores_closed_panels_and_keeps_the_selected_tabs() {
        let (mut harness, _file) = docking("show-all");
        for action in [
            DockAction::Select("outline".into()),
            DockAction::Select("problems".into()),
            DockAction::Close("search".into()),
            DockAction::Close("preview".into()),
        ] {
            harness.send(Msg::Dock(action));
        }
        let before = selected(&harness.state().layout);
        assert_eq!(before, ["outline", "editor", "problems", "inspector"]);
        harness.send(Msg::ShowAll);
        let layout = &harness.state().layout;
        assert!(layout.contains("search") && layout.contains("preview"));
        assert_eq!(selected(layout), before);
    }

    #[test]
    fn unchecking_wrap_long_lines_stops_the_panels_wrapping() {
        let (mut harness, _file) = docking("wrap");
        let height = |harness: &Harness<Docking>| {
            let hint = harness
                .context()
                .snapshots()
                .into_iter()
                .find(|node| node.semantics.label.starts_with("Drag a tab"))
                .expect("the editor's hint");
            hint.bounds.height
        };
        let wrapped = height(&harness);
        harness.send(Msg::Wrap(false));
        assert!(
            height(&harness) < wrapped,
            "{} of {wrapped}",
            height(&harness)
        );
    }
}
