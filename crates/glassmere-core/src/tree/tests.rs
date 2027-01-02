//! Unit tests for the parent module, kept in their own file so the module itself stays short.

use super::*;
use crate::testing_rng::next_random;
use alloc::vec;
use glassmere_scene::{Affine, FontFamily, GradientStop, Image, Path, Stroke, TextSpan};

fn rect(x: f32) -> Rect {
    Rect {
        x,
        y: 2.0,
        width: 3.0,
        height: 4.0,
    }
}

/// A colour that tells the primitive at `x` from others.
fn color(x: f32) -> Color {
    Color(x as u8, 2, 3, 255)
}

fn quad(x: f32) -> Primitive {
    Primitive::Quad {
        rect: rect(x),
        color: color(x),
        radius: 0.5,
    }
}

fn text(x: f32, text: &str) -> Primitive {
    Primitive::Text {
        rect: rect(x),
        text: text.into(),
        font_size: 12.0 + x,
        color: color(x),
    }
}

fn styled(x: f32, text: &str) -> Primitive {
    Primitive::StyledText {
        rect: rect(x),
        text: text.into(),
        style: TextStyle {
            font_size: 10.0 + x,
            family: FontFamily::Named(format!("family {x}").into()),
            weight: 700,
            ..TextStyle::default()
        },
        color: color(x),
    }
}

fn chunk(
    before: Vec<Primitive>,
    children: Vec<Rc<PaintChunk>>,
    after: Vec<Primitive>,
) -> Rc<PaintChunk> {
    let split = before.len();
    let mut primitives = before;
    primitives.extend(after);
    Rc::new(PaintChunk::new(primitives, split, children, None))
}

/// The scene `chunks` flatten to.
fn flattened(chunks: &[Rc<PaintChunk>]) -> Vec<Primitive> {
    let mut flat = Vec::new();
    for chunk in chunks {
        chunk.append_to(&mut flat);
    }
    flat
}

/// Puts `chunks` one after another over `buffer` in assembly `assembly`
/// and cuts the buffer where they end, as the scene is assembled. Returns
/// where that is.
fn assemble(buffer: &mut Vec<Primitive>, chunks: &[Rc<PaintChunk>], assembly: u64) -> usize {
    let mut at = 0;
    for chunk in chunks {
        chunk.place(buffer, &mut at, assembly);
    }
    buffer.truncate(at);
    at
}

/// One primitive of every kind, told apart from those of another call by
/// `x`.
fn every_kind(x: f32) -> Vec<Primitive> {
    let mut path = Path::new();
    path.move_to(Point { x, y: 1.0 })
        .line_to(Point { x: 3.0, y: 4.0 })
        .close();
    vec![
        quad(x),
        text(x, "text"),
        styled(x, "styled"),
        Primitive::RichText {
            rect: rect(x),
            spans: vec![TextSpan::new("one"), TextSpan::new("two").weight(700)],
            style: TextStyle::default(),
            color: Color(1, 1, 1, 255),
        },
        Primitive::Image {
            rect: rect(x),
            image: Image::from_rgba8(1, 1, vec![9, 8, 7, 255]).unwrap(),
            source: rect(0.0),
            tint: Some(Color(1, 2, 3, 4)),
            radius: 1.0,
        },
        Primitive::PushClip(rect(x)),
        Primitive::PopClip,
        Primitive::PushLayer {
            bounds: rect(x),
            opacity: 0.5,
            transform: Affine::translate(x, 2.0),
        },
        Primitive::Gradient {
            rect: rect(x),
            radius: 2.0,
            from: Point { x: 0.0, y: 0.0 },
            to: Point { x: 1.0, y: 1.0 },
            stops: vec![
                GradientStop {
                    at: 0.0,
                    color: Color(0, 0, 0, 255),
                },
                GradientStop {
                    at: 1.0,
                    color: Color(255, 255, 255, 255),
                },
            ],
            radial: false,
        },
        Primitive::Shadow {
            rect: rect(x),
            radius: 1.0,
            color: Color(0, 0, 0, 128),
            blur: 4.0,
            spread: 1.0,
            offset: Point { x: 1.0, y: 2.0 },
            inset: false,
        },
        Primitive::Custom {
            rect: rect(x),
            id: 7,
        },
        Primitive::PopLayer,
        Primitive::Path {
            path,
            fill: Some(Color(1, 2, 3, 255).into()),
            stroke: Some(Stroke {
                width: 1.0,
                color: Color(4, 5, 6, 255),
                ..Stroke::default()
            }),
        },
    ]
}

/// Where a kind of primitive is in `every_kind`. A kind added to the
/// scene fails here until the list has one of it.
fn kind(primitive: &Primitive) -> usize {
    match primitive {
        Primitive::Quad { .. } => 0,
        Primitive::Text { .. } => 1,
        Primitive::StyledText { .. } => 2,
        Primitive::RichText { .. } => 3,
        Primitive::Image { .. } => 4,
        Primitive::PushClip(_) => 5,
        Primitive::PopClip => 6,
        Primitive::PushLayer { .. } => 7,
        Primitive::Gradient { .. } => 8,
        Primitive::Shadow { .. } => 9,
        Primitive::Custom { .. } => 10,
        Primitive::PopLayer => 11,
        Primitive::Path { .. } => 12,
        // `Primitive` is `non_exhaustive`, so the compiler no longer says it.
        _ => panic!("a kind of primitive that `every_kind` has none of"),
    }
}

#[test]
fn a_slot_of_any_kind_takes_a_primitive_of_any_kind() {
    assert!(every_kind(0.0).iter().map(kind).eq(0..13));
    for slot in every_kind(1.0) {
        for source in every_kind(2.0) {
            let mut written = slot.clone();
            overwrite(&mut written, &source);
            assert_eq!(written, source, "{slot:?} written over by {source:?}");
            assert_eq!(format!("{written:?}"), format!("{source:?}"));
        }
    }
}

