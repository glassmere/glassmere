//! The data grid builder: `Ui::data_grid` declares the grid and handles its
//! cell cursor and editor, and the header, filter row and footer are declared
//! by the functions at the end of the file from what they share in `GridParts`.

use super::*;
use super::{DragSourceBuilder, DropTargetBuilder};
use crate::widget_kind::WidgetKind;
use crate::{CollectionInfo, Role};
// Needed where `core` lacks the method (the MSRV); unused where `core` has it.
#[cfg(not(feature = "std"))]
#[allow(
    unused_imports,
    reason = "newer compilers have these float methods in `core`; older ones, down to the MSRV, need the trait"
)]
use crate::float::FloatExt as _;
use crate::{
    Axis, CellStyle, GridModel, GridMsg, GridState, Length, SortDirection, VirtualListOptions,
    collection::{After, CollectionInput, CollectionKind, FilterNote},
};
use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;
use glassmere_scene::{Color, TextAlign};

impl<Msg: 'static> Ui<'_, Msg> {
    /// A virtual grid whose changes are sent as [`GridMsg`]s, shown from
    /// `state`, which the view does not change. Dragging a header's end edge
    /// sends `ResizeColumn`, a header clicked sends `Sort`, a header dropped
    /// on another sends `MoveColumn`, the header menu sends `HideColumn`,
    /// `ShowAllColumns`, `ResetColumns` or `FreezeColumns`, a
    /// row chosen by pointer or keyboard sends `Select`, and typing in a
    /// filter field sends `Filter`, which the grid turns into
    /// `FiltersApplied` once typing pauses; filter text the application set
    /// itself applies at once. Committing a cell edit sends `Edit`, and Enter
    /// or a double click on a cell that cannot be edited sends `Activate`. The model's
    /// [`footer`](GridModel::footer) rows are pinned under the body. A
    /// column's text is aligned by [`column_align`](GridModel::column_align)
    /// in its header, body and footer alike, and a body cell is coloured, or
    /// aligned on its own, by [`cell_style`](GridModel::cell_style).
    ///
    /// The cell cursor, the sideways scroll and the cell being edited belong
    /// to the grid's node, not to `state`. An edit stays open, showing its
    /// draft, until the model's value for the cell differs from what it was
    /// when the edit began, so a `set_cell` that refuses the value leaves the
    /// editor open. Report the refusal with [`GridState::refuse_edit`] and the
    /// editor shows it and accepts another commit; Escape cancels the edit.
    /// Messages that follow a commit (the edit itself, the move to the next
    /// row) are sent one batch later.
    ///
    /// With a model that answers [`ListModel::row_revision`](crate::ListModel::row_revision)
    /// the header is kept as well while the columns, their layout and the
    /// sort stay, if `on` captures nothing. A kept header sends the messages
    /// `on` made when the header was last declared, so `on` must then make
    /// its message from its argument alone, not from a global that changes.
    ///
    /// # Panics
    ///
    /// In a debug build, if the model has no columns or a column's width is
    /// not finite and positive, or if `options` is out of range as
    /// [`VirtualListOptions`] says. A release build leaves the grid out and
    /// reports a [`DiagnosticKind::Misuse`](crate::DiagnosticKind::Misuse)
    /// diagnostic.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_core::{GridMsg, GridState, VirtualListOptions};
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # use glassmere_core::{GridColumn, GridModel, ItemId, ListModel, SortDirection};
    /// # struct People { rows: Vec<[&'static str; 2]>, columns: Vec<GridColumn> }
    /// # impl People {
    /// #     fn new() -> Self {
    /// #         let rows = vec![["Ada", "London"], ["Grace", "New York"]];
    /// #         Self { rows, columns: vec![GridColumn::new("Name", 160.0), GridColumn::new("City", 120.0)] }
    /// #     }
    /// # }
    /// # impl ListModel for People {
    /// #     fn len(&self) -> usize { self.rows.len() }
    /// #     fn item_id(&self, index: usize) -> ItemId { ItemId(index as u64) }
    /// #     fn index_of(&self, id: ItemId) -> Option<usize> { Some(id.0 as usize).filter(|row| *row < self.rows.len()) }
    /// #     fn label(&self, index: usize) -> String { self.rows[index][0].to_owned() }
    /// # }
    /// # impl GridModel for People {
    /// #     fn columns(&self) -> &[GridColumn] { &self.columns }
    /// #     fn cell(&self, row: usize, column: usize) -> String { self.rows[row][column].to_owned() }
    /// #     fn sort(&mut self, _column: usize, _direction: SortDirection) -> bool { false }
    /// # }
    /// # #[derive(Clone)]
    /// # enum Msg { Grid(GridMsg) }
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| ui.map(|_: Msg| (), |ui| {
    /// let model = People::new();
    /// let state = GridState::default();
    /// ui.data_grid(&model, &state, VirtualListOptions::default(), Msg::Grid);
    /// # }));
    /// ```
    #[track_caller]
    #[expect(
        clippy::too_many_lines,
        reason = "one declaration: its steps share about thirty locals"
    )]
    pub fn data_grid(
        &mut self,
        model: &impl GridModel,
        state: &GridState,
        options: VirtualListOptions,
        on: impl Fn(GridMsg) -> Msg + 'static,
    ) {
        // The header's handlers hold `on`. One that holds nothing is the
        // same on every frame, so only then can a header be kept, and only
        // for a model that gives revisions, which is how an application
        // asks for what was declared to be kept.
        let on_type = (core::mem::size_of_val(&on) == 0
            && !model.is_empty()
            && model.row_revision(0).is_some())
        .then(|| core::any::Any::type_id(&on));
        let on: Rc<dyn Fn(GridMsg) -> Msg> = Rc::new(on);
        let key = self.next_key();
        let columns = model.columns().to_vec();
        if columns.is_empty()
            || !columns
                .iter()
                .all(|column| column.width.is_finite() && column.width > 0.0)
        {
            self.misuse("grid columns need finite positive widths".to_owned());
            return;
        }
        // The same limits as a list or tree, checked before anything is
        // declared. The rows' own check, made on the height that is left for
        // them, then only has the extent of the model to add.
        if let Err(message) = options.check(0.0) {
            self.misuse(message.to_owned());
            return;
        }
        let count = columns.len();
        let visible = state.columns.visible(count);
        let widths: Vec<f32> = visible
            .iter()
            .map(|column| state.columns.width(*column, columns[*column].width))
            .collect();
        // What it declares follows its scroll and cursor, which no `Ui::memo`
        // state names.
        self.host.outside += 1;
        let rtl = self.context.direction() == crate::Direction::Rtl;
        let invalid_number = self.context.tr("glassmere-number-invalid", &[]);
        let domain = format!("grid-column:{}", key.describe());
        let filterable = columns.iter().any(|column| column.filterable);
        let rows = self
            .context
            .child(self.parent, &key, Kind::Column)
            .and_then(|grid| {
                self.context.child(
                    Some(grid),
                    &WidgetKey::Named("$rows".into()),
                    Kind::Collection,
                )
            });

        // The cursor, the sideways scroll and the open editor are the grid
        // node's. What only a grid understands arrives in its inbox.
        let mut grid = rows
            .map(|rows| self.context.take_grid(rows))
            .unwrap_or_default();
        let selected = state.rows.selected();
        // What the next batch is to send: the edits, and the row to go to.
        let mut sends = Vec::new();
        let mut inputs = core::mem::take(&mut grid.inbox);
        if !self.enabled {
            inputs.clear();
        }
        if !visible.contains(&grid.cursor) {
            grid.cursor = visible[0];
        }
        let editable = columns
            .get(grid.cursor)
            .is_some_and(|column| column.editor.is_some());
        let cursor_before = grid.cursor;
        // Where the keyboard goes once this declaration is reconciled.
        let (mut focus_editor, mut focus_rows) = (core::mem::take(&mut grid.focus_editor), false);
        grid.closing = false;
        // There is no editor to go back to without the row or the column. An
        // edit that was sent ends below, with what follows it.
        if let Some(edit) = &grid.edit
            && edit.waiting.is_none()
            && (model.index_of(edit.item).is_none() || !visible.contains(&edit.column))
        {
            grid.edit = None;
            focus_rows = rows
                .zip(self.context.focused())
                .is_some_and(|(rows, focused)| self.context.within(focused, rows));
        }
        // Whether typed text has just opened the editor.
        let mut typing = false;
        for input in inputs {
            let mut start = None;
            match input {
                // Enter opens an editable cell; elsewhere it activates the row.
                CollectionInput::Activate if editable => start = Some(None),
                CollectionInput::Activate => {
                    if let Some(item) = selected
                        && grid.edit.is_none()
                    {
                        sends.push(CollectionInput::Activated(item));
                    }
                }
                // The second press of it has opened an editable cell already,
                // and may have moved the cursor in this very batch.
                CollectionInput::DoubleClick(item) => {
                    if columns[grid.cursor].editor.is_none() && grid.edit.is_none() {
                        sends.push(CollectionInput::Activated(item));
                    }
                }
                CollectionInput::Cell { item, position } => {
                    let Some(&column) = visible.get(position) else {
                        continue;
                    };
                    // A second press on the current cell opens it.
                    let again =
                        grid.edit.is_none() && grid.cursor == column && grid.shown == Some(item);
                    grid.cursor = column;
                    start = again.then_some(None);
                }
                CollectionInput::Column(by) if grid.edit.is_none() => {
                    let at = visible
                        .iter()
                        .position(|column| *column == grid.cursor)
                        .unwrap_or(0);
                    grid.cursor = visible[at.saturating_add_signed(by).min(visible.len() - 1)];
                }
                CollectionInput::ScrollX(delta) => {
                    grid.scroll_x += if rtl { -delta } else { delta };
                }
                CollectionInput::Edit => start = Some(None),
                CollectionInput::Type(text) => match &mut grid.edit {
                    Some(edit) if typing => edit.text.push_str(&text),
                    _ => start = Some(Some(text)),
                },
                CollectionInput::EditKey { key, shift } => {
                    let step = if shift { -1 } else { 1 };
                    if key == crate::Key::Escape {
                        grid.edit = None;
                        focus_rows = true;
                    } else {
                        // Enter and Tab send the value first; a refused value
                        // keeps the editor open and the cursor where it is.
                        let after = if key == crate::Key::Enter {
                            After::Row(step)
                        } else {
                            After::Column(step)
                        };
                        if commit_edit(
                            model,
                            &mut grid,
                            &columns,
                            &invalid_number,
                            after,
                            &mut sends,
                            self.context,
                        ) {
                            finish_edit(after, &mut grid, &visible, &mut sends, &mut focus_rows);
                        }
                    }
                }
                _ => {}
            }
            if let Some(typed) = start {
                focus_editor |= if grid.edit.is_none() {
                    typing = typed.is_some();
                    begin_edit(
                        self.context,
                        model,
                        &mut grid,
                        &columns,
                        selected,
                        typed,
                        &mut sends,
                    )
                } else {
                    // One edit at a time: go back to the one that is open.
                    true
                };
            }
        }
        // A refusal the application reported answers the edit that waits for
        // it: the editor stays, shows why, and can be committed again.
        if state.refusals != grid.refusals_seen {
            grid.refusals_seen = state.refusals;
            if let (Some(edit), Some((item, column, message))) = (&mut grid.edit, &state.refusal)
                && edit.waiting.is_some()
                && edit.item == *item
                && edit.column == *column
            {
                edit.error = Some(message.clone());
                edit.waiting = None;
            }
        }
        // An edit the model has taken is over.
        if let Some(edit) = &grid.edit
            && let Some(after) = edit.waiting
            && model
                .index_of(edit.item)
                .is_none_or(|row| model.value(row, edit.column) != edit.original)
        {
            grid.edit = None;
            finish_edit(after, &mut grid, &visible, &mut sends, &mut focus_rows);
        }

        // Filters: typing waits for a pause, which the kernel times; text the
        // application set applies at once. The view reports what is pending.
        let wanted = state.wanted_filters();
        let pending = wanted.as_slice() != state.applied_filters();
        let mut typed_filter = false;
        // Which columns exist this frame. The first declaration does not know
        // its width yet and shows everything; the next one knows.
        let viewport = rows.and_then(|rows| self.context.read_viewport(rows, Axis::Horizontal));
        if viewport.is_none() {
            self.await_layout();
        }
        // An editor that is to take the keyboard is brought into view, as is
        // the cell the cursor moved to.
        let editor = grid.edit.as_ref().filter(|_| focus_editor);
        let (reveal_row, reveal_column) = match editor {
            Some(edit) => (Some(edit.item), Some(edit.column)),
            None => (None, (grid.cursor != cursor_before).then_some(grid.cursor)),
        };
        // Focus can only be asked for inside a row that exists already.
        if let (Some(item), Some(rows)) = (reveal_row, rows) {
            let row = WidgetKey::named(self.context.name_of(format_args!("item-{}", item.0)));
            if (self.context)
                .child(Some(rows), &row, Kind::CollectionRow)
                .is_none()
            {
                grid.focus_editor = core::mem::take(&mut focus_editor);
                self.request_redraw();
            }
        }
        let plan = ColumnPlan::new(
            &visible,
            &widths,
            state.columns.frozen,
            // A grid as wide as its content is zero wide with no rows, which
            // as a viewport would leave out every column, and so the width,
            // for good.
            viewport
                .filter(|width| *width > 0.0)
                .unwrap_or(f32::INFINITY),
            &mut grid.scroll_x,
            reveal_column,
            rtl,
        );
        // Rows whose editor has just closed get the keyboard below.
        let rows_focused =
            rows.is_some_and(|rows| focus_rows || self.context.focused() == Some(rows));
        let theme = self.context.theme();
        // The text of a refused edit is read on `danger` in the colour the
        // contrast checker pairs with it, and the caret follows the text. No
        // colour is read on `danger` and on `highlight`, so text selected in
        // the cell is below 4.5:1.
        let (cursor_fill, error_fill, error_text, footer_fill) = (
            theme.control_hover,
            theme.danger,
            theme.window,
            theme.control,
        );
        let fills = RowFills {
            cursor: cursor_fill,
            selected: theme.selection,
            even: theme.row,
            odd: theme.row_alternate,
        };
        let footer = model.footer();
        // Set by the editor in its cell, applied after the rows are declared:
        // a choice was picked, or the keyboard left the cell.
        let (mut picked, mut left) = (false, false);
        // An editor scrolled out of view is not declared to say it was left.
        if rows_focused && let Some(edit) = &mut grid.edit {
            left = core::mem::take(&mut edit.focused);
        }
        // What a row is declared from besides the model: the columns and the
        // row height for every row, the cell cursor for the selected one. The
        // row being edited is declared every frame.
        let (cursor, editing) = (grid.cursor, grid.edit.as_ref().map(|edit| edit.item));
        let align = |column| model.column_align(column);
        let line = plan.line(options.row_height, align);
        let seen = move |item, is_selected: bool| {
            (editing != Some(item)).then(|| {
                line ^ if is_selected {
                    (cursor as u64 + 1) << 1 | u64::from(rows_focused)
                } else {
                    0
                }
            })
        };
        self.group(
            key,
            Kind::Column,
            {
                let mut wrapper = Style {
                    width: options.style.width,
                    gap: 0.0,
                    ..Style::default()
                };
                if options.fill {
                    // The header and the footer take what they need and the
                    // rows, which also grow, share the rest: the wrapper
                    // has to be what the parent leaves, or they have none.
                    wrapper.height = Length::Px(0.0);
                    wrapper.min_height = Length::Px(0.0);
                    wrapper.grow = 1.0;
                    wrapper.shrink = 1.0;
                }
                wrapper
            },
            |ui| {
                let parts = GridParts {
                    columns: &columns,
                    state,
                    plan: &plan,
                    visible: &visible,
                    on: &on,
                    row_height: options.row_height,
                    align: &align,
                };
                // Everything the header is declared from, when it can be
                // kept. An open menu may be one of its own, which is declared
                // from where the pointer is in it.
                let header = on_type.filter(|_| !ui.context.any_popup()).map(|on| {
                    use core::hash::{Hash, Hasher};
                    let mut hasher = crate::collections::StableHasher::new();
                    (line, on, rtl, ui.enabled, ui.context.looks(), ui.text).hash(&mut hasher);
                    // Its handlers hold where every column is, and `line`
                    // has only those in view.
                    let layout = &state.columns;
                    (&layout.order, &layout.hidden, layout.frozen).hash(&mut hasher);
                    for (column, width) in &layout.widths {
                        (column, width.to_bits()).hash(&mut hasher);
                    }
                    state
                        .sort
                        .map(|(column, direction)| (column, direction == SortDirection::Ascending))
                        .hash(&mut hasher);
                    for column in &columns {
                        (&column.label, column.sortable).hash(&mut hasher);
                    }
                    hasher.finish()
                });
                grid_header(ui, &parts, &domain, rtl, header);
                if filterable {
                    typed_filter |= grid_filters(ui, &parts);
                }
                let header_rows = if filterable { 2.0 } else { 1.0 };
                // The boxes of a row of cells follow from the column widths
                // alone, unless the layout would make a cell taller: one
                // lower than its padding of 6 a side. No column is narrower.
                // ponytail: left-to-right only; a right-to-left grid goes
                // by the layout.
                let fixed = !rtl && options.row_height >= 12.0 && ui.context.placing();
                let nav = ui.rows(
                    WidgetKey::named("$rows"),
                    model,
                    &state.rows,
                    VirtualListOptions {
                        height: (options.height
                            - options.row_height * (header_rows + footer.len() as f32)
                            - plan.bar_height())
                        .max(1.0),
                        ..options.clone()
                    },
                    CollectionKind::Grid,
                    reveal_row,
                    seen,
                    |ui, model, index, is_selected| {
                        let item = model.item_id(index);
                        spread(
                            ui,
                            "$cells",
                            options.row_height,
                            &plan,
                            // A row with an editor in it goes by the layout.
                            fixed && grid.edit.as_ref().is_none_or(|edit| edit.item != item),
                            &mut |ui, position, column, width| {
                                let cell = Style {
                                    width: Length::Px(width),
                                    height: Length::Px(options.row_height),
                                    padding: 6.0,
                                    ..Style::default()
                                };
                                let cursor = grid.cursor;
                                if let Some(edit) = grid
                                    .edit
                                    .as_mut()
                                    .filter(|edit| edit.item == item && edit.column == column)
                                {
                                    // The editor takes the cell's place.
                                    let descriptor = &columns[column];
                                    // A number cell is a number field: Up and Down,
                                    // PageUp and PageDown, the wheel and assistive
                                    // technology step its draft, which stays a draft
                                    // until Enter or Tab stores it.
                                    let number = if let Some(crate::CellEditor::Number(options)) =
                                        &descriptor.editor
                                    {
                                        let from = match edit.original {
                                            crate::CellValue::Number(number) => number,
                                            _ => options.constrain(0.0),
                                        };
                                        let step = if options.step > 0.0 {
                                            options.step
                                        } else {
                                            1.0
                                        };
                                        if let Some((text, steps)) =
                                            ui.take_number(&WidgetKey::Named("$edit".into()))
                                        {
                                            edit.text = text;
                                            if let Some(steps) = steps {
                                                let base = options
                                                    .parse_in(ui.context, &edit.text)
                                                    .unwrap_or(from);
                                                let next = options.constrain(base + steps * step);
                                                edit.text = options.bare_in(ui.context, next);
                                                edit.error = None;
                                            }
                                        }
                                        Some(crate::NumericValue {
                                            value: options
                                                .parse_in(ui.context, &edit.text)
                                                .unwrap_or(from),
                                            min: options.min,
                                            max: options.max,
                                            step,
                                        })
                                    } else {
                                        None
                                    };
                                    let mut style = Style {
                                        padding: 4.0,
                                        radius: 0.0,
                                        ..Style::button()
                                    }
                                    .width(Length::Px(width))
                                    .height(Length::Px(options.row_height));
                                    if edit.error.is_some() {
                                        style.background = Some(error_fill);
                                        style.foreground = Some(error_text);
                                    }
                                    let response = match &descriptor.editor {
                                        Some(crate::CellEditor::Choice(choices)) => {
                                            let choices: Vec<&str> =
                                                choices.iter().map(String::as_str).collect();
                                            let (response, changed) = ui.combo_box_at(
                                                "$edit",
                                                descriptor.label.clone(),
                                                &mut edit.choice,
                                                &choices,
                                                style,
                                            );
                                            // Picking a choice is the whole edit.
                                            picked |= changed;
                                            response
                                        }
                                        _ => {
                                            ui.text_input_at(
                                                "$edit",
                                                descriptor.label.clone(),
                                                &mut edit.text,
                                                "",
                                                style,
                                                number,
                                            )
                                            .0
                                        }
                                    };
                                    if let Some(error) = &edit.error {
                                        ui.tooltip(error.clone());
                                    }
                                    if focus_editor {
                                        ui.request_focus("$edit");
                                    }
                                    // Leaving the cell any other way sends the value too.
                                    // Asking has the view declared again when the
                                    // keyboard comes or goes.
                                    let focused = response.focused();
                                    left |= edit.focused && !focused;
                                    // Once: a refused draft is not sent again
                                    // until the editor has had the keyboard.
                                    edit.focused = focused || focus_editor;
                                    return;
                                }
                                let current = is_selected && column == cursor && rows_focused;
                                let look = model.cell_style(index, column);
                                // A model that styles nothing is a constant here.
                                let (background, foreground) =
                                    if look.background.is_none() && look.foreground.is_none() {
                                        (current.then_some(cursor_fill), None)
                                    } else {
                                        cell_colors(&look, fills, index, is_selected, current)
                                    };
                                ui.label_at(
                                    ui.context.name_of(format_args!("{column}")),
                                    model.cell(index, column),
                                    Style {
                                        background,
                                        foreground,
                                        text_align: aligned(
                                            look.align.unwrap_or_else(|| align(column)),
                                        ),
                                        ..cell
                                    },
                                );
                                ui.set_control(Control::Widget(Box::new(GridCell {
                                    row: index,
                                    column: position,
                                    header: false,
                                    sort: None,
                                })));
                            },
                        );
                    },
                );
                ui.set_handler(rows_handler(on.clone(), nav));
                if !footer.is_empty() {
                    grid_footer(ui, &parts, &footer, model.len(), footer_fill);
                }
                plan.scrollbar(ui, rtl);
                if focus_rows || core::mem::take(&mut grid.refocus) {
                    ui.request_focus("$rows");
                }
            },
        );
        if picked || left {
            let after = if picked {
                After::Refocus
            } else {
                After::Nothing
            };
            grid.closing = commit_edit(
                model,
                &mut grid,
                &columns,
                &invalid_number,
                after,
                &mut sends,
                self.context,
            );
            if grid.closing {
                // The combo box that had the keyboard is gone with the editor:
                // the next declaration hands the keyboard back to the rows.
                finish_edit(after, &mut grid, &visible, &mut sends, &mut focus_rows);
            }
            // The cell is declared already, with the editor and without the
            // reason of a refusal.
            self.request_redraw();
        }
        let queued = !sends.is_empty();
        // Filters this grid already sent and the application has not applied
        // are not sent again, and do not keep frames coming. Those of a new
        // grid wait for its rows, which the next declaration has.
        let mut waiting = pending && rows.is_some();
        if let Some(rows) = rows {
            if pending {
                if typed_filter || self.context.grid_filters_waiting(rows) {
                    self.context
                        .note_grid_filters(rows, FilterNote::Waiting(wanted));
                } else if self.context.grid_filters_sent(rows, &wanted) {
                    self.context
                        .note_grid_filters(rows, FilterNote::Sent(wanted));
                    waiting = false;
                } else {
                    // Set from code: the model hears about it at once.
                    self.context
                        .queue_grid_input(rows, CollectionInput::FiltersDue);
                    self.context
                        .note_grid_filters(rows, FilterNote::Sent(wanted));
                }
            } else {
                self.context.note_grid_filters(rows, FilterNote::Applied);
            }
            for input in sends.drain(..) {
                self.context.queue_grid_input(rows, input);
            }
            grid.shown = selected;
            grid.takes_text = matches!(
                columns.get(grid.cursor).and_then(|it| it.editor.as_ref()),
                Some(crate::CellEditor::Text | crate::CellEditor::Number(_))
            );
            self.context.put_grid(rows, grid);
        }
        // Frames until what was queued has been sent, and until the delay of
        // typed filters is over.
        if waiting || queued {
            self.request_redraw();
        }
        self.set_control(Control::Widget(Box::new(GridWidget {
            label: self.name_or(options.label, "glassmere-list-items"),
            rows: model.len() + footer.len(),
            columns: visible.len(),
        })));
    }
}

