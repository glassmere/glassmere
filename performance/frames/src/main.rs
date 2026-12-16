//! Frame times of the 1,000,000-row table of `glassmere-bench` in a real
//! window: a new row is revealed as soon as the last frame is done, and the
//! duration of every `glassmere.*` tracing span is recorded. `--jump` jumps
//! about the table instead of scrolling ten rows at a time, and `--gpu` asks
//! for the GPU renderer from the start.
//!
//! The present mode is `Immediate`, so a frame does not wait for the display
//! and `glassmere.frame` is the processor's work for one frame: update,
//! declare, layout, paint, render and present. GPU execution is not in it.
#![expect(
    clippy::print_stdout,
    reason = "a measurement reports on standard output"
)]
use glassmere::{
    App, AppOptions, Effects, GpuPresentMode, GraphicsBackend, GraphicsOptions, Size, Ui, run,
};
use glassmere_bench::{ROWS, Table, TableMsg};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tracing::{Event, Metadata, Subscriber, span};

/// Frames left out at the start: the first frames and the warm-up.
const WARMUP: usize = 200;
const FRAMES: usize = 2000;

#[derive(Clone, Default)]
struct Times {
    next: Arc<AtomicU64>,
    open: Arc<Mutex<HashMap<u64, (&'static str, Instant)>>>,
    spans: Arc<Mutex<BTreeMap<&'static str, Vec<f64>>>>,
}

impl Subscriber for Times {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.is_span() && metadata.name().starts_with("glassmere.")
    }

    fn new_span(&self, attributes: &span::Attributes<'_>) -> span::Id {
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        if let Ok(mut open) = self.open.lock() {
            open.insert(id, (attributes.metadata().name(), Instant::now()));
        }
        span::Id::from_u64(id)
    }

    fn try_close(&self, id: span::Id) -> bool {
        let closed = self
            .open
            .lock()
            .ok()
            .and_then(|mut open| open.remove(&id.into_u64()));
        if let (Some((name, started)), Ok(mut spans)) = (closed, self.spans.lock()) {
            spans
                .entry(name)
                .or_default()
                .push(started.elapsed().as_secs_f64() * 1000.0);
        }
        true
    }

    fn record(&self, _: &span::Id, _: &span::Record<'_>) {}
    fn record_follows_from(&self, _: &span::Id, _: &span::Id) {}
    fn event(&self, _: &Event<'_>) {}
    fn enter(&self, _: &span::Id) {}
    fn exit(&self, _: &span::Id) {}
}

struct Frames {
    table: Table,
    jump: bool,
}

impl App for Frames {
    type Message = TableMsg;

    fn init(&mut self, effects: &mut Effects<'_, TableMsg>) {
        let step = if self.jump { 97_003 } else { 10 };
        // Waits for the mailbox to drain, so about one message a frame.
        let rows = effects.channel(1, TableMsg::Reveal);
        std::thread::spawn(move || {
            let mut row = 0;
            while rows.send_blocking(row).is_ok() {
                row = (row + step) % ROWS;
            }
        });
    }

    fn update(&mut self, message: TableMsg, effects: &mut Effects<'_, TableMsg>) {
        self.table.update(message, effects);
    }

    fn view(&self, ui: &mut Ui<'_, TableMsg>) {
        self.table.view(ui);
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let jump = std::env::args().any(|argument| argument == "--jump");
    let mut graphics = GraphicsOptions {
        present_mode: GpuPresentMode::Immediate,
        ..GraphicsOptions::default()
    };
    if std::env::args().any(|argument| argument == "--gpu") {
        graphics.backend = GraphicsBackend::Auto;
    }
    let times = Times::default();
    tracing::subscriber::set_global_default(times.clone())?;
    run(
        AppOptions {
            title: "Frames".into(),
            size: Size::new(1280.0, 800.0),
            frame_limit: Some((WARMUP + FRAMES) as u64),
            graphics,
            ..AppOptions::default()
        },
        Frames {
            table: Table::new(),
            jump,
        },
    )?;
    let spans = times
        .spans
        .lock()
        .map_err(|_| "a measured thread panicked")?;
    println!("span,count,p50_ms,p99_ms,max_ms");
    for (name, all) in &*spans {
        let mut kept = all.clone();
        kept.drain(..WARMUP.min(kept.len() / 2));
        kept.sort_by(f64::total_cmp);
        if let Some(max) = kept.last() {
            println!(
                "{name},{},{:.3},{:.3},{max:.3}",
                kept.len(),
                kept[kept.len() / 2],
                kept[kept.len() * 99 / 100]
            );
        }
    }
    Ok(())
}