/// The text of a primitive that has some.
fn held(primitive: &Primitive) -> &String {
    match primitive {
        Primitive::Text { text, .. } | Primitive::StyledText { text, .. } => text,
        other => panic!("{other:?} has no text"),
    }
}

#[test]
fn a_text_slot_takes_text_of_any_length_whatever_room_it_has() {
    let texts = ["", "a", "a longer text than most of the others", "ünï ✓"];
    for old in texts {
        for room in [0, 8, 4096] {
            for new in texts {
                let mut plain = text(1.0, "");
                let mut styled_slot = styled(1.0, "");
                for slot in [&mut plain, &mut styled_slot] {
                    let (Primitive::Text { text, .. } | Primitive::StyledText { text, .. }) = slot
                    else {
                        unreachable!()
                    };
                    *text = String::with_capacity(room);
                    text.push_str(old);
                }
                for (mut slot, source) in [(plain, text(2.0, new)), (styled_slot, styled(2.0, new))]
                {
                    let (capacity, allocation) = (held(&slot).capacity(), held(&slot).as_ptr());
                    overwrite(&mut slot, &source);
                    assert_eq!(slot, source, "{old:?} over {new:?} with room {room}");
                    // Room that fits is used, not given back for a clone.
                    if capacity >= new.len() && capacity <= new.len() * 2 + 32 {
                        assert_eq!(held(&slot).as_ptr(), allocation, "room {room} for {new:?}");
                    }
                }
            }
        }
    }
}

/// A text, a styled text and a quad with `x` for every float they have.
fn floats(x: f32) -> [Primitive; 3] {
    let (rect, color) = (Rect { x, ..rect(0.0) }, Color(1, 1, 1, 1));
    [
        Primitive::Text {
            rect,
            text: "text".into(),
            font_size: x,
            color,
        },
        Primitive::StyledText {
            rect,
            text: "text".into(),
            style: TextStyle {
                font_size: x,
                ..TextStyle::default()
            },
            color,
        },
        Primitive::Quad {
            rect,
            color,
            radius: x,
        },
    ]
}

#[test]
fn a_slot_takes_the_bits_of_its_source_and_not_only_a_value_equal_to_them() {
    // 0.0 and -0.0 are equal and print differently, and NaN is not equal
    // to itself. The primitives are compared as the text they print.
    for (old, new) in [(0.0, -0.0), (-0.0, 0.0), (f32::NAN, 1.0), (1.0, f32::NAN)] {
        let sources = floats(new);
        for (mut slot, source) in floats(old).into_iter().zip(&sources) {
            overwrite(&mut slot, source);
            assert_eq!(
                format!("{slot:?}"),
                format!("{source:?}"),
                "{old} then {new}"
            );
        }
    }
}

/// The kinds of primitive that own nothing, with a value of their own in
/// every field: `seed` and what is added to it for each field, through
/// `float`. Two seeds a few apart give primitives that differ in every
/// field, and no two fields of one primitive hold the same.
fn plain_with(seed: f32, float: fn(f32) -> f32) -> [Primitive; 6] {
    let rect = |at: f32| Rect {
        x: float(at),
        y: float(at + 1.0),
        width: float(at + 2.0),
        height: float(at + 3.0),
    };
    let byte = |at: f32| (at as u32 % 250) as u8;
    let color = |at: f32| Color(byte(at), byte(at + 1.0), byte(at + 2.0), byte(at + 3.0));
    [
        Primitive::Quad {
            rect: rect(seed),
            color: color(seed + 4.0),
            radius: float(seed + 8.0),
        },
        Primitive::PushClip(rect(seed + 9.0)),
        Primitive::PopClip,
        Primitive::PushLayer {
            bounds: rect(seed + 13.0),
            opacity: float(seed + 17.0),
            transform: Affine {
                a: float(seed + 18.0),
                b: float(seed + 19.0),
                c: float(seed + 20.0),
                d: float(seed + 21.0),
                e: float(seed + 22.0),
                f: float(seed + 23.0),
            },
        },
        Primitive::PopLayer,
        Primitive::Shadow {
            rect: rect(seed + 24.0),
            radius: float(seed + 28.0),
            color: color(seed + 29.0),
            blur: float(seed + 33.0),
            spread: float(seed + 34.0),
            offset: Point {
                x: float(seed + 35.0),
                y: float(seed + 36.0),
            },
            inset: (seed as u32 & 1) == 0,
        },
    ]
}

fn plain(seed: f32) -> [Primitive; 6] {
    plain_with(seed, |x| x)
}

/// One primitive of every kind, those that own nothing with a value of
/// their own in every field.
fn distinct(seed: f32, float: fn(f32) -> f32) -> Vec<Primitive> {
    let mut kinds = every_kind(seed);
    for primitive in plain_with(seed, float) {
        let at = kind(&primitive);
        kinds[at] = primitive;
    }
    kinds
}

/// The fields of a primitive that owns nothing, as bits: `==` and `Debug`
/// do not tell 0.0 from -0.0 or one NaN from another. A primitive that
/// owns something has none.
fn words(primitive: &Primitive) -> Vec<u32> {
    let rect = |rect: &Rect| [rect.x, rect.y, rect.width, rect.height].map(f32::to_bits);
    let color = |color: &Color| [color.0, color.1, color.2, color.3].map(u32::from);
    match primitive {
        Primitive::Quad {
            rect: at,
            color: paint,
            radius,
        } => [&rect(at)[..], &color(paint), &[radius.to_bits()]].concat(),
        Primitive::PushClip(at) => rect(at).to_vec(),
        Primitive::PushLayer {
            bounds,
            opacity,
            transform,
        } => {
            let Affine { a, b, c, d, e, f } = *transform;
            let transform = [a, b, c, d, e, f].map(f32::to_bits);
            [&rect(bounds)[..], &[opacity.to_bits()], &transform].concat()
        }
        Primitive::Shadow {
            rect: at,
            radius,
            color: paint,
            blur,
            spread,
            offset,
            inset,
        } => {
            let floats = [radius, blur, spread, &offset.x, &offset.y].map(|x| x.to_bits());
            [&rect(at)[..], &color(paint), &floats, &[u32::from(*inset)]].concat()
        }
        _ => Vec::new(),
    }
}