/// The end edge of each header that a pointer drags to resize its column, in
/// logical pixels.
const SIZER: f32 = 5.0;
/// What one "Wider" or "Narrower" of the column menu changes.
const WIDTH_STEP: f32 = 20.0;

/// What the header, the filter row and the footer of one grid read.
struct GridParts<'g, Msg> {
    columns: &'g [crate::GridColumn],
    state: &'g GridState,
    plan: &'g ColumnPlan,
    /// The columns shown, in the order they are shown.
    visible: &'g [usize],
    on: &'g Rc<dyn Fn(GridMsg) -> Msg>,
    row_height: f32,
    /// Where the text of a model column sits, from `GridModel::column_align`.
    align: &'g dyn Fn(usize) -> TextAlign,
}

/// What a cell of this alignment sets as its `text_align`: the start sets none,
/// so a cell with no alignment still takes what the style above the grid says.
fn aligned(align: TextAlign) -> Option<TextAlign> {
    (align != TextAlign::Start).then_some(align)
}

/// The fills a body cell is drawn over, in the theme in use.
#[derive(Clone, Copy)]
struct RowFills {
    /// The current cell's.
    cursor: Color,
    /// A selected row's.
    selected: Color,
    /// An even row's, and an odd row's.
    even: Color,
    odd: Color,
}

