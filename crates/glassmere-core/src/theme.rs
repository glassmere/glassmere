//! The theme: the colours and font the built-in controls paint with, the
//! built-in dark and light themes, and the token names by which stylesheets
//! refer to them.
use alloc::string::String;
use glassmere_scene::{Color, FontFamily};

/// Design tokens every built-in control paints with. Applications read them
/// through `Ui::theme` for their own surfaces and switch them at runtime with
/// `Context::set_theme`; a switch invalidates paint, and layout only when fonts differ.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    /// The theme's name: `dark` and `light` for the built-in ones.
    pub name: String,
    /// The window's background: the winit host clears the window to it unless
    /// `AppOptions::background` is set.
    pub window: Color,
    /// A background above the window's: the app bar, the strip of a
    /// `Ui::menu_bar` in the body, a data grid's horizontal scroll bar row and
    /// the selected tab of the default tab style.
    pub surface: Color,
    /// The background of popups and popovers (menus and drop-downs), dialogs
    /// and toasts.
    pub popup: Color,
    /// A button, text field, text area, rich editor, combo box or menu button
    /// at rest.
    pub control: Color,
    /// A button or disclosure under the pointer, and an unselected tab under
    /// it in the default tab style. A button with an opaque background of its
    /// own is shaded from that background instead, here and while pressed.
    pub control_hover: Color,
    /// A button or disclosure while it is pressed.
    pub control_pressed: Color,
    /// The background of a button that cannot be used.
    pub control_disabled: Color,
    /// Text, unless a style gives another colour.
    pub text: Color,
    /// Secondary text, such as the shortcut hint of a menu item and the weekday
    /// names of a calendar.
    pub text_muted: Color,
    /// Text on something that cannot be used.
    pub text_disabled: Color,
    /// The colour of what is on or filled: the filled part of a slider, a
    /// switch that is on, a checked box or radio button, the dots of a
    /// spinner, and the text of a link.
    pub accent: Color,
    /// The focus ring.
    pub focus: Color,
    /// Selected rows and highlighted popup choices.
    pub selection: Color,
    /// Text selection in the focused editor.
    pub highlight: Color,
    /// Text selection in an unfocused editor.
    pub selection_inactive: Color,
    /// The background of the even rows of a list, tree or grid, counting the
    /// first as zero; a selected row has `selection` instead.
    pub row: Color,
    /// The background of the odd rows.
    pub row_alternate: Color,
    /// The groove of a slider, a progress bar or a switch, and a border with no
    /// colour of its own.
    pub track: Color,
    /// What moves in a track: the knob of a slider, and of a switch that is
    /// off unless `thumb` is the accent, where an off knob would read as on
    /// and takes `window` instead. A switch that is on draws its knob in
    /// `window`.
    pub thumb: Color,
    /// Scroll bar thumbs.
    pub scrollbar: Color,
    /// Translucent cover behind modal dialogs.
    pub scrim: Color,
    /// The edge of what floats over the window: drop-down lists, menus,
    /// popovers, tooltips and dialogs, so that they stand apart from what
    /// they cover even where `popup` is close to it.
    pub popup_border: Color,
    /// The colour of the shadow those cast. Its alpha is how dark the
    /// shadow is where it is darkest.
    pub shadow: Color,
    /// Something that went well: the mark of a success toast.
    pub success: Color,
    /// Something that needs attention: the mark of a warning toast.
    pub warning: Color,
    /// Something that failed or destroys: the mark of an error toast.
    pub danger: Color,
    /// The font family of text, unless a style names another.
    pub font_family: FontFamily,
    /// The size of text, in logical pixels, unless a style sets another.
    pub font_size: f32,
}

impl Theme {
    /// The dark theme, which `ThemeChoice::System` follows when the operating
    /// system is dark.
    #[must_use]
    pub fn dark() -> Self {
        Self {
            name: "dark".into(),
            window: Color::rgb(15, 23, 34),
            surface: Color::rgb(24, 35, 49),
            popup: Color::rgb(38, 51, 67),
            control: Color::rgb(45, 66, 84),
            control_hover: Color::rgb(56, 94, 110),
            control_pressed: Color::rgb(28, 115, 112),
            control_disabled: Color::rgb(36, 43, 54),
            text: Color::rgb(226, 232, 240),
            text_muted: Color::rgb(163, 176, 192),
            text_disabled: Color::rgb(114, 128, 145),
            accent: Color::rgb(103, 232, 206),
            focus: Color::rgb(103, 232, 206),
            selection: Color::rgb(22, 105, 99),
            highlight: Color::rgb(35, 107, 150),
            selection_inactive: Color::rgb(65, 78, 94),
            row: Color::rgb(25, 36, 49),
            row_alternate: Color::rgb(20, 30, 42),
            track: Color::rgb(95, 111, 132),
            thumb: Color::WHITE,
            scrollbar: Color::rgb(100, 116, 139),
            scrim: Color(2, 6, 23, 150),
            popup_border: Color::rgb(61, 79, 99),
            shadow: Color(0, 0, 0, 120),
            success: Color::rgb(52, 199, 123),
            warning: Color::rgb(245, 166, 35),
            danger: Color::rgb(235, 87, 87),
            font_family: FontFamily::SansSerif,
            font_size: 16.0,
        }
    }

