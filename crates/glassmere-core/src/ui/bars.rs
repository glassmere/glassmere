//! Toolbars and status bars: the strips above and below a window's content
//! that desktop applications have, as Qt's `QToolBar` and `QStatusBar`,
//! GTK's toolbar and status bar boxes, and the toolbars of Electron apps.

use super::*;
use crate::Length;
use crate::app::Handler;
use alloc::format;

impl<'a, M: 'static> Ui<'a, M> {
    /// A row of tool buttons in the bar colour: [`tool_button`](Self::tool_button)s,
    /// [`tool_separator`](Self::tool_separator)s, and any other widget, such
    /// as a search field. Tab visits its buttons like any others, and the
    /// arrow keys also move between them, as in a native toolbar; assistive
    /// technology is told it is a toolbar. Its tools are keyed under `$row`.
    #[track_caller]
    pub fn toolbar(&mut self, content: impl FnOnce(&mut Ui<'_, M>)) {
        let style = Style {
            align_self: Some(crate::Align::Stretch),
            padding: 4.0,
            background: Some(self.theme().surface),
            ..Style::default()
        };
        let key = self.next_key();
        // The scope is a column; the row inside it lays the tools out.
        let row = Style {
            align_items: crate::Align::Center,
            gap: 2.0,
            ..Style::default()
        };
        self.group(key, Kind::FocusScope, style, |ui| {
            ui.keyed("$row", |ui| ui.row(row, content));
        });
        self.set_control(Control::FocusScope {
            scope: crate::FocusScope {
                arrows: true,
                ..crate::FocusScope::default()
            },
            toolbar: true,
        });
    }

    /// A flat button for `command` in a toolbar, whose click sends `message`.
    /// It is the command's declaration, as [`command_button`](Self::command_button)
    /// is: the command's shortcut and a menu pick of it reach `message` too,
    /// so a window declares a command one way or the other, not both. With an
    /// icon it shows the icon alone, and its tooltip and accessible name are
    /// the label; the tooltip adds the shortcut. A command with `checked` is
    /// a toggle, drawn pressed while it is on and reported as pressed.
    #[track_caller]
    pub fn tool_button(&mut self, command: &crate::Command, message: M) -> Response<'a> {
        let command = self.command(command);
        let theme = self.context.theme();
        let on = command.checked == Some(true);
        let wash = |alpha: u8| Color(theme.text.0, theme.text.1, theme.text.2, alpha);
        let style = Style {
            padding: 6.0,
            radius: 4.0,
            background: Some(if on { wash(22) } else { Color(0, 0, 0, 0) }),
            ..Style::default()
        }
        .on_hover(crate::Paint {
            background: Some(wash(if on { 28 } else { 12 })),
            ..crate::Paint::default()
        })
        .on_pressed(crate::Paint {
            background: Some(wash(30)),
            ..crate::Paint::default()
        });
        let text = if command.icon.is_some() {
            String::new()
        } else {
            command.label.clone()
        };
        let response = self.button(Button::new(text).enabled(command.enabled).style(style));
        let tooltip = match &command.shortcut {
            Some(shortcut) => format!("{} ({})", command.label, shortcut.describe()),
            None => command.label.clone(),
        };
        self.tooltip(tooltip);
        self.set_control(Control::Command {
            lead: if command.icon.is_some() {
                crate::ui::ICON
            } else {
                0.0
            },
            id: command.id,
            shortcut: command.shortcut,
            while_editing: command.while_editing,
            scoped: command.scoped,
            label: command.label,
            icon: command.icon,
            checked: command.checked,
            selected: None,
            content: false,
        });
        self.set_handler(Handler::Message(message));
        response
    }

    /// A thin upright line between groups of tool buttons.
    #[track_caller]
    pub fn tool_separator(&mut self) {
        let color = self.theme().text_muted;
        self.spacer(Style {
            width: Length::Px(1.0),
            height: Length::Px(20.0),
            margin: crate::Edges::xy(4.0, 0.0),
            background: Some(Color(color.0, color.1, color.2, 90)),
            ..Style::default()
        });
    }

    /// The strip along the bottom of a window: a row in the bar colour, in
    /// muted text, for what the application is doing and where the user is,
    /// such as "Ln 12, Col 4" or "Saved". Declare it last in the window, so
    /// that it sits under the content. Its items wrap onto a second line in a
    /// window too narrow for them. It is reported as a status bar;
    /// changes to it are not announced, which is what a toast is for.
    #[track_caller]
    pub fn status_bar(&mut self, content: impl FnOnce(&mut Ui<'_, M>)) {
        let theme = self.context.theme();
        let style = Style {
            align_self: Some(crate::Align::Stretch),
            align_items: crate::Align::Center,
            padding: 4.0,
            gap: 16.0,
            row_gap: Some(2.0),
            wrap_items: true,
            font_size: Some(theme.font_size * 0.85),
            foreground: Some(theme.text_muted),
            background: Some(theme.surface),
            padding_sides: Some(crate::Edges::xy(10.0, 4.0)),
            ..Style::default()
        };
        let key = self.next_key();
        self.group(key, Kind::Row, style, content);
        self.set_control(Control::StatusBar);
    }
}
