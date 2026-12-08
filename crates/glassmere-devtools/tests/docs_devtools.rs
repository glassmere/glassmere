//! Pins what the documentation of `glassmere-devtools` says about the CSV
//! export, the recorder, the captured model and the layer rows.
use glassmere_core::{Context, Dirty, FrameStats, Length, MonospaceMeasurer, Style};
use glassmere_devtools::{FrameRecord, GpuSnapshot, InspectorModel, Recorder};
use glassmere_scene::Size;
use std::time::Duration;

const TARGET: Size = Size::new(400.0, 300.0);

#[allow(
    clippy::field_reassign_with_default,
    reason = "`FrameStats` is `non_exhaustive`, so it is filled in field by field"
)]
fn stats(frame: u64, dirty: Dirty) -> FrameStats {
    let mut stats = FrameStats::default();
    stats.frame = frame;
    stats.dirty = dirty;
    stats.declare = Duration::from_micros(11);
    stats.layout = Duration::from_micros(22);
    stats.paint = Duration::from_micros(33);
    stats.shaping = Duration::from_micros(44);
    stats
}

fn fields(line: &str) -> Vec<&str> {
    line.split(',').collect()
}

/// Every row has the columns of the header, in the same order; times are in
/// microseconds, `gpu_us` is empty until a GPU time arrives, and `dirty` is
/// the `Debug` form of the flags, which has no comma in it.
#[test]
fn csv_rows_match_the_header() {
    let mut recorder = Recorder::new(8);
    recorder.frame(
        stats(1, Dirty::empty()),
        Duration::from_micros(500),
        Duration::from_micros(900),
    );
    recorder.frame(
        stats(2, Dirty::LAYOUT | Dirty::PAINT | Dirty::TEXT),
        Duration::from_micros(500),
        Duration::from_micros(900),
    );
    recorder.gpu(
        GpuSnapshot {
            draw_calls: 7,
            memory: vec![("a".into(), 100), ("b".into(), 24)],
            ..GpuSnapshot::default()
        },
        Some((1, Duration::from_micros(250))),
    );
    let csv = recorder.csv();
    assert!(csv.ends_with('\n'));
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0], FrameRecord::CSV_HEADER);
    let header = fields(lines[0]);
    for row in &lines[1..] {
        assert_eq!(fields(row).len(), header.len(), "{row}");
    }
    let column = |row: &str, name: &str| {
        let at = header.iter().position(|column| *column == name).unwrap();
        fields(row)[at].to_owned()
    };
    for name in header.iter().filter(|name| name.ends_with("_us")) {
        assert!(
            [
                "declare_us",
                "layout_us",
                "paint_us",
                "shaping_us",
                "render_us",
                "total_us",
                "gpu_us"
            ]
            .contains(name)
        );
    }
    assert_eq!(column(lines[1], "frame"), "1");
    assert_eq!(column(lines[1], "declare_us"), "11");
    assert_eq!(column(lines[1], "shaping_us"), "44");
    assert_eq!(column(lines[1], "render_us"), "500");
    assert_eq!(column(lines[1], "total_us"), "900");
    assert_eq!(column(lines[1], "gpu_us"), "250");
    assert_eq!(column(lines[2], "gpu_us"), "");
    assert_eq!(column(lines[1], "dirty"), format!("{:?}", Dirty::empty()));
    assert_eq!(
        column(lines[2], "dirty"),
        format!("{:?}", Dirty::LAYOUT | Dirty::PAINT | Dirty::TEXT)
    );
    // The report goes on the newest frame only.
    assert_eq!(column(lines[1], "draw_calls"), "0");
    assert_eq!(column(lines[2], "draw_calls"), "7");
    assert_eq!(column(lines[2], "gpu_memory_bytes"), "124");
}

/// A recorder keeps the newest `capacity` frames and events, oldest first,
/// and an event's sequence number is never reused.
#[test]
fn recorder_is_bounded() {
    let mut recorder = Recorder::new(3);
    assert!(recorder.gpu_snapshot().is_none());
    for number in 0..5 {
        recorder.frame(
            stats(number, Dirty::empty()),
            Duration::ZERO,
            Duration::ZERO,
        );
        recorder.event(number, format!("event {number}"), number % 2 == 0);
    }
    let frames: Vec<u64> = recorder.frames().iter().map(|f| f.stats.frame).collect();
    assert_eq!(frames, [2, 3, 4]);
    let events: Vec<(u64, u64, &str, bool)> = recorder
        .events()
        .iter()
        .map(|e| (e.sequence, e.frame, e.description.as_str(), e.handled))
        .collect();
    assert_eq!(
        events,
        [
            (2, 2, "event 2", true),
            (3, 3, "event 3", false),
            (4, 4, "event 4", true)
        ]
    );
}

