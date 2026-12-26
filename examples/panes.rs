//! Tabs, panes and overlays: closable tabs with icons, split panes whose
//! dividers drag, a popover, tooltips and menus. `--rtl` mirrors the window.
//! Run it with `cargo run -p glassmere-examples --example panes`.
use glassmere::{
    Align, App, AppOptions, Axis, Button, Color, Command, DirectionChoice, Effects, Icon, Label,
    Length, MenuItem, PopoverOptions, Shortcut, Size, SplitOptions, Style, Tab, TextWrap, Theme,
    Tooltip, TooltipPlacement, Ui, run,
};
use std::time::Duration;

#[derive(Clone)]
enum Msg {
    Select(usize),
    Close(usize),
    Sidebar(f32),
    EditorSplit(f32),
    ToggleShare,
    Share(bool),
    Link(String),
    Menu(usize),
    New,
    Open(String),
}

/// One of the example's SVG icons, drawn in the text colour.
fn icon(svg: &[u8]) -> Icon {
    Icon::new(glassmere::image::decode(svg).expect("the example's icons decode"))
}

/// The editor's context menu, shared by the view and the `Menu` message: a
/// row with an icon, a check item, and rows whose labels line up with them.
/// The icon is decoded once, in `main`: a decode is a new image each time,
/// and a menu with a new image differs from the one before.
fn editor_menu(find: &Icon, wrap: bool) -> [MenuItem; 7] {
    [
        MenuItem::new("Find").icon(find.clone()),
        MenuItem::new("Word wrap").checked(wrap),
        MenuItem::separator(),
        MenuItem::new("Copy"),
        MenuItem::new("Paste"),
        MenuItem::disabled("Cut"),
        MenuItem::new("Delete"),
    ]
}

struct Panes {
    tabs: Vec<Tab>,
    selected: usize,
    sidebar: f32,
    editor_split: f32,
    share: bool,
    link: String,
    last_menu: String,
    closed: u32,
    wrap: bool,
    untitled: u32,
    find_icon: Icon,
}

impl App for Panes {
    type Message = Msg;

    fn update(&mut self, message: Msg, _effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Select(index) => self.selected = index,
            Msg::Close(index) => {
                // Two closes before a frame name the same place.
                if self.tabs.len() > 1 && index < self.tabs.len() {
                    self.tabs.remove(index);
                    self.closed += 1;
                    if index < self.selected {
                        self.selected -= 1;
                    }
                    self.selected = self.selected.min(self.tabs.len() - 1);
                }
            }
            Msg::New => {
                self.untitled += 1;
                self.open(format!("untitled {}", self.untitled));
            }
            Msg::Open(name) => self.open(name),
            Msg::Sidebar(fraction) => self.sidebar = fraction,
            Msg::EditorSplit(fraction) => self.editor_split = fraction,
            Msg::ToggleShare => self.share = !self.share,
            Msg::Share(open) => self.share = open,
            Msg::Link(link) => self.link = link,
            Msg::Menu(choice) => {
                self.last_menu
                    .clone_from(&editor_menu(&self.find_icon, self.wrap)[choice].label);
                if self.last_menu == "Word wrap" {
                    self.wrap = !self.wrap;
                }
            }
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let theme = ui.theme().clone();
        let muted = Style::default()
            .font_size(13.0)
            .foreground(theme.text_muted)
            .wrap(TextWrap::Word)
            .width(Length::Percent(1.0));
        let page = Style::default()
            .width(Length::Percent(1.0))
            .height(Length::Percent(1.0))
            .padding(20.0)
            .gap(12.0);
        let sidebar = SplitOptions {
            min_first: 140.0,
            min_second: 240.0,
            style: Style::default()
                .width(Length::Percent(1.0))
                .height(Length::Px(460.0)),
            ..SplitOptions::default()
        };
        let editor_split = SplitOptions {
            min_first: 120.0,
            min_second: 80.0,
            ..SplitOptions::default()
        };
        ui.scroll(page, |ui| {
            self.toolbar(ui, &muted);
            ui.label(
                Label::new(
                    "Hover the toolbar, the files and the buttons for tooltips, or Tab to a \
                     control and wait. Right-click the editor (or press Shift+F10 while it has \
                     focus) for a context menu. Drag the dividers or focus one and use the \
                     arrow keys.",
                )
                .style(muted),
            );
            ui.tabs_close(
                self.selected,
                &self.tabs,
                Msg::Select,
                Msg::Close,
                |ui, index| {
                    ui.split(
                        self.sidebar,
                        Axis::Horizontal,
                        sidebar.clone(),
                        Msg::Sidebar,
                        |ui| {
                            files(ui);
                        },
                        |ui| {
                            ui.split(
                                self.editor_split,
                                Axis::Vertical,
                                editor_split.clone(),
                                Msg::EditorSplit,
                                |ui| {
                                    self.editor(ui, index, &theme);
                                },
                                |ui| {
                                    output(ui, &theme);
                                },
                            );
                        },
                    );
                },
            );
        });
    }
}

