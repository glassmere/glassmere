//! Cell editing in a data grid: opening an editor, committing its value and
//! what follows a commit.

// Needed where `core` lacks the method (the MSRV); unused where `core` has it.
#[cfg(not(feature = "std"))]
#[allow(
    unused_imports,
    reason = "newer compilers have these float methods in `core`; older ones, down to the MSRV, need the trait"
)]
use crate::float::FloatExt as _;
use crate::{
    GridModel,
    collection::{After, CollectionInput, GridNode, NodeEdit},
};
use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;

/// Opens the editor of the current cell, or sends the toggled value of a
/// bool cell. `typed` replaces the content of a text or number cell. Returns
/// whether an editor opened and wants the keyboard.
pub(super) fn begin_edit(
    context: &crate::Context,
    model: &impl GridModel,
    grid: &mut GridNode,
    columns: &[crate::GridColumn],
    selected: Option<crate::ItemId>,
    typed: Option<String>,
    sends: &mut Vec<CollectionInput>,
) -> bool {
    let column = grid.cursor;
    let Some(item) = selected else {
        return false;
    };
    let (Some(row), Some(editor)) = (
        model.index_of(item),
        columns
            .get(column)
            .and_then(|column| column.editor.as_ref()),
    ) else {
        return false;
    };
    let value = model.value(row, column);
    let original = value.clone();
    let (text, choice) = match (editor, value) {
        (crate::CellEditor::Bool, value) => {
            // Typed text is not a request to toggle; Space and Enter are.
            if typed.is_some() {
                return false;
            }
            let next = !matches!(value, crate::CellValue::Bool(true));
            sends.push(CollectionInput::EditValue {
                item,
                column,
                value: crate::CellValue::Bool(next),
            });
            return false;
        }
        (crate::CellEditor::Choice(choices), value) => {
            let choice = match value {
                crate::CellValue::Choice(choice) => choice,
                _ => 0,
            };
            (String::new(), choice.min(choices.len().saturating_sub(1)))
        }
        // The draft is the bare number: the unit is shown, not typed.
        (crate::CellEditor::Number(options), crate::CellValue::Number(number)) => {
            (options.bare_in(context, number), 0)
        }
        (_, crate::CellValue::Text(text)) => (text, 0),
        _ => (model.cell(row, column), 0),
    };
    grid.edit = Some(NodeEdit {
        item,
        column,
        text: typed.unwrap_or_else(|| text.clone()),
        choice,
        error: None,
        focused: false,
        start_text: text,
        start_choice: choice,
        original,
        waiting: None,
    });
    true
}

/// Sends the open editor's value. Returns whether the edit is over: there was
/// nothing to store, or the value is what the cell already held. Otherwise it
/// stays open until the model's value for the cell changes (`finish_edit`
/// then runs), or the user cancels; a number that does not parse keeps it
/// open with the reason.
pub(super) fn commit_edit(
    model: &impl GridModel,
    grid: &mut GridNode,
    columns: &[crate::GridColumn],
    // What to say about text that is not a number, in the user's language.
    invalid: &str,
    after: After,
    sends: &mut Vec<CollectionInput>,
    context: &crate::Context,
) -> bool {
    let Some(edit) = &mut grid.edit else {
        return true;
    };
    if edit.waiting.is_some() {
        return false;
    }
    let (Some(_), Some(editor)) = (
        model.index_of(edit.item),
        columns
            .get(edit.column)
            .and_then(|column| column.editor.as_ref()),
    ) else {
        // The row or the column went away while it was being edited.
        grid.edit = None;
        return true;
    };
    if edit.text == edit.start_text && edit.choice == edit.start_choice {
        grid.edit = None;
        return true;
    }
    let value = match editor {
        crate::CellEditor::Number(options) => match options.parse_in(context, &edit.text) {
            Some(number) => crate::CellValue::Number(number),
            None => {
                edit.error = Some(invalid.to_owned());
                return false;
            }
        },
        crate::CellEditor::Choice(_) => crate::CellValue::Choice(edit.choice),
        _ => crate::CellValue::Text(edit.text.clone()),
    };
    // The draft reads differently (`30.0`, a clamped or snapped number) but is
    // the value the cell holds: the model's value will not change, so waiting
    // for it to would keep the editor open for good.
    if value == edit.original {
        grid.edit = None;
        return true;
    }
    sends.push(CollectionInput::EditValue {
        item: edit.item,
        column: edit.column,
        value,
    });
    edit.error = None;
    edit.waiting = Some(after);
    false
}

/// What follows an edit that ended.
pub(super) fn finish_edit(
    after: After,
    grid: &mut GridNode,
    visible: &[usize],
    sends: &mut Vec<CollectionInput>,
    focus_rows: &mut bool,
) {
    match after {
        After::Nothing => {}
        After::Row(step) => {
            sends.push(CollectionInput::Move(step));
            *focus_rows = true;
        }
        After::Column(step) => {
            let at = visible
                .iter()
                .position(|column| *column == grid.cursor)
                .unwrap_or(0);
            grid.cursor = visible[at.saturating_add_signed(step).min(visible.len() - 1)];
            *focus_rows = true;
        }
        After::Refocus => grid.refocus = true,
    }
}
