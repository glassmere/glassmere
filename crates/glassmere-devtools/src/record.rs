//! What a host records about a window while it runs: frames, events and the
//! renderer's GPU report, in a bounded [`Recorder`]. It knows nothing of the
//! inspector's views.

use glassmere_core::FrameStats;
use std::{collections::VecDeque, time::Duration};

/// One presented frame: core phase timings plus the host's render and total time.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct FrameRecord {
    /// The core's counters and phase timings for this frame. `FrameStats::declared`
    /// says whether the view ran in it.
    pub stats: FrameStats,
    /// The host's time for rendering the frame, as given to [`Recorder::frame`].
    /// `glassmere-winit` measures it after the core's layout and paint, until the
    /// frame is presented.
    pub render: Duration,
    /// The host's time for the whole frame, as given to [`Recorder::frame`].
    /// `glassmere-winit` measures it from the start of the redraw to just after
    /// the frame is presented, so it includes the core's phases and `render`.
    pub total: Duration,
    /// Time the GPU spent on this frame. It arrives a few frames late, and
    /// never on adapters without timestamp queries.
    pub gpu: Option<Duration>,
    /// The draw calls of the report passed to [`Recorder::gpu`] after this frame
    /// was recorded. Zero until then, and always zero if the host passes none.
    pub draw_calls: u32,
    /// Bytes the renderer had allocated on the GPU, as the report passed to
    /// [`Recorder::gpu`] after this frame was recorded says
    /// ([`GpuSnapshot::memory_total`]). Zero until then.
    pub gpu_memory: u64,
}

/// What the renderer reports about the GPU, as of the latest frame. Plain
/// data, so that the inspector does not depend on a renderer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GpuSnapshot {
    /// Adapter name and backend, such as `NVIDIA GeForce RTX 4070 (Dx12)`.
    pub adapter: String,
    /// The window is painted without a graphics adapter, so the rest of this
    /// says nothing and the tab reports the fallback instead.
    pub software: bool,
    /// Whether the device was created with timestamp queries, which is what lets
    /// passes be timed. Without them only the CPU's render time is known.
    pub timestamps: bool,
    /// The most recent frame whose GPU times have arrived, by pass.
    pub passes: Vec<(String, Duration)>,
    /// Draw calls the renderer issued in the latest frame. A text batch counts as
    /// one.
    pub draw_calls: u32,
    /// How many of the draw calls draw quads.
    pub quads: u32,
    /// Text batches drawn in the latest frame.
    pub text_batches: u32,
    /// Render passes in the latest frame: the target plus one per offscreen layer.
    pub render_passes: u32,
    /// Bytes by category, as the renderer accounts for its own allocations.
    pub memory: Vec<(String, u64)>,
    /// The highest total of renderer-allocated bytes seen so far, as the renderer
    /// reports it.
    pub memory_peak: u64,
    /// The driver's allocator, for the whole device: allocated and reserved
    /// bytes. Only some backends report it.
    pub driver: Option<(u64, u64)>,
}

impl GpuSnapshot {
    /// Total bytes across the categories in [`GpuSnapshot::memory`].
    #[must_use]
    pub fn memory_total(&self) -> u64 {
        self.memory.iter().map(|(_, bytes)| bytes).sum()
    }
}

impl FrameRecord {
    /// The first line of [`Recorder::csv`]: the column names of
    /// [`FrameRecord::csv_row`], comma-separated and in the same order. Columns
    /// ending in `_us` are microseconds.
    pub const CSV_HEADER: &'static str = "frame,declare_us,layout_us,paint_us,shaping_us,render_us,total_us,created,reused,removed,elements,element_bytes,text_measures,layout_passes,paint_nodes,paint_cache_hits,scene_rebuilt,dirty,gpu_us,draw_calls,gpu_memory_bytes";

    /// This frame as one CSV line matching [`FrameRecord::CSV_HEADER`]. Times are
    /// in microseconds, `gpu_us` is empty when the GPU time is not known, and
    /// `dirty` is the `Debug` form of the dirty flags.
    pub fn csv_row(&self) -> String {
        let s = &self.stats;
        format!(
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{:?},{},{},{}",
            s.frame,
            s.declare.as_micros(),
            s.layout.as_micros(),
            s.paint.as_micros(),
            s.shaping.as_micros(),
            self.render.as_micros(),
            self.total.as_micros(),
            s.created,
            s.reused,
            s.removed,
            s.elements,
            s.element_bytes,
            s.text_measures,
            s.layout_passes,
            s.paint_nodes,
            s.paint_cache_hits,
            s.scene_rebuilt,
            s.dirty,
            // Empty when the GPU time is not known, rather than a zero that
            // would read as a measurement.
            self.gpu
                .map_or_else(String::new, |gpu| gpu.as_micros().to_string()),
            self.draw_calls,
            self.gpu_memory
        )
    }

    /// Column titles for [`FrameRecord::summary`] rows.
    pub(crate) const SUMMARY_HEADER: &'static str = "frame   declare  layout   paint  shaping  render     gpu   total ms   +new ~reused -gone  painted   dirty";

