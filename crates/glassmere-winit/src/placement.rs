//! Choosing the screen a window opens on, and where on it. Nothing here
//! touches a window or the event loop, so the choices can be tested alone: the
//! desktop supplies the screens, the owner and the pointer.

use crate::Placement;

/// A screen's place on the desktop, in physical pixels, as winit reports its
/// position and size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ScreenRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl ScreenRect {
    /// Whether the desktop point is inside this screen: its left and top
    /// edges belong to it, its right and bottom edges do not.
    fn contains(&self, (x, y): (f64, f64)) -> bool {
        x >= f64::from(self.x)
            && y >= f64::from(self.y)
            && x < f64::from(self.x) + f64::from(self.width)
            && y < f64::from(self.y) + f64::from(self.height)
    }
}

/// The first of `screens` that contains the desktop point `at`, in physical
/// pixels.
pub(crate) fn screen_at<S>(
    screens: impl IntoIterator<Item = (S, ScreenRect)>,
    at: (f64, f64),
) -> Option<S> {
    screens
        .into_iter()
        .find(|(_, rect)| rect.contains(at))
        .map(|(screen, _)| screen)
}

/// The first of `screens` whose name contains `name`, ignoring case. A screen
/// without a name never matches.
pub(crate) fn screen_named<S>(
    screens: impl IntoIterator<Item = (S, Option<String>)>,
    name: &str,
) -> Option<S> {
    let name = name.to_lowercase();
    screens
        .into_iter()
        .find(|(_, screen)| {
            screen
                .as_ref()
                .is_some_and(|screen| screen.to_lowercase().contains(&name))
        })
        .map(|(screen, _)| screen)
}

/// The top-left corner that puts a window of `window` outer size, in physical
/// pixels, in the middle of `screen`. A window larger than the screen gets a
/// corner left of or above the screen's own.
pub(crate) fn centered_corner(screen: ScreenRect, window: (u32, u32)) -> (i32, i32) {
    (
        screen.x + (screen.width as i32 - window.0 as i32) / 2,
        screen.y + (screen.height as i32 - window.1 as i32) / 2,
    )
}

