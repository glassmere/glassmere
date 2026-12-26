//! What a view declares about its window: the native menu and tray icon,
//! and the parts of a window that draws its own frame (title bar, caption
//! buttons, resize grips, menu bar and the ready-made `AppBar`).

use super::controls::{forward_mark, item_style, popup_rows_height};
use super::*;
use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// How wide a menu and the submenus under it are.
#[derive(Clone, Copy)]
pub(super) enum MenuWidth {
    /// What the application chose, whatever is in them.
    Set(crate::Length),
    /// Each as wide as its longest item needs, and this at least.
    AtLeast(f32),
}

/// The size and colours of the caption buttons [`Ui::window_buttons_with`]
/// draws. The default is 46 logical pixels wide and 30 tall, in the colours
/// of the theme.
///
/// ```
/// use glassmere_core::{Paint, WindowButtons};
/// # use glassmere_scene::Color;
/// let buttons = WindowButtons::new()
///     .normal(Paint::foreground(Color::rgb(200, 200, 200)))
///     .hover(Paint::background(Color::rgb(60, 60, 60)));
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct WindowButtons {
    pub(crate) width: f32,
    pub(crate) height: crate::Length,
    normal: crate::Paint,
    hover: crate::Paint,
    pressed: crate::Paint,
    close_hover: crate::Paint,
    close_pressed: crate::Paint,
}

impl WindowButtons {
    /// Caption buttons 46 logical pixels wide and 30 tall.
    pub fn new() -> Self {
        Self {
            width: caption::WIDTH,
            height: crate::Length::Px(caption::HEIGHT),
            normal: crate::Paint::default(),
            hover: crate::Paint::default(),
            pressed: crate::Paint::default(),
            close_hover: crate::Paint::default(),
            close_pressed: crate::Paint::default(),
        }
    }

    /// All three buttons at rest: by default no fill and the theme's text
    /// colour. What `paint` leaves `None` stays as it is by default, here and
    /// in the methods below.
    pub fn normal(mut self, paint: crate::Paint) -> Self {
        self.normal = paint;
        self
    }

    /// The minimize and maximize buttons under the pointer.
    pub fn hover(mut self, paint: crate::Paint) -> Self {
        self.hover = paint;
        self
    }

    /// The minimize and maximize buttons while held down.
    pub fn pressed(mut self, paint: crate::Paint) -> Self {
        self.pressed = paint;
        self
    }

    /// The close button under the pointer: by default red, with a white mark.
    pub fn close_hover(mut self, paint: crate::Paint) -> Self {
        self.close_hover = paint;
        self
    }

    /// The close button while held down.
    pub fn close_pressed(mut self, paint: crate::Paint) -> Self {
        self.close_pressed = paint;
        self
    }

    /// How wide each of the three buttons is, in logical pixels.
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// How tall each button is. `Length::Percent(1.0)` is as tall as the
    /// title bar they are in, which needs a height of its own.
    pub fn height(mut self, height: crate::Length) -> Self {
        self.height = height;
        self
    }
}

impl Default for WindowButtons {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a, M: 'static> Ui<'a, M> {
    /// The application's menu: the menu bar on macOS and, on Windows, the
    /// window's own menu bar when the window has the system's frame and the
    /// view does not draw this menu itself, in an [`AppBar`] or with
    /// `Ui::menu_bar`. Declaring the same menu again changes
    /// nothing, so a view may set it every frame. Choosing an item sends
    /// `Event::Command` with that command's id, which activates the command
    /// the view declared, exactly as its button would. While a modal dialog is
    /// open an item does nothing unless the dialog declares that command, and
    /// the native menu still shows it enabled.
    #[track_caller]
    pub fn set_menu(&mut self, menu: crate::Menu) {
        self.host.menu = Some(menu);
    }

    /// What the host says about the window: whether it is maximized and
    /// whether it has the keyboard focus, as it set them before this
    /// declaration.
    #[track_caller]
    #[must_use]
    pub fn window(&self) -> crate::WindowInfo {
        self.context.window_info()
    }

    /// The tree as the previous frame left it: bounds, hit testing and
    /// snapshots of what was declared then. Nothing declared in this view is
    /// in it yet.
    #[must_use]
    pub fn context(&self) -> &'a crate::Context {
        self.context
    }

    /// The window's logical size, which is what `Ui::resize_frame` places
    /// its grips by.
    #[track_caller]
    #[must_use]
    pub fn window_size(&self) -> glassmere_scene::Size {
        self.context.size()
    }