#[test]
fn a_slot_takes_every_field_of_its_source_whatever_kind_each_is_and_whatever_the_floats() {
    fn same(x: f32) -> f32 {
        x
    }
    fn zero(_: f32) -> f32 {
        0.0
    }
    fn negative(_: f32) -> f32 {
        -0.0
    }
    fn nan(_: f32) -> f32 {
        f32::from_bits(0x7fc0_1234)
    }
    fn other_nan(_: f32) -> f32 {
        f32::from_bits(0x7fc0_5678)
    }
    // How the floats of the slot and of its source are made.
    type Floats = fn(f32) -> f32;
    let cases: [(Floats, Floats); 7] = [
        (same, same),
        (zero, negative),
        (negative, zero),
        (zero, nan),
        (nan, zero),
        (other_nan, nan),
        (nan, other_nan),
    ];
    for (slot_float, source_float) in cases {
        let (slots, sources) = (distinct(100.0, slot_float), distinct(201.0, source_float));
        assert!(slots.iter().map(kind).eq(0..13));
        for slot in &slots {
            for source in &sources {
                let mut written = slot.clone();
                overwrite(&mut written, source);
                let note = format!("{slot:?} written over by {source:?}");
                assert_eq!(format!("{written:?}"), format!("{source:?}"), "{note}");
                assert_eq!(words(&written), words(source), "{note}");
            }
        }
    }
}

#[test]
fn a_slice_that_fits_the_output_exactly_or_is_empty_leaves_its_length_and_room_alone() {
    let source = [quad(1.0), text(2.0, "two"), styled(3.0, "three")];
    for (length, at, source) in [
        (4, 1, &source[..]),
        (3, 0, &source[..]),
        (4, 3, &source[..0]),
    ] {
        let mut output: Vec<Primitive> = (0..length).map(|x| quad(10.0 + x as f32)).collect();
        output.reserve_exact(12);
        let room = output.capacity();
        let before = output.clone();
        let mut next = at;
        place_slice(source, &mut output, &mut next);
        assert_eq!(next, at + source.len());
        assert_eq!((output.len(), output.capacity()), (length, room));
        assert_eq!(output[..at], before[..at]);
        assert_eq!(output[at..next], *source);
        assert_eq!(output[next..], before[next..]);
    }
}

#[test]
fn a_slice_longer_than_the_output_has_left_is_appended_where_it_runs_out() {
    let source = [quad(1.0), text(2.0, "two"), styled(3.0, "three"), quad(4.0)];
    // Nothing to write over, one primitive, and all but the last two.
    for (length, at) in [(2, 2), (2, 1), (3, 1), (0, 0)] {
        let mut output: Vec<Primitive> = (0..length).map(|x| quad(10.0 + x as f32)).collect();
        let before = output.clone();
        let mut next = at;
        place_slice(&source, &mut output, &mut next);
        assert_eq!(next, at + source.len());
        assert_eq!(output.len(), at + source.len());
        assert_eq!(output[..at], before[..at]);
        assert_eq!(output[at..], source);
    }
}

#[test]
fn room_is_kept_when_it_fits_and_given_up_when_it_is_far_too_much_or_too_little() {
    // The text needs 21 bytes and the room is 64: the allocation stays.
    let mut into = String::with_capacity(64);
    into.push_str("old text");
    let (room, allocation) = (into.capacity(), into.as_ptr());
    refill(&mut into, "a text of some length");
    assert_eq!(into, "a text of some length");
    assert_eq!((into.capacity(), into.as_ptr()), (room, allocation));

    // A long text left room for 4096 bytes and the next one needs 5.
    let mut into = String::with_capacity(4096);
    into.push_str(&"long ".repeat(500));
    refill(&mut into, "short");
    assert_eq!(into, "short");
    assert!(
        into.capacity() <= 2 * 5 + 32,
        "kept room for {}",
        into.capacity()
    );

    // Too little room for the text that comes.
    let mut into = String::from("ab");
    refill(&mut into, "a text that does not fit");
    assert_eq!(into, "a text that does not fit");

    // Nothing to put, and nothing to put it in.
    let mut into = String::new();
    refill(&mut into, "");
    assert_eq!(into, "");
}

/// A small generator, so that a failure comes again.
struct Dice(u64);

impl Dice {
    fn below(&mut self, bound: usize) -> usize {
        (next_random(&mut self.0) % bound as u64) as usize
    }
}

/// Chunks that change from one assembly to the next the way a tree's do,
/// each primitive told apart from every other by its position.
struct Forest {
    dice: Dice,
    next: f32,
    /// Chunks that left the tree and may come back to it.
    gone: Vec<Rc<PaintChunk>>,
}

impl Forest {
    fn primitives(&mut self) -> Vec<Primitive> {
        (0..self.dice.below(4))
            .map(|_| {
                self.next += 1.0;
                let length = self.dice.below(40);
                match self.dice.below(8) {
                    0 => text(self.next, &"t".repeat(length)),
                    1 => styled(self.next, &"s".repeat(length)),
                    which => plain(self.next)[which - 2].clone(),
                }
            })
            .collect()
    }

    fn grow(&mut self, depth: usize) -> Rc<PaintChunk> {
        if self.dice.below(4) == 0 && !self.gone.is_empty() {
            let back = self.dice.below(self.gone.len());
            return self.gone.swap_remove(back);
        }
        let children = if depth == 0 { 0 } else { self.dice.below(4) };
        let children = (0..children).map(|_| self.grow(depth - 1)).collect();
        let (before, after) = (self.primitives(), self.primitives());
        chunk(before, children, after)
    }