/// The fill and the text colour of row `index`'s body cell with this `look`.
/// A fill of its own is moved half way to the cursor's on the current cell and
/// half way to the selection's on a selected row, so the cell shows both what
/// the application gave it and where the user is; a cell with none has the
/// cursor's on the current cell and the row's otherwise. A text colour that
/// cannot be read on what is under it is moved just far enough that it can.
fn cell_colors(
    look: &CellStyle,
    fills: RowFills,
    index: usize,
    selected: bool,
    current: bool,
) -> (Option<Color>, Option<Color>) {
    use crate::animation::lerp_color;
    let fill = match look.background {
        Some(own) if current => Some(lerp_color(own, fills.cursor, 0.5)),
        Some(own) if selected => Some(lerp_color(own, fills.selected, 0.5)),
        own => own.or(current.then_some(fills.cursor)),
    };
    let foreground = look.foreground.map(|ink| {
        let row = match (selected, index % 2) {
            (true, _) => fills.selected,
            (false, 0) => fills.even,
            (false, _) => fills.odd,
        };
        crate::contrast::legible(
            ink,
            fill.map_or(row, |fill| crate::contrast::over(fill, row)),
        )
    });
    (fill, foreground)
}

/// Leaves the header as it is, its handlers too, when it was last declared
/// from `hash` and no input waits in it for a declaration. Returns whether
/// it did.
fn keep_header<Msg: 'static>(ui: &mut Ui<'_, Msg>, hash: u64, height: f32) -> bool {
    let header = (ui.context).child(ui.parent, &WidgetKey::named("$header"), Kind::Row);
    let kept = header.is_some_and(|id| {
        ui.context.memo_hash(id) == Some(hash) && !ui.context.awaits_declaration(id)
    });
    if kept {
        ui.row_at("$header", line_style(height), |_| {});
        ui.set_control(Control::Memo(hash));
        ui.context.count_skipped();
    }
    kept
}

