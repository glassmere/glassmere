//! Whether a window skips animations: the application's own option, the
//! switch that says whether the system is followed, and how the system's
//! answer is taken into a `Context`. The probe that asks the system is
//! `system_motion`; this is what the host does with its answer.

use crate::{system_motion, wakeup::WakeHandle};
use glassmere_core::Context;
use std::{
    ffi::OsStr,
    sync::atomic::{AtomicBool, Ordering},
};

/// Whether windows follow the system's reduced-motion preference, see
/// [`follow_system_reduced_motion`](crate::follow_system_reduced_motion).
pub(crate) static FOLLOW_SYSTEM_MOTION: AtomicBool = AtomicBool::new(true);

/// The environment variable that, set to exactly this, keeps the system's
/// reduced-motion preference from being asked or applied.
pub(crate) const SYSTEM_MOTION_VARIABLE: &str = "GLASSMERE_SYSTEM_MOTION";

/// Whether `value`, the content of `GLASSMERE_SYSTEM_MOTION`, switches the
/// system's preference off. Only `off` does.
pub(crate) fn system_motion_switched_off(value: Option<&OsStr>) -> bool {
    value == Some(OsStr::new("off"))
}

/// Whether the system's preference is followed: `following` is the setting of
/// [`follow_system_reduced_motion`](crate::follow_system_reduced_motion) and
/// `variable` the environment variable.
fn system_motion_followed(following: bool, variable: Option<&OsStr>) -> bool {
    following && !system_motion_switched_off(variable)
}

/// Whether asking the system can change what a window does: not when the
/// application already asks for reduced motion, and not when the system is
/// not followed.
pub(crate) fn probe_wanted(app: bool, following: bool) -> bool {
    !app && following
}

/// `probe_wanted` for the setting `following` and the environment `variable`,
/// as `apply_system_motion` takes the answer.
fn should_probe(app: bool, following: bool, variable: Option<&OsStr>) -> bool {
    probe_wanted(app, system_motion_followed(following, variable))
}

/// Asks the system in the background for a window whose option is `app`,
/// unless that cannot matter.
pub(crate) fn probe_system_motion(wake: &WakeHandle, app: bool) {
    if should_probe(
        app,
        FOLLOW_SYSTEM_MOTION.load(Ordering::Relaxed),
        std::env::var_os(SYSTEM_MOTION_VARIABLE).as_deref(),
    ) {
        system_motion::refresh(wake);
    }
}

/// The system's answer when it is followed, and no answer when it is not.
/// `read` is not called then, so that nothing is asked of the system.
fn system_answer(
    followed: bool,
    read: impl FnOnce() -> (usize, Option<bool>),
) -> (usize, Option<bool>) {
    if followed { read() } else { (0, None) }
}

/// Whether animations are skipped: the application asked for it, or the
/// system did. An application cannot turn motion on against the system.
fn resolve_reduced_motion(app: bool, system: Option<bool>) -> bool {
    app || system.unwrap_or(false)
}

/// Takes the system's current preference into `context`, with the
/// application's own option on top, and notes in `seen` which answer that was,
/// so that a later change of the answer is noticed. It takes the fields and
/// not `self` because its callers hold a borrow of the window state, as
/// `check_families` does.
pub(crate) fn apply_system_motion(context: &mut Context, seen: &mut usize, app: bool) {
    let followed = system_motion_followed(
        FOLLOW_SYSTEM_MOTION.load(Ordering::Relaxed),
        std::env::var_os(SYSTEM_MOTION_VARIABLE).as_deref(),
    );
    apply_answer(context, seen, app, followed, system_motion::snapshot);
}

/// `apply_system_motion` for a preference that is `followed` or not, and the
/// answer that `read` gives.
fn apply_answer(
    context: &mut Context,
    seen: &mut usize,
    app: bool,
    followed: bool,
    read: impl FnOnce() -> (usize, Option<bool>),
) {
    take_system_motion(context, seen, app, system_answer(followed, read));
}

/// `apply_system_motion` for the answer `snapshot` pairs with its generation.
fn take_system_motion(
    context: &mut Context,
    seen: &mut usize,
    app: bool,
    (generation, system): (usize, Option<bool>),
) {
    *seen = generation;
    context.set_reduced_motion(resolve_reduced_motion(app, system));
}

/// Takes the system's answer again when it is not the one `seen` stands for.
pub(crate) fn follow_system_motion(context: &mut Context, seen: &mut usize, app: bool) {
    if system_motion::generation() != *seen {
        apply_system_motion(context, seen, app);
    }
}

#[cfg(test)]
mod reduced_motion_tests {
    use super::{
        FOLLOW_SYSTEM_MOTION, apply_answer, follow_system_motion, probe_wanted,
        resolve_reduced_motion, should_probe, system_answer, system_motion, system_motion_followed,
        system_motion_switched_off, take_system_motion,
    };
    use crate::follow_system_reduced_motion;
    use glassmere_core::{Context, MonospaceMeasurer};
    use glassmere_scene::Size;
    use glassmere_widgets::{Spinner, UiWidgets};
    use std::{ffi::OsStr, sync::atomic::Ordering};

    #[test]
    fn the_application_forces_it_and_the_system_adds_to_it() {
        assert!(!resolve_reduced_motion(false, None));
        assert!(!resolve_reduced_motion(false, Some(false)));
        assert!(resolve_reduced_motion(false, Some(true)));
        assert!(resolve_reduced_motion(true, None));
        assert!(resolve_reduced_motion(true, Some(false)));
        assert!(resolve_reduced_motion(true, Some(true)));
    }