impl Panes {
    /// Shows the tab of this name, making one first if there is none.
    fn open(&mut self, name: String) {
        let found = self.tabs.iter().position(|tab| tab.label == name);
        self.selected = found.unwrap_or_else(|| {
            self.tabs.push(Tab::closable(name));
            self.tabs.len() - 1
        });
    }

    fn toolbar(&self, ui: &mut Ui<'_, Msg>, muted: &Style) {
        let theme = ui.theme();
        // Beside its button, and bare, which takes the style exactly: square
        // corners and no shadow.
        let share_popover = PopoverOptions {
            placement: TooltipPlacement::After,
            width: Length::Px(340.0),
            style: Style::default()
                .background(theme.popup)
                .padding(12.0)
                .border(1.0)
                .border_color(theme.popup_border),
            ..PopoverOptions::bare()
        };
        let toolbar = Style::default()
            .gap(8.0)
            .align_items(Align::Center)
            .wrap_items(true);
        ui.row(toolbar, |ui| {
            // Ctrl+N is its keyboard path, so Tab skips the button; a click
            // still works and leaves focus where it was.
            let new = Command::with_id("new", "New", Some(Shortcut::primary('n')));
            ui.button(
                Button::new("New")
                    .command(&new)
                    .on_click(Msg::New)
                    .style(Style::button().focusable(false)),
            );
            ui.tooltip("Create a new document (Ctrl+N)");
            ui.button("Open…");
            // Shows after 150 ms instead of the usual half second.
            ui.tooltip_with(
                Tooltip::new("Open a document from disk").delay(Duration::from_millis(150)),
            );
            ui.button(Button::new("Share ▾").on_click(Msg::ToggleShare));
            ui.tooltip("Share a link to this document");
            ui.popover(self.share, share_popover.clone(), Msg::Share, |ui| {
                ui.label(Label::new("Share link").style(Style::default().font_weight(700)));
                ui.text_input("Link", &self.link, Msg::Link);
                ui.row(Style::default().gap(8.0), |ui| {
                    ui.button("Copy");
                    ui.button("Email…");
                });
            });
            ui.label(
                Label::new(format!(
                    "Context menu: {}  ·  closed tabs: {}",
                    self.last_menu, self.closed
                ))
                .style(muted.clone()),
            );
        });
    }

    fn editor(&self, ui: &mut Ui<'_, Msg>, index: usize, theme: &Theme) {
        let wrapped = Style::default()
            .wrap(if self.wrap {
                TextWrap::Word
            } else {
                TextWrap::None
            })
            .width(Length::Percent(1.0));
        let editor_area = Style::default()
            .width(Length::Percent(1.0))
            .height(Length::Percent(1.0))
            .padding(12.0)
            .background(theme.surface);
        ui.context_menu(
            &editor_menu(&self.find_icon, self.wrap),
            editor_area.clone(),
            Msg::Menu,
            |ui| {
                ui.label(
                    Label::new(format!(
                        "Editor for tab {index}: right-click anywhere in this area."
                    ))
                    .style(wrapped.clone()),
                );
                ui.button("A focusable control inside the area");
                ui.tooltip_with(
                    Tooltip::new("Above the button, in the accent colour")
                        .placement(TooltipPlacement::Above)
                        .style(
                            Style::default()
                                .background(theme.accent)
                                .foreground(theme.window)
                                .padding(10.0)
                                .radius(10.0)
                                .font_weight(700),
                        ),
                );
            },
        );
    }
}

fn files(ui: &mut Ui<'_, Msg>) {
    let file_list = Style::default()
        .padding(8.0)
        .gap(4.0)
        .width(Length::Percent(1.0));
    let file_button = Style::button()
        .width(Length::Percent(1.0))
        .padding(8.0)
        .background(Color::TRANSPARENT);
    ui.column(file_list.clone(), |ui| {
        ui.label(Label::new("Files").style(Style::default().font_weight(700)));
        for name in ["README.md", "notes.md", "main.rs", "Cargo.toml"] {
            ui.keyed(name, |ui| {
                ui.button(
                    Button::new(name)
                        .style(file_button.clone())
                        .on_click(Msg::Open(name.into())),
                )
            });
            // Beside the list, where it covers nothing in it.
            ui.tooltip_with(
                Tooltip::new(format!("Open {name} in a new tab"))
                    .placement(TooltipPlacement::After),
            );
        }
    });
}

