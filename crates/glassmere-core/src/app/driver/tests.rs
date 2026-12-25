//! Unit tests for the parent module, kept in their own file so the module itself stays short.

use super::*;
use crate::{Toast, ToastId};

const GONE: WindowId = WindowId(1);
const KEPT: WindowId = WindowId(2);

/// A driver with what two windows were aimed at or were waiting on: a file
/// dialog and a toast with an action, raised and not yet raised.
fn aimed_at_two_windows() -> AppDriver<u32> {
    let mut driver = AppDriver::<u32>::new(|| true);
    let effects = &mut driver.effects;
    for (number, window) in [(1, GONE), (2, KEPT)] {
        #[cfg(feature = "std")]
        effects.requests.file_busy.push(window);
        effects
            .requests
            .toasts
            .push((window, number, Toast::new("saved")));
        effects.toast_actions.insert(number, Box::new(|_| 0));
        effects
            .toast_messages
            .insert((window, ToastId(number)), Box::new(|_| 0));
    }
    driver
}

#[test]
fn a_window_that_closed_takes_its_dialog_toasts_and_their_actions_with_it() {
    let mut driver = aimed_at_two_windows();
    driver.forget_windows(|window| window == GONE);
    let effects = &driver.effects;
    #[cfg(feature = "std")]
    assert_eq!(
        effects.requests.file_busy,
        [KEPT],
        "the dialog it waited on"
    );
    let toasts: Vec<_> = effects
        .requests
        .toasts
        .iter()
        .map(|toast| toast.0)
        .collect();
    assert_eq!(toasts, [KEPT], "the toasts not yet raised");
    let numbers: Vec<_> = effects.toast_actions.keys().copied().collect();
    assert_eq!(numbers, [2], "what their actions would send");
    let raised: Vec<_> = effects.toast_messages.keys().copied().collect();
    assert_eq!(raised, [(KEPT, ToastId(2))], "what the raised ones send");
}

#[cfg(feature = "std")]
#[test]
fn a_channel_whose_senders_are_gone_is_let_go_once_empty() {
    let mut driver = AppDriver::<u32>::new(|| true);
    let sender = Effects::new(&mut driver.effects).channel(8, |value| value);
    sender.try_send(5).unwrap();
    let kept = Effects::new(&mut driver.effects).channel(8, |value| value);
    drop(sender);
    let mut out = Vec::new();
    driver.deliver(WindowId::MAIN, &mut Context::new(), &mut out);
    assert_eq!(out, [5]);
    assert_eq!(
        driver.effects.channels.len(),
        1,
        "the closed channel stayed"
    );
    drop(kept);
}
