//! `Style::same_as`: `==` for the case that nearly every node is in on every
//! frame, a node declared again as it was.
//!
//! The derived `==` tests the fields one after the other, and most of them are
//! an `Option` or a `Length` that is unset on both sides, which costs it five
//! or so instructions each: some 410 for two default styles. This makes the
//! same decisions in less than half of that, by testing together what a vector
//! instruction can test at once and by skipping what is unset on both sides.

use super::*;

/// `a.f == b.f` for every listed field, in that order.
macro_rules! all_eq {
    ($a:expr, $b:expr; $first:ident $(, $f:ident)* $(,)?) => {
        $a.$first == $b.$first $(&& $a.$f == $b.$f)*
    };
}

/// `all_eq!` for fields that are mostly unset: `unset` says whether one is.
/// That all of them are, on both sides, is one `or` of the words that tell it
/// and one branch, and nothing else is compared then. Otherwise they are
/// compared in a function of its own, so that the registers it needs are not
/// saved on the common path.
macro_rules! unset_or_eq {
    ($unset:path, $a:expr, $b:expr; $first:ident $(, $f:ident)* $(,)?) => {
        ($unset(&$a.$first) & $unset(&$b.$first) $(& $unset(&$a.$f) & $unset(&$b.$f))*) || {
            #[inline(never)]
            fn compare(a: &Style, b: &Style) -> bool {
                all_eq!(a, b; $first $(, $f)*)
            }
            compare($a, $b)
        }
    };
}

impl Style {
    /// The same answer as `self == other`, in fewer instructions when the two
    /// are equal. A field left out here would make a change to it go unseen:
    /// the tests below name every field of `Style` and fail when one is.
    ///
    /// Not inlined, for one copy of the code whose speed does not depend on
    /// the registers its caller is short of.
    #[inline(never)]
    pub(crate) fn same_as(&self, other: &Self) -> bool {
        small_eq(self, other)
            && floats_eq(self, other)
            && all_eq!(self, other;
                width, height, min_width, max_width, min_height, max_height, basis)
            && unset_or_eq!(Option::is_none, self, other;
                foreground, font_size, font_family, font_weight, line_height, letter_spacing)
            && unset_or_eq!(Option::is_none, self, other;
                border_color, background, accent_color, focus_ring)
            && unset_or_eq!(Option::is_none, self, other;
                aspect_ratio, row_gap, column_gap, padding_sides, border_sides, offset,
                offset_end, area, area_name)
            && unset_or_eq!(Option::is_none, self, other;
                gradient, shadow, background_image, states, transition, layout_transition,
                enter, exit, animation, radius_corners, scroll_fade)
            && unset_or_eq!(Vec::is_empty, self, other;
                columns, rows, auto_columns, auto_rows, areas)
    }
}

/// The fields that are one byte: a `bool`, a fieldless enum, an `Option` of
/// one. They are compared in a function of their own: the compiler merges the
/// byte compares of neighbouring fields into a few wide ones only when nothing
/// else is mixed in.
///
/// An `Option` is compared as the number of its variant, or 255 for `None`,
/// which is the same answer for an enum of fewer than 255 variants.
#[inline(never)]
fn small_eq(a: &Style, b: &Style) -> bool {
    macro_rules! key {
        ($s:ident.$f:ident) => {
            $s.$f.map_or(u8::MAX, |variant| variant as u8)
        };
    }
    a.wrap_items == b.wrap_items
        && a.reverse == b.reverse
        && a.hidden == b.hidden
        && a.unclipped == b.unclipped
        && a.blocks_pointer == b.blocks_pointer
        && a.focusable == b.focusable
        && a.wrap == b.wrap
        && a.text_decoration == b.text_decoration
        && a.text_overflow == b.text_overflow
        && a.auto_flow == b.auto_flow
        && a.align_items == b.align_items
        && a.justify_content == b.justify_content
        && a.italic.map_or(u8::MAX, u8::from) == b.italic.map_or(u8::MAX, u8::from)
        && key!(a.direction) == key!(b.direction)
        && key!(a.base_direction) == key!(b.base_direction)
        && key!(a.text_align) == key!(b.text_align)
        && key!(a.align_self) == key!(b.align_self)
        && key!(a.justify_self) == key!(b.justify_self)
        && key!(a.align_content) == key!(b.align_content)
        && key!(a.cursor) == key!(b.cursor)
        && a.margin_auto == b.margin_auto
        && a.z_index == b.z_index
}

/// Every `f32` of a style, those of its margin and transform included. The
/// destructuring stops compiling when `Edges` or `Transform` gets another.
fn floats(s: &Style) -> [f32; 16] {
    let Edges {
        top,
        right,
        bottom,
        left,
    } = s.margin;
    let Transform {
        translate: (tx, ty),
        scale: (sx, sy),
        rotate,
    } = s.transform;
    [
        s.padding, s.border, s.gap, s.grow, s.shrink, s.radius, s.opacity, top, right, bottom,
        left, tx, ty, sx, sy, rotate,
    ]
}

