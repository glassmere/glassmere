//! The body of each inspector tab. The Tree, Events and Frames tabs read the
//! inspector's list state and so are methods of `Inspector`; the others need
//! only the model.

use super::details::details;
use super::rows::{EventRows, FrameRows, Rows};
use super::{Inspector, InspectorMsg, orange};
use crate::model::{ExportStatus, InspectorModel, Tab};
use crate::record::{FrameRecord, GpuSnapshot, millis};
use glassmere_core::{Button, Label};
use glassmere_core::{
    Length, NodeId, StateKind, Style, TextOverflow, TextWrap, Ui, VirtualListOptions,
};
use glassmere_scene::Affine;
use std::fmt::Display;
use std::time::Duration;

/// The padding of a row's text: 6 px or more keeps it clear of the accent bar
/// of a selected row.
const ROW_PADDING: f32 = 6.0;

/// "1 frame", "2 frames", "2 passes": the noun agrees with the count.
pub(super) fn counted<T: Display + PartialEq + From<u8>>(count: T, noun: &str) -> String {
    let ending = if count == T::from(1) {
        ""
    } else if noun.ends_with(['s', 'h']) {
        "es"
    } else {
        "s"
    };
    format!("{count} {noun}{ending}")
}

/// A line of text that is ended with an ellipsis where it does not fit, with
/// all of it in a tooltip.
fn row_label(ui: &mut Ui<'_, InspectorMsg>, key: &str, text: String, style: Style) {
    ui.keyed(key, |ui| {
        let style = Style {
            text_overflow: TextOverflow::Ellipsis,
            ..style
        };
        ui.label(Label::new(text.clone()).style(style));
        ui.tooltip(text);
    });
}

impl Inspector {
    /// The Tree and Accessibility tabs: the node list and the selected node.
    pub(super) fn nodes_tab(
        &self,
        ui: &mut Ui<'_, InspectorMsg>,
        model: &InspectorModel,
        width: f32,
        list_height: f32,
    ) {
        let accessibility = self.tab == Tab::Accessibility;
        let selected = self.tree.selected().map(|id| NodeId(id.0));
        let tree_width = (width * 0.56).floor();
        let options = VirtualListOptions {
            label: "Nodes".into(),
            height: list_height,
            row_height: 28.0,
            style: Style {
                width: Length::Px(tree_width),
                ..Style::default()
            },
            ..VirtualListOptions::default()
        };
        let hint = Label::new(
            "Select a node. Arrows move, Right/Left expand and collapse. Orange rows changed in \
             the last declaration; ▮ marks a repainted node.",
        )
        .style(Style {
            font_size: Some(13.0),
            foreground: Some(ui.theme().text_muted),
            width: Length::Percent(1.0),
            wrap: TextWrap::Word,
            ..Style::default()
        });
        ui.keyed("body", |ui| {
            let layout = Style::default().gap(12.0).width(Length::Percent(1.0));
            ui.row(layout, |ui| {
                let rows = Rows::new(model, &self.collapsed, accessibility);
                ui.keyed("tree", |ui| {
                    ui.tree_view_with(
                        &rows,
                        &self.tree,
                        options,
                        InspectorMsg::Tree,
                        |ui, rows, index, selected| {
                            let node = rows.node(index);
                            let changed = !node.details.changed.is_empty();
                            let style = Style {
                                width: Length::Percent(1.0),
                                // The indent takes its share of the row.
                                min_width: Length::Px(0.0),
                                shrink: 1.0,
                                padding: ROW_PADDING,
                                font_size: Some(13.0),
                                foreground: (changed && !selected).then(|| orange(ui.theme())),
                                ..Style::default()
                            };
                            row_label(ui, "label", rows.text(index), style);
                        },
                    );
                });
                // The padding keeps the text clear of the scrollbar.
                let side = Style::default()
                    .gap(4.0)
                    .padding(6.0)
                    .width(Length::Px(width - tree_width - 12.0))
                    .height(Length::Px(list_height));
                ui.keyed("details", |ui| {
                    ui.scroll(side, |ui| match selected.and_then(|id| model.node(id)) {
                        Some(node) => details(ui, model, node),
                        None => ui.keyed("hint", |ui| ui.label(hint)),
                    });
                });
            });
        });
    }

