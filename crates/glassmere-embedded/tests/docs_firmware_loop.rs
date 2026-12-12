//! Compiles and runs the firmware loop shown in `docs/embedded.md` against
//! stand-ins for the hardware, and checks what that page says `EmbeddedUi`
//! reports: the whole screen as damage at first, none after `presented`.
use core::time::Duration;
use glassmere_core::{App, Button, Effects, Label, Ui};
use glassmere_embedded::{EmbeddedUi, Framebuffer, Rgb565};

#[derive(Default)]
struct Thermostat {
    measured: i32,
}

#[derive(Clone)]
enum Message {
    Warmer,
    Measured(i32),
}

impl App for Thermostat {
    type Message = Message;

    fn update(&mut self, message: Message, _: &mut Effects<'_, Message>) {
        match message {
            Message::Warmer => self.measured += 1,
            Message::Measured(tenths) => self.measured = tenths,
        }
    }

    fn view(&self, ui: &mut Ui<'_, Message>) {
        ui.label(Label::new(format!("{}", self.measured)));
        ui.button(Button::new("+").on_click(Message::Warmer));
    }
}

struct Touch(Vec<Option<(f32, f32)>>);
impl Touch {
    fn read(&mut self) -> Option<(f32, f32)> {
        self.0.remove(0)
    }
}
struct Sensor(Vec<Option<i32>>);
impl Sensor {
    fn poll(&mut self) -> Option<i32> {
        self.0.remove(0)
    }
}
struct Timer(u64);
impl Timer {
    fn now(&mut self) -> Duration {
        self.0 += 16;
        Duration::from_millis(self.0)
    }
}
#[derive(Default)]
struct Panel(Vec<(i32, i32)>);
impl Panel {
    fn send(&mut self, x: i32, y: i32, pixels: &[Rgb565]) {
        assert!(
            y + (pixels.len() / 320) as i32 <= 240,
            "a band past the panel"
        );
        self.0.push((x, y));
    }
}

/// The loop of the page, with `loop` bounded to four turns and the sleep
/// recorded.
#[test]
fn the_loop_on_the_page_runs() {
    // The button "+" is the 33 by 42 box under the label.
    let mut touch = Touch(vec![None, Some((20.0, 50.0)), Some((20.0, 50.0)), None]);
    let mut sensor = Sensor(vec![Some(200), None, None, None]);
    let mut timer = Timer(0);
    let mut panel = Panel::default();
    let mut slept = 0;
    let sleep_until = |_: Option<Duration>| slept += 1;
    let mut sleep_until = sleep_until;

    let mut ui = EmbeddedUi::new(Thermostat::default(), 320, 240);
    assert_eq!(ui.damage().len(), 1);
    assert_eq!(
        (ui.damage()[0].width, ui.damage()[0].height),
        (320.0, 240.0)
    );
    let mut band = [Rgb565::default(); 320 * 24];
    let mut pressed = false;
    for _ in 0..4 {
        let touched = touch.read();
        match (touched, pressed) {
            (Some((x, y)), false) => ui.press(x, y),
            (Some((x, y)), true) => ui.drag(x, y),
            (None, true) => ui.release(),
            (None, false) => {}
        }
        pressed = touched.is_some();
        if let Some(reading) = sensor.poll() {
            ui.send(Message::Measured(reading));
        }

        if ui.update(timer.now()) {
            for damage in ui.damage().to_vec() {
                let bottom = ((damage.y + damage.height) as i32 + 1).min(240);
                for y in (damage.y as i32..bottom).step_by(24) {
                    let rows = 24.min(240 - y) as u32;
                    let mut frame = Framebuffer::new(&mut band, 320, rows).at(0, y);
                    ui.render(&mut frame);
                    panel.send(0, y, &band[..320 * rows as usize]);
                }
            }
            ui.presented();
            assert!(ui.damage().is_empty());
        }
        if !ui.animating() {
            sleep_until(ui.next_wake());
        }
    }
    assert!(!panel.0.is_empty());
    assert_eq!(panel.0[0], (0, 0));
    // The sensor said 200, then the touch pressed, dragged and released on the
    // button: one more.
    assert_eq!(ui.app().measured, 201);
    assert!(slept > 0);
}

fn painted(transform: glassmere_scene::Affine) -> Vec<Rgb565> {
    use glassmere_scene::{Color, Primitive, Rect, Scene, Size};
    let scene = Scene {
        size: Size::new(40.0, 20.0),
        primitives: vec![
            Primitive::PushLayer {
                bounds: Rect {
                    x: 0.0,
                    y: 0.0,
                    width: 40.0,
                    height: 20.0,
                },
                opacity: 1.0,
                transform,
            },
            Primitive::Quad {
                rect: Rect {
                    x: 0.0,
                    y: 0.0,
                    width: 8.0,
                    height: 8.0,
                },
                color: Color(255, 0, 0, 255),
                radius: 0.0,
            },
            Primitive::PopLayer,
        ],
    };
    let mut pixels = vec![Rgb565::default(); 40 * 20];
    glassmere_embedded::EmbeddedRenderer::default().render(
        &scene,
        &mut Framebuffer::new(&mut pixels, 40, 20),
        Some(Color(0, 0, 0, 255)),
    );
    pixels
}

/// A layer whose transform is only a move is moved. One with any scale in it
/// is not moved at all, its translation included.
#[test]
fn a_layer_is_moved_only_by_a_pure_translation() {
    use glassmere_scene::Affine;
    let still = painted(Affine::IDENTITY);
    let moved = painted(Affine::translate(10.0, 0.0));
    let scaled = painted(Affine::scale(2.0, 2.0).then(Affine::translate(10.0, 0.0)));
    assert_ne!(still, moved);
    assert_eq!(still, scaled);
}

struct Counted {
    declared: std::cell::Cell<usize>,
    taps: usize,
}

impl App for Counted {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Effects<'_, ()>) {
        self.taps += 1;
    }

    fn view(&self, ui: &mut Ui<'_, ()>) {
        self.declared.set(self.declared.get() + 1);
        ui.button(Button::new("Tap").on_click(()));
    }
}

/// `update` declares the view when something changed and not otherwise.
#[test]
fn the_view_is_declared_only_when_something_changed() {
    let mut ui = EmbeddedUi::new(
        Counted {
            declared: std::cell::Cell::new(0),
            taps: 0,
        },
        320,
        240,
    );
    assert!(ui.update(Duration::ZERO));
    let first = ui.app().declared.get();
    assert!(first >= 1);
    ui.presented();
    for turn in 1..4 {
        assert!(!ui.update(Duration::from_millis(16 * turn)));
    }
    assert_eq!(ui.app().declared.get(), first, "nothing changed");
    ui.send(());
    ui.update(Duration::from_millis(100));
    assert_eq!(ui.app().taps, 1);
    assert!(ui.app().declared.get() > first);
}