/// The screen `placement` asks for, or `None` to leave the window to the
/// system. Each source is asked only when the placement needs it:
///
/// - `System` asks for nothing.
/// - `Centered` takes the pointer's screen, else the primary one.
/// - `WithOwner` takes the owner's screen, else the pointer's, else the
///   primary one.
/// - `Named` takes the screen `named` finds for the text, else the primary one.
///
/// `primary` is the system's primary screen, or the first screen when the
/// system names none.
pub(crate) fn choose_screen<S>(
    placement: &Placement,
    owner: impl FnOnce() -> Option<S>,
    pointer: impl FnOnce() -> Option<S>,
    named: impl FnOnce(&str) -> Option<S>,
    primary: impl FnOnce() -> Option<S>,
) -> Option<S> {
    match placement {
        Placement::System => None,
        Placement::Centered => pointer().or_else(primary),
        Placement::WithOwner => owner().or_else(pointer).or_else(primary),
        Placement::Named(name) => named(name).or_else(primary),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: ScreenRect = ScreenRect {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    const RIGHT: ScreenRect = ScreenRect {
        x: 1920,
        y: -200,
        width: 2560,
        height: 1440,
    };

    fn pick(
        placement: &Placement,
        owner: Option<&'static str>,
        pointer: Option<&'static str>,
    ) -> Option<&'static str> {
        choose_screen(
            placement,
            || owner,
            || pointer,
            |name| screen_named([("left", Some("DP-1".to_owned()))], name),
            || Some("primary"),
        )
    }

    #[test]
    fn the_screen_under_a_point_owns_its_top_left_edges_and_not_its_bottom_right() {
        let screens = [("left", LEFT), ("right", RIGHT)];
        assert_eq!(screen_at(screens, (10.0, 10.0)), Some("left"));
        assert_eq!(screen_at(screens, (1919.9, 1079.9)), Some("left"));
        assert_eq!(screen_at(screens, (1920.0, 0.0)), Some("right"));
        assert_eq!(screen_at(screens, (3000.0, -200.0)), Some("right"));
        assert_eq!(screen_at(screens, (3000.0, -200.1)), None);
        assert_eq!(screen_at(screens, (4480.0, 0.0)), None);
        // The bottom edge is no more the screen's than the right one.
        assert_eq!(screen_at(screens, (10.0, 1080.0)), None);
        assert_eq!(screen_at(screens, (3000.0, 1239.9)), Some("right"));
        assert_eq!(screen_at(screens, (3000.0, 1240.0)), None);
        assert_eq!(screen_at(screens, (-1.0, 0.0)), None);
    }

    #[test]
    fn a_window_is_centred_on_its_screen_in_the_desktops_pixels() {
        assert_eq!(centered_corner(LEFT, (800, 600)), (560, 240));
        assert_eq!(centered_corner(RIGHT, (800, 600)), (1920 + 880, -200 + 420));
        // Bigger than the screen: the corner is left of and above the screen's.
        assert_eq!(centered_corner(LEFT, (2000, 1100)), (-40, -10));
    }

    #[test]
    fn a_screen_is_found_by_part_of_its_name_ignoring_case() {
        let screens = || {
            [
                (1, None),
                (2, Some("Dell U2720Q".to_owned())),
                (3, Some("Built-in Retina".to_owned())),
            ]
        };
        assert_eq!(screen_named(screens(), "u27"), Some(2));
        assert_eq!(screen_named(screens(), "RETINA"), Some(3));
        assert_eq!(screen_named(screens(), "tv"), None);
        assert_eq!(screen_named(screens(), ""), Some(2));
    }

    #[test]
    fn system_placement_leaves_the_window_to_the_system() {
        assert_eq!(
            pick(&Placement::System, Some("owner"), Some("pointer")),
            None
        );
    }

    #[test]
    fn centered_takes_the_pointers_screen_and_falls_back_to_the_primary_one() {
        let placement = Placement::Centered;
        assert_eq!(
            pick(&placement, Some("owner"), Some("pointer")),
            Some("pointer")
        );
        assert_eq!(pick(&placement, Some("owner"), None), Some("primary"));
    }

    #[test]
    fn with_owner_takes_the_owners_screen_then_the_pointers_then_the_primary() {
        let placement = Placement::WithOwner;
        assert_eq!(
            pick(&placement, Some("owner"), Some("pointer")),
            Some("owner")
        );
        assert_eq!(pick(&placement, None, Some("pointer")), Some("pointer"));
        assert_eq!(pick(&placement, None, None), Some("primary"));
    }

    #[test]
    fn named_takes_the_matching_screen_and_falls_back_to_the_primary_one() {
        assert_eq!(
            pick(
                &Placement::Named("dp".into()),
                Some("owner"),
                Some("pointer")
            ),
            Some("left")
        );
        assert_eq!(
            pick(
                &Placement::Named("hdmi".into()),
                Some("owner"),
                Some("pointer")
            ),
            Some("primary")
        );
    }

    #[test]
    fn a_source_is_asked_only_when_the_placement_needs_it() {
        let ask = |placement: &Placement| {
            let asked = std::cell::RefCell::new(Vec::new());
            let _ = choose_screen::<u8>(
                placement,
                || {
                    asked.borrow_mut().push("owner");
                    None
                },
                || {
                    asked.borrow_mut().push("pointer");
                    None
                },
                |_| {
                    asked.borrow_mut().push("named");
                    None
                },
                || {
                    asked.borrow_mut().push("primary");
                    None
                },
            );
            asked.into_inner()
        };
        assert!(ask(&Placement::System).is_empty());
        assert_eq!(ask(&Placement::Centered), ["pointer", "primary"]);
        assert_eq!(ask(&Placement::WithOwner), ["owner", "pointer", "primary"]);
        assert_eq!(ask(&Placement::Named("x".into())), ["named", "primary"]);
    }
}