    /// What follows `old`: itself, or a new chunk that keeps, changes,
    /// loses and gains children.
    fn follow(&mut self, old: &Rc<PaintChunk>) -> Rc<PaintChunk> {
        if self.dice.below(2) == 0 {
            return old.clone();
        }
        let mut children: Vec<_> = old
            .children
            .iter()
            .map(|child| self.follow(child))
            .collect();
        if !children.is_empty() && self.dice.below(3) == 0 {
            let lost = children.remove(self.dice.below(children.len()));
            self.gone.push(lost);
        }
        if self.dice.below(3) == 0 {
            let at = self.dice.below(children.len() + 1);
            let gained = self.grow(2);
            children.insert(at, gained);
        }
        let (before, after) = if self.dice.below(2) == 0 {
            let (before, after) = old.primitives.split_at(old.split);
            (before.to_vec(), after.to_vec())
        } else {
            (self.primitives(), self.primitives())
        };
        chunk(before, children, after)
    }
}

/// Every chunk counts the primitives that flattening it gives.
fn counted(chunk: &PaintChunk) {
    let mut flat = Vec::new();
    chunk.append_to(&mut flat);
    assert_eq!(chunk.count(), flat.len());
    for child in &chunk.children {
        counted(child);
    }
}

#[test]
fn placed_chunks_are_the_flattened_ones_whatever_the_buffer_and_the_history_were() {
    for seed in 1..=30u64 {
        let mut forest = Forest {
            dice: Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
            next: 0.0,
            gone: Vec::new(),
        };
        let count = forest.dice.below(3) + 1;
        let mut roots: Vec<_> = (0..count).map(|_| forest.grow(3)).collect();
        // Something in the buffer before the first assembly.
        let mut buffer = forest.primitives();
        let mut assembly = 1;
        for step in 0..100 {
            roots = roots.iter().map(|root| forest.follow(root)).collect();
            match forest.dice.below(10) {
                // The same chunk twice in one scene.
                0 => roots.push(roots[0].clone()),
                1 if roots.len() > 1 => {
                    roots.pop();
                }
                _ => {}
            }
            match forest.dice.below(10) {
                // A frame that does not paint.
                0 => continue,
                // A pass that stopped part of the way and left no scene.
                1 => {
                    assembly += 1;
                    let mut at = 0;
                    let mut lost = core::mem::take(&mut buffer);
                    let reached = forest.dice.below(roots.len() + 1);
                    for root in roots.iter().take(reached) {
                        root.place(&mut lost, &mut at, assembly);
                    }
                    continue;
                }
                _ => {}
            }
            assembly += 1;
            let placed = assemble(&mut buffer, &roots, assembly);
            let flat = flattened(&roots);
            let at = format!("seed {seed}, step {step}");
            assert_eq!(buffer, flat, "{at}");
            let bits = |scene: &[Primitive]| scene.iter().map(words).collect::<Vec<_>>();
            assert_eq!(bits(&buffer), bits(&flat), "{at}");
            assert_eq!(placed, flat.len(), "{at}");
            if step % 10 == 0 {
                assert_eq!(format!("{buffer:?}"), format!("{flat:?}"), "{at}");
                roots.iter().for_each(|root| counted(root));
            }
            // What the overlays draw after the tree.
            for tail in 0..forest.dice.below(5) {
                buffer.push(quad(-1.0 - tail as f32));
            }
        }
    }
}

#[test]
fn the_chunks_of_a_painted_tree_count_what_they_flatten_to() {
    let mut context = Context::new();
    let view = Style::default()
        .width(Length::Px(100.0))
        .height(Length::Px(30.0));
    context.run(
        Size::new(300.0, 200.0),
        &mut crate::MonospaceMeasurer,
        |ui| {
            ui.keyed("view", |ui| {
                ui.scroll(view, |ui| {
                    for row in 0..3 {
                        ui.keyed(format!("row{row}"), |ui| ui.label("row"));
                    }
                });
            });
        },
    );
    let root = context.nodes[&context.root].paint_cache.clone().unwrap();
    // Nothing is drawn over the tree, so the scene is the root's chunk.
    assert_eq!(root.count(), context.paint.scene.primitives.len());
    counted(&root);

    // A row draws a clip, its text and the pop, which is 3, and a row the
    // view clips away draws nothing. The view draws its clip, the rows in
    // it, the thumb of its scroll bar and the pop: 3 and 3 for each. The
    // root has a clip and a pop around the view: 2 more. Rows are 33 px
    // apart in a view of 30, so one of the three shows.
    let visible = context
        .nodes
        .values()
        .filter(|node| node.kind == Kind::Label && node.clip.width > 0.0 && node.clip.height > 0.0)
        .count();
    assert_eq!(visible, 1);
    let report = context.memory();
    assert_eq!((report.nodes, report.cached_nodes), (5, 5));
    let rows = 3 * visible;
    assert_eq!(report.cached_primitives, (2 + 3 + rows) + (3 + rows) + rows);
    let mut flattened = 0;
    for node in context.nodes.values() {
        let mut flat = Vec::new();
        node.paint_cache.as_ref().unwrap().append_to(&mut flat);
        flattened += flat.len();
    }
    assert_eq!(report.cached_primitives, flattened);
}

/// A leaf of the application's own that draws `count` quads. The clip
/// around them and its pop make its chunk `count + 2` primitives.
fn quads(count: usize) -> CustomWidget {
    CustomWidget {
        size: Size::new(40.0, 20.0),
        primitives: (0..count).map(|at| quad(at as f32)).collect(),
        ..CustomWidget::default()
    }
}

/// The chunk that the node at `path` was painted into.
fn painted(context: &Context, path: &[&str]) -> Rc<PaintChunk> {
    let id = context.find(path).unwrap();
    context.nodes[&id].paint_cache.clone().unwrap()
}