    pub(super) fn events_tab(
        &self,
        ui: &mut Ui<'_, InspectorMsg>,
        model: &InspectorModel,
        mono: &Style,
        list_height: f32,
    ) {
        let rows = EventRows(&model.events);
        let options = VirtualListOptions {
            label: "Events".into(),
            height: list_height,
            row_height: 28.0,
            ..VirtualListOptions::default()
        };
        ui.keyed("events", |ui| {
            ui.virtual_list_with(
                &rows,
                &self.events,
                options,
                InspectorMsg::Events,
                |ui, rows, index, selected| {
                    let event = &rows.0[index];
                    let muted = !event.handled && !selected;
                    let text = format!(
                        "f{:<6} {} {}",
                        event.frame,
                        if event.handled { "●" } else { "○" },
                        event.description
                    );
                    let style = Style {
                        foreground: muted.then(|| ui.theme().text_muted),
                        padding: ROW_PADDING,
                        ..mono.clone()
                    };
                    row_label(ui, "label", text, style);
                },
            );
        });
    }

    pub(super) fn frames_tab(
        &self,
        ui: &mut Ui<'_, InspectorMsg>,
        model: &InspectorModel,
        mono: &Style,
        list_height: f32,
    ) {
        let count = model.frames.len().max(1) as f64;
        let average = |pick: fn(&FrameRecord) -> Duration| {
            model
                .frames
                .iter()
                .map(pick)
                .sum::<Duration>()
                .as_secs_f64()
                * 1000.0
                / count
        };
        let summary = format!(
            "{} recorded  ·  average declare {:.2} ms  ·  layout {:.2}  ·  paint {:.2}  ·  \
             shaping {:.2}  ·  render {:.2}  ·  total {:.2}",
            counted(model.frames.len(), "frame"),
            average(|frame| frame.stats.declare),
            average(|frame| frame.stats.layout),
            average(|frame| frame.stats.paint),
            average(|frame| frame.stats.shaping),
            average(|frame| frame.render),
            average(|frame| frame.total)
        );
        // A body of a height of its own, so that the list fills what the
        // summary, wrapped as many lines as the width makes it, leaves.
        ui.keyed("frames-tab", |ui| {
            ui.column(
                Style::default()
                    .width(Length::Percent(1.0))
                    .height(Length::Px(list_height)),
                |ui| {
                    ui.keyed("summary", |ui| {
                        ui.label(Label::new(summary).style(Style {
                            width: Length::Percent(1.0),
                            wrap: TextWrap::Word,
                            ..Style::default()
                        }));
                    });
                    ui.keyed("actions", |ui| {
                        ui.row(Style::default().gap(8.0), |ui| {
                            ui.keyed("export", |ui| {
                                ui.button(
                                    Button::new("Export CSV").on_click(InspectorMsg::ExportCsv),
                                )
                            });
                        });
                    });
                    if let Some(export) = &model.export {
                        let text = match export {
                            ExportStatus::Written(path) => format!("Written to {}", path.display()),
                            ExportStatus::Failed(error) => format!("Export failed: {error}"),
                        };
                        let style = Style {
                            font_size: Some(13.0),
                            foreground: Some(ui.theme().text_muted),
                            width: Length::Percent(1.0),
                            ..Style::default()
                        };
                        row_label(ui, "path", text, style);
                    }
                    ui.keyed("columns", |ui| {
                        ui.label(Label::new(FrameRecord::SUMMARY_HEADER).style(Style {
                            foreground: Some(ui.theme().text_muted),
                            padding: ROW_PADDING,
                            ..mono.clone()
                        }));
                    });
                    let rows = FrameRows(&model.frames);
                    let options = VirtualListOptions {
                        label: "Frames".into(),
                        // What it assumes until it is laid out.
                        height: (list_height - 134.0).max(120.0),
                        row_height: 28.0,
                        ..VirtualListOptions::default()
                    }
                    .filling();
                    ui.keyed("frames", |ui| {
                        ui.virtual_list_with(
                            &rows,
                            &self.frames,
                            options,
                            InspectorMsg::Frames,
                            |ui, rows, index, _| {
                                let style = Style {
                                    padding: ROW_PADDING,
                                    ..mono.clone()
                                };
                                row_label(ui, "label", rows.0[index].summary(), style);
                            },
                        );
                    });
                },
            );
        });
    }
}

