//! Paint chunks: what one node painted, kept so a frame that did not touch
//! the node puts the same primitives back into the scene without painting it
//! again. Separate from `paint`, which fills the chunks.

use super::*;

pub(super) struct PaintChunk {
    /// What the node draws itself: the first `split` of them go before its
    /// children and the rest after.
    pub(super) primitives: Vec<Primitive>,
    pub(super) split: usize,
    pub(super) children: Vec<Rc<PaintChunk>>,
    /// Primitives in this chunk and everything under it.
    pub(super) total: usize,
    /// The assembly that last put this chunk into the scene and the index it
    /// put it at, or `(0, 0)` before any has. A chunk is only ever replaced,
    /// whole, by a value that starts at `(0, 0)`, so until something else is
    /// written over that range, the range holds it. Anything that rewrote the
    /// `primitives`, `split` or `children` of a chunk would have to set this
    /// back to `(0, 0)`.
    pub(super) placed: core::cell::Cell<(u64, usize)>,
    /// Where the corner of the node is, for a chunk whose `primitives` were
    /// painted as if it were at the origin (`Context::paints_from_corner`):
    /// they are moved by this as they are put into the scene, so the chunk
    /// stands when its node only moves. `None` for a chunk painted where its
    /// node is. The chunks under it each have their own.
    pub(super) corner: core::cell::Cell<Option<Point>>,
}

impl PaintChunk {
    pub(super) fn new(
        primitives: Vec<Primitive>,
        split: usize,
        children: Vec<Rc<PaintChunk>>,
        corner: Option<Point>,
    ) -> Self {
        debug_assert!(split <= primitives.len());
        let total = primitives.len() + children.iter().map(|child| child.total).sum::<usize>();
        Self {
            primitives,
            split,
            children,
            total,
            placed: core::cell::Cell::new((0, 0)),
            corner: core::cell::Cell::new(corner),
        }
    }

    /// Moves a chunk painted from its node's corner to where the corner is
    /// now. The scene no longer holds it as it was placed.
    pub(super) fn carry(&self, corner: Point) {
        self.corner.set(Some(corner));
        self.placed.set((0, 0));
    }

    /// Takes what a chunk that is to be written over has room for: its
    /// primitives, emptied, and the buffer of the first text among them. It
    /// lets go of its children first, and of the list they are in, so that the
    /// chunk of a child, which is painted after this one, is held by no other
    /// chunk and can be written over too. What is left of the chunk is not fit
    /// to be read: `put_in` writes it over.
    pub(super) fn take_room(&mut self) -> (Vec<Primitive>, Option<String>) {
        self.children = Vec::new();
        let text = self
            .primitives
            .iter_mut()
            .find_map(|primitive| match primitive {
                Primitive::Text { text, .. } | Primitive::StyledText { text, .. } => {
                    Some(core::mem::take(text))
                }
                _ => None,
            });
        self.primitives.clear();
        (core::mem::take(&mut self.primitives), text)
    }

    /// This chunk in the allocation `spare` is, written over, when nothing
    /// else holds that, and in a new one when something does. What is written
    /// is the whole chunk, so that nothing of the one it replaces is left in
    /// it: not its total, and not where it was placed.
    pub(super) fn put_in(self, spare: Option<Rc<Self>>) -> Rc<Self> {
        match spare {
            Some(mut spare) => match Rc::get_mut(&mut spare) {
                Some(slot) => {
                    *slot = self;
                    spare
                }
                None => Rc::new(self),
            },
            None => Rc::new(self),
        }
    }

    /// Primitives in this chunk and everything under it.
    pub(super) fn count(&self) -> usize {
        self.total
    }

    pub(super) fn append_to(&self, output: &mut Vec<Primitive>) {
        let (before, after) = self.primitives.split_at(self.split);
        let by = self.corner.get();
        let from = output.len();
        output.extend_from_slice(before);
        if let Some(by) = by {
            shift(&mut output[from..], by);
        }
        for child in &self.children {
            child.append_to(output);
        }
        let from = output.len();
        output.extend_from_slice(after);
        if let Some(by) = by {
            shift(&mut output[from..], by);
        }
    }

    /// Writes what `append_to` would append into `output` from the index
    /// `*at` on, over the primitives there, and moves `*at` past it.
    /// `assembly` is the number of this assembly of the scene. It is at least
    /// 2, so that the one before it is never the 0 of a chunk not yet placed.
    ///
    /// An assembly writes forward only and cuts the scene where it ends. A
    /// chunk that the assembly before put at this very index is therefore
    /// still whole there and is left alone, if the scene reaches that far: an
    /// assembly that did not finish leaves it empty, and `*at` must not pass
    /// its end.
    pub(super) fn place(&self, output: &mut Vec<Primitive>, at: &mut usize, assembly: u64) {
        let here = *at;
        let end = here + self.total;
        let there = self.placed.get() == (assembly - 1, here) && end <= output.len();
        self.placed.set((assembly, here));
        if there {
            *at = end;
            return;
        }
        let (before, after) = self.primitives.split_at(self.split);
        place_slice(before, output, at);
        for child in &self.children {
            child.place(output, at, assembly);
        }
        place_slice(after, output, at);
        debug_assert_eq!(*at, end);
        if let Some(by) = self.corner.get() {
            shift(&mut output[here..here + before.len()], by);
            shift(&mut output[end - after.len()..end], by);
        }
    }

    /// Checks that `scene` holds what `append_to` appends from the index
    /// `from` on, and returns the index after it.
    #[cfg(debug_assertions)]
    pub(super) fn assert_placed(&self, scene: &[Primitive], from: usize) -> usize {
        let (before, after) = self.primitives.split_at(self.split);
        let by = self.corner.get();
        let mut at = assert_primitives(scene, before, from, by);
        for child in &self.children {
            at = child.assert_placed(scene, at);
        }
        assert_primitives(scene, after, at, by)
    }
}

