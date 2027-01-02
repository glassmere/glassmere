//! The side panel of the Tree and Accessibility tabs: everything known about
//! the selected node. Kept out of the tabs for its size.

use super::InspectorMsg;
use crate::model::{InspectedNode, InspectorModel};
use glassmere_core::{Button, Label};
use glassmere_core::{Length, NodeSnapshot, Style, TextWrap, Ui};
use glassmere_scene::Color;

/// The properties that differ from the default and that `details` does not
/// print line by line (the box model, paint, the pointer and the rest).
fn also_set(style: &Style) -> String {
    let default = Style::default();
    let mut set = Vec::new();
    macro_rules! differs {
        ($($field:ident),+ $(,)?) => {$(
            if style.$field != default.$field {
                set.push(format!("{} {:?}", stringify!($field), style.$field));
            }
        )+};
    }
    differs!(
        radius_corners,
        padding_sides,
        margin,
        margin_auto,
        border,
        border_color,
        border_sides,
        accent_color,
        row_gap,
        column_gap,
        wrap_items,
        reverse,
        basis,
        align_content,
        auto_flow,
        areas,
        area_name,
        gradient,
        shadow,
        background_image,
        text_align,
        line_height,
        letter_spacing,
        text_decoration,
        text_overflow,
        hidden,
        unclipped,
        opacity,
        transform,
        transition,
        layout_transition,
        enter,
        exit,
        animation,
        offset,
        offset_end,
        blocks_pointer,
        focusable,
        cursor,
        z_index,
        scroll_fade,
        focus_ring,
        direction,
        base_direction,
    );
    set.join(" · ")
}

pub(super) fn details(ui: &mut Ui<'_, InspectorMsg>, model: &InspectorModel, node: &InspectedNode) {
    let snapshot = &node.snapshot;
    node_identity(ui, model, node);
    node_style(ui, node);
    node_values(ui, snapshot);
    if snapshot.semantics.focusable {
        ui.keyed("focus", |ui| {
            ui.button(
                Button::new("Focus in inspected window").on_click(InspectorMsg::Focus(snapshot.id)),
            )
        });
    }
}

/// One line of the panel, kept apart from the others by `key`.
fn line(ui: &mut Ui<'_, InspectorMsg>, key: &str, text: String) {
    ui.keyed(key, |ui| {
        ui.label(Label::new(text).style(Style {
            font_size: Some(13.0),
            width: Length::Percent(1.0),
            wrap: TextWrap::Word,
            ..Style::default()
        }));
    });
}

/// Where the node is and what it is: its path, kind, label, bounds, state
/// and what the last declaration changed.
fn node_identity(ui: &mut Ui<'_, InspectorMsg>, model: &InspectorModel, node: &InspectedNode) {
    let snapshot = &node.snapshot;
    let details = &node.details;
    line(ui, "path", format!("Path: {}", model.path(snapshot.id)));
    line(
        ui,
        "kind",
        format!(
            "{} · {:?} · id {}",
            details.kind, snapshot.semantics.role, snapshot.id.0
        ),
    );
    line(
        ui,
        "label",
        format!("Label: \"{}\"", snapshot.semantics.label),
    );
    if !details.text.is_empty() && details.text != snapshot.semantics.label {
        line(ui, "text", format!("Text: \"{}\"", details.text));
    }
    let bounds = snapshot.bounds;
    line(
        ui,
        "bounds",
        format!(
            "Bounds {:.1}, {:.1}  {:.1} × {:.1}",
            bounds.x, bounds.y, bounds.width, bounds.height
        ),
    );
    if snapshot.clip != bounds {
        let clip = snapshot.clip;
        line(
            ui,
            "clip",
            format!(
                "Clip {:.1}, {:.1}  {:.1} × {:.1}",
                clip.x, clip.y, clip.width, clip.height
            ),
        );
    }
    let mut state = Vec::new();
    state.push(if snapshot.semantics.disabled {
        "disabled"
    } else {
        "enabled"
    });
    if snapshot.semantics.focusable {
        state.push("focusable");
    }
    if model.focused == Some(snapshot.id) {
        state.push("focused");
    }
    if model.hovered == Some(snapshot.id) {
        state.push("hovered");
    }
    line(ui, "state", format!("State: {}", state.join(", ")));
    line(
        ui,
        "changed",
        format!(
            "Last declaration: {}{}",
            if details.changed.is_empty() {
                "unchanged".to_owned()
            } else {
                format!("{:?}", details.changed)
            },
            if details.painted { " · repainted" } else { "" }
        ),
    );
}