    /// A strip that moves the window, for a window with the system's title
    /// bar turned off, which placing one does for a window that has it.
    /// Pressing it starts a move; pressing it twice maximizes or restores.
    /// A [`Ui::menu_bar`] in it is drawn flat, as part of the bar. Unless
    /// the style gives a height, it is 30 logical pixels tall.
    /// Whatever is declared inside it keeps working, because a press that
    /// lands on a control there is that control's.
    ///
    /// A modal dialog leaves the bar clear, as it would the system's: it is
    /// not dimmed, it moves the window, and the
    /// [`window_buttons`](Self::window_buttons) work. What else is in it waits
    /// until the dialog closes.
    ///
    /// ```
    /// use glassmere_core::{Style, WindowCommand};
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # #[derive(Clone)]
    /// # enum Msg { Window(WindowCommand) }
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| ui.map(|_: Msg| (), |ui| {
    /// ui.title_bar(Style::default().padding(6.0), |ui| {
    ///     ui.label("My application");
    ///     ui.window_buttons(Msg::Window);
    /// });
    /// # }));
    /// ```
    #[track_caller]
    pub fn title_bar(&mut self, style: Style, content: impl FnOnce(&mut Ui<'_, M>)) {
        let mut style = style;
        if style.height == crate::Length::Auto {
            style.height = crate::Length::Px(caption::HEIGHT);
        }
        // A row, so that a title, a menu and the buttons sit side by side
        // the way a title bar's do.
        let outer = core::mem::replace(&mut self.host.in_title_bar, true);
        self.row(style, content);
        self.host.in_title_bar = outer;
        self.set_control(Control::TitleBar);
        self.host.frameless = true;
        self.host.outside += 1;
    }

    /// Minimize, maximize or restore, and close, as three buttons. The
    /// middle one says which it is from `Ui::window`. A click sends
    /// `on_command(command)`; `Effects::window_command` in `update` carries
    /// it out.
    #[track_caller]
    pub fn window_buttons(&mut self, on_command: impl Fn(crate::WindowCommand) -> M) {
        self.window_buttons_with(WindowButtons::new(), on_command);
    }

    /// [`window_buttons`](Self::window_buttons) with a size of its own, for a
    /// title bar taller or wider than the default 46 by 30: the buttons are
    /// `WindowButtons::width` wide and as tall as `WindowButtons::height`, so
    /// `.height(Length::Percent(1.0))` makes each fill the title bar and its
    /// hover reaches the top and the bottom.
    #[track_caller]
    pub fn window_buttons_with(
        &mut self,
        buttons: WindowButtons,
        on_command: impl Fn(crate::WindowCommand) -> M,
    ) {
        self.caption_buttons(buttons, |command| {
            crate::app::Handler::Message(on_command(command))
        });
    }

    /// `window_buttons_with` whose clicks go to the handler `handler` makes.
    #[track_caller]
    fn caption_buttons(
        &mut self,
        buttons: WindowButtons,
        handler: impl Fn(crate::WindowCommand) -> crate::app::Handler<M>,
    ) {
        let maximized = self.window().maximized;
        let foreground = self.theme().text;
        // A wash of the text colour, which is how a desktop marks a caption
        // button: light over a dark title bar, dark over a light one.
        let wash = |alpha: u8| Color(foreground.0, foreground.1, foreground.2, alpha);
        let (hover, pressed) = (wash(caption::WASH_HOVER), wash(caption::WASH_PRESSED));
        // Side by side with nothing between them, as the system's are.
        // The row is as tall as the buttons, so that a height of the title
        // bar's own (a percentage) reaches them through it.
        let row = Style::default().gap(0.0).height(buttons.height);
        self.row(row, |ui| {
            for (key, glyph, name, command) in [
                (
                    "minimize",
                    caption::MINIMIZE,
                    "glassmere-minimize",
                    crate::WindowCommand::Minimize,
                ),
                (
                    "maximize",
                    if maximized {
                        caption::RESTORE
                    } else {
                        caption::MAXIMIZE
                    },
                    if maximized {
                        "glassmere-restore"
                    } else {
                        "glassmere-maximize"
                    },
                    crate::WindowCommand::ToggleMaximize,
                ),
                (
                    "close",
                    caption::CLOSE,
                    "glassmere-close",
                    crate::WindowCommand::Close,
                ),
            ] {
                // Closing is the one that is dangerous, and every desktop
                // says so the same way: red under the pointer, white on it.
                let closing = matches!(command, crate::WindowCommand::Close);
                let (over, down, fill, held) = if closing {
                    (
                        buttons.close_hover,
                        buttons.close_pressed,
                        caption::CLOSE_HOVER,
                        caption::CLOSE_PRESSED,
                    )
                } else {
                    (buttons.hover, buttons.pressed, hover, pressed)
                };
                let state = |set: crate::Paint, background: Color| crate::Paint {
                    background: set.background.or(Some(background)),
                    foreground: set.foreground.or(closing.then_some(Color::WHITE)),
                    ..set
                };
                let normal = buttons.normal;
                let mut style = Style {
                    width: crate::Length::Px(buttons.width),
                    height: buttons.height,
                    // The glyph sits in the middle of the box, which is the
                    // size the shell's own buttons are.
                    justify_content: crate::Justify::Center,
                    align_items: crate::Align::Center,
                    padding: 0.0,
                    radius: normal.radius.unwrap_or(0.0),
                    background: normal.background.or(Some(Color(0, 0, 0, 0))),
                    foreground: normal.foreground.or(Some(foreground)),
                    ..Style::default()
                }
                .on_hover(state(over, fill))
                .on_pressed(state(down, held));
                style.opacity = normal.opacity.unwrap_or(style.opacity);
                style.transform = normal.transform.unwrap_or(style.transform);
                ui.button_at(key, glyph, true, style);
                ui.set_handler(handler(command));
                // The glyph is what is drawn; the name is what is announced,
                // and what the tooltip says where the system does not show
                // its own.
                let label = ui.tr(name);
                ui.tooltip(label);
                // Windows asks where these are, to show its own tooltips over
                // them and offer its snap layouts over the maximize button.
                ui.set_control(match command {
                    crate::WindowCommand::Minimize => Control::MinimizeButton,
                    crate::WindowCommand::Close => Control::CloseButton,
                    _ => Control::MaximizeButton,
                });
            }
        });
    }

    /// The eight edges and corners of a window that has no system border,
    /// as narrow strips over the content and the dialogs, so that an open
    /// dialog does not keep the window at its size. Declare it once, anywhere
    /// in the view; a press on one starts a resize. `thickness` is in logical
    /// pixels, and six is comfortable.
    ///
    /// The grips are placed from the size the window had last frame, so a
    /// resize moves them a frame later, which nothing can see while the
    /// platform is drawing the drag.
    #[track_caller]
    pub fn resize_frame(&mut self, thickness: f32) {
        // Its grips follow the window's size, which no `Ui::memo` state names.
        self.host.outside += 1;
        let size = self.window_size();
        let side = thickness.max(1.0);
        // A maximized window has no edge to pull, and its top row belongs to
        // the title bar: the corner of the screen is the close button's.
        if self.window().maximized || size.width <= side * 2.0 || size.height <= side * 2.0 {
            return;
        }
        // Out of flow and over the whole window, so that the grips sit on
        // top of the content and displace none of it.
        let frame = Style {
            offset: Some((0.0, 0.0)),
            width: crate::Length::Px(size.width),
            height: crate::Length::Px(size.height),
            ..Style::default()
        };
        let key = self.next_key();
        self.group(key, Kind::Container, frame, |ui| {
            for edge in crate::ResizeEdge::ALL {
                use crate::ResizeEdge::{
                    East, North, NorthEast, NorthWest, South, SouthEast, SouthWest, West,
                };
                let (x, y, width, height) = match edge {
                    North => (side, 0.0, size.width - side * 2.0, side),
                    South => (side, size.height - side, size.width - side * 2.0, side),
                    West => (0.0, side, side, size.height - side * 2.0),
                    East => (size.width - side, side, side, size.height - side * 2.0),
                    NorthWest => (0.0, 0.0, side, side),
                    NorthEast => (size.width - side, 0.0, side, side),
                    SouthWest => (0.0, size.height - side, side, side),
                    SouthEast => (size.width - side, size.height - side, side, side),
                };
                ui.group(
                    WidgetKey::named(edge.name()),
                    Kind::Container,
                    Style {
                        offset: Some((x, y)),
                        width: crate::Length::Px(width.max(0.0)),
                        height: crate::Length::Px(height.max(0.0)),
                        ..Style::default()
                    },
                    |_| {},
                );
                ui.set_control(Control::ResizeGrip(edge));
            }
        });
        // Above dialogs, whose scrim would take the presses on it.
        if let Some(frame) = self.take_declared() {
            self.layers.push(frame);
        }
    }

    /// Draws `menu` as a menu bar, a row of flat headings each opening its
    /// items in a dropdown. Placed in the body of the view it is a bar of its
    /// own, under the system's title bar or under an [`AppBar`]. Choosing an
    /// item activates that command, exactly as the platform's own menu does,
    /// so a view handles both the same way: through the command it declared.
    /// In a modal dialog an item whose command is declared outside it does
    /// nothing.
    ///
    /// When `menu` is also the one given to `Ui::set_menu`, the host leaves
    /// out the window's own menu bar on Windows, so that it is shown once.
    /// A submenu inside a menu is a row that opens it beside the menu, to
    /// any depth: on hover, on a click, on Enter and on the arrow key that
    /// points the reading way. The other arrow key and Escape go back out.
    #[track_caller]
    pub fn menu_bar(&mut self, menu: &crate::Menu) {
        // In a title bar it is part of that bar. Anywhere else it is a strip
        // across its parent in the app bar's colour, so that it reads as a
        // bar of its own under whatever is above it.
        let strip = if self.host.in_title_bar {
            Style::default()
        } else {
            Style {
                align_self: Some(crate::Align::Stretch),
                padding: 4.0,
                background: Some(self.theme().surface),
                ..Style::default()
            }
        };
        self.draw_menu_bar(menu, strip);
    }

    /// The title bar of a window that draws its own, ready made: see
    /// [`AppBar`]. It moves the window when pressed and maximizes it when
    /// pressed twice, its buttons minimize, maximize and close the window
    /// without the app handling a message, and the edges of the window
    /// resize it. It is drawn in the app's theme, with the title dimmed
    /// while the window has no keyboard focus. Place it before the body.
    #[track_caller]
    pub fn app_bar(&mut self, bar: AppBar) {
        let theme = self.context.theme();
        let focused = self.window().focused;
        let title = bar
            .title
            .unwrap_or_else(|| self.context.window_title().to_owned());
        let style = Style {
            width: crate::Length::Percent(1.0),
            height: crate::Length::Px(caption::HEIGHT),
            align_items: crate::Align::Center,
            background: Some(theme.surface),
            ..Style::default()
        };
        self.group(WidgetKey::named("$title-bar"), Kind::Row, style, |ui| {
            ui.keyed("$title", |ui| {
                ui.label(crate::Label::new(title).style(Style {
                    padding: 10.0,
                    foreground: Some(if focused {
                        theme.text
                    } else {
                        theme.text_muted
                    }),
                    ..Style::default()
                }));
            });
            if let Some(menu) = &bar.menu {
                ui.keyed("$menu", |ui| ui.draw_menu_bar(menu, Style::default()));
            }
            // Everything after this sits at the far end.
            ui.spacer_at("$gap", Style::default().grow(1.0));
            ui.keyed("$buttons", |ui| {
                ui.caption_buttons(WindowButtons::new(), crate::app::Handler::Window);
            });
        });
        self.set_control(Control::TitleBar);
        self.host.frameless = true;
        self.host.outside += 1;
    }

    /// The row of headings behind `menu_bar` and the menu of an `AppBar`:
    /// one menu button per top-level submenu, in the `strip` style. A pick
    /// goes to the host as a command, and the menu is noted as drawn.
    #[track_caller]
    fn draw_menu_bar(&mut self, menu: &crate::Menu, strip: Style) {
        self.host.drawn_menus.push(menu.clone());
        self.host.outside += 1;
        let foreground = self.theme().text;
        // A wash of the text colour, as the caption buttons use but fainter,
        // for a heading is no button: light over a dark bar, dark over a
        // light one.
        let wash = |alpha: u8| Color(foreground.0, foreground.1, foreground.2, alpha);
        let heading = Style {
            padding: 5.0,
            radius: 4.0,
            background: Some(Color(0, 0, 0, 0)),
            ..Style::default()
        }
        .on_hover(crate::Paint {
            background: Some(wash(8)),
            ..crate::Paint::default()
        })
        // A heading is pressed while its dropdown is open.
        .on_pressed(crate::Paint {
            background: Some(wash(14)),
            ..crate::Paint::default()
        });
        let style = Style {
            gap: 2.0,
            align_items: crate::Align::Center,
            ..strip
        };
        let mut chosen = None;
        self.row(style, |ui| {
            for (index, entry) in menu.entries.iter().enumerate() {
                let crate::MenuEntry::Submenu { label, entries } = entry else {
                    continue;
                };
                let (_, command) = ui.menu_tree(
                    WidgetKey::named(format!("menu{index}")),
                    label.clone(),
                    entries,
                    heading.clone(),
                    MenuWidth::AtLeast(260.0),
                );
                if command.is_some() {
                    chosen = command;
                }
            }
        });
        self.set_control(Control::MenuBar);
        if let Some(id) = chosen {
            self.host.commands.push(id);
        }
    }

    /// A menu button over `entries`, whose submenus open beside the menu
    /// they are in. Returns the button's response and the id of the command
    /// picked since the last declaration.
    #[track_caller]
    pub(super) fn menu_tree(
        &mut self,
        key: WidgetKey,
        text: String,
        entries: &[crate::MenuEntry],
        style: Style,
        popup_width: MenuWidth,
    ) -> (Response<'a>, Option<String>) {
        let chosen = self.take_command(&key, Kind::MenuButton, entries);
        let items = crate::platform::level_items(entries);
        let owner = self.context.child(self.parent, &key, Kind::MenuButton);
        let children = self.menu_level(owner, entries, &items, popup_width);
        let response = self.push(Element {
            text,
            style,
            enabled: self.enabled && items.iter().any(|item| item.enabled),
            children,
            control: Control::Menu { items },
            ..Element::new(key, Kind::MenuButton)
        });
        (response, chosen)
    }

    /// The id of the command picked from the menu declared under `key` since
    /// the last declaration, when it can be chosen.
    #[track_caller]
    pub(super) fn take_command(
        &mut self,
        key: &WidgetKey,
        kind: Kind,
        entries: &[crate::MenuEntry],
    ) -> Option<String> {
        let path = match self.take_update(key, kind) {
            Some(ControlUpdate::Choice(index)) => vec![index],
            Some(ControlUpdate::Path(path)) => path,
            _ => Vec::new(),
        };
        crate::platform::command_at(entries, &path).map(|command| command.id.clone())
    }

    /// The popup of one level of a menu while `owner` has it open, with the
    /// popups of the submenus open under it.
    #[track_caller]
    pub(super) fn menu_level(
        &mut self,
        owner: Option<NodeId>,
        entries: &[crate::MenuEntry],
        items: &[crate::MenuItem],
        widths: MenuWidth,
    ) -> Vec<Element> {
        let Some(popup) = owner
            .and_then(|owner| self.context.popup_of(owner))
            .filter(|_| self.enabled)
        else {
            return Vec::new();
        };
        let selection = self.context.theme().selection;
        let lead = crate::MenuItem::lead(items);
        let width = match widths {
            MenuWidth::Set(width) => width,
            MenuWidth::AtLeast(least) => crate::Length::Px(self.menu_width(owner, items, least)),
        };
        let height = popup_rows_height(items);
        let mut child = self.scope(owner);
        child.group(
            WidgetKey::named("$popup"),
            Kind::Popup,
            // As tall as its rows: the window is what cuts it short.
            child.popup_style(width, height),
            |ui| {
                ui.popup_rows(items, popup, height, |ui, index, key| {
                    let item = &items[index];
                    let style = item_style(index == popup.highlighted, selection);
                    let (children, control) = match &entries[index] {
                        crate::MenuEntry::Submenu { entries, .. } => {
                            let row = ui.context.child(ui.parent, &key, Kind::Choice);
                            let inner = crate::platform::level_items(entries);
                            let children = ui.menu_level(row, entries, &inner, widths);
                            let control = Control::Submenu {
                                items: inner,
                                hint: forward_mark(ui.context.direction()).into(),
                                lead,
                                index,
                            };
                            (children, control)
                        }
                        _ => (
                            Vec::new(),
                            Control::Choice {
                                hint: item.hint.clone(),
                                icon: item.icon.clone(),
                                checked: item.checked,
                                lead,
                                index,
                                selected: false,
                                menu: true,
                            },
                        ),
                    };
                    ui.push(Element {
                        text: item.label.clone(),
                        style,
                        enabled: item.enabled,
                        children,
                        control,
                        ..Element::new(key, Kind::Choice)
                    });
                });
            },
        );
        child.elements[0].control = Control::Popup { menu: true };
        child.elements
    }

    /// The application's tray icon, or `None` to take it away. Choosing a
    /// command of its menu sends `Event::Command`, which a modal dialog open
    /// at the time keeps from commands declared outside it, a Quit included.
    #[track_caller]
    pub fn set_tray(&mut self, tray: Option<crate::Tray>) {
        self.host.tray = Some(tray);
    }
}