/// An event's description is cut to 300 characters and an ellipsis, on a
/// character boundary, and the memory of the rest is given back.
#[test]
fn a_large_event_description_is_cut() {
    let mut recorder = Recorder::new(4);
    let pasted = format!("Text({:?})", "é".repeat(500_000));
    assert!(pasted.len() > 1_000_000);
    recorder.event(1, pasted, true);
    recorder.event(1, "x".repeat(300), true);
    recorder.event(1, "x".repeat(301), true);
    let kept: Vec<&str> = recorder
        .events()
        .iter()
        .map(|event| event.description.as_str())
        .collect();
    assert_eq!(kept[0].chars().count(), 301);
    assert!(kept[0].starts_with("Text(\"éé"));
    assert!(kept[0].ends_with('…'));
    assert!(recorder.events()[0].description.capacity() < 4096);
    assert_eq!(kept[1], "x".repeat(300), "300 characters are kept whole");
    assert_eq!(kept[2], format!("{}…", "x".repeat(300)));
}

/// Zero capacity is treated as one, and panics in a debug build.
#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "recorder capacity must be positive")]
fn zero_capacity_panics_in_debug() {
    let _recorder = Recorder::new(0);
}

/// A GPU time is stored on the newest record with the frame number it comes
/// with, and one for a frame the recorder no longer holds changes nothing.
#[test]
fn gpu_times_find_their_frame() {
    let mut recorder = Recorder::new(2);
    for number in [1, 2, 3] {
        recorder.frame(
            stats(number, Dirty::empty()),
            Duration::ZERO,
            Duration::ZERO,
        );
    }
    recorder.gpu(GpuSnapshot::default(), Some((2, Duration::from_micros(40))));
    recorder.gpu(GpuSnapshot::default(), Some((1, Duration::from_micros(30))));
    let gpu: Vec<Option<Duration>> = recorder.frames().iter().map(|f| f.gpu).collect();
    assert_eq!(gpu, [Some(Duration::from_micros(40)), None]);
    assert_eq!(recorder.gpu_snapshot(), Some(&GpuSnapshot::default()));
}

/// The model's nodes are parent first with their depth, the root is left out
/// of a path, an unknown id has an empty one, a node without an explicit key
/// is named by its call site, and the fields the host fills are at their
/// defaults.
#[test]
fn capture_and_paths() {
    let mut context = Context::new();
    context.run(TARGET, &mut MonospaceMeasurer, |ui| {
        ui.keyed("page", |ui| {
            ui.column(Style::default(), |ui| {
                ui.label("anonymous");
            });
        });
    });
    let model = InspectorModel::capture(&context, "Target", TARGET, &Recorder::new(1));
    assert_eq!((model.title.as_str(), model.size), ("Target", TARGET));
    assert_eq!(model.export, None);
    assert_eq!(model.viewport, Size::new(760.0, 820.0));
    assert_eq!(model.root, context.root());
    assert_eq!(model.nodes()[0].snapshot.id, model.root);
    let depths: Vec<usize> = model.nodes().iter().map(|node| node.depth).collect();
    assert_eq!(depths, [0, 1, 2]);
    assert_eq!(model.path(model.root), "");
    let label = model.nodes()[2].snapshot.id;
    let path = model.path(label);
    assert!(path.starts_with("page/"), "{path}");
    assert!(path.contains("docs_devtools.rs:"), "{path}");
    assert!(!model.node(label).unwrap().details.explicit);
    assert_eq!(model.path(glassmere_core::NodeId(u64::MAX)), "");
    assert!(model.node(glassmere_core::NodeId(u64::MAX)).is_none());
}

/// A layer row has the depth it sits at, the bounds, opacity and transform
/// of its `PushLayer`, and counts the primitives of the layers inside it.
#[test]
fn layer_rows() {
    let mut context = Context::new();
    context.run(TARGET, &mut MonospaceMeasurer, |ui| {
        ui.keyed("outer", |ui| {
            ui.container(
                Style::default()
                    .width(Length::Px(200.0))
                    .height(Length::Px(100.0))
                    .background(glassmere_scene::Color::rgb(10, 20, 30))
                    .opacity(0.5),
                |ui| {
                    ui.keyed("inner", |ui| {
                        ui.container(
                            Style::default()
                                .width(Length::Px(50.0))
                                .height(Length::Px(20.0))
                                .background(glassmere_scene::Color::rgb(30, 20, 10))
                                .opacity(0.25),
                            |ui| {
                                ui.label("x");
                            },
                        );
                    });
                },
            );
        });
    });
    let model = InspectorModel::capture(&context, "Target", TARGET, &Recorder::new(1));
    let [outer, inner] = &model.layers[..] else {
        panic!("{:?}", model.layers);
    };
    assert_eq!((outer.depth, inner.depth), (0, 1));
    assert_eq!((outer.opacity, inner.opacity), (0.5, 0.25));
    assert_eq!((outer.bounds.width, outer.bounds.height), (200.0, 100.0));
    assert_eq!((inner.bounds.width, inner.bounds.height), (50.0, 20.0));
    assert_eq!(outer.transform, glassmere_scene::Affine::IDENTITY);
    assert!(inner.primitives >= 1);
    assert!(outer.primitives > inner.primitives);
}