pub(super) fn diagnostics_tab(
    ui: &mut Ui<'_, InspectorMsg>,
    model: &InspectorModel,
    mono: &Style,
    list_height: f32,
) {
    // The line that says there are none takes room from the list under it.
    let list_height = if model.diagnostics.is_empty() {
        list_height - 36.0
    } else {
        list_height
    };
    if model.diagnostics.is_empty() {
        ui.keyed("none", |ui| {
            ui.label(
                Label::new("No framework diagnostics. Checks run in debug builds.").style(Style {
                    foreground: Some(ui.theme().text_muted),
                    ..mono.clone()
                }),
            );
        });
    }
    let list = Style {
        width: Length::Percent(1.0),
        height: Length::Px(list_height),
        gap: 6.0,
        ..Style::default()
    };
    ui.keyed("diagnostics", |ui| {
        ui.scroll(list, |ui| {
            for (index, entry) in model.diagnostics.iter().enumerate() {
                // Selecting an entry shows its node in the tree.
                let title = format!(
                    "{:?}  ·  {}  ·  ×{}",
                    entry.kind,
                    if entry.path.is_empty() {
                        "(window)"
                    } else {
                        entry.path.as_str()
                    },
                    entry.count
                );
                let entry_style = Style {
                    width: Length::Percent(1.0),
                    padding: 6.0,
                    text_overflow: TextOverflow::Ellipsis,
                    ..Style::button()
                };
                let button = Button::new(title.clone())
                    .enabled(entry.node.is_some())
                    .style(entry_style);
                let button = match entry.node {
                    Some(node) => button.on_click(InspectorMsg::ShowNode(node)),
                    None => button,
                };
                ui.keyed(format!("entry-{index}"), |ui| {
                    ui.button(button);
                    // A path too long for the button is cut; this has all of it.
                    ui.tooltip(title);
                });
                let message = Label::new(entry.message.clone()).style(Style {
                    font_size: Some(12.0),
                    foreground: Some(ui.theme().text_muted),
                    width: Length::Percent(1.0),
                    wrap: TextWrap::Word,
                    ..Style::default()
                });
                ui.keyed(format!("message-{index}"), |ui| ui.label(message));
            }
        });
    });
}

/// What the window holds on the CPU, and the layers of its last scene.
pub(super) fn scene_tab(
    ui: &mut Ui<'_, InspectorMsg>,
    model: &InspectorModel,
    mono: &Style,
    list_height: f32,
) {
    // A body of a height of its own, so that the layers fill what the memory
    // lines, wrapped as many lines as the width makes them, leave. Where that is
    // next to nothing, both scroll.
    ui.keyed("scene", |ui| {
        let body = Style::default()
            .width(Length::Percent(1.0))
            .height(Length::Px(list_height));
        ui.scroll(body, |ui| scene_body(ui, model, mono));
    });
}

