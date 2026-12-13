//! The scenarios the benchmarks time and the profiler samples.
//!
//! Each is a small `App` and one step of it: a frame with the input that
//! frame would have, a paint of a scene, or a batch of text to shape. They
//! are headless, so what they measure is the framework's own work, and the
//! same step runs under `cargo bench`, where it is timed, and under the
//! `profile` binary, where it is sampled, counted or fingerprinted.
//!
//! Text is measured two ways. Most scenarios use the monospace measurer,
//! which costs nothing, so that the number is the tree's. The scenarios that
//! call `text_system()` (see `--list`) use the real text system over the one
//! font the workspace carries, so that they run the same on every machine.
//!
//! A scenario also describes what its last step left: every node, the
//! scene and the damage, or the pixels a renderer painted. A change that
//! is meant to make a step cheaper and nothing else leaves that
//! description as it was, which is what `profile --fingerprint` checks.

mod apps;
mod harness;
mod scenarios;
mod steps;

pub use apps::{
    Article, CELLS, Change, Controls, ControlsMsg, Form, FormMsg, List, ListMsg, NODES, Outline,
    OutlineMsg, PAGE_ROWS, Panes, PanesMsg, Picker, PickerMsg, ROWS, SHOWN, Sidebar, Source,
    SourceMsg, TABS, Tabbed, TabbedMsg, Table, TableMsg, Wall, WallMsg, controls_part, part,
};
pub use harness::{Fingerprint, Run, Step, WINDOW, describe, text_system};
pub use scenarios::{Scenario, scenarios};