fn output(ui: &mut Ui<'_, Msg>, theme: &Theme) {
    let output_panel = Style::default().padding(12.0).width(Length::Percent(1.0));
    ui.column(output_panel.clone(), |ui| {
        ui.label(
            Label::new("Output panel · drag the divider above").style(
                Style::default()
                    .font_size(13.0)
                    .foreground(theme.text_muted),
            ),
        );
        ui.button("Clear");
        ui.tooltip_with(
            Tooltip::new("Before the button: on its start side")
                .placement(TooltipPlacement::Before),
        );
    });
}

/// The window the example opens in.
const SIZE: Size = Size::new(960.0, 720.0);

/// The example as it starts, with the share popover showing when `open`.
fn app(open: bool) -> Panes {
    Panes {
        tabs: vec![
            Tab::new("Overview").icon(icon(include_bytes!("assets/sliders.svg"))),
            Tab::closable("notes.md"),
            Tab::closable("main.rs"),
        ],
        selected: 0,
        sidebar: 0.28,
        editor_split: 0.65,
        share: open,
        link: String::from("https://example.test/doc/42"),
        last_menu: String::from("none"),
        closed: 0,
        wrap: true,
        untitled: 0,
        find_icon: icon(include_bytes!("assets/search.svg")),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    // `--rtl` mirrors the window as a right-to-left locale would.
    let direction = if std::env::args().any(|arg| arg == "--rtl") {
        DirectionChoice::Rtl
    } else {
        DirectionChoice::Auto
    };
    let open = std::env::args().any(|arg| arg == "--open");
    run(
        AppOptions {
            title: "Glassmere / Tabs, panes and overlays".into(),
            size: SIZE,
            frame_limit: smoke.then_some(3),
            direction,
            ..AppOptions::default()
        },
        app(open),
    )?;
    Ok(())
}

#[cfg(test)]
#[path = "tests/reachable/mod.rs"]
#[allow(dead_code, reason = "not every helper is used here")]
mod reachable;

#[cfg(test)]
mod tests {
    use super::*;
    use glassmere::Action;
    use glassmere_testing::Harness;

    fn panes(size: Size) -> Harness<Panes> {
        let mut harness = Harness::app(size, app(false));
        harness.run();
        harness
    }

    #[test]
    fn closing_a_tab_before_the_selected_one_keeps_it_selected() {
        let mut harness = panes(SIZE);
        harness.app_mut().tabs.push(Tab::closable("lib.rs"));
        harness.send(Msg::Select(2));
        harness.send(Msg::Close(1));
        let app = harness.state();
        assert_eq!(app.tabs[app.selected].label, "main.rs");
    }

    /// Both presses name the tab by the place it had when the view last ran.
    #[test]
    fn the_last_tab_closed_twice_before_a_frame_closes_once() {
        let mut harness = panes(SIZE);
        let last = harness.by_label("Close main.rs");
        harness.action(last, Action::Activate);
        harness.action(last, Action::Activate);
        harness.run();
        assert_eq!(harness.state().tabs.len(), 2);
    }

    #[test]
    fn new_and_the_files_open_tabs() {
        let mut harness = panes(SIZE);
        harness.press_shortcut(&Shortcut::primary('n'));
        harness.click(harness.by_label("New"));
        assert_eq!(harness.state().tabs.len(), 5);
        assert_eq!(harness.state().selected, 4);
        harness.click(harness.by_label("README.md"));
        let app = harness.state();
        assert_eq!(app.tabs[app.selected].label, "README.md");
        assert_eq!(app.tabs.len(), 6);
        // A file that is open already is shown, not opened again.
        harness.send(Msg::Open("main.rs".into()));
        assert_eq!(harness.state().tabs.len(), 6);
        assert_eq!(harness.state().selected, 2);
    }

    #[test]
    fn a_small_window_scrolls_to_the_whole_page() {
        let harness = panes(Size::new(480.0, 360.0));
        assert_eq!(
            reachable::out_of_reach(harness.context()),
            Vec::<String>::new()
        );
    }

    #[test]
    fn word_wrap_in_the_menu_wraps_the_editors_text() {
        let mut harness = panes(Size::new(480.0, 640.0));
        let height = |harness: &Harness<Panes>| {
            harness
                .bounds(harness.by_label("Editor for tab 0: right-click anywhere in this area."))
                .height
        };
        let wrapped = height(&harness);
        harness.app_mut().wrap = false;
        harness.run();
        assert!(
            height(&harness) < wrapped,
            "{} of {wrapped}",
            height(&harness)
        );
    }
}
