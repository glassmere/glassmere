//! Inspector model and views shared by hosts; no platform dependencies.
//!
//! A host records per-window frames and events in a [`Recorder`], captures an
//! [`InspectorModel`] from the inspected window's context before declaring the
//! inspector, then applies the [`InspectorResponse`] and [`Inspector::overlay`]
//! back to the inspected window.
#![warn(missing_docs)]

mod inspector;
mod model;
mod record;

pub use inspector::{Inspector, InspectorMsg, InspectorResponse};
pub use model::{ExportStatus, InspectedNode, InspectorModel, LayerRow, Tab};
pub use record::{EventRecord, FrameRecord, GpuSnapshot, Recorder};