#[test]
fn a_node_that_draws_eight_primitives_or_fewer_holds_them_in_a_vector_of_eight() {
    let mut context = Context::new();
    context.run(
        Size::new(300.0, 200.0),
        &mut crate::MonospaceMeasurer,
        |ui| {
            ui.keyed("button", |ui| ui.button("Button"));
            for count in [0, 2, 4, 5, 6] {
                ui.keyed(format!("quads{count}"), |ui| {
                    ui.custom(Style::default(), quads(count), ())
                });
            }
            // A layer and its pop are two primitives more: four quads draw
            // eight.
            ui.keyed("layered", |ui| {
                ui.custom(Style::default().opacity(0.5), quads(4), ())
            });
        },
    );
    for (path, drawn) in [
        ("button", 4),
        ("quads0", 2),
        ("quads2", 4),
        ("quads4", 6),
        ("quads5", 7),
        ("quads6", 8),
        ("layered", 8),
    ] {
        let chunk = painted(&context, &[path]);
        assert_eq!(chunk.primitives.len(), drawn, "{path}");
        // Room for eight whatever the node draws: the vector did not start
        // with less, grow to what it holds or shrink to it afterwards.
        // `with_capacity` promises at least what it was asked for, not exactly.
        let room = chunk.primitives.capacity();
        assert!((8..=16).contains(&room), "{path}: room for {room}");
    }
}

#[test]
fn a_widget_that_draws_many_primitives_has_room_for_its_pops_and_not_for_as_many_again() {
    let mut context = Context::new();
    context.run(
        Size::new(300.0, 200.0),
        &mut crate::MonospaceMeasurer,
        |ui| {
            ui.keyed("plain", |ui| ui.custom(Style::default(), quads(100), ()));
            ui.keyed("layered", |ui| {
                ui.custom(Style::default().opacity(0.5), quads(100), ())
            });
        },
    );
    for (path, drawn) in [("plain", 102), ("layered", 104)] {
        let chunk = painted(&context, &[path]);
        assert_eq!(chunk.primitives.len(), drawn, "{path}");
        // Extending a vector makes it just big enough for what is added,
        // and a pop pushed after that would move all of it to one twice as
        // big.
        let room = chunk.primitives.capacity();
        assert!(
            room < drawn + drawn / 2,
            "{path} draws {drawn} primitives and has room for {room}"
        );
    }
}

/// A chunk of two primitives inside another, which assembly 2 put at the
/// index 1 of a scene of four. Those two are overwritten with marks, so
/// that a later assembly shows by what it leaves of them whether it wrote
/// them again.
fn marked_scene() -> (Rc<PaintChunk>, Rc<PaintChunk>, Vec<Primitive>) {
    let inner = chunk(vec![quad(1.0)], vec![], vec![quad(2.0)]);
    let outer = around(vec![quad(0.0)], &inner);
    let mut scene = Vec::new();
    assemble(&mut scene, core::slice::from_ref(&outer), 2);
    assert_eq!(scene.len(), 4);
    scene[1] = quad(99.0);
    scene[2] = quad(99.0);
    (outer, inner, scene)
}

fn around(before: Vec<Primitive>, inner: &Rc<PaintChunk>) -> Rc<PaintChunk> {
    chunk(before, vec![inner.clone()], vec![quad(3.0)])
}

#[test]
fn a_chunk_is_left_alone_only_where_the_assembly_before_put_it() {
    let marks = [quad(99.0), quad(99.0)];

    // The next assembly puts it at the same index again.
    let (_, inner, mut scene) = marked_scene();
    assemble(&mut scene, &[around(vec![quad(0.0)], &inner)], 3);
    assert_eq!(scene[1..3], marks, "written again");
    assert_eq!((scene[0].clone(), scene[3].clone()), (quad(0.0), quad(3.0)));

    // So does a chunk that is put again whole.
    let (outer, _, mut scene) = marked_scene();
    scene[0] = quad(98.0);
    assemble(&mut scene, &[outer], 3);
    assert_eq!(scene[..3], [quad(98.0), quad(99.0), quad(99.0)]);

    // And the one after, for as long as it stays where it is.
    let (outer, _, mut scene) = marked_scene();
    scene[0] = quad(98.0);
    for assembly in 3..6 {
        assemble(&mut scene, core::slice::from_ref(&outer), assembly);
        assert_eq!(scene[..3], [quad(98.0), quad(99.0), quad(99.0)]);
    }

    // The assembly before was not the one that put it there.
    let (_, inner, mut scene) = marked_scene();
    let outer = around(vec![quad(0.0)], &inner);
    assemble(&mut scene, core::slice::from_ref(&outer), 4);
    assert_eq!(scene, flattened(&[outer]), "left alone");

    // It lands at another index.
    let (_, inner, mut scene) = marked_scene();
    let shifted = around(vec![quad(0.0), quad(0.5)], &inner);
    assemble(&mut scene, core::slice::from_ref(&shifted), 3);
    assert_eq!(scene, flattened(&[shifted]), "left alone");

    // The scene is too short to hold it where it was put.
    let (_, inner, mut scene) = marked_scene();
    scene.truncate(2);
    let outer = around(vec![quad(0.0)], &inner);
    assemble(&mut scene, core::slice::from_ref(&outer), 3);
    assert_eq!(scene, flattened(&[outer]), "left alone");

    // There is no scene, as after a pass that did not finish.
    let (_, inner, _) = marked_scene();
    let outer = around(vec![quad(0.0)], &inner);
    let mut scene = Vec::new();
    assemble(&mut scene, core::slice::from_ref(&outer), 3);
    assert_eq!(scene, flattened(&[outer]), "left alone");
}

#[cfg(debug_assertions)]
#[test]
fn the_check_of_a_placed_chunk_accepts_what_was_placed_even_with_a_nan_in_it() {
    let nan = Primitive::Quad {
        rect: Rect {
            x: f32::NAN,
            ..rect(0.0)
        },
        color: color(1.0),
        radius: f32::NAN,
    };
    let tree = chunk(
        vec![quad(1.0)],
        vec![chunk(vec![nan], vec![], vec![quad(2.0)])],
        vec![quad(3.0)],
    );
    let mut scene = Vec::new();
    assemble(&mut scene, core::slice::from_ref(&tree), 2);
    assert_eq!(tree.assert_placed(&scene, 0), 4);
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "of the scene, where")]
fn the_check_of_a_placed_chunk_finds_a_primitive_that_is_not_where_it_was_placed() {
    let tree = chunk(
        vec![quad(1.0)],
        vec![chunk(vec![quad(2.0)], vec![], vec![])],
        vec![quad(3.0)],
    );
    let mut scene = Vec::new();
    assemble(&mut scene, core::slice::from_ref(&tree), 2);
    scene[1] = quad(9.0);
    tree.assert_placed(&scene, 0);
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "of the scene, where")]
fn the_check_of_a_placed_chunk_finds_a_scene_that_ends_before_it_does() {
    let tree = chunk(vec![quad(1.0), quad(2.0)], vec![], vec![quad(3.0)]);
    let mut scene = Vec::new();
    assemble(&mut scene, core::slice::from_ref(&tree), 2);
    scene.pop();
    tree.assert_placed(&scene, 0);
}