/// All of them at once: `&` and not `&&`, so that it is a vector compare and
/// not sixteen branches. The answer is that of `==` on each (NaN is not equal
/// to itself, and -0.0 is equal to 0.0), as in the derived `==`.
#[inline]
fn floats_eq(a: &Style, b: &Style) -> bool {
    let (x, y) = (floats(a), floats(b));
    x.iter().zip(&y).fold(true, |same, (p, q)| same & (p == q))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BackgroundImage;
    use crate::testing_rng::next_random;
    use glassmere_scene::{Corners, Image};

    /// Sets a field to a value other than its default.
    type Setter<'a> = Box<dyn Fn(&mut Style) + 'a>;

    /// A setter for every field of `Style`. Naming every field is what makes
    /// this stop compiling when `Style` gets one that is not listed.
    macro_rules! setters {
        ($($field:ident = $value:expr),+ $(,)?) => {{
            let Style { $($field: _),+ } = Style::default();
            let setters: Vec<(&str, Setter<'_>)> = vec![
                $((stringify!($field), Box::new(|style: &mut Style| style.$field = $value))),+
            ];
            setters
        }};
    }

    /// Every style built from these holds the one image given: images are
    /// equal by identity, so a second one would make styles with the same
    /// fields unequal.
    fn setters(image: &Image) -> Vec<(&str, Setter<'_>)> {
        setters!(
            width = Length::Px(1.0),
            height = Length::Px(1.0),
            min_width = Length::Px(1.0),
            max_width = Length::Percent(1.0),
            min_height = Length::Px(1.0),
            max_height = Length::Percent(1.0),
            aspect_ratio = Some(1.0),
            padding = 1.0,
            padding_sides = Some(Edges::ZERO),
            margin = Edges::all(1.0),
            margin_auto = AutoEdges::HORIZONTAL,
            border = 1.0,
            border_color = Some(Color::WHITE),
            border_sides = Some(Edges::ZERO),
            gap = 1.0,
            row_gap = Some(1.0),
            column_gap = Some(1.0),
            grow = 1.0,
            wrap_items = true,
            reverse = true,
            basis = Length::Px(1.0),
            shrink = 1.0,
            radius = 1.0,
            radius_corners = Some(Box::new(Corners::top(1.0))),
            align_items = Align::Center,
            justify_content = Justify::Center,
            align_content = Some(Justify::Start),
            align_self = Some(Align::Start),
            justify_self = Some(Align::Start),
            columns = vec![Track::Auto],
            rows = vec![Track::Auto],
            auto_columns = vec![Track::Auto],
            auto_rows = vec![Track::Auto],
            auto_flow = AutoFlow::Column,
            areas = vec![String::from("a")],
            area = Some(GridArea::cell(1, 1)),
            area_name = Some(String::from("a")),
            background = Some(Color::WHITE),
            accent_color = Some(Color::WHITE),
            gradient = Some(Box::new(Gradient::down(Color::WHITE, Color::WHITE))),
            shadow = Some(Box::new(Shadow::new(Color::WHITE, 1.0))),
            background_image = Some(Box::new(BackgroundImage::new(image))),
            foreground = Some(Color::WHITE),
            font_size = Some(1.0),
            font_family = Some(FontFamily::Serif),
            font_weight = Some(700),
            italic = Some(false),
            text_align = Some(TextAlign::Start),
            line_height = Some(1.0),
            letter_spacing = Some(1.0),
            hidden = true,
            unclipped = true,
            wrap = TextWrap::Word,
            text_decoration = TextDecoration::Underline,
            text_overflow = TextOverflow::Clip,
            states = Some(Box::default()),
            opacity = 0.5,
            transform = Transform::scale(2.0),
            transition = Some(Box::new(Transition::new(100))),
            layout_transition = Some(Box::new(Transition::new(100))),
            enter = Some(Box::new(Effect::fade(100))),
            exit = Some(Box::new(Effect::fade(100))),
            animation = Some(Box::new(Animation::spin(100))),
            offset = Some((1.0, 1.0)),
            blocks_pointer = true,
            offset_end = Some((1.0, 1.0)),
            focusable = false,
            cursor = Some(Cursor::Default),
            z_index = 1,
            scroll_fade = Some(Box::new(ScrollFade::new(Color::WHITE, 1.0))),
            focus_ring = Some(FocusRing::new(1.0)),
            direction = Some(Direction::Ltr),
            base_direction = Some(Direction::Ltr),
        )
    }

    fn image() -> Image {
        Image::from_rgba8(1, 1, vec![0, 0, 0, 255]).unwrap()
    }

    #[test]
    fn a_change_to_any_field_is_seen() {
        let base = Style::default();
        assert!(base.same_as(&base.clone()));
        for (field, set) in setters(&image()) {
            let mut changed = base.clone();
            set(&mut changed);
            assert!(changed != base, "{field} is left as it was");
            assert!(!changed.same_as(&base), "{field}: unset, then set");
            assert!(!base.same_as(&changed), "{field}: set, then unset");
            assert!(changed.same_as(&changed.clone()), "{field}: set on both");
        }
    }

    #[test]
    fn a_different_value_in_a_field_that_is_set_on_both_is_seen() {
        let base = Style::default();
        let pairs: [(&str, Setter<'_>, Setter<'_>); 9] = [
            (
                "direction",
                Box::new(|s| s.direction = Some(Direction::Ltr)),
                Box::new(|s| s.direction = Some(Direction::Rtl)),
            ),
            (
                "base_direction",
                Box::new(|s| s.base_direction = Some(Direction::Ltr)),
                Box::new(|s| s.base_direction = Some(Direction::Rtl)),
            ),
            (
                "text_align",
                Box::new(|s| s.text_align = Some(TextAlign::Start)),
                Box::new(|s| s.text_align = Some(TextAlign::Center)),
            ),
            (
                "align_self",
                Box::new(|s| s.align_self = Some(Align::Start)),
                Box::new(|s| s.align_self = Some(Align::Center)),
            ),
            (
                "justify_self",
                Box::new(|s| s.justify_self = Some(Align::Start)),
                Box::new(|s| s.justify_self = Some(Align::Center)),
            ),
            (
                "align_content",
                Box::new(|s| s.align_content = Some(Justify::Start)),
                Box::new(|s| s.align_content = Some(Justify::Center)),
            ),
            (
                "cursor",
                Box::new(|s| s.cursor = Some(Cursor::Default)),
                Box::new(|s| s.cursor = Some(Cursor::Pointer)),
            ),
            (
                "italic",
                Box::new(|s| s.italic = Some(false)),
                Box::new(|s| s.italic = Some(true)),
            ),
            (
                "foreground",
                Box::new(|s| s.foreground = Some(Color::WHITE)),
                Box::new(|s| s.foreground = Some(Color(0, 0, 0, 255))),
            ),
        ];
        for (field, first, second) in &pairs {
            let (mut a, mut b) = (base.clone(), base.clone());
            first(&mut a);
            second(&mut b);
            assert!(a != b, "{field} is left as it was");
            assert!(!a.same_as(&b), "{field}: one value, then another");
            assert!(!b.same_as(&a), "{field}: the other way");
        }
    }

    #[test]
    fn a_change_to_any_part_of_the_margin_and_the_transform_is_seen() {
        let base = Style::default();
        let zero = Edges::ZERO;
        let identity = Transform::IDENTITY;
        let margins = [
            Edges { top: 1.0, ..zero },
            Edges { right: 1.0, ..zero },
            Edges {
                bottom: 1.0,
                ..zero
            },
            Edges { left: 1.0, ..zero },
        ];
        let transforms = [
            Transform {
                translate: (1.0, 0.0),
                ..identity
            },
            Transform {
                translate: (0.0, 1.0),
                ..identity
            },
            Transform {
                scale: (2.0, 1.0),
                ..identity
            },
            Transform {
                scale: (1.0, 2.0),
                ..identity
            },
            Transform {
                rotate: 1.0,
                ..identity
            },
        ];
        let changed = margins
            .map(|margin| Style {
                margin,
                ..base.clone()
            })
            .into_iter()
            .chain(transforms.map(|transform| Style {
                transform,
                ..base.clone()
            }));
        for style in changed {
            assert!(style != base && !style.same_as(&base) && style.same_as(&style.clone()));
        }
    }

    #[test]
    fn answers_as_eq_does_for_nan_and_signed_zero() {
        let base = Style::default();
        let nan = Style {
            opacity: f32::NAN,
            ..base.clone()
        };
        let nan_length = Style {
            width: Length::Px(f32::NAN),
            ..base.clone()
        };
        let zero = Style {
            padding: 0.0,
            ..base.clone()
        };
        let negative_zero = Style {
            padding: -0.0,
            ..base.clone()
        };
        for (a, b) in [
            (&nan, &nan),
            (&nan, &base),
            (&nan_length, &nan_length),
            (&zero, &negative_zero),
        ] {
            assert_eq!(a.same_as(b), a == b);
        }
    }

    /// Styles with some of their fields set, equal, a field apart or not
    /// related, answer as `==` does.
    #[test]
    fn answers_as_eq_does_for_styles_with_several_fields_set() {
        let image = image();
        let setters = setters(&image);
        let build = |fields: u128| {
            let mut style = Style::default();
            for (index, (_, set)) in setters.iter().enumerate() {
                if (fields >> index) & 1 == 1 {
                    set(&mut style);
                }
            }
            style
        };
        let all = (1_u128 << setters.len()) - 1;
        let mut state = 0x9E37_79B9_7F4A_7C15;
        let mut draw =
            || (u128::from(next_random(&mut state)) << 64) | u128::from(next_random(&mut state));
        for round in 0..6000 {
            // About one field in eight is set.
            let first = draw() & draw() & draw() & all;
            let second = match round % 3 {
                0 => first,
                1 => first ^ (1 << (draw() % setters.len() as u128)),
                _ => draw() & draw() & draw() & all,
            };
            let (a, b) = (build(first), build(second));
            assert_eq!(a.same_as(&b), a == b, "{first:#x} and {second:#x}");
            assert_eq!(a == b, first == second, "{first:#x} and {second:#x}");
        }
    }
}
