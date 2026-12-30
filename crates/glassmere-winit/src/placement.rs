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

/// The smallest rectangle around all of `screens`, or `None` without any.
pub(crate) fn around(screens: impl IntoIterator<Item = ScreenRect>) -> Option<ScreenRect> {
    screens.into_iter().reduce(|all, screen| {
        let (x, y) = (all.x.min(screen.x), all.y.min(screen.y));
        let end = |start: i32, side: u32| start.saturating_add_unsigned(side);
        ScreenRect {
            x,
            y,
            width: end(all.x, all.width)
                .max(end(screen.x, screen.width))
                .abs_diff(x),
            height: end(all.y, all.height)
                .max(end(screen.y, screen.height))
                .abs_diff(y),
        }
    })
}

/// The corner and the size, in physical pixels, for a window of `size` that
/// is larger than `room`, what a window can take of its screen: cut to the
/// room and inside it, in the middle unless `corner` says where it was. `None`
/// for a window that fits. A window that was at `corner` and lies within
/// `screens`, the rectangle around several screens, fits too: its user drew it
/// over more than one.
pub(crate) fn fitted(
    size: (u32, u32),
    corner: Option<(i32, i32)>,
    room: ScreenRect,
    screens: Option<ScreenRect>,
) -> Option<((i32, i32), (u32, u32))> {
    let within = |(x, y): (i32, i32), all: ScreenRect| {
        x >= all.x
            && y >= all.y
            && x.saturating_add_unsigned(size.0) <= all.x.saturating_add_unsigned(all.width)
            && y.saturating_add_unsigned(size.1) <= all.y.saturating_add_unsigned(all.height)
    };
    if size.0 <= room.width && size.1 <= room.height
        || corner
            .zip(screens)
            .is_some_and(|(corner, all)| within(corner, all))
    {
        return None;
    }
    let size = (size.0.min(room.width), size.1.min(room.height));
    let (x, y) = corner.unwrap_or_else(|| centered_corner(room, size));
    let inside = |at: i32, side: u32, start: i32, whole: u32| {
        at.clamp(start, start.saturating_add_unsigned(whole - side))
    };
    let corner = (
        inside(x, size.0, room.x, room.width),
        inside(y, size.1, room.y, room.height),
    );
    Some((corner, size))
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
    fn a_window_larger_than_its_screen_is_cut_to_the_room_there() {
        // A full HD screen with a taskbar, at 125 %: 1440 by 900 is 1800 by 1125.
        let room = ScreenRect {
            height: 1020,
            ..LEFT
        };
        assert_eq!(fitted((1800, 1000), None, room, None), None);
        assert_eq!(
            fitted((1800, 1125), None, room, None),
            Some(((60, 0), (1800, 1020)))
        );
        // One that was somewhere stays as near to that as it can.
        assert_eq!(
            fitted((1800, 1125), Some((192, 194)), room, None),
            Some(((120, 0), (1800, 1020)))
        );
        assert_eq!(
            fitted((3000, 700), Some((-50, 300)), room, None),
            Some(((0, 300), (1920, 700)))
        );
        // The room of a screen that does not start at the corner of the desktop.
        assert_eq!(
            fitted((3000, 1000), None, RIGHT, None),
            Some(((1920, 20), (2560, 1000)))
        );
    }

    #[test]
    fn a_window_its_user_drew_over_two_screens_keeps_its_size() {
        let both = around([LEFT, RIGHT]).unwrap();
        assert_eq!(
            both,
            ScreenRect {
                x: 0,
                y: -200,
                width: 4480,
                height: 1440
            }
        );
        let wide = (3000, 900);
        assert_eq!(fitted(wide, Some((100, 50)), LEFT, Some(both)), None);
        // It has never been open yet, or reaches past both of them.
        assert!(fitted(wide, None, LEFT, Some(both)).is_some());
        assert!(fitted(wide, Some((1800, 50)), LEFT, Some(both)).is_some());
        assert_eq!(around([]), None);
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
