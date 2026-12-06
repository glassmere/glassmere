//! Widgets that sit over or around other content: tooltips, context menus,
//! popovers and the command palette. Tabs and split panes are declared
//! here too.

use super::*;
use crate::{Align, Axis, Length, MenuItem, PopoverOptions, SplitOptions, Tab, TextInput, Tooltip};
use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;
use glassmere_scene::Color;

/// What a command palette sends; see [`Ui::command_palette`].
pub struct CommandPalette<M = ()> {
    on_query: Box<dyn Fn(String) -> M>,
    on_open: Option<Box<dyn Fn(bool) -> M>>,
    on_pick: Option<Rc<dyn Fn(usize) -> M>>,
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
        }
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

/// What a tab strip takes beyond its tabs and its content.
pub(super) struct TabsExtra<'a, M> {
    /// A dock group gives the id of the panel it shows.
    pub(super) dock_panel: Option<&'a str>,
    /// Sends the index of a tab whose close button was pressed.
    pub(super) on_close: Option<&'a dyn Fn(usize) -> M>,
    /// The look of the tabs, instead of the default one.
    pub(super) style: Option<&'a crate::TabStyle>,
}

impl<'a, M: 'static> Ui<'a, M> {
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
            element.tooltip = Some(Box::new(tooltip.into()));
        }
    }

    /// A tab strip over one panel, showing tab `selected`. Clicking or
    /// Arrow/Home/End on the focused tab sends `on_select(index)`; only the
    /// selected tab is in the Tab order, and Tab moves on into the panel.
    /// Closing a closable tab is not reported here; `tabs_close` reports it.
    ///
    /// Tabs that do not fit make the strip scroll, given a box with a limit
    /// around it. A column with no width of its own is as wide as its widest
    /// content, the strip included: give each such column
    /// `max_width(Length::Percent(1.0))`.
    #[track_caller]
    pub fn tabs(
        &mut self,
        selected: usize,
        tabs: &[Tab],
        on_select: impl Fn(usize) -> M + 'static,
        content: impl FnOnce(&mut Ui<'_, M>, usize),
    ) {
        self.tabs_close_with(selected, tabs, on_select, None, None, content);
    }

    /// [`tabs`](Self::tabs) with a [`TabStyle`](crate::TabStyle) for the tabs
    /// in place of the default look: the selected tab takes `active` and the
    /// others `tab`. The panel and the keyboard are the same.
    #[track_caller]
    pub fn tabs_styled(
        &mut self,
        selected: usize,
        tabs: &[Tab],
        style: &crate::TabStyle,
        on_select: impl Fn(usize) -> M + 'static,
        content: impl FnOnce(&mut Ui<'_, M>, usize),
    ) {
        self.tabs_close_with(selected, tabs, on_select, None, Some(style), content);
    }

    /// `tabs` that also sends `on_close(index)` when the close button of a
    /// closable tab is pressed, or Delete on the focused tab.
    #[track_caller]
    pub fn tabs_close(
        &mut self,
        selected: usize,
        tabs: &[Tab],
        on_select: impl Fn(usize) -> M + 'static,
        on_close: impl Fn(usize) -> M,
        content: impl FnOnce(&mut Ui<'_, M>, usize),
    ) {
        self.tabs_close_with(selected, tabs, on_select, Some(&on_close), None, content);
    }

    #[track_caller]
    fn tabs_close_with(
        &mut self,
        selected: usize,
        tabs: &[Tab],
        on_select: impl Fn(usize) -> M + 'static,
        on_close: Option<&dyn Fn(usize) -> M>,
        style: Option<&crate::TabStyle>,
        content: impl FnOnce(&mut Ui<'_, M>, usize),
    ) {
        let extra = TabsExtra {
            dock_panel: None,
            on_close,
            style,
        };
        self.tabs_with(selected, tabs, extra, |_, _| {}, content);
        // The strip's choices reach the tabs group, which `tabs` declared last.
        self.set_handler(crate::app::Handler::Map(Box::new(
            move |update| match update {
                ControlUpdate::Choice(index) => Some(on_select(index)),
                _ => None,
            },
        )));
    }

    /// `tabs` with extra strip content after the tabs. A dock group gives the
    /// id of the panel it shows: the panel then stretches over the parent's
    /// remaining height, and follows the dock panel when the dock moves it.
    #[track_caller]
    pub(super) fn tabs_with(
        &mut self,
        selected: usize,
        tabs: &[Tab],
        extra: TabsExtra<'_, M>,
        strip_extra: impl FnOnce(&mut Ui<'_, M>, usize),
        content: impl FnOnce(&mut Ui<'_, M>, usize),
    ) {
        let TabsExtra {
            dock_panel,
            on_close,
            style: tab_style,
        } = extra;
        let key = self.next_key();
        let current = selected.min(tabs.len().saturating_sub(1));
        let (surface, hover) = {
            let theme = self.context.theme();
            (theme.surface, theme.control_hover)
        };
        let count = tabs.len();
        let fill = dock_panel.is_some();
        let stretch = |style: Style| {
            if fill {
                style.grow(1.0).shrink(1.0)
            } else {
                style
            }
        };
        self.group(
            key,
            Kind::Tabs,
            stretch(Style::default().width(Length::Percent(1.0)).gap(0.0)),
            |ui| {
                let strip = Style::default().gap(2.0).align_items(Align::End);
                ui.group(
                    WidgetKey::named("$strip"),
                    Kind::TabList,
                    if fill {
                        strip.width(Length::Percent(1.0))
                    } else {
                        // As wide as its tabs, up to the width there is:
                        // past that the strip scrolls.
                        strip.max_width(Length::Percent(1.0))
                    },
                    |ui| {
                        for (index, tab) in tabs.iter().enumerate() {
                            let active = index == current;
                            ui.push(Element {
                                text: tab.label.clone(),
                                style: match tab_style {
                                    Some(styles) if active => styles.active.clone(),
                                    Some(styles) => styles.tab.clone(),
                                    None => Style {
                                        padding: 10.0,
                                        radius: 6.0,
                                        background: active.then_some(surface),
                                        states: (!active).then(|| {
                                            Box::new(crate::StateStyles {
                                                hover: crate::Paint::background(hover),
                                                ..Default::default()
                                            })
                                        }),
                                        ..Style::default()
                                    },
                                },
                                enabled: ui.enabled,
                                control: Control::Tab {
                                    index,
                                    selected: active,
                                    closable: tab.closable,
                                    icon: tab.icon.clone(),
                                },
                                ..Element::new(WidgetKey::Named(index.to_string()), Kind::Tab)
                            });
                            if tab.closable {
                                ui.button_at(
                                    format!("$close-{index}"),
                                    "×",
                                    true,
                                    Style {
                                        padding: 6.0,
                                        radius: 6.0,
                                        background: Some(Color::TRANSPARENT),
                                        // Level with the tab's label, not
                                        // on the strip's bottom edge.
                                        align_self: Some(Align::Center),
                                        ..Style::default()
                                    },
                                );
                                if let Some(on_close) = on_close {
                                    ui.set_handler(crate::app::Handler::Message(on_close(index)));
                                }
                                // The button shows only a symbol; this names it.
                                ui.tooltip(ui.context.tr(
                                    "glassmere-tab-close",
                                    &[("name", tab.label.as_str().into())],
                                ));
                            }
                        }
                        strip_extra(ui, current);
                        // The strip puts these over its edges while tabs are
                        // hidden past them, and hides them otherwise.
                        let rtl = ui.context.direction() == crate::Direction::Rtl;
                        for (key, end, name) in [
                            ("$scroll-start", false, "glassmere-tab-scroll-start"),
                            ("$scroll-end", true, "glassmere-tab-scroll-end"),
                        ] {
                            let name = ui.context.tr(name, &[]);
                            ui.push(Element {
                                text: if end == rtl { "‹" } else { "›" }.into(),
                                style: Style {
                                    width: Length::Px(crate::tree::STRIP_BUTTON),
                                    height: Length::Percent(1.0),
                                    padding: 4.0,
                                    radius: 6.0,
                                    justify_content: crate::Justify::Center,
                                    align_items: Align::Center,
                                    offset: Some((0.0, 0.0)),
                                    ..Style::button()
                                },
                                tooltip: Some(Box::new(Tooltip::new(name))),
                                control: Control::StripScroll { end },
                                ..Element::new(WidgetKey::Named(key.into()), Kind::Button)
                            });
                        }
                    },
                );
                ui.set_control(Control::TabList);
                ui.group(
                    dock_panel.map_or_else(
                        || WidgetKey::named("$panel"),
                        |id| WidgetKey::Panel(id.into()),
                    ),
                    Kind::TabPanel,
                    stretch(
                        Style::default()
                            .width(Length::Percent(1.0))
                            .padding(if fill { 10.0 } else { 16.0 })
                            .radius(8.0)
                            .background(surface),
                    ),
                    |ui| content(ui, current),
                );
                ui.set_control(Control::TabPanel);
            },
        );
        self.set_control(Control::Tabs {
            count,
            selected: current,
        });
    }

    /// Two panes separated by a draggable divider. `ratio` is the first
    /// pane's share of the space along `axis`, between 0.0 and 1.0; pixel
    /// minimums clamp both sides. Dragging the divider sends `on` of the new
    /// share. The divider is focusable and moves with the arrow keys, Home
    /// and End.
    #[track_caller]
    pub fn split(
        &mut self,
        ratio: f32,
        axis: Axis,
        options: SplitOptions,
        on: impl Fn(f32) -> M + 'static,
        first: impl FnOnce(&mut Ui<'_, M>),
        second: impl FnOnce(&mut Ui<'_, M>),
    ) {
        let key = self.next_key();
        let kind = match axis {
            Axis::Horizontal => Kind::SplitRow,
            Axis::Vertical => Kind::Split,
        };
        let share = if ratio.is_finite() {
            ratio.clamp(0.0, 1.0)
        } else {
            0.5
        };
        let mut style = options.style.clone();
        style.gap = 0.0;
        let first_style = match axis {
            Axis::Horizontal => Style::default()
                .width(Length::Percent(share))
                .min_width(Length::Px(options.min_first))
                .height(Length::Percent(1.0)),
            Axis::Vertical => Style::default()
                .height(Length::Percent(share))
                .min_height(Length::Px(options.min_first))
                .width(Length::Percent(1.0)),
        }
        .gap(0.0);
        let divider_style = match axis {
            Axis::Horizontal => Style::default()
                .width(Length::Px(options.divider))
                .height(Length::Percent(1.0)),
            Axis::Vertical => Style::default()
                .height(Length::Px(options.divider))
                .width(Length::Percent(1.0)),
        };
        let second_style = match axis {
            Axis::Horizontal => Style::default()
                .min_width(Length::Px(options.min_second))
                .height(Length::Percent(1.0)),
            Axis::Vertical => Style::default()
                .min_height(Length::Px(options.min_second))
                .width(Length::Percent(1.0)),
        }
        .grow(1.0)
        .shrink(1.0)
        .gap(0.0);
        self.group(key, kind, style, |ui| {
            ui.group(
                WidgetKey::named("$first"),
                Kind::Container,
                first_style,
                first,
            );
            ui.push(Element {
                style: divider_style,
                enabled: ui.enabled,
                control: Control::Divider {
                    axis,
                    fraction: share,
                    min_first: options.min_first,
                    min_second: options.min_second,
                },
                ..Element::new(WidgetKey::Named("$divider".into()), Kind::Divider)
            });
            ui.group(
                WidgetKey::named("$second"),
                Kind::Container,
                second_style,
                second,
            );
        });
        self.set_control(Control::Split { axis });
        self.set_handler(crate::app::Handler::Map(Box::new(
            move |update| match update {
                ControlUpdate::Number(number) if number.is_finite() => {
                    Some(on((number as f32).clamp(0.0, 1.0)))
                }
                _ => None,
            },
        )));
    }

    /// Everything the window can do, filtered by what is typed. The
    /// application owns whether it is open and the query. Commands are shown
    /// with the shortcut the user would press, and a disabled one cannot be
    /// chosen. The palette declares no commands of its own, so it never takes
    /// a shortcut from the window.
    ///
    /// Escape or a scrim click sends `palette`'s `on_open(false)`; typing sends
    /// its `on_query(text)`; Enter or a click on a row sends its
    /// `on_pick(index)`, where `index` is into `commands`. The application
    /// closes the palette and clears the query in `update`.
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
        } = palette;
        // Dialogs need a plain name; a call-site key has none of its own.
        let name = match self.next_key() {
            WidgetKey::Named(name) => name,
            WidgetKey::Site(..) | WidgetKey::Panel(_) => "$palette".to_owned(),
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
            width: Length::Px(560.0),
            ..crate::DialogOptions::new(title)
        };
        self.dialog_declared(
            name,
            open,
            options,
            |ui| {
                if opened {
                    // The palette is typed into the moment it appears.
                    ui.request_focus("query");
                }
                let matches: Vec<(usize, crate::Command)> = commands
                    .iter()
                    .enumerate()
                    .filter(|(_, command)| crate::text_matches(&command.label, query))
                    .map(|(index, command)| (index, ui.command(command)))
                    .take(12)
                    .collect();
                // Enter in the field picks the first command that can run.
                let first = matches
                    .iter()
                    .find(|(_, command)| command.enabled)
                    .map(|(index, _)| *index);
                let mut input = TextInput::new(ui.context.tr("glassmere-palette-query", &[]));
                if let (Some(index), Some(on_pick)) = (first, &on_pick) {
                    input = input.on_submit(on_pick(index));
                }
                ui.at("query").text_input(input, query, on_query);
                let row = Style {
                    width: Length::Percent(1.0),
                    padding: 8.0,
                    radius: 6.0,
                    background: None,
                    ..Style::button()
                };
                ui.column_at(
                    "matches",
                    Style::default().gap(2.0).width(Length::Percent(1.0)),
                    |ui| {
                        for (index, command) in &matches {
                            ui.button_at(
                                format!("match{index}"),
                                &command.label,
                                command.enabled,
                                row.clone(),
                            );
                            if let Some(on_pick) = &on_pick {
                                ui.set_handler(crate::app::Handler::Message(on_pick(*index)));
                            }
                            if let Some(shortcut) = &command.shortcut {
                                ui.set_control(Control::Hint(shortcut.describe()));
                            }
                        }
                        if matches.is_empty() {
                            let nothing = ui.context.tr("glassmere-palette-empty", &[]);
                            ui.label_keyed_at("empty", nothing);
                        }
                    },
                );
            },
            on_open.map_or_else(|| crate::app::Handler::Map(Box::new(|_| None)), closing),
        );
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
    pub(super) fn context_menu_with(
        &mut self,
        items: &[MenuItem],
        style: Style,
        pick: crate::app::Handler<M>,
        content: impl FnOnce(&mut Ui<'_, M>),
    ) {
        let key = self.next_key();
        let popup = self.popup_children(
            &key,
            Kind::ContextArea,
            items,
            usize::MAX,
            true,
            Length::Px(220.0),
        );
        self.context_area(key, popup, items.to_vec(), style, content);
        self.set_handler(pick);
    }

    /// Content with a right-click (or Shift+F10 / Menu key) menu that is
    /// `menu`: its commands, separators and submenus, which open beside the
    /// menu they are in to any depth. Choosing a command activates it,
    /// exactly as in [`Ui::menu_bar`]: through the command the view declared,
    /// with [`Ui::command_button`]. A command that is disabled cannot be
    /// chosen.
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
        let popup = self.menu_level(owner, &menu.entries, &items, Length::Px(220.0));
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

    /// An anchored, non-modal panel below the previously declared widget,
    /// shown while `open`. Focus moves inside on open and returns to the
    /// anchor on close; Escape or a press outside the panel and its anchor
    /// sends `on_open(false)`.
    #[track_caller]
    pub fn popover(
        &mut self,
        open: bool,
        options: PopoverOptions,
        on_open: impl Fn(bool) -> M + 'static,
        content: impl FnOnce(&mut Ui<'_, M>),
    ) {
        let key = self.next_key();
        let Some(anchor) = self.declared.and_then(|index| self.elements.get(index)) else {
            self.misuse("popover needs a preceding anchor widget in the same parent".to_owned());
            return;
        };
        let anchor_id = self.context.child(self.parent, &anchor.key, anchor.kind);
        let popover_id = anchor_id.and_then(|id| self.context.child(Some(id), &key, Kind::Popover));
        if !open {
            return;
        }
        let popup = self.context.theme().popup;
        let mut panel = options.style;
        panel.width = options.width;
        if panel.background.is_none() {
            panel.background = Some(popup);
        }
        if panel.radius == 0.0 {
            panel.radius = 8.0;
        }
        if panel.padding == 0.0 {
            panel.padding = 12.0;
        }
        let enabled = self.enabled;
        let handler = Some(self.handler_index(closing(on_open)));
        let mut child = self.scope(popover_id);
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
            control: Control::Popover,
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