/// Writes `source` into `output` from the index `*at` on, over the primitives
/// there for as far as they reach and after them from there, and moves `*at`
/// past it. Every slot written becomes a copy of its source.
pub(super) fn place_slice(source: &[Primitive], output: &mut Vec<Primitive>, at: &mut usize) {
    let fits = source.len().min(output.len() - *at);
    let (over, rest) = source.split_at(fits);
    for (slot, primitive) in output[*at..*at + fits].iter_mut().zip(over) {
        overwrite(slot, primitive);
    }
    if !rest.is_empty() {
        output.extend_from_slice(rest);
    }
    *at += source.len();
}

/// Moves `slots`, just written from a chunk painted from its node's corner,
/// to where the corner is: by `by`, as `Primitive::translated` does, but in
/// place, so that a text keeps the room it has.
fn shift(slots: &mut [Primitive], by: Point) {
    for slot in slots {
        match slot {
            Primitive::Quad { rect, .. }
            | Primitive::Text { rect, .. }
            | Primitive::StyledText { rect, .. }
            | Primitive::PushClip(rect) => *rect = rect.translated(by),
            Primitive::PopClip | Primitive::PopLayer => {}
            other => *other = other.translated(by),
        }
    }
}

/// Makes `slot` a copy of `source`, writing text over the text the slot held
/// instead of allocating it again, and the fields of a primitive that owns
/// nothing one by one. No field is left alone for being equal already: 0.0
/// and -0.0 are equal, and are not the same.
pub(super) fn overwrite(slot: &mut Primitive, source: &Primitive) {
    match (slot, source) {
        (
            Primitive::Text {
                rect,
                text,
                font_size,
                color,
            },
            Primitive::Text {
                rect: source_rect,
                text: source_text,
                font_size: source_size,
                color: source_color,
            },
        ) => {
            *rect = *source_rect;
            *font_size = *source_size;
            *color = *source_color;
            refill(text, source_text);
        }
        (
            Primitive::StyledText {
                rect,
                text,
                style,
                color,
            },
            Primitive::StyledText {
                rect: source_rect,
                text: source_text,
                style: source_style,
                color: source_color,
            },
        ) => {
            *rect = *source_rect;
            *color = *source_color;
            style.clone_from(source_style);
            refill(text, source_text);
        }
        (
            Primitive::Quad {
                rect,
                color,
                radius,
            },
            Primitive::Quad {
                rect: source_rect,
                color: source_color,
                radius: source_radius,
            },
        ) => {
            *rect = *source_rect;
            *color = *source_color;
            *radius = *source_radius;
        }
        (Primitive::PushClip(rect), Primitive::PushClip(source_rect)) => *rect = *source_rect,
        (Primitive::PopClip, Primitive::PopClip) | (Primitive::PopLayer, Primitive::PopLayer) => {}
        (slot, source) => overwrite_effect(slot, source),
    }
}

/// The rest of `overwrite`: a layer and a shadow have their fields written one
/// by one, and any other pair, which is not of one kind, is cloned.
fn overwrite_effect(slot: &mut Primitive, source: &Primitive) {
    match (slot, source) {
        (
            Primitive::PushLayer {
                bounds,
                opacity,
                transform,
            },
            Primitive::PushLayer {
                bounds: source_bounds,
                opacity: source_opacity,
                transform: source_transform,
            },
        ) => {
            *bounds = *source_bounds;
            *opacity = *source_opacity;
            *transform = *source_transform;
        }
        (
            Primitive::Shadow {
                rect,
                radius,
                color,
                blur,
                spread,
                offset,
                inset,
            },
            Primitive::Shadow {
                rect: source_rect,
                radius: source_radius,
                color: source_color,
                blur: source_blur,
                spread: source_spread,
                offset: source_offset,
                inset: source_inset,
            },
        ) => {
            *rect = *source_rect;
            *radius = *source_radius;
            *color = *source_color;
            *blur = *source_blur;
            *spread = *source_spread;
            *offset = *source_offset;
            *inset = *source_inset;
        }
        (slot, source) => *slot = source.clone(),
    }
}

/// Makes `into` a copy of `from`. The room `into` has is kept when `from` fits
/// in it and it is not more than twice the length of `from` plus 32 bytes: one
/// long text must not leave its room to every text that comes after it.
pub(super) fn refill(into: &mut String, from: &str) {
    let room = into.capacity();
    if room >= from.len() && room <= from.len().saturating_mul(2).saturating_add(32) {
        into.clear();
        into.push_str(from);
    } else {
        #[expect(
            clippy::assigning_clones,
            reason = "a new string gives back the room `into` has far too much of"
        )]
        {
            *into = from.to_owned();
        }
    }
}

/// Checks that `scene` holds `primitives` from the index `at` on, and returns
/// the index after them. A primitive with a NaN in it is not equal to itself,
/// so its text stands in for it.
#[cfg(debug_assertions)]
fn assert_primitives(
    scene: &[Primitive],
    primitives: &[Primitive],
    at: usize,
    by: Option<Point>,
) -> usize {
    for (index, primitive) in primitives.iter().enumerate() {
        let placed = scene.get(at + index);
        let moved = by.map(|by| primitive.translated(by));
        let primitive = moved.as_ref().unwrap_or(primitive);
        let same = |placed: &Primitive| {
            placed == primitive || format!("{placed:?}") == format!("{primitive:?}")
        };
        assert!(
            placed.is_some_and(same),
            "{placed:?} is at {} of the scene, where {primitive:?} was placed",
            at + index
        );
    }
    at + primitives.len()
}
