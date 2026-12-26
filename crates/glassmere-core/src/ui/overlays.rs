//! Widgets that sit over or around other content: tooltips, context menus,
//! popovers and the command palette.

use super::window::MenuWidth;
use super::*;
use crate::{Length, MenuItem, PopoverOptions, Tooltip, VirtualListOptions};
use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

/// How tall a row of a command palette is, how many it shows at most, and how
/// much of the window its dialog needs beside them.
const ROW_HEIGHT: f32 = 40.0;
const ROWS_SHOWN: usize = 12;
const DIALOG_SPACE: f32 = 190.0;
/// What a footer takes beside them, with the gap above it.
const FOOTER_SPACE: f32 = 28.0;

/// How wide a context menu is at least; longer items make it wider.
const CONTEXT_MENU: f32 = 220.0;

/// What a command palette sends; see [`Ui::command_palette`].
#[must_use]
pub struct CommandPalette<M = ()> {
    on_query: Box<dyn Fn(String) -> M>,
    on_open: Option<Box<dyn Fn(bool) -> M>>,
    on_pick: Option<Rc<dyn Fn(usize) -> M>>,
    width: Length,
    placeholder: String,
    footer: String,
    style: Style,
}

impl<M> core::fmt::Debug for CommandPalette<M> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("CommandPalette").finish_non_exhaustive()
    }
}

impl<M> CommandPalette<M> {
    /// A palette that sends `on_query(text)` as the query is typed.
    pub fn new(on_query: impl Fn(String) -> M + 'static) -> Self {
        Self {
            on_query: Box::new(on_query),
            on_open: None,
            on_pick: None,
            width: Length::Px(560.0),
            placeholder: String::new(),
            footer: String::new(),
            style: Style::default(),
        }
    }

    /// How wide the panel is; 560 logical pixels by default. A window
    /// narrower than that gets a panel that fits, as for any dialog.
    pub fn width(mut self, width: Length) -> Self {
        self.width = width;
        self
    }

    /// Greyed text in the query field while nothing is typed.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    /// A muted line under the list, such as a note on the keys. It stays
    /// where it is while the list scrolls, shows also when nothing matches,
    /// and ends in an ellipsis when it does not fit. Empty, the default,
    /// leaves it out.
    pub fn footer(mut self, footer: impl Into<String>) -> Self {
        self.footer = footer.into();
        self
    }

    /// The panel's style, with the meaning of
    /// [`DialogOptions::style`](crate::DialogOptions::style). Its `width` is
    /// replaced by [`width`](Self::width).
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// Escape or a scrim click sends `message(false)`.
    pub fn on_open(mut self, message: impl Fn(bool) -> M + 'static) -> Self {
        self.on_open = Some(Box::new(message));
        self
    }

    /// Enter, or a click on a row, sends `message(index)`, where `index` is
    /// into the commands the palette was given.
    pub fn on_pick(mut self, message: impl Fn(usize) -> M + 'static) -> Self {
        self.on_pick = Some(Rc::new(message));
        self
    }
}

impl<M: 'static> Ui<'_, M> {
    /// Attaches help to the previously declared widget. It appears after a
    /// short dwell of the pointer or of keyboard focus, and doubles as the
    /// widget's accessible description. The same as
    /// `tooltip_with(Tooltip::new(text))`.
    #[track_caller]
    pub fn tooltip(&mut self, text: impl Into<String>) {
        self.tooltip_with(Tooltip::new(text));
    }

    /// `tooltip` with a say in where the tooltip goes, how long it waits and how
    /// it looks. Text alone is a tooltip: `ui.tooltip_with("Save")`.
    #[track_caller]
    pub fn tooltip_with(&mut self, tooltip: impl Into<Tooltip>) {
        if let Some(element) = self.declared() {
            // The tooltip of a number field or a password field with its
            // buttons is the field's: the pointer is over that, not the row.
            let element = match element.children.first_mut() {
                Some(field) if field.key.same(&WidgetKey::named("$field")) => field,
                _ => element,
            };
            element.tooltip = Some(Box::new(tooltip.into()));
        } else if self.elements.is_empty() {
            // A widget that was left out has been reported already.
            self.misuse("tooltip needs a preceding widget in the same parent".to_owned());
        }
    }