fn scene_body(ui: &mut Ui<'_, InspectorMsg>, model: &InspectorModel, mono: &Style) {
    let memory = &model.memory;
    let kb = |bytes: usize| format!("{:.1} KiB", bytes as f64 / 1024.0);
    for (index, line) in [
        format!(
            "{}  ·  {} flat  ·  {} of text and keys",
            counted(memory.nodes, "node"),
            kb(memory.node_bytes),
            kb(memory.text_bytes)
        ),
        format!(
            "{} in the scene  ·  {}",
            counted(memory.scene_primitives, "primitive"),
            kb(memory.scene_bytes)
        ),
        format!(
            "{} holding {}",
            counted(memory.cached_nodes, "paint cache"),
            counted(memory.cached_primitives, "primitive")
        ),
        format!(
            "{} decoded  ·  {}",
            counted(memory.images, "image"),
            kb(memory.image_bytes)
        ),
        "The layout engine's own arena, the allocator's overhead and the glyph atlas are not \
         counted here; the atlas lives on the GPU."
            .to_owned(),
    ]
    .into_iter()
    .enumerate()
    {
        ui.keyed(format!("memory-{index}"), |ui| {
            ui.label(Label::new(line).style(Style {
                foreground: Some(if index == 4 {
                    ui.theme().text_muted
                } else {
                    ui.theme().accent
                }),
                width: Length::Percent(1.0),
                wrap: TextWrap::Word,
                ..mono.clone()
            }));
        });
    }
    if model.layers.is_empty() {
        ui.keyed("no-layers", |ui| {
            ui.label(
                Label::new(
                    "No layers in the last scene. One is made by an opacity or a transform.",
                )
                .style(Style {
                    foreground: Some(ui.theme().text_muted),
                    ..mono.clone()
                }),
            );
        });
        return;
    }
    ui.keyed("layers", |ui| {
        ui.scroll(
            Style {
                width: Length::Percent(1.0),
                gap: 2.0,
                ..Style::default()
            }
            .flex(1.0)
            .min_height(Length::Px(80.0)),
            |ui| {
                for (index, layer) in model.layers.iter().enumerate() {
                    let moved = layer.transform != Affine::IDENTITY;
                    ui.keyed(format!("layer-{index}"), |ui| {
                        ui.label(Label::new(format!(
                        "{}{:.0}x{:.0} at {:.0},{:.0}  ·  {} primitives  ·  opacity {:.2}{}",
                        "  ".repeat(layer.depth),
                        layer.bounds.width,
                        layer.bounds.height,
                        layer.bounds.x,
                        layer.bounds.y,
                        layer.primitives,
                        layer.opacity,
                        if moved { "  ·  transformed" } else { "" }
                    )).style(mono.clone()));
                    });
                }
            },
        );
    });
}

/// The reactive store: what it holds, what each derived value read, and what
/// moved last. Empty until the window calls `Ui::observe`.
pub(super) fn state_tab(
    ui: &mut Ui<'_, InspectorMsg>,
    model: &InspectorModel,
    mono: &Style,
    list_height: f32,
) {
    if model.state.is_empty() {
        ui.keyed("none", |ui| {
            ui.label(
                Label::new(
                    "No reactive store observed. Call Ui::observe(&store) in the window's view.",
                )
                .style(Style {
                    foreground: Some(ui.theme().text_muted),
                    ..mono.clone()
                }),
            );
        });
        return;
    }
    let newest = model
        .state
        .iter()
        .map(|node| node.changed_at)
        .max()
        .unwrap_or_default();
    let width = model
        .state
        .iter()
        .map(|node| node.name.len())
        .max()
        .unwrap_or(1);
    ui.keyed("state", |ui| {
        ui.scroll(
            Style {
                width: Length::Percent(1.0),
                height: Length::Px(list_height),
                gap: 2.0,
                ..Style::default()
            },
            |ui| {
                for (index, node) in model.state.iter().enumerate() {
                    let inputs: Vec<&str> = node
                        .inputs
                        .iter()
                        .filter_map(|input| model.state.get(*input))
                        .map(|input| input.name.as_str())
                        .collect();
                    let kind = match node.kind {
                        StateKind::Signal => "signal",
                        StateKind::Memo => "memo  ",
                        _ => "state ",
                    };
                    let mut row = format!(
                        "{kind}  {:width$}  v{}",
                        node.name,
                        node.version,
                        width = width
                    );
                    if node.dirty {
                        row.push_str("  out of date");
                    }
                    if !inputs.is_empty() {
                        row.push_str(&format!("  <- {}", inputs.join(", ")));
                    }
                    // What moved on the last change stands out, which is the
                    // question the graph is usually opened to answer.
                    let changed = node.changed_at == newest && newest > 0;
                    ui.keyed(format!("state-{index}"), |ui| {
                        ui.label(Label::new(row).style(Style {
                            foreground: Some(if changed {
                                ui.theme().accent
                            } else {
                                ui.theme().text_muted
                            }),
                            wrap: TextWrap::Word,
                            ..mono.clone()
                        }));
                    });
                }
            },
        );
    });
}

