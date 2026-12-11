//! The loop of `examples/embedded-firmware` on a board whose finger changes between
//! two reads of the touch controller, and the thermostat's temperatures.
use embedded_firmware::{Board, HEIGHT, Message, Thermostat, WIDTH, run};
use glassmere::Size;
use glassmere::embedded::Rgb565;
use glassmere_testing::Harness;
use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::rc::Rc;
use std::time::Duration;

/// The thermostat's "+" button, in panel pixels.
const PLUS: (u16, u16) = (295, 84);
const TURNS: usize = 40;
/// What the controller reports at the first read of a turn and at any later one.
const ON: [bool; 2] = [true, true];
const OFF: [bool; 2] = [false, false];

/// What `run` did, which the test reads after the loop is left.
struct Log {
    touch_reads: usize,
    turns: usize,
    screen: Vec<Rgb565>,
}

/// A board with a finger on the "+" button as the script says, for each turn. A turn
/// ends at `temperature`, which the loop calls once.
struct Finger {
    script: Vec<[bool; 2]>,
    reads_this_turn: usize,
    log: Rc<RefCell<Log>>,
}

/// Leaves `run`, which does not return.
struct Stop;

impl Board for Finger {
    fn now(&mut self) -> Duration {
        Duration::from_millis(16 * self.log.borrow().turns as u64)
    }

    fn touch(&mut self) -> Option<(u16, u16)> {
        let mut log = self.log.borrow_mut();
        log.touch_reads += 1;
        let down = self.script[log.turns][self.reads_this_turn.min(1)];
        self.reads_this_turn += 1;
        down.then_some(PLUS)
    }

    fn temperature(&mut self) -> Option<i32> {
        let mut log = self.log.borrow_mut();
        log.turns += 1;
        self.reads_this_turn = 0;
        if log.turns == self.script.len() {
            resume_unwind(Box::new(Stop));
        }
        None
    }

    fn flush(&mut self, x: u16, y: u16, width: u16, pixels: &[Rgb565]) {
        let mut log = self.log.borrow_mut();
        for (row, line) in pixels.chunks(usize::from(width)).enumerate() {
            let start = (usize::from(y) + row) * WIDTH as usize + usize::from(x);
            log.screen[start..start + line.len()].copy_from_slice(line);
        }
    }

    fn sleep(&mut self, _: Option<Duration>) {}
}

/// Runs the firmware's loop for `TURNS` turns, the first of them with no finger and
/// then `gesture`, and returns what it did.
fn firmware(gesture: &[[bool; 2]]) -> Log {
    let mut script = vec![OFF];
    script.extend_from_slice(gesture);
    script.resize(TURNS, OFF);
    let log = Rc::new(RefCell::new(Log {
        touch_reads: 0,
        turns: 0,
        screen: vec![Rgb565::default(); (WIDTH * HEIGHT) as usize],
    }));
    let board = Finger {
        script,
        reads_this_turn: 0,
        log: log.clone(),
    };
    let ended = catch_unwind(AssertUnwindSafe(move || {
        run(board);
    }));
    assert!(
        ended.unwrap_err().is::<Stop>(),
        "the loop ended for another reason"
    );
    Rc::try_unwrap(log).ok().unwrap().into_inner()
}

#[test]
fn the_touch_controller_is_read_once_per_turn() {
    let log = firmware(&[ON, ON, ON]);
    assert_eq!(log.touch_reads, TURNS);
}

#[test]
fn a_lift_between_two_reads_still_ends_the_tap() {
    let idle = firmware(&[]).screen;
    let tapped = firmware(&[ON, ON, ON]).screen;
    assert_ne!(tapped, idle, "a tap shows");
    // The finger is gone at the second read of turn 3, which the loop does not make.
    assert!(firmware(&[ON, ON, [true, false]]).screen == tapped);
}

#[test]
fn a_touch_between_two_reads_still_starts_the_tap() {
    let tapped = firmware(&[OFF, ON, ON]).screen;
    // The finger lands at the second read of turn 1, which the loop does not make.
    assert!(firmware(&[[false, true], ON, ON]).screen == tapped);
}

#[test]
fn a_negative_temperature_is_written_with_one_sign() {
    for (tenths, text) in [
        (204, "20.4 °C"),
        (0, "0.0 °C"),
        (-5, "-0.5 °C"),
        (-12, "-1.2 °C"),
        (-100, "-10.0 °C"),
    ] {
        let size = Size::new(WIDTH as f32, HEIGHT as f32);
        let mut harness = Harness::app(size, Thermostat::default());
        harness.send(Message::Measured(tenths));
        harness.by_label(text);
    }
}