#[test]
fn a_chunk_nothing_else_holds_is_written_over_whole() {
    let inner = chunk(vec![quad(1.0)], vec![], vec![]);
    let spare = chunk(
        vec![quad(0.0), text(2.0, "text")],
        vec![inner],
        vec![quad(3.0)],
    );
    let mut scene = Vec::new();
    assemble(&mut scene, core::slice::from_ref(&spare), 2);
    assert_eq!(spare.placed.get(), (2, 0));
    assert_eq!(spare.total, 4);
    let at = Rc::as_ptr(&spare);

    let written = PaintChunk::new(vec![quad(5.0)], 1, vec![], None).put_in(Some(spare));
    // The same allocation holds a chunk that has nothing of the old one:
    // not its primitives, its children, its total or where it was placed.
    assert_eq!(Rc::as_ptr(&written), at);
    assert_eq!(written.primitives, [quad(5.0)]);
    assert_eq!((written.split, written.total), (1, 1));
    assert!(written.children.is_empty());
    assert_eq!(written.placed.get(), (0, 0));
}

#[test]
fn a_chunk_that_something_else_holds_is_left_as_it_is() {
    let spare = chunk(vec![quad(0.0)], vec![], vec![quad(3.0)]);
    let held = spare.clone();
    let mut scene = Vec::new();
    assemble(&mut scene, core::slice::from_ref(&spare), 2);
    let at = Rc::as_ptr(&spare);

    let written = PaintChunk::new(vec![quad(5.0)], 1, vec![], None).put_in(Some(spare));
    assert_ne!(Rc::as_ptr(&written), at);
    assert_eq!(written.primitives, [quad(5.0)]);
    assert_eq!(written.placed.get(), (0, 0));
    assert_eq!(held.primitives, [quad(0.0), quad(3.0)]);
    assert_eq!((held.split, held.total), (1, 2));
    assert_eq!(held.placed.get(), (2, 0));

    let alone = PaintChunk::new(vec![quad(6.0)], 0, vec![], None).put_in(None);
    assert_eq!(alone.primitives, [quad(6.0)]);
}

#[test]
fn the_room_of_a_chunk_is_taken_and_its_children_are_let_go_of() {
    let inner = chunk(vec![quad(1.0)], vec![], vec![]);
    let mut spare = chunk(
        vec![
            quad(0.0),
            text(1.0, "the first text"),
            styled(2.0, "second"),
        ],
        vec![inner.clone()],
        vec![quad(3.0)],
    );
    assert_eq!(Rc::strong_count(&inner), 2);
    let room = spare.primitives.capacity();

    let (primitives, taken) = Rc::get_mut(&mut spare).unwrap().take_room();
    assert!(primitives.is_empty());
    assert_eq!(primitives.capacity(), room);
    let taken = taken.expect("a text was taken");
    assert_eq!(taken, "the first text");
    // Nothing holds the chunk of the child but the one that has it.
    assert_eq!(Rc::strong_count(&inner), 1);
    assert!(spare.children.is_empty());

    // A chunk with no text has no buffer to give.
    let mut bare = chunk(vec![quad(0.0)], vec![], vec![quad(3.0)]);
    let (_, taken) = Rc::get_mut(&mut bare).unwrap().take_room();
    assert_eq!(taken, None);
}

fn frame(context: &mut Context, view: impl FnOnce(&mut Ui<'_>)) {
    context.run(Size::new(300.0, 200.0), &mut crate::MonospaceMeasurer, view);
}

fn ids(context: &Context) -> Vec<u64> {
    let mut ids: Vec<u64> = context.paint.spare_chunks.keys().map(|id| id.0).collect();
    ids.sort_unstable();
    ids
}

#[test]
fn a_node_whose_paint_is_invalidated_is_not_cached_while_its_chunk_waits_to_be_written_over() {
    let view = |ui: &mut Ui<'_>| {
        ui.keyed("a", |ui| ui.button("A"));
        ui.keyed("b", |ui| ui.button("B"));
    };
    let mut context = Context::new();
    frame(&mut context, view);
    assert!(ids(&context).is_empty());
    let cached = context.memory();
    let (a, root) = (context.find(&["a"]).unwrap(), context.root);

    context.invalidate_paint(a);
    // What the node and the root drew waits, and neither is cached.
    let mut waiting = vec![a.0, root.0];
    waiting.sort_unstable();
    assert_eq!(ids(&context), waiting);
    assert!(context.nodes[&a].paint_cache.is_none());
    assert!(context.nodes[&root].paint_cache.is_none());
    let invalidated = context.memory();
    assert_eq!(invalidated.cached_nodes, cached.cached_nodes - 2);
    assert!(invalidated.cached_primitives < cached.cached_primitives);
    // The node is found invalid again, and what waits is not touched.
    context.invalidate_paint(a);
    assert_eq!(ids(&context), waiting);
    assert_eq!(context.memory(), invalidated);

    frame(&mut context, view);
    assert!(ids(&context).is_empty());
    assert_eq!(context.memory(), cached);
}