    /// The light theme, which `ThemeChoice::System` follows when the operating
    /// system is light.
    #[must_use]
    pub fn light() -> Self {
        Self {
            name: "light".into(),
            window: Color::rgb(246, 247, 249),
            surface: Color::rgb(255, 255, 255),
            popup: Color::rgb(255, 255, 255),
            control: Color::rgb(226, 232, 240),
            control_hover: Color::rgb(203, 213, 225),
            control_pressed: Color::rgb(148, 163, 184),
            control_disabled: Color::rgb(241, 245, 249),
            text: Color::rgb(15, 23, 42),
            text_muted: Color::rgb(86, 102, 124),
            text_disabled: Color::rgb(148, 163, 184),
            accent: Color::rgb(15, 118, 110),
            focus: Color::rgb(15, 118, 110),
            selection: Color::rgb(204, 251, 241),
            highlight: Color::rgb(191, 219, 254),
            selection_inactive: Color::rgb(226, 232, 240),
            row: Color::rgb(255, 255, 255),
            row_alternate: Color::rgb(241, 245, 249),
            track: Color::rgb(128, 143, 165),
            thumb: Color::rgb(15, 118, 110),
            scrollbar: Color::rgb(148, 163, 184),
            scrim: Color(15, 23, 42, 90),
            popup_border: Color::rgb(203, 213, 225),
            shadow: Color(15, 23, 42, 46),
            success: Color::rgb(22, 163, 74),
            warning: Color::rgb(217, 119, 6),
            danger: Color::rgb(220, 38, 38),
            font_family: FontFamily::SansSerif,
            font_size: 16.0,
        }
    }
}

impl Theme {
    /// The shadow under a drop-down list, a menu or a popover.
    pub(crate) fn popup_shadow(&self) -> crate::Shadow {
        crate::Shadow::lift(self.shadow, 8.0, 4.0)
    }

    /// The shadow under a dialog, which floats highest.
    pub(crate) fn dialog_shadow(&self) -> crate::Shadow {
        crate::Shadow::lift(self.shadow, 16.0, 8.0)
    }

    /// The shadow under a tooltip, which floats just off what it describes.
    pub(crate) fn tooltip_shadow(&self) -> crate::Shadow {
        crate::Shadow::lift(self.shadow, 4.0, 2.0)
    }
}

/// Declares the token table once: [`TOKENS`], and the by-name accessors
/// [`Theme::token`] and [`Theme::set_token`], so a token is added in one place.
/// The count comes first so that `TOKENS` keeps a plain array type; a count
/// that does not match the rows does not compile.
macro_rules! tokens {
    ($count:literal; $($name:literal => $field:ident,)*) => {
        /// Token names accepted by stylesheets and `Theme::set_token`.
        pub const TOKENS: [&str; $count] = [$($name),*];

        impl Theme {
            /// The colour of the token called `name` (one of [`TOKENS`]), or
            /// `None` for a name that is not a token.
            pub fn token(&self, name: &str) -> Option<Color> {
                match name {
                    $($name => Some(self.$field),)*
                    _ => None,
                }
            }

            /// Sets the token called `name` (one of [`TOKENS`]); returns false,
            /// changing nothing, for a name that is not a token.
            pub fn set_token(&mut self, name: &str, color: Color) -> bool {
                let slot = match name {
                    $($name => &mut self.$field,)*
                    _ => return false,
                };
                *slot = color;
                true
            }
        }
    };
}

tokens! {
    26;
    "window" => window,
    "surface" => surface,
    "popup" => popup,
    "control" => control,
    "control-hover" => control_hover,
    "control-pressed" => control_pressed,
    "control-disabled" => control_disabled,
    "text" => text,
    "text-muted" => text_muted,
    "text-disabled" => text_disabled,
    "accent" => accent,
    "focus" => focus,
    "selection" => selection,
    "highlight" => highlight,
    "selection-inactive" => selection_inactive,
    "row" => row,
    "row-alternate" => row_alternate,
    "track" => track,
    "thumb" => thumb,
    "scrollbar" => scrollbar,
    "scrim" => scrim,
    "popup-border" => popup_border,
    "shadow" => shadow,
    "success" => success,
    "warning" => warning,
    "danger" => danger,
}
