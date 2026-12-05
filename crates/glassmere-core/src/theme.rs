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
    /// off. A switch that is on draws its knob in `window`.
    pub thumb: Color,
    /// Scroll bar thumbs.
    pub scrollbar: Color,
    /// Translucent cover behind modal dialogs.
    pub scrim: Color,
    /// The font family of text, unless a style names another.
    pub font_family: FontFamily,
    /// The size of text, in logical pixels, unless a style sets another.
    pub font_size: f32,
}

/// Token names accepted by stylesheets and `Theme::set_token`.
pub const TOKENS: [&str; 21] = [
    "window",
    "surface",
    "popup",
    "control",
    "control-hover",
    "control-pressed",
    "control-disabled",
    "text",
    "text-muted",
    "text-disabled",
    "accent",
    "focus",
    "selection",
    "highlight",
    "selection-inactive",
    "row",
    "row-alternate",
    "track",
    "thumb",
    "scrollbar",
    "scrim",
];

impl Theme {
    /// The dark theme, which `ThemeChoice::System` follows when the operating
    /// system is dark.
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
            font_family: FontFamily::SansSerif,
            font_size: 16.0,
        }
    }

    /// The light theme, which `ThemeChoice::System` follows when the operating
    /// system is light.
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
            track: Color::rgb(203, 213, 225),
            thumb: Color::rgb(15, 118, 110),
            scrollbar: Color::rgb(148, 163, 184),
            scrim: Color(15, 23, 42, 90),
            font_family: FontFamily::SansSerif,
            font_size: 16.0,
        }
    }

    fn slot(&mut self, name: &str) -> Option<&mut Color> {
        Some(match name {
            "window" => &mut self.window,
            "surface" => &mut self.surface,
            "popup" => &mut self.popup,
            "control" => &mut self.control,
            "control-hover" => &mut self.control_hover,
            "control-pressed" => &mut self.control_pressed,
            "control-disabled" => &mut self.control_disabled,
            "text" => &mut self.text,
            "text-muted" => &mut self.text_muted,
            "text-disabled" => &mut self.text_disabled,
            "accent" => &mut self.accent,
            "focus" => &mut self.focus,
            "selection" => &mut self.selection,
            "highlight" => &mut self.highlight,
            "selection-inactive" => &mut self.selection_inactive,
            "row" => &mut self.row,
            "row-alternate" => &mut self.row_alternate,
            "track" => &mut self.track,
            "thumb" => &mut self.thumb,
            "scrollbar" => &mut self.scrollbar,
            "scrim" => &mut self.scrim,
            _ => return None,
        })
    }

    /// The colour of the token called `name` (one of [`TOKENS`]), or `None`
    /// for a name that is not a token.
    pub fn token(&self, name: &str) -> Option<Color> {
        Some(match name {
            "window" => self.window,
            "surface" => self.surface,
            "popup" => self.popup,
            "control" => self.control,
            "control-hover" => self.control_hover,
            "control-pressed" => self.control_pressed,
            "control-disabled" => self.control_disabled,
            "text" => self.text,
            "text-muted" => self.text_muted,
            "text-disabled" => self.text_disabled,
            "accent" => self.accent,
            "focus" => self.focus,
            "selection" => self.selection,
            "highlight" => self.highlight,
            "selection-inactive" => self.selection_inactive,
            "row" => self.row,
            "row-alternate" => self.row_alternate,
            "track" => self.track,
            "thumb" => self.thumb,
            "scrollbar" => self.scrollbar,
            "scrim" => self.scrim,
            _ => return None,
        })
    }

    /// Returns false for an unknown token name.
    pub fn set_token(&mut self, name: &str, color: Color) -> bool {
        match self.slot(name) {
            Some(slot) => {
                *slot = color;
                true
            }
            None => false,
        }
    }
}