#[test]
fn the_chunk_of_a_node_that_is_removed_before_it_is_painted_again_is_not_kept() {
    let mut context = Context::new();
    frame(&mut context, |ui| {
        ui.keyed("a", |ui| ui.button("A"));
        ui.keyed("b", |ui| ui.button("B"));
    });
    let b = context.find(&["b"]).unwrap();
    context.invalidate_paint(b);
    assert!(ids(&context).contains(&b.0));
    frame(&mut context, |ui| {
        ui.keyed("a", |ui| ui.button("A"));
    });
    assert!(context.find(&["b"]).is_none());
    assert!(ids(&context).is_empty());
}

/// The room a node's chunk has for primitives, and how many it holds.
fn primitives_room(context: &Context, path: &[&str]) -> (usize, usize) {
    let chunk = painted(context, path);
    (chunk.primitives.capacity(), chunk.primitives.len())
}

#[test]
fn a_node_painted_again_has_the_room_its_primitives_had_but_not_much_more_than_it_needs() {
    let mut context = Context::new();
    let mut paint = |count| {
        frame(&mut context, |ui| {
            ui.keyed("quads", |ui| ui.custom(Style::default(), quads(count), ()));
        });
        primitives_room(&context, &["quads"])
    };
    // The clip and its pop are two more than the quads.
    assert_eq!(paint(20), (22, 22));
    // Fewer primitives go in the room there is.
    assert_eq!(paint(10), (22, 12));
    assert_eq!(paint(11), (22, 13));
    assert_eq!(paint(100), (102, 102));
    // A node that is down to a few has room for eight, and not for a hundred.
    let (room, drawn) = paint(2);
    assert_eq!(drawn, 4);
    assert!((8..=32).contains(&room), "{room}");
}

/// Whether the label at `key` draws its text as a styled text, and the room
/// the buffer of the text has.
fn text_room(context: &Context, key: &str) -> (bool, usize) {
    painted(context, &[key])
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Text { text, .. } => Some((false, text.capacity())),
            Primitive::StyledText { text, .. } => Some((true, text.capacity())),
            _ => None,
        })
        .expect("the label draws its text")
}

#[test]
fn a_label_painted_again_has_the_room_its_text_had_but_not_much_more_than_it_needs() {
    let mut context = Context::new();
    let mut paint = |text: &str| {
        frame(&mut context, |ui| {
            // Clipped, so the long text is drawn whole.
            let clip = Style::default().text_overflow(crate::TextOverflow::Clip);
            ui.keyed("label", |ui| {
                ui.label(crate::Label::new(text).style(clip.clone()));
            });
            // A bold label draws its text as a styled text.
            ui.keyed("bold", |ui| {
                ui.label(crate::Label::new(text).style(clip.clone().font_weight(700)));
            });
        });
        [text_room(&context, "label"), text_room(&context, "bold")]
    };
    let both = |room| [(false, room), (true, room)];
    assert_eq!(paint("a text of twenty chars"), both(22));
    // A shorter one goes in the room there is, and so does one as long.
    assert_eq!(paint("ten chars!"), both(22));
    assert_eq!(paint("another twenty chars!!"), both(22));
    // A longer one needs another, and a short one after it does not keep it.
    assert_eq!(paint(&"long ".repeat(200)), both(1000));
    assert_eq!(paint("ab"), both(2));
}

/// A list of `len` ids that has room for `room`.
fn id_list(len: usize, room: usize) -> Vec<NodeId> {
    let mut list = Vec::with_capacity(room);
    list.extend((0..len as u64).map(|id| NodeId(id + 1)));
    list
}

#[test]
fn a_list_of_ids_is_kept_emptied_and_only_while_it_is_small_and_few_are_kept() {
    let mut context = Context::new();
    // One with no room, and one with too much, are let go.
    context.give_ids(Vec::new());
    context.give_ids(id_list(4097, 4097));
    assert!(context.declaration.id_spare.is_empty());
    // The largest is kept, emptied.
    context.give_ids(id_list(4096, 4096));
    assert_eq!(context.declaration.id_spare.len(), 1);
    assert!(
        context.declaration.id_spare[0].is_empty()
            && context.declaration.id_spare[0].capacity() >= 4096
    );
    for _ in 0..400 {
        context.give_ids(id_list(3, 4));
    }
    assert_eq!(context.declaration.id_spare.len(), 256);
    assert!(context.declaration.id_spare.iter().all(Vec::is_empty));
}

// Placing the children of a node takes a list and gives it back, so the
// lists kept are those in use at the deepest place, not one for each
// node that has children.
#[test]
fn placing_the_children_of_many_nodes_keeps_a_list_for_each_level() {
    let mut context = Context::new();
    frame(&mut context, |ui| {
        for at in 0..300 {
            ui.keyed(format!("column{at}"), |ui| {
                ui.column(Style::default(), |ui| {
                    ui.label("one");
                    ui.label("two");
                });
            });
        }
    });
    let kept = context.declaration.id_spare.len();
    assert!((1..=4).contains(&kept), "{kept}");
}

#[test]
fn the_lists_kept_for_copying_children_hold_nothing_whatever_the_frames_were() {
    fn nested(ui: &mut Ui<'_>, depth: usize, width: usize) {
        for at in 0..width {
            ui.keyed(format!("label{at}"), |ui| ui.label("a label"));
        }
        if depth > 0 {
            ui.keyed("deeper", |ui| {
                ui.column(Style::default(), |ui| nested(ui, depth - 1, width));
            });
        }
    }
    let mut context = Context::new();
    let kept = |context: &Context| {
        assert!(context.declaration.id_spare.len() <= 256);
        assert!(
            context
                .declaration
                .id_spare
                .iter()
                .all(alloc::vec::Vec::is_empty)
        );
        assert!(
            context
                .declaration
                .id_spare
                .iter()
                .all(|list| list.capacity() <= 4096)
        );
        context.declaration.id_spare.len()
    };
    for (depth, width) in [(10, 3), (10, 30), (4, 1), (0, 0), (10, 3)] {
        frame(&mut context, |ui| nested(ui, depth, width));
        frame(&mut context, |ui| nested(ui, depth, width));
        kept(&context);
    }
    assert!(kept(&context) > 0);
    // A container with more children than a list is kept at, then the
    // same with few, then with many again, each placed afresh.
    for count in [5000, 5, 5000] {
        frame(&mut context, |ui| {
            for at in 0..count {
                ui.keyed(format!("child{at}"), |ui| ui.label("x"));
            }
        });
        kept(&context);
    }
}