fn mebibytes(bytes: u64) -> String {
    if bytes < 1 << 20 {
        // A few vertex buffers would otherwise read as nothing at all.
        return format!("{:.1} KiB", bytes as f64 / 1024.0);
    }
    format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
}

/// A label, a value and a bar whose length is `share` of the track beside them.
fn bar_row(
    ui: &mut Ui<'_, InspectorMsg>,
    key: &str,
    label: &str,
    value: String,
    share: f32,
    mono: &Style,
) {
    ui.keyed(key, |ui| {
        ui.row(
            Style {
                gap: 10.0,
                width: Length::Percent(1.0),
                align_items: glassmere_core::Align::Center,
                ..Style::default()
            },
            |ui| {
                ui.keyed("label", |ui| {
                    ui.label(Label::new(label).style(mono.clone().width(Length::Px(190.0))));
                });
                ui.keyed("value", |ui| {
                    ui.label(Label::new(value).style(mono.clone().width(Length::Px(110.0))));
                });
                ui.keyed("track", |ui| {
                    ui.container(Style::default().grow(1.0).height(Length::Px(8.0)), |ui| {
                        let accent = ui.theme().accent;
                        ui.keyed("bar", |ui| {
                            ui.container(
                                Style::default()
                                    .width(Length::Percent(share.clamp(0.0, 1.0)))
                                    .height(Length::Px(8.0))
                                    .radius(3.0)
                                    .background(accent),
                                |_| {},
                            );
                        });
                    });
                });
            },
        );
    });
}

pub(super) fn gpu_tab(
    ui: &mut Ui<'_, InspectorMsg>,
    model: &InspectorModel,
    mono: &Style,
    list_height: f32,
) {
    // The padding keeps the bars and their numbers clear of the scrollbar.
    let body = Style::default()
        .gap(12.0)
        .padding(6.0)
        .width(Length::Percent(1.0))
        .height(Length::Px(list_height));
    ui.keyed("gpu", |ui| {
        ui.scroll(body, |ui| gpu_body(ui, model, mono));
    });
}

fn gpu_body(ui: &mut Ui<'_, InspectorMsg>, model: &InspectorModel, mono: &Style) {
    let muted = Style {
        font_size: Some(13.0),
        foreground: Some(ui.theme().text_muted),
        ..Style::default()
    };
    let Some(gpu) = &model.gpu else {
        ui.keyed("none", |ui| {
            ui.label(Label::new("This host does not report GPU statistics.").style(muted));
        });
        return;
    };
    ui.keyed("adapter", |ui| ui.label(gpu.adapter.clone()));
    if gpu.software {
        ui.keyed("software", |ui| {
            ui.label(
                Label::new(
                    "This window is painted by the CPU renderer, so there is nothing on a GPU to \
             measure. The render column of the Frames tab is the time that took.",
                )
                .style(Style {
                    wrap: glassmere_core::TextWrap::Word,
                    width: Length::Percent(1.0),
                    ..muted
                }),
            );
        });
        return;
    }
    gpu_time(ui, model, gpu, &muted);
    ui.keyed("counters", |ui| {
        ui.label(format!(
            "{}  ·  {}  ·  {}  ·  {}",
            counted(gpu.draw_calls, "draw call"),
            counted(gpu.quads, "quad"),
            counted(gpu.text_batches, "text batch"),
            counted(gpu.render_passes, "render pass")
        ));
    });
    gpu_passes(ui, gpu, mono, &muted);
    gpu_memory(ui, gpu, mono, muted);
}