/// The header row: for each column a sort button that is also a drag source
/// and a drop target for reordering, a resize handle, and a context menu.
fn grid_header<Msg: 'static>(
    ui: &mut Ui<'_, Msg>,
    parts: &GridParts<'_, Msg>,
    domain: &str,
    rtl: bool,
    kept_by: Option<u64>,
) {
    let (columns, state, on, visible) = (parts.columns, parts.state, parts.on, parts.visible);
    if kept_by.is_some_and(|hash| keep_header(ui, hash, parts.row_height)) {
        return;
    }
    // Menu entries name physical directions; the start is on the right in a
    // right-to-left grid.
    let (toward_start, toward_end) = if rtl {
        ("glassmere-grid-move-right", "glassmere-grid-move-left")
    } else {
        ("glassmere-grid-move-left", "glassmere-grid-move-right")
    };
    let (toward_start, toward_end) = (
        ui.context.tr(toward_start, &[]),
        ui.context.tr(toward_end, &[]),
    );
    let layout = Rc::new(state.columns.clone());
    let visible_shared = Rc::new(visible.to_vec());
    let domain = domain.to_owned();
    spread(
        ui,
        "$header",
        parts.row_height,
        parts.plan,
        false,
        &mut |ui, position, column, width| {
            let descriptor = &columns[column];
            let direction = state
                .sort
                .filter(|(selected, _)| *selected == column)
                .map(|(_, direction)| direction);
            let align = (parts.align)(column);
            let label = header_label(&descriptor.label, direction, align);
            // The start edge of a header's text is where a body cell's is. In
            // another alignment the button reaches to the end of the column,
            // under the resize handle, which lies over its last few pixels.
            let beneath = align != TextAlign::Start;
            let reach = if beneath { width } else { width - SIZER };
            let cell = Style {
                width: Length::Px(width),
                height: Length::Px(parts.row_height),
                gap: 0.0,
                ..Style::default()
            };
            let (actions, menu) = column_menu(
                ui.context,
                parts,
                column,
                position,
                width,
                (&toward_start, &toward_end),
            );
            let pick = column_pick(parts, &layout, &visible_shared, actions, column);
            let domain = &domain;
            ui.at(column.to_string())
                .context_menu_with(&menu, cell.clone(), pick, |ui| {
                    ui.row_at("$cell", cell.clone(), |ui| {
                        // Unnamed, so pointer-only: the menu is the keyboard path.
                        let payload = crate::DragPayload::Item {
                            domain: domain.clone(),
                            id: crate::ItemId(column as u64),
                        };
                        let grip = cell.clone().width(Length::Px(reach));
                        // The drop's handler follows: it takes only this
                        // grid's columns.
                        let target = DropTargetBuilder::new("", crate::DropKind::Item);
                        ui.at("$drop").drop_target(grip.clone(), target, |ui| {
                            let source = DragSourceBuilder::new("", payload);
                            ui.at("$drag").drag_source(grip, source, |ui| {
                                let sort = Style {
                                    padding: 6.0,
                                    radius: 0.0,
                                    text_align: aligned(align),
                                    ..Style::button()
                                }
                                .width(Length::Px(reach))
                                .height(Length::Px(parts.row_height))
                                // Tab passes a header that does nothing.
                                .focusable(descriptor.sortable);
                                // A column that does not sort still moves,
                                // resizes and has its menu: it is not greyed.
                                ui.button_at("$sort", label, true, sort);
                                if descriptor.sortable {
                                    let next = if direction == Some(SortDirection::Ascending) {
                                        SortDirection::Descending
                                    } else {
                                        SortDirection::Ascending
                                    };
                                    ui.set_handler(crate::app::Handler::Message(on(
                                        GridMsg::Sort(column, next),
                                    )));
                                }
                                ui.set_control(Control::Widget(Box::new(GridCell {
                                    row: 0,
                                    column: position,
                                    header: true,
                                    sort: direction,
                                })));
                            });
                        });
                        header_edge(ui, parts, column, width, domain, beneath.then_some(rtl));
                    });
                });
        },
    );
    if let Some(hash) = kept_by {
        ui.set_control(Control::Memo(hash));
    }
}