    pub(crate) fn summary(&self) -> String {
        let s = &self.stats;
        format!(
            "{:<7} {:>7.2} {:>7.2} {:>7.2} {:>7.2} {:>7.2} {:>7} {:>7.2}    {:>4} {:>7} {:>5}  {:>3}/{:<4} {}",
            s.frame,
            millis(s.declare),
            millis(s.layout),
            millis(s.paint),
            millis(s.shaping),
            millis(self.render),
            self.gpu
                .map_or_else(|| "-".to_owned(), |gpu| format!("{:.2}", millis(gpu))),
            millis(self.total),
            s.created,
            s.reused,
            s.removed,
            s.paint_nodes,
            s.paint_nodes + s.paint_cache_hits,
            dirty_names(s.dirty)
        )
    }
}

fn dirty_names(dirty: glassmere_core::Dirty) -> String {
    if dirty.is_empty() {
        return "-".into();
    }
    dirty
        .iter_names()
        .map(|(name, _)| name.to_ascii_lowercase())
        .collect::<Vec<_>>()
        .join("|")
}

pub(crate) fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

/// One input event delivered to the inspected window.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct EventRecord {
    /// Position of the event in everything the recorder has been given, counting
    /// from zero. It is never reused, so it still identifies the row after older
    /// events have been dropped.
    pub sequence: u64,
    /// The number of the core's latest frame (`FrameStats::frame`) when the event
    /// was recorded.
    pub frame: u64,
    /// Text the host gave for the event, cut to 300 characters and an ellipsis,
    /// so that a large paste is not kept whole. `glassmere-winit` uses the
    /// event's `Debug` form.
    pub description: String,
    /// Whether the host reports that the window handled the event.
    /// `glassmere-winit` gives what `Context::event` returned, which is true when
    /// the window needs a redraw because of the event.
    pub handled: bool,
}

/// The most characters of an event's description a recorder keeps.
const DESCRIPTION_CHARS: usize = 300;

/// Bounded per-window history. Recording a frame allocates nothing; an event
/// keeps its description, cut to a few hundred characters.
pub struct Recorder {
    frames: VecDeque<FrameRecord>,
    events: VecDeque<EventRecord>,
    capacity: usize,
    next_event: u64,
    gpu: Option<GpuSnapshot>,
}

impl Recorder {
    /// A recorder that keeps at most `capacity` frames and `capacity` events,
    /// dropping the oldest first. `capacity` must be positive; zero is treated as
    /// one, and panics in debug builds.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        debug_assert!(capacity > 0, "recorder capacity must be positive");
        let capacity = capacity.max(1);
        Self {
            frames: VecDeque::with_capacity(capacity),
            events: VecDeque::with_capacity(capacity),
            capacity,
            next_event: 0,
            gpu: None,
        }
    }

    /// Records a presented frame, with the host's `render` time and `total` time
    /// for it. Its `gpu` starts as `None` and its `draw_calls` and `gpu_memory`
    /// as zero; [`Recorder::gpu`] fills them in.
    pub fn frame(&mut self, stats: FrameStats, render: Duration, total: Duration) {
        if self.frames.len() == self.capacity {
            self.frames.pop_front();
        }
        self.frames.push_back(FrameRecord {
            stats,
            render,
            total,
            gpu: None,
            draw_calls: 0,
            gpu_memory: 0,
        });
    }

    /// The renderer's report after the frame just recorded. `completed` is a
    /// GPU time that has arrived for a frame recorded earlier, given with that
    /// frame's `FrameStats::frame`; it is stored on the newest record with that
    /// number, if the recorder still holds one.
    pub fn gpu(&mut self, snapshot: GpuSnapshot, completed: Option<(u64, Duration)>) {
        if let Some(last) = self.frames.back_mut() {
            last.draw_calls = snapshot.draw_calls;
            last.gpu_memory = snapshot.memory_total();
        }
        if let Some((frame, time)) = completed
            && let Some(record) = self
                .frames
                .iter_mut()
                .rev()
                .find(|record| record.stats.frame == frame)
        {
            record.gpu = Some(time);
        }
        self.gpu = Some(snapshot);
    }

    /// The report most recently passed to [`Recorder::gpu`], or `None` before the
    /// first.
    #[must_use]
    pub fn gpu_snapshot(&self) -> Option<&GpuSnapshot> {
        self.gpu.as_ref()
    }

    /// Records an input event that reached the inspected window while `frame`, a
    /// `FrameStats::frame` number, was the core's latest, and whether the window
    /// `handled` it.
    pub fn event(&mut self, frame: u64, description: String, handled: bool) {
        // A new string, so that the memory of a large one is given back.
        let description = match description.char_indices().nth(DESCRIPTION_CHARS) {
            Some((end, _)) => format!("{}…", &description[..end]),
            None => description,
        };
        if self.events.len() == self.capacity {
            self.events.pop_front();
        }
        self.events.push_back(EventRecord {
            sequence: self.next_event,
            frame,
            description,
            handled,
        });
        self.next_event += 1;
    }

    /// The recorded frames, oldest first.
    #[must_use]
    pub fn frames(&self) -> &VecDeque<FrameRecord> {
        &self.frames
    }

    /// The recorded events, oldest first.
    #[must_use]
    pub fn events(&self) -> &VecDeque<EventRecord> {
        &self.events
    }

    /// The recorded frames as CSV: [`FrameRecord::CSV_HEADER`], then one
    /// [`FrameRecord::csv_row`] per frame, each line ending in a newline.
    #[must_use]
    pub fn csv(&self) -> String {
        let mut out = String::from(FrameRecord::CSV_HEADER);
        out.push('\n');
        for frame in &self.frames {
            out.push_str(&frame.csv_row());
            out.push('\n');
        }
        out
    }
}