    #[test]
    fn the_system_is_asked_only_where_it_can_matter() {
        for app in [false, true] {
            for following in [false, true] {
                assert_eq!(probe_wanted(app, following), !app && following);
            }
        }
    }

    #[test]
    fn the_system_is_not_asked_when_the_variable_switches_it_off() {
        for app in [false, true] {
            for following in [false, true] {
                for variable in [None, Some("off"), Some("on")] {
                    let wanted = should_probe(app, following, variable.map(OsStr::new));
                    assert_eq!(wanted, !app && following && variable != Some("off"));
                }
            }
        }
    }

    #[test]
    fn only_off_switches_the_system_off() {
        assert!(system_motion_switched_off(Some(OsStr::new("off"))));
        for value in [
            None,
            Some(""),
            Some("on"),
            Some("OFF"),
            Some("off "),
            Some("1"),
        ] {
            assert!(
                !system_motion_switched_off(value.map(OsStr::new)),
                "{value:?}"
            );
        }
        for following in [false, true] {
            for variable in [None, Some("off"), Some("on")] {
                let followed = system_motion_followed(following, variable.map(OsStr::new));
                assert_eq!(followed, following && variable != Some("off"));
            }
        }
    }

    #[test]
    fn without_following_a_system_answer_changes_nothing() {
        for app in [false, true] {
            for following in [false, true] {
                for answer in [None, Some(false), Some(true)] {
                    let mut asked = false;
                    let (generation, system) = system_answer(following, || {
                        asked = true;
                        (4, answer)
                    });
                    assert_eq!(asked, following);
                    assert_eq!(generation, if following { 4 } else { 0 });
                    assert_eq!(
                        resolve_reduced_motion(app, system),
                        app || (following && answer == Some(true)),
                        "{app} {following} {answer:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_setting_starts_on_and_can_be_switched() {
        // The only test that touches the setting: tests share the process.
        assert!(FOLLOW_SYSTEM_MOTION.load(Ordering::Relaxed));
        follow_system_reduced_motion(false);
        assert!(!FOLLOW_SYSTEM_MOTION.load(Ordering::Relaxed));
        follow_system_reduced_motion(true);
        assert!(FOLLOW_SYSTEM_MOTION.load(Ordering::Relaxed));
    }

    /// Whether `context` skips animations, as a spinner shows: it asks for
    /// another frame only while animations are on.
    fn skips_animations(context: &mut Context) -> bool {
        context.run(Size::new(100.0, 100.0), &mut MonospaceMeasurer, |ui| {
            ui.spinner(Spinner::new("Busy"));
        });
        !context.animating()
    }

    #[test]
    fn a_context_takes_the_answer_and_the_option_and_notes_which_answer() {
        let answers = [None, Some(false), Some(true)];
        for app in [false, true] {
            for system in answers {
                let mut context = Context::new();
                let mut seen = 99;
                take_system_motion(&mut context, &mut seen, app, (7, system));
                assert_eq!(seen, 7);
                let expected = app || system == Some(true);
                assert_eq!(skips_animations(&mut context), expected, "{app} {system:?}");
            }
        }
        // A later answer replaces an earlier one, in both directions.
        let mut context = Context::new();
        let mut seen = 0;
        take_system_motion(&mut context, &mut seen, false, (1, Some(true)));
        assert!(skips_animations(&mut context));
        take_system_motion(&mut context, &mut seen, false, (2, Some(false)));
        assert_eq!(seen, 2);
        assert!(!skips_animations(&mut context));
    }

    #[test]
    fn a_window_takes_the_system_answer_only_while_it_follows_it() {
        for app in [false, true] {
            for followed in [false, true] {
                for system in [None, Some(false), Some(true)] {
                    let mut context = Context::new();
                    let mut seen = 99;
                    apply_answer(&mut context, &mut seen, app, followed, || (3, system));
                    assert_eq!(seen, if followed { 3 } else { 0 });
                    let expected = app || (followed && system == Some(true));
                    assert_eq!(
                        skips_animations(&mut context),
                        expected,
                        "{app} {followed} {system:?}"
                    );
                }
            }
        }
    }

    /// Which answer the host has is the machine's: on a CI host with no
    /// preference only the agreement with the live answer is observed, and the
    /// arms of the answer are the test above's.
    #[test]
    fn a_window_takes_the_live_answer_of_the_system_it_runs_on() {
        let (generation, system) = system_motion::snapshot();
        for app in [false, true] {
            let mut context = Context::new();
            let mut seen = generation + 5;
            apply_answer(&mut context, &mut seen, app, true, system_motion::snapshot);
            assert_eq!(seen, generation);
            let expected = resolve_reduced_motion(app, system);
            assert_eq!(skips_animations(&mut context), expected, "{app}");
        }
    }

    #[test]
    fn a_frame_takes_the_answer_only_when_it_is_a_newer_one() {
        let (generation, system) = system_motion::snapshot();
        let taken = resolve_reduced_motion(false, system);
        // Set apart from what the answer would make it, to see whether it ran.
        let mut context = Context::new();
        context.set_reduced_motion(!taken);

        let mut seen = generation;
        follow_system_motion(&mut context, &mut seen, false);
        assert_eq!(seen, generation);
        assert_eq!(skips_animations(&mut context), !taken);

        let mut seen = generation + 5;
        follow_system_motion(&mut context, &mut seen, false);
        assert_eq!(seen, generation);
        assert_eq!(skips_animations(&mut context), taken);
    }
}