/// The text of a header: the label and the arrow of the sort. An `End` header
/// has its arrow before the label, so that the label, which the numbers below
/// end with, stays where it is.
fn header_label(label: &str, direction: Option<SortDirection>, align: TextAlign) -> String {
    let arrow = match direction {
        Some(SortDirection::Ascending) => "↑",
        Some(SortDirection::Descending) => "↓",
        None => return label.to_owned(),
    };
    if align == TextAlign::End {
        format!("{arrow} {label}")
    } else {
        format!("{label} {arrow}")
    }
}

/// What an entry of a column's menu does.
#[derive(Clone, Copy)]
enum ColumnAction {
    MoveStart,
    MoveEnd,
    Wider,
    Narrower,
    Hide,
    ShowAll,
    Reset,
    Freeze,
    Unfreeze,
}

/// The entries of a column's menu, and what each does while it can be picked.
/// The two labels are those of the entries that move the column.
fn column_menu<Msg: 'static>(
    context: &crate::Context,
    parts: &GridParts<'_, Msg>,
    column: usize,
    position: usize,
    width: f32,
    (toward_start, toward_end): (&str, &str),
) -> ([Option<ColumnAction>; 9], [crate::MenuItem; 9]) {
    let (columns, state, visible) = (parts.columns, parts.state, parts.visible);
    let count = columns.len();
    let descriptor = &columns[column];
    let text = |key: &str| context.tr(key, &[]);
    let named = |key: &str| context.tr(key, &[("name", descriptor.label.as_str().into())]);
    let item = |label: &str, enabled| crate::MenuItem {
        enabled,
        ..crate::MenuItem::new(label)
    };
    let entries = [
        (ColumnAction::MoveStart, item(toward_start, position > 0)),
        (
            ColumnAction::MoveEnd,
            item(toward_end, position + 1 < visible.len()),
        ),
        (
            ColumnAction::Wider,
            item(
                &text("glassmere-grid-wider"),
                width < crate::GridColumns::MAX_WIDTH,
            ),
        ),
        (
            ColumnAction::Narrower,
            item(
                &text("glassmere-grid-narrower"),
                width > crate::GridColumns::MIN_WIDTH,
            ),
        ),
        (
            ColumnAction::Hide,
            item(&named("glassmere-grid-hide"), visible.len() > 1),
        ),
        (
            ColumnAction::ShowAll,
            item(&text("glassmere-grid-show-all"), visible.len() < count),
        ),
        (
            ColumnAction::Reset,
            item(&text("glassmere-grid-reset"), true),
        ),
        (
            ColumnAction::Freeze,
            item(
                &named("glassmere-grid-freeze"),
                state.columns.frozen != position + 1,
            ),
        ),
        (
            ColumnAction::Unfreeze,
            item(&text("glassmere-grid-unfreeze"), state.columns.frozen > 0),
        ),
    ];
    (
        entries
            .each_ref()
            .map(|(action, item)| item.enabled.then_some(*action)),
        entries.map(|(_, item)| item),
    )
}

