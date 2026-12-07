//! Pins what the crate-level documentation of `glassmere` says about its
//! example and about the retained tree: the example's buttons do what its
//! comments say, the view runs again only when something it reads may have
//! changed, and a widget declared again keeps its focus, scroll offset and
//! selection while unchanged nodes reuse their paint.
#![expect(
    clippy::let_underscore_must_use,
    reason = "a send fails only when the receiver is gone, and the sender has nothing left to do then"
)]
use glassmere::{
    Action, App, Button, Dirty, Effects, Event, Label, Size, Style, TextEdit, Theme, Toast, Ui,
};
use glassmere_testing::Harness;

#[derive(Clone)]
enum Msg {
    Increase,
    Save,
    Saved(u32),
    Light,
    Name(String),
    Nothing,
}

struct Counter {
    count: u32,
    name: String,
}

impl App for Counter {
    type Message = Msg;

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Increase => self.count += 1,
            Msg::Save => {
                let count = self.count;
                effects.spawn(
                    "save",
                    move |out| {
                        let _ = out.send_blocking(count);
                    },
                    Msg::Saved,
                );
            }
            Msg::Saved(count) => effects.toast(Toast::success(format!("Saved {count}"))),
            Msg::Light => effects.set_theme(Theme::light()),
            Msg::Name(name) => self.name = name,
            Msg::Nothing => {}
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let card = Style::default()
            .padding(16.0)
            .gap(8.0)
            .radius(8.0)
            .background(ui.theme().surface);
        ui.keyed("card", |ui| {
            ui.container(card, |ui| {
                ui.label(Label::new(format!("Count: {}", self.count)));
                ui.row(Style::default().gap(8.0), |ui| {
                    ui.button(Button::new("Increase").on_click(Msg::Increase));
                    ui.button(Button::new("Save").on_click(Msg::Save));
                    ui.button(Button::new("Light theme").on_click(Msg::Light));
                    ui.button(Button::new("Nothing").on_click(Msg::Nothing));
                });
                ui.text_input("Name", &self.name, Msg::Name);
                ui.keyed("list", |ui| {
                    ui.scroll(Style::default().height(glassmere::Length::Px(60.0)), |ui| {
                        for line in 0..30 {
                            ui.keyed(format!("line{line}"), |ui| ui.label(format!("Line {line}")));
                        }
                    });
                });
            });
        });
    }
}

fn harness() -> Harness<Counter> {
    Harness::app(
        Size::new(500.0, 400.0),
        Counter {
            count: 0,
            name: String::new(),
        },
    )
}

#[test]
fn the_example_buttons_do_what_its_comments_say() {
    let mut h = harness();
    let increase = h.by_label("Increase");
    h.click(increase);
    h.by_label("Count: 1");
    // The job's message comes back in a batch of its own, and raises a toast.
    let save = h.by_label("Save");
    h.click(save);
    for _ in 0..200 {
        h.run();
        if h.context().details(h.context().root()).is_some()
            && h.snapshot_tree().contains("\"Saved 1\"")
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    h.find(&["$toasts", "1", "$text"]);
    // The theme the view reads from changes with the switch.
    let before = h.snapshot_scene();
    assert!(
        before.contains("Quad 0.0,0.0 ")
            && before.contains(&format!(
                "#{:02x}{:02x}{:02x}",
                h.context().theme().surface.0,
                h.context().theme().surface.1,
                h.context().theme().surface.2
            ))
    );
    let light = h.by_label("Light theme");
    h.click(light);
    assert_eq!(h.context().theme().name, Theme::light().name);
    let surface = Theme::light().surface;
    assert!(h.snapshot_scene().contains(&format!(
        "#{:02x}{:02x}{:02x}",
        surface.0, surface.1, surface.2
    )));
}

#[test]
fn the_view_runs_again_only_when_something_it_reads_may_have_changed() {
    let mut h = harness();
    let increase = h.by_label("Increase");
    // A pointer move over a node the view did not observe declares nothing.
    assert!(!h.hover(increase).declared);
    // A message does, and only the nodes that changed are painted again.
    let stats = h.click(increase);
    assert!(stats.declared && stats.messages == 1);
    assert!(stats.paint_cache_hits > 0, "{stats:?}");
    assert!(stats.paint_nodes < 12, "{stats:?}");
    // A message that changes nothing the view shows declares it again, and
    // lays nothing out.
    let nothing = h.by_label("Nothing");
    h.action(nothing, Action::Activate);
    let stats = h.run();
    assert!(stats.declared && stats.messages == 1);
    assert_eq!(stats.layout_passes, 0, "{stats:?}");
    assert!(!stats.dirty.contains(Dirty::LAYOUT), "{stats:?}");
}

#[test]
fn a_widget_declared_again_keeps_its_focus_scroll_offset_and_selection() {
    let mut h = harness();
    let name = h.by_label("Name");
    h.focus(name);
    h.type_text("Ada");
    h.event(Event::Text(TextEdit::SelectAll));
    let list = h.find(&["card", "list"]);
    let scroll = h
        .context()
        .node(list)
        .unwrap()
        .scroll
        .expect("a scroll view");
    assert!(scroll.maximum > 100.0);
    h.action(list, Action::ScrollTo(100.0));
    h.run();
    // A message that changes what the view shows declares it again.
    let increase = h.by_label("Increase");
    h.action(increase, Action::Activate);
    let stats = h.run();
    assert!(stats.declared && stats.messages == 1, "{stats:?}");
    assert_eq!(h.state().count, 1);
    assert_eq!(h.context().focused(), Some(name));
    assert_eq!(
        h.context().node(list).unwrap().scroll.unwrap().offset,
        100.0
    );
    // The selection survived: typing replaces all of the name.
    h.focus(name);
    h.type_text("Bo");
    assert_eq!(h.state().name, "Bo");
}