// A node keeps the vector its children were declared in, and lets go of one
// that is mostly empty; a node that is gone takes its vector with it. So a
// declaration far larger than the ones around it leaves no room behind.
#[test]
fn the_vectors_of_a_huge_declaration_are_not_kept_once_a_small_one_follows() {
    fn rows(ui: &mut Ui<'_>, count: usize) {
        for at in 0..count {
            ui.keyed(format!("row{at}"), |ui| {
                ui.row(Style::default(), |ui| {
                    ui.label("a label");
                });
            });
        }
    }
    /// The elements the kept vectors have room for.
    fn room(context: &Context) -> usize {
        let capacity = |node: &Node| {
            let spare = node.spare.take();
            let capacity = spare.capacity();
            assert!(spare.is_empty());
            node.spare.set(spare);
            capacity
        };
        context.nodes.values().map(capacity).sum()
    }
    let mut context = Context::new();
    frame(&mut context, |ui| rows(ui, 20));
    frame(&mut context, |ui| rows(ui, 20));
    let small = room(&context);
    assert!((40..=4 * 40).contains(&small), "{small}");
    frame(&mut context, |ui| rows(ui, 2000));
    assert!(room(&context) >= 4000);
    // The vector that held 2000 rows is let go by the declaration that puts
    // 20 in it, and the next one makes its own.
    frame(&mut context, |ui| rows(ui, 20));
    assert!(room(&context) < small);
    frame(&mut context, |ui| rows(ui, 20));
    assert_eq!(room(&context), small);
}

// The vector of a node that is removed waits for one that is created, but not
// more than 512 of them, none with room for over 64 elements, and not past the
// next declaration.
#[test]
fn the_vector_of_a_removed_node_is_kept_for_a_created_one_within_limits() {
    fn rows(ui: &mut Ui<'_>, name: &str, count: usize, labels: usize) {
        for at in 0..count {
            ui.keyed(format!("{name}{at}"), |ui| {
                ui.row(Style::default(), |ui| {
                    for _ in 0..labels {
                        ui.label("a label");
                    }
                });
            });
        }
    }
    let kept = |context: &Context| context.declaration.vector_spare.borrow().len();
    let mut context = Context::new();
    frame(&mut context, |ui| rows(ui, "a", 600, 2));
    frame(&mut context, |ui| rows(ui, "b", 600, 2));
    assert_eq!(kept(&context), 512);
    // The declaration that follows takes what it needs and lets go of the rest.
    frame(&mut context, |ui| rows(ui, "b", 600, 2));
    assert_eq!(kept(&context), 0);
    frame(&mut context, |ui| rows(ui, "c", 1, 100));
    frame(&mut context, |ui| rows(ui, "d", 1, 100));
    assert_eq!(kept(&context), 0, "a vector for a hundred is too large");
}

#[test]
fn what_the_side_tables_keep_for_a_node_goes_when_a_declaration_removes_the_node() {
    use crate::collection::{FilterTimer, GridNode, ListAnchor};
    let mut context = Context::new();
    frame(&mut context, |ui| {
        ui.keyed("gone", |ui| ui.label("a"));
        ui.keyed("kept", |ui| ui.label("b"));
    });
    let [gone, kept] = ["gone", "kept"].map(|key| context.find(&[key]).unwrap());
    for id in [gone, kept] {
        let tables = &mut context.collections;
        tables.grid_timers.insert(
            id,
            FilterTimer {
                due: Duration::ZERO,
                filters: Vec::new(),
                fired: false,
            },
        );
        tables.grid_nodes.get_mut().insert(id, GridNode::default());
        tables.revealed.get_mut().insert(id, (None, 0));
        let anchor = ListAnchor {
            item: crate::ItemId(1),
            within: 0.0,
            offset: 0.0,
            pushed: false,
        };
        tables.list_anchors.get_mut().insert(id, anchor);
        tables
            .lost_selections
            .get_mut()
            .insert(id, crate::ItemId(1));
        context
            .animation
            .image_plays
            .insert(id, super::image::Play::resting());
    }
    frame(&mut context, |ui| ui.keyed("kept", |ui| ui.label("b")));
    let held = |id: NodeId| {
        let tables = &context.collections;
        [
            tables.grid_timers.contains_key(&id),
            tables.grid_nodes.borrow().contains_key(&id),
            tables.revealed.borrow().contains_key(&id),
            tables.list_anchors.borrow().contains_key(&id),
            tables.lost_selections.borrow().contains_key(&id),
            context.animation.image_plays.contains_key(&id),
        ]
    };
    assert_eq!(held(gone), [false; 6]);
    assert_eq!(held(kept), [true; 6]);
}

#[test]
fn grid_filters_that_are_due_together_are_sent_in_the_same_order_in_every_context() {
    let mut context = Context::new();
    let ids: Vec<NodeId> = (1..=16).map(NodeId).collect();
    for id in &ids {
        let timer = crate::collection::FilterTimer {
            due: Duration::ZERO,
            filters: Vec::new(),
            fired: false,
        };
        context.collections.grid_timers.insert(*id, timer);
    }
    assert_eq!(context.due_grid_filters(), ids);
}

/// A node is kept for every widget there is and an element is copied for
/// every widget of every frame, so their sizes are memory and time. A node
/// was 1,352 bytes before the custom widget few have went behind a `Box`.
/// The pointer of `scroll_fade` in the style made a node 1,208 and an element
/// 1,064, which the measurement does not show.
/// Raise a limit only with a measurement of `form/redeclare-10000`.
#[test]
fn node_and_element_stay_small() {
    let (node, element) = (size_of::<Node>(), size_of::<Element>());
    assert!(node <= 1208, "Node is {node} bytes");
    assert!(element <= 1064, "Element is {element} bytes");
}