/// The handler of a column's menu: what a pick sends to change the columns.
fn column_pick<Msg: 'static>(
    parts: &GridParts<'_, Msg>,
    layout: &Rc<crate::GridColumns>,
    visible_shared: &Rc<Vec<usize>>,
    actions: [Option<ColumnAction>; 9],
    column: usize,
) -> crate::app::Handler<Msg> {
    let count = parts.columns.len();
    // A pick sends what it does to the columns.
    let (on_pick, layout, visible_now) = (parts.on.clone(), layout.clone(), visible_shared.clone());
    let default_width = parts.columns[column].width;
    crate::app::Handler::Map(Box::new(move |update| {
        let ControlUpdate::Choice(index) = update else {
            return None;
        };
        let action = actions.get(index).copied().flatten()?;
        let width = layout.width(column, default_width);
        let message = match action {
            ColumnAction::MoveStart | ColumnAction::MoveEnd => {
                let mut next = (*layout).clone();
                let start = matches!(action, ColumnAction::MoveStart);
                next.shift(count, column, if start { -1 } else { 1 });
                GridMsg::MoveColumn(next.order)
            }
            ColumnAction::Wider => GridMsg::ResizeColumn(column, width + WIDTH_STEP),
            ColumnAction::Narrower => GridMsg::ResizeColumn(column, width - WIDTH_STEP),
            ColumnAction::Hide => GridMsg::HideColumn(column),
            ColumnAction::ShowAll => GridMsg::ShowAllColumns,
            ColumnAction::Reset => GridMsg::ResetColumns,
            ColumnAction::Freeze => {
                let at = visible_now.iter().position(|other| *other == column);
                GridMsg::FreezeColumns(at.map_or(0, |at| at + 1))
            }
            ColumnAction::Unfreeze => GridMsg::FreezeColumns(0),
        };
        Some(on_pick(message))
    }))
}

