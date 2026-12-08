//! The turn of a host that docs/hosts.md walks through, with the clipboard,
//! the clock and the renderer played by the test.
use glassmere_core::{
    App, AppDriver, Button, Clip, Context, Effects, Event, MonospaceMeasurer, Ui, WindowCommand,
};
use glassmere_scene::{Point, Size};
use std::time::Duration;

#[derive(Clone)]
enum Msg {
    Copy,
    Paste,
    Pasted(Clip),
    Close,
}

#[derive(Default)]
struct Notes {
    pasted: String,
}

impl App for Notes {
    type Message = Msg;

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Copy => effects.copy(Clip::text("copied")),
            Msg::Paste => effects.paste(Msg::Pasted),
            Msg::Pasted(clip) => self.pasted = clip.text,
            Msg::Close => effects.window_command(WindowCommand::Close),
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.keyed("copy", |ui| {
            ui.button(Button::new("Copy").on_click(Msg::Copy))
        });
        ui.keyed("paste", |ui| {
            ui.button(Button::new("Paste").on_click(Msg::Paste));
        });
        ui.keyed("close", |ui| {
            ui.button(Button::new("Close").on_click(Msg::Close))
        });
    }
}

fn click(context: &mut Context, key: &str) {
    let bounds = context.node(context.find(&[key]).unwrap()).unwrap().bounds;
    let at = Point {
        x: bounds.x + 4.0,
        y: bounds.y + 4.0,
    };
    context.event(Event::pointer_moved(at));
    context.event(Event::pointer_down());
    context.event(Event::pointer_up());
}

#[test]
fn a_turn_sets_the_clock_feeds_input_runs_a_frame_and_takes_what_the_view_asked() {
    let size = Size::new(400.0, 300.0);
    let mut app = Notes::default();
    let mut context = Context::new();
    let mut driver = AppDriver::new(|| true);
    let mut clipboard = String::from("from the system");
    let mut painted = Vec::new();
    let mut turn =
        |now: u64, input: &dyn Fn(&mut Context), app: &mut Notes, context: &mut Context| {
            context.set_now(Duration::from_millis(now));
            input(context);
            let stats = driver.frame(app, context, size, &mut MonospaceMeasurer);
            if let Some(clip) = context.take_clip() {
                clipboard = clip.text;
            }
            if context.take_paste_request() {
                context.set_clip(Clip::text(clipboard.clone()));
            }
            let commands = context.take_window_commands();
            if stats.scene_rebuilt {
                painted.push((
                    context.scene().primitives.len(),
                    context.damage_regions().len(),
                ));
            }
            (context.animating(), context.next_wake(), commands.len())
        };

    // The first turn declares the view: there is a scene, and damage to paint.
    let first = turn(0, &|_| {}, &mut app, &mut context);
    assert_eq!(first, (false, None, 0));

    // A copy: the click becomes a message in the turn's batch, and the clip
    // is there to take after it.
    turn(
        10,
        &|context| click(context, "copy"),
        &mut app,
        &mut context,
    );
    // A paste asks, and the host answers with `set_clip`, which asks for a
    // turn of its own, in which `update` hears the clip.
    turn(
        20,
        &|context| click(context, "paste"),
        &mut app,
        &mut context,
    );
    assert!(context.animating(), "the answer asks for another turn");
    turn(30, &|_| {}, &mut app, &mut context);
    assert_eq!(app.pasted, "copied");

    // A window command is taken after the frame that produced it.
    let last = turn(
        40,
        &|context| click(context, "close"),
        &mut app,
        &mut context,
    );
    assert_eq!(last.2, 1);

    // The frames that rebuilt the scene were painted, each with damage.
    assert!(
        painted
            .iter()
            .all(|(primitives, damage)| *primitives > 0 && *damage > 0)
    );
    assert!(painted.len() >= 2);
}