/// The GPU frame time, or why there is none.
fn gpu_time(
    ui: &mut Ui<'_, InspectorMsg>,
    model: &InspectorModel,
    gpu: &GpuSnapshot,
    muted: &Style,
) {
    let timed: Vec<Duration> = model.frames.iter().filter_map(|frame| frame.gpu).collect();
    if gpu.timestamps {
        let times = timed.last().map_or_else(
            || "no frame timed yet".to_owned(),
            |last| {
                let average = millis(timed.iter().sum()) / timed.len() as f64;
                format!(
                    "last {:.2} ms  ·  average {average:.2} ms over {}",
                    millis(*last),
                    counted(timed.len(), "frame")
                )
            },
        );
        ui.keyed("time", |ui| {
            ui.label(format!("GPU frame time  ·  {times}"));
        });
    } else {
        let note = Label::new(
            "This adapter has no timestamp queries, so GPU time is unknown. The render column of \
             the Frames tab is CPU time: it measures the driver's queue, not the GPU.",
        )
        .style(Style {
            wrap: glassmere_core::TextWrap::Word,
            width: Length::Percent(1.0),
            ..muted.clone()
        });
        ui.keyed("time", |ui| ui.label(note));
    }
}

/// The bars of the passes of the last timed frame.
fn gpu_passes(ui: &mut Ui<'_, InspectorMsg>, gpu: &GpuSnapshot, mono: &Style, muted: &Style) {
    if !gpu.passes.is_empty() {
        ui.keyed("passes-title", |ui| {
            ui.label(Label::new("Passes of the last timed frame").style(muted.clone()));
        });
        let longest = gpu
            .passes
            .iter()
            .map(|(_, time)| time.as_secs_f32())
            .fold(f32::MIN_POSITIVE, f32::max);
        ui.keyed("passes", |ui| {
            ui.column(
                Style::default().gap(4.0).width(Length::Percent(1.0)),
                |ui| {
                    for (index, (label, time)) in gpu.passes.iter().enumerate() {
                        bar_row(
                            ui,
                            &format!("pass-{index}"),
                            label,
                            format!("{:.3} ms", millis(*time)),
                            time.as_secs_f32() / longest,
                            mono,
                        );
                    }
                },
            );
        });
    }
}

/// The bars of the GPU memory by category, and what the driver reports.
fn gpu_memory(ui: &mut Ui<'_, InspectorMsg>, gpu: &GpuSnapshot, mono: &Style, muted: Style) {
    let total = gpu.memory_total();
    ui.keyed("memory-title", |ui| {
        ui.label(
            Label::new(format!(
                "GPU memory allocated by the renderer  ·  {}  ·  peak {}",
                mebibytes(total),
                mebibytes(gpu.memory_peak)
            ))
            .style(muted.clone()),
        );
    });
    ui.keyed("memory", |ui| {
        ui.column(
            Style::default().gap(4.0).width(Length::Percent(1.0)),
            |ui| {
                for (index, (category, bytes)) in gpu.memory.iter().enumerate() {
                    bar_row(
                        ui,
                        &format!("memory-{index}"),
                        category,
                        mebibytes(*bytes),
                        *bytes as f32 / total.max(1) as f32,
                        mono,
                    );
                }
            },
        );
    });
    ui.keyed("driver", |ui| {
        ui.label(Label::new(match gpu.driver {
            Some((allocated, reserved)) => format!(
                "The driver's allocator reports {} allocated and {} reserved for the whole device.",
                mebibytes(allocated),
                mebibytes(reserved)
            ),
            None => "This backend does not report the driver's allocator.".to_owned(),
        }).style(muted));
    });
}