/// The end of a column's header: where a dropped header lands, and the
/// handle that resizes the column. `over` is `Some(rtl)` when the header's
/// button reaches under the handle, which then lies over the end of the column
/// by its edge in that direction, and `None` when the handle follows the button.
fn header_edge<Msg: 'static>(
    ui: &mut Ui<'_, Msg>,
    parts: &GridParts<'_, Msg>,
    column: usize,
    width: f32,
    domain: &str,
    over: Option<bool>,
) {
    let (columns, state, on, visible) = (parts.columns, parts.state, parts.on, parts.visible);
    let resize_label = ui.context.tr(
        "glassmere-grid-resize",
        &[("name", columns[column].label.as_str().into())],
    );
    let arranged = state.columns.arranged(columns.len());
    let (drop_domain, visible_now, on_drop) = (domain.to_owned(), visible.to_vec(), on.clone());
    ui.set_handler(crate::app::Handler::Map(Box::new(
        move |update| match update {
            ControlUpdate::Drop(crate::DragPayload::Item { domain: from, id })
                if from == drop_domain =>
            {
                Some(on_drop(GridMsg::MoveColumn(moved_order(
                    &arranged,
                    &visible_now,
                    id.0 as usize,
                    column,
                ))))
            }
            _ => None,
        },
    )));
    let sizer = Style::default()
        .width(Length::Px(SIZER))
        .height(Length::Px(parts.row_height));
    ui.push(Element {
        style: match over {
            None => sizer,
            Some(false) => sizer.offset_end(0.0, 0.0),
            Some(true) => sizer.offset(0.0, 0.0),
        },
        enabled: ui.enabled,
        control: Control::Sizer {
            label: resize_label,
            size: width,
            min: crate::GridColumns::MIN_WIDTH,
            max: crate::GridColumns::MAX_WIDTH,
        },
        ..Element::new(WidgetKey::Named("$size".into()), Kind::Divider)
    });
    let on_resize = on.clone();
    ui.set_handler(crate::app::Handler::Map(Box::new(
        move |update| match update {
            ControlUpdate::Number(size) => {
                Some(on_resize(GridMsg::ResizeColumn(column, size as f32)))
            }
            _ => None,
        },
    )));
}