    /// Everything the window can do, filtered by what is typed. The
    /// application owns whether it is open and the query. Commands are shown
    /// with the shortcut the user would press, and a disabled one cannot be
    /// chosen. The palette is a modal dialog that declares no commands of its
    /// own, so while it is open no shortcut or menu pick of the window does
    /// anything, the one that opened it included: it is closed by Escape or a
    /// click on the scrim.
    ///
    /// The matches are a list that scrolls and declares only the rows in
    /// view, so thousands of commands cost no more than a dozen. The query
    /// field keeps the keyboard: Up and Down move a highlight over the
    /// commands that can be picked, round at the ends, and the list scrolls to
    /// it. The highlight is the first such command whenever the query changes,
    /// and the palette keeps it, not the application.
    ///
    /// Escape or a scrim click sends `palette`'s `on_open(false)`; typing sends
    /// its `on_query(text)`; Enter sends `on_pick(index)` for the highlighted
    /// command, and so does a click on a row, where `index` is into
    /// `commands`. The application closes the palette and clears the query in
    /// `update`.
    ///
    /// ```
    /// use glassmere_core::{Command, CommandPalette, Length};
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(640.0, 480.0), &mut MonospaceMeasurer, |ui| {
    /// let commands = [Command::with_id("save", "Save", None)];
    /// let palette = CommandPalette::new(|_query| ())
    ///     .width(Length::Px(480.0))
    ///     .placeholder("Type a command")
    ///     .footer("Enter runs it, Escape closes");
    /// ui.command_palette(true, "", &commands, palette);
    /// # });
    /// ```
    #[track_caller]
    pub fn command_palette(
        &mut self,
        open: bool,
        query: &str,
        commands: &[crate::Command],
        palette: CommandPalette<M>,
    ) {
        let CommandPalette {
            on_query,
            on_open,
            on_pick,
            width,
            placeholder,
            footer,
            style,
        } = palette;
        // Dialogs need a plain name; a call-site key has none of its own.
        let name = match self.next_key() {
            WidgetKey::Named(name) => name,
            // Two palettes of one view are two dialogs.
            site => format!("$palette:{}", site.describe()),
        };
        // Nothing is there on the frame the palette appears on.
        let opened = self
            .context
            .child(
                Some(self.context.root()),
                &WidgetKey::Named(format!("$dialog:{name}")),
                Kind::Dialog,
            )
            .is_none();
        let title = self.context.tr("glassmere-palette", &[]);
        let options = crate::DialogOptions {
            width,
            style,
            ..crate::DialogOptions::new(title)
        };
        if !open {
            self.context.forget_palette(&name);
        }
        let palette_name = name.clone();
        self.dialog_declared(
            name,
            open,
            options,
            |ui| {
                if opened {
                    // The palette is typed into the moment it appears.
                    ui.request_focus("query");
                }
                let matches: Vec<usize> = (0..commands.len())
                    .filter(|&index| crate::text_matches(&commands[index].label, query))
                    .collect();
                let enabled = matches
                    .iter()
                    .copied()
                    .filter(|&index| commands[index].enabled)
                    .collect();
                // Up and Down move the highlight, which the kernel keeps, and
                // Enter picks it, so the field keeps the keyboard.
                let highlighted =
                    ui.context
                        .highlight_command(&palette_name, opened, query, enabled);
                let label = ui.context.tr("glassmere-palette-query", &[]);
                let key = ui.at("query").next_key();
                let style = Style {
                    width: Length::Percent(1.0),
                    ..Self::field_style()
                };
                ui.text_field(
                    key,
                    label,
                    query,
                    &placeholder,
                    style,
                    FieldExtra::default(),
                );
                let pick = on_pick.clone();
                ui.set_handler(crate::app::Handler::Field {
                    change: Some(Box::new(move |update| match update {
                        ControlUpdate::Text(text) => {
                            Some(on_query(crate::editor::single_line(&text)))
                        }
                        ControlUpdate::Choice(index) => pick.as_ref().map(|pick| pick(index)),
                        _ => None,
                    })),
                    submit: None,
                });
                if matches.is_empty() {
                    let nothing = ui.context.tr("glassmere-palette-empty", &[]);
                    ui.label_keyed_at("empty", nothing);
                } else {
                    let mut space = DIALOG_SPACE;
                    if !footer.is_empty() {
                        space += FOOTER_SPACE;
                    }
                    ui.palette_list(commands, &matches, highlighted, space, &on_pick);
                }
                ui.palette_footer(footer);
            },
            on_open.map_or_else(|| crate::app::Handler::Map(Box::new(|_| None)), closing),
        );
    }

    /// The matching commands of a command palette, in a window that has
    /// `space` of its height taken by the rest of the dialog.
    #[track_caller]
    fn palette_list(
        &mut self,
        commands: &[crate::Command],
        matches: &[usize],
        highlighted: (Option<usize>, u32),
        space: f32,
        on_pick: &Option<Rc<dyn Fn(usize) -> M>>,
    ) {
        // Fewer in a short window, so that the highlight stays in it.
        let fits = ((self.context.size().height - space) / ROW_HEIGHT) as usize;
        let shown = fits.clamp(3, ROWS_SHOWN);
        let options = VirtualListOptions {
            height: matches.len().min(shown) as f32 * ROW_HEIGHT,
            row_height: ROW_HEIGHT,
            ..VirtualListOptions::default()
        };
        let selection = self.context.theme().selection;
        self.command_rows(matches, highlighted, options, |ui, index, highlighted| {
            let command = ui.command(&commands[index]);
            // A button as tall as its row, with square corners that
            // the row's own fill does not show behind.
            let row = Style {
                width: Length::Percent(1.0),
                height: Length::Px(ROW_HEIGHT),
                padding: 8.0,
                radius: 0.0,
                background: highlighted.then_some(selection),
                ..Style::button()
            };
            ui.button_at("pick", &command.label, command.enabled, row);
            if let Some(on_pick) = on_pick {
                ui.set_handler(crate::app::Handler::Message(on_pick(index)));
            }
            if let Some(shortcut) = &command.shortcut {
                ui.set_control(Control::Hint(shortcut.describe()));
            }
        });
    }

    /// The line under a command palette's list, when it has one.
    fn palette_footer(&mut self, footer: String) {
        if footer.is_empty() {
            return;
        }
        let style = Style {
            width: Length::Percent(1.0),
            foreground: Some(self.context.theme().text_muted),
            wrap: glassmere_scene::TextWrap::None,
            ..Style::default()
        };
        self.label_at("$footer", footer, style);
    }

    /// Content with a right-click (or Shift+F10 / Menu key) menu that sends
    /// `on_pick(index)` when an enabled item is chosen.
    #[track_caller]
    pub fn context_menu(
        &mut self,
        items: &[MenuItem],
        style: Style,
        on_pick: impl Fn(usize) -> M + 'static,
        content: impl FnOnce(&mut Ui<'_, M>),
    ) {
        let pick = crate::app::Handler::Map(Box::new(move |update| match update {
            ControlUpdate::Choice(index) => Some(on_pick(index)),
            _ => None,
        }));
        self.context_menu_with(items, style, pick, content);
    }

    /// `context_menu` whose picks go to `pick`.
    #[track_caller]
    pub(crate) fn context_menu_with(
        &mut self,
        items: &[MenuItem],
        style: Style,
        pick: crate::app::Handler<M>,
        content: impl FnOnce(&mut Ui<'_, M>),
    ) {
        let key = self.next_key();
        let owner = self.context.child(self.parent, &key, Kind::ContextArea);
        let width = Length::Px(self.menu_width(owner, items, CONTEXT_MENU));
        let popup = self.popup_children(&key, Kind::ContextArea, items, usize::MAX, true, width);
        self.context_area(key, popup, items.to_vec(), style, content);
        self.set_handler(pick);
    }

    /// Content with a right-click (or Shift+F10 / Menu key) menu that is
    /// `menu`: its commands, separators and submenus, which open beside the
    /// menu they are in to any depth. Choosing a command activates it,
    /// exactly as in [`Ui::menu_bar`]: through the command the view declared,
    /// with [`Ui::command_button`]. A command that is disabled cannot be
    /// chosen, and in a modal dialog neither can one declared outside it.
    #[track_caller]
    pub fn command_context_menu(
        &mut self,
        menu: &crate::Menu,
        style: Style,
        content: impl FnOnce(&mut Ui<'_, M>),
    ) {
        let key = self.next_key();
        let chosen = self.take_command(&key, Kind::ContextArea, &menu.entries);
        let items = crate::platform::level_items(&menu.entries);
        let owner = self.context.child(self.parent, &key, Kind::ContextArea);
        let width = MenuWidth::AtLeast(CONTEXT_MENU);
        let popup = self.menu_level(owner, &menu.entries, &items, width);
        self.context_area(key, popup, items, style, content);
        if let Some(id) = chosen {
            self.host.commands.push(id);
        }
    }

    /// The area of a context menu, with `popup` (its open levels, if any)
    /// ahead of `content`.
    #[track_caller]
    fn context_area(
        &mut self,
        key: WidgetKey,
        popup: Vec<Element>,
        items: Vec<MenuItem>,
        style: Style,
        content: impl FnOnce(&mut Ui<'_, M>),
    ) {
        self.group(key, Kind::ContextArea, style, |ui| {
            // The popup panel must be the first child, like combo and menu owners.
            // Its keys are taken like any sibling's: `Keys` reads them here.
            ui.elements.extend(popup);
            content(ui);
        });
        self.set_control(Control::ContextMenu { items });
    }

    /// An anchored, non-modal panel below the previously declared widget, or
    /// on the side [`PopoverOptions::placement`] asks for, shown while `open`.
    /// Focus moves inside on open and returns to the anchor on close; Escape or a press outside the panel and its anchor
    /// sends `on_open(false)`. A modal dialog that opens over the popover,
    /// which its content may declare, covers it as it does the page and leaves
    /// it open. The anchor keeps the size it has while the popover is closed.
    ///
    /// # Panics
    ///
    /// In a debug build, if no widget was declared before it in the same
    /// parent to anchor to. A release build leaves the popover out and
    /// reports a [`DiagnosticKind::Misuse`](crate::DiagnosticKind::Misuse)
    /// diagnostic.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_core::PopoverOptions;
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # #[derive(Clone)]
    /// # enum Msg { Menu(bool) }
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| ui.map(|_: Msg| (), |ui| {
    /// ui.button("Options");
    /// ui.popover(true, PopoverOptions::default(), Msg::Menu, |ui| {
    ///     ui.label("Sort by name");
    /// });
    /// # }));
    /// ```
    #[track_caller]
    pub fn popover(
        &mut self,
        open: bool,
        options: PopoverOptions,
        on_open: impl Fn(bool) -> M + 'static,
        content: impl FnOnce(&mut Ui<'_, M>),
    ) {
        let key = self.next_key();
        let Some((place, anchor)) = self
            .declared
            .and_then(|index| Some((index, self.elements.get(index)?)))
        else {
            self.misuse("popover needs a preceding anchor widget in the same parent".to_owned());
            return;
        };
        let anchor_id = self.context.child_of(self.parent, anchor, place);
        let popover_id = anchor_id.and_then(|id| self.context.child(Some(id), &key, Kind::Popover));
        if !open {
            return;
        }
        // The content inherits through the anchor, not through what is around
        // this call.
        let above = anchor.style.inherited_text(self.text);
        let popup = self.context.theme().popup;
        let mut panel = options.style;
        panel.width = options.width;
        if !options.bare {
            if panel.background.is_none() {
                panel.background = Some(popup);
            }
            if panel.radius == 0.0 {
                panel.radius = 8.0;
            }
            if panel.padding == 0.0 {
                panel.padding = 12.0;
            }
        }
        self.give_popup_effects(&mut panel);
        let enabled = self.enabled;
        let handler = Some(self.handler_index(closing(on_open)));
        let mut child = self.scope(popover_id);
        child.text = panel.inherited_text(above);
        content(&mut child);
        let element = Element {
            handler,
            seq: 0,
            key,
            kind: Kind::Popover,
            text: String::new(),
            style: panel,
            enabled,
            children: child.elements,
            custom: None,
            tooltip: None,
            field: None,
            control: Control::Popover {
                bare: options.bare,
                placement: options.placement,
            },
        };
        if let Some(anchor) = self.declared() {
            anchor.children.push(element);
        }
    }

    /// Stores a handler for an element declared by hand, which `set_handler`
    /// cannot reach because it is not the last one pushed.
    pub(super) fn handler_index(&mut self, handler: crate::app::Handler<M>) -> u32 {
        let index = self.handler_base + self.handlers.len() as u32;
        self.handlers.push(handler);
        index
    }
}

/// The handler of a dismissible layer: its dismissal sends `on_open(false)`.
pub(super) fn closing<M: 'static>(on_open: impl Fn(bool) -> M + 'static) -> crate::app::Handler<M> {
    crate::app::Handler::Map(Box::new(move |update| match update {
        ControlUpdate::Dismiss => Some(on_open(false)),
        _ => None,
    }))
}