/// The style the node was declared with and what it resolved to.
fn node_style(ui: &mut Ui<'_, InspectorMsg>, node: &InspectedNode) {
    let details = &node.details;
    let style = &details.style;
    line(
        ui,
        "layout",
        format!(
            "Style: width {:?} · height {:?} · padding {} · gap {} · grow {} · shrink {} · \
             radius {}",
            style.width,
            style.height,
            style.padding,
            style.gap,
            style.grow,
            style.shrink,
            style.radius
        ),
    );
    line(
        ui,
        "align",
        format!(
            "Align items {:?} · justify {:?} · self {:?}/{:?} · min {:?}×{:?} · \
             max {:?}×{:?} · aspect {:?}",
            style.align_items,
            style.justify_content,
            style.align_self,
            style.justify_self,
            style.min_width,
            style.min_height,
            style.max_width,
            style.max_height,
            style.aspect_ratio
        ),
    );
    let tracks = [
        &style.columns,
        &style.rows,
        &style.auto_columns,
        &style.auto_rows,
    ];
    if tracks.iter().any(|tracks| !tracks.is_empty()) || style.area.is_some() {
        line(
            ui,
            "grid",
            format!(
                "Grid columns {:?} · rows {:?} · auto {:?}/{:?} · area {:?}",
                style.columns, style.rows, style.auto_columns, style.auto_rows, style.area
            ),
        );
    }
    let also = also_set(style);
    if !also.is_empty() {
        line(ui, "also", format!("Also set: {also}"));
    }
    let resolved = &details.resolved;
    line(
        ui,
        "font",
        format!(
            "Font: {:?} {}px · weight {}{} · {:?}{}",
            resolved.font_family,
            resolved.font_size,
            resolved.font_weight,
            if resolved.italic { " · italic" } else { "" },
            style.wrap,
            if style.font_family.is_none()
                && style.font_size.is_none()
                && style.font_weight.is_none()
                && style.italic.is_none()
            {
                " · inherited"
            } else {
                ""
            }
        ),
    );
    line(
        ui,
        "colors",
        format!(
            "Background {} · Foreground {}{}",
            style
                .background
                .map_or("theme default".to_owned(), Color::hex),
            resolved.foreground.hex(),
            if style.foreground.is_none() {
                " (inherited)"
            } else {
                ""
            }
        ),
    );
    if let Some(states) = &style.states {
        line(ui, "states", format!("State overrides: {states:?}"));
    }
}

/// What the node holds: its value, state flags, scroll and selection.
fn node_values(ui: &mut Ui<'_, InspectorMsg>, snapshot: &NodeSnapshot) {
    if let Some(value) = &snapshot.value {
        line(ui, "value", format!("Value: \"{value}\""));
    }
    if let Some(checked) = snapshot.checked {
        line(ui, "checked", format!("Checked: {checked}"));
    }
    if let Some(selected) = snapshot.selected {
        line(ui, "selected", format!("Selected: {selected}"));
    }
    if let Some(expanded) = snapshot.expanded {
        line(ui, "expanded", format!("Expanded: {expanded}"));
    }
    if let Some(numeric) = snapshot.numeric {
        line(
            ui,
            "numeric",
            format!(
                "Value {} in {}..={} step {}",
                numeric.value, numeric.min, numeric.max, numeric.step
            ),
        );
    }
    if let Some(scroll) = snapshot.scroll {
        line(
            ui,
            "scroll",
            format!("Scroll {:.1} of {:.1}", scroll.offset, scroll.maximum),
        );
    }
    if let Some(info) = snapshot.collection {
        line(ui, "collection", format!("Collection: {info:?}"));
    }
    if let Some(drag) = snapshot.drag {
        line(ui, "drag", format!("Drag: {drag:?}"));
    }
    if let Some(selection) = snapshot.text_selection {
        line(ui, "selection", format!("Text selection: {selection:?}"));
    }
}