/// The filter row under the header: a text field for each filterable column.
/// Returns whether one of them was typed in since the last declaration.
fn grid_filters<Msg: 'static>(ui: &mut Ui<'_, Msg>, parts: &GridParts<'_, Msg>) -> bool {
    let mut typed = false;
    spread(
        ui,
        "$filters",
        parts.row_height,
        parts.plan,
        false,
        &mut |ui, _, column, width| {
            let descriptor = &parts.columns[column];
            let field = Style {
                padding: 4.0,
                radius: 0.0,
                ..Style::button()
            }
            .width(Length::Px(width))
            .height(Length::Px(parts.row_height));
            if descriptor.filterable {
                typed |= ui
                    .context
                    .child(
                        ui.parent,
                        &WidgetKey::Named(column.to_string()),
                        Kind::TextInput,
                    )
                    .is_some_and(|id| ui.context.text_typed(id));
                let mut shown = parts
                    .state
                    .filters
                    .get(&column)
                    .cloned()
                    .unwrap_or_default();
                ui.text_input_at(
                    column.to_string(),
                    ui.context.tr(
                        "glassmere-grid-filter",
                        &[("name", descriptor.label.as_str().into())],
                    ),
                    &mut shown,
                    &ui.context.tr("glassmere-filter-placeholder", &[]),
                    field,
                    None,
                );
                let on_filter = parts.on.clone();
                ui.set_handler(crate::app::Handler::Field {
                    change: Some(Box::new(move |update| match update {
                        ControlUpdate::Text(text) => {
                            Some(on_filter(GridMsg::Filter { column, text }))
                        }
                        _ => None,
                    })),
                    submit: None,
                });
            } else {
                ui.label_at(
                    column.to_string(),
                    "",
                    field.background(glassmere_scene::Color::TRANSPARENT),
                );
            }
        },
    );
    typed
}

/// The footer rows the model pins under the body, in the same columns.
fn grid_footer<Msg: 'static>(
    ui: &mut Ui<'_, Msg>,
    parts: &GridParts<'_, Msg>,
    footer: &[Vec<String>],
    first_row: usize,
    fill: glassmere_scene::Color,
) {
    // Pinned under the body, in the same columns.
    ui.column_at("$footer", Style::default().gap(0.0), |ui| {
        for (index, texts) in footer.iter().enumerate() {
            spread(
                ui,
                &index.to_string(),
                parts.row_height,
                parts.plan,
                false,
                &mut |ui, position, column, width| {
                    let text = texts.get(column).cloned().unwrap_or_default();
                    ui.label_at(
                        column.to_string(),
                        text,
                        Style {
                            width: Length::Px(width),
                            height: Length::Px(parts.row_height),
                            padding: 6.0,
                            background: Some(fill),
                            font_weight: Some(700),
                            text_align: aligned((parts.align)(column)),
                            ..Style::default()
                        },
                    );
                    ui.set_control(Control::Widget(Box::new(GridCell {
                        row: first_row + index,
                        column: position,
                        header: false,
                        sort: None,
                    })));
                },
            );
        }
    });
}

/// The data grid, named by its label.
#[derive(Clone, Debug, PartialEq)]
struct GridWidget {
    label: String,
    /// Its rows, footer rows included and header rows not.
    rows: usize,
    /// The columns it shows.
    columns: usize,
}

impl WidgetKind for GridWidget {
    fn label(&self) -> Option<&str> {
        Some(&self.label)
    }

    fn role(&self) -> Option<Role> {
        Some(Role::Grid)
    }

    fn collection_info(&self) -> Option<CollectionInfo> {
        Some(CollectionInfo {
            item: None,
            index: 0,
            total: self.rows,
            level: 0,
            column: None,
            columns: Some(self.columns),
            sort: None,
        })
    }
}

/// A cell of the data grid, or a header, at its row in the model and its
/// display position.
#[derive(Clone, Debug, PartialEq)]
struct GridCell {
    row: usize,
    column: usize,
    header: bool,
    sort: Option<SortDirection>,
}

/// Whether `widget` is the grid's own cell, which paints nothing itself.
pub(crate) fn is_grid_cell(widget: &dyn WidgetKind) -> bool {
    (widget as &dyn core::any::Any).is::<GridCell>()
}

impl WidgetKind for GridCell {
    fn role(&self) -> Option<Role> {
        Some(if self.header {
            Role::ColumnHeader
        } else {
            Role::Cell
        })
    }

    fn collection_info(&self) -> Option<CollectionInfo> {
        Some(CollectionInfo {
            item: None,
            index: self.row,
            total: 0,
            level: 0,
            column: Some(self.column),
            columns: None,
            sort: self.sort,
        })
    }
}
