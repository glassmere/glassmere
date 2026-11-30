# An immediate-style view on a retained tree

Glassmere's `view` is a function you call after every batch of input:

```rust
fn view(&self, ui: &mut Ui<'_, Msg>) {
    ui.label(format!("Count: {}", self.count));
    ui.button(Button::new("Increase").on_click(Msg::Increase));
}
```

There is no widget tree for you to hold, and no diffing to write. Yet a text field declared this way keeps its caret, selection and undo history from one call to the next, a scroll area keeps its offset, an animation keeps its clock, and a changed label repaints a changed label. This post is about how that works, what it costs, and where it can go wrong. It is a description of the code in this repository, so the numbers and names are the ones you will find in it.

## The two things a retained UI needs that immediate mode does not give you

Immediate-mode libraries are pleasant because the view is just code: a function of your state, nothing to synchronise. The usual price is that anything that has to outlive a frame (focus, a half-typed IME composition, the accessibility tree, a running transition) needs an identity, and the identity is derived from something you must keep stable by hand.

A retained toolkit gives each widget an identity and a place to keep that state, at the price of a tree you build, hold and patch.

Glassmere keeps the retained tree and removes the building and patching: the view declares, and the framework reconciles the declaration against the tree.

## Identity comes from the call site

When the view calls `ui.button(..)`, the method is `#[track_caller]`. Its identity is the source location of the call, plus how many siblings the same location declared before it. So:

```rust
if self.show_banner {
    ui.label("Welcome back");      // identity: this line, first
}
ui.text_input("Name", &self.name, Msg::Name);   // identity: this line, first
```

hiding the banner does not shift the text field's identity, because the field is identified by its own line and not by its index among the siblings. Its focus ring, caret and undo history stay with it.

That rule is not enough in a loop, where one line declares many widgets that differ only in their order. Delete the first item and every row below it would inherit the state of the row above. For that case there is `ui.keyed(item.id, |ui| ..)`, which names the row from your data. Explicit keys and call-site keys live in separate namespaces, and a helper function that declares widgets can be `#[track_caller]` itself, so that its widgets are identified by where the helper was called.

The failure mode is a key that changes every frame, which throws all retained state away on each declaration. The framework notices: after `UNSTABLE_ID_FRAMES` (8) consecutive frames of wholesale child replacement, the node gets an `UnstableIds` diagnostic, shown in the inspector and, in debug builds, printed once on stderr.

## Handlers do not live in the elements

An immediate-mode view creates closures every frame. If comparing the new declaration with the old one had to compare those closures, nothing could ever be equal. So the handlers are not part of the element. Reconciliation keeps a node's handler in a slot beside the node, outside the element that is compared. Comparing two elements never touches it, and the slot is overwritten with the newest one.

Input is turned into messages through those slots. Events that land between frames are queued against the node they hit. At the end of the batch, the queue is resolved through the handlers into messages, the whole batch goes to `App::update`, and then the view runs **once**. A view therefore never sees state that is half-updated, and nothing a view does can trigger another declaration on its own.

## What a change costs

After reconciliation, the framework knows which properties of which nodes changed, and each kind of change asks for only the work it needs:

| Change | Work requested |
| --- | --- |
| Nothing changed | Reconciliation only |
| Colour, radius, hover or pressed state | Affected paint chunks, then scene flattening |
| Text or font size | Text measurement and paint; layout only if the measured size changed |
| Width, padding, gap, grow | Layout and scene |
| Scroll offset | Bounds, clips and paint; **no** layout request |
| Theme switch | Paint caches dropped and repainted; layout only if resolved fonts change |

Paint is stored as a tree of chunks, one per subtree. Invalidation walks the ancestors, and clean chunks are reused without regenerating their descendants. The flat scene a renderer reads is written over the previous one, copying only the commands of chunks that were regenerated or moved.

The context then reports damage: at most eight rectangles, with rectangles that overlap or lie within 8 logical pixels of each other merged, so that two changes far apart cost two small passes and not the box between them. The wgpu renderer keeps a canvas texture, loads it, and redraws each damaged region under its own scissor. The CPU renderer does the same on its own buffer. Neither is trusted by reasoning alone: a test in `glassmere-render-cpu` paints every frame twice, once incrementally and once in full, and compares the pixels byte for byte.

## What it does not do

This is the honest part. **The view still runs, and it still declares every widget on every batch**, because that is what makes it plain code. Reconciliation is linear over a sibling list (per-parent hash indexes keep identity lookups from going quadratic), but it is not free for a tree of a hundred thousand nodes. Two things reduce it:

- **Virtualization.** Lists, trees and the data grid take a *model* rather than data, and the view declares only the realised range: a million-row list keeps a few dozen nodes.
- **Declaring less.** `Ui::memo(&state, style, |ui| ..)` skips the content of a subtree whose state has not changed, and the retained subtree stays as it was, still painting, scrolling and animating. `App::view_state` goes further: if a message leaves what the view reads unchanged, the view is not run at all, and values bound with `bound_label` are patched into the retained tree directly.

Both are promises you make: state that the content reads but the memo key does not cover shows stale content. The framework cannot check that for you, which is why they are opt-in.

Some mistakes are visible only at run time, so debug builds run checks on the tree. One of them, `RELAYOUT_FRAMES`, counts consecutive frames in which layout ran and moved nothing; after 30 of them the offending node is reported, since layout that runs every frame and changes nothing means something is invalidating it needlessly. Others flag a tree that repaints more than half of itself for 60 frames, containers with 500 or more direct children, and oversized offscreen layers. They are collected in debug builds and off in release unless you ask (`Context::set_diagnostics`), and they appear in the inspector (F12) with the key path of the node.

## Where the `unsafe` is

`unsafe_code` is `forbid`den across the workspace. The one exception is `glassmere-win32`, and it exists for one reason: on Windows 11, a window that draws its own title bar has to answer `WM_NCHITTEST` with `HTMAXBUTTON` over its maximize button, or the system will not show the snap layouts flyout. That message is *sent*, not posted, so no event loop can answer it. Only the window procedure can, and reaching it means subclassing the window. The crate holds that one procedure, a shared rectangle it reads and a list of what it saw; everything it learns is handed back as ordinary events for the framework to handle in its usual, safe way. With its `menu` feature it also attaches a menu bar, which takes a raw window handle. The crate is empty on other platforms.

Keeping that boundary this small is a deliberate bet: the kernel crates also build without `std`, forbid `unsafe`, and run on a microcontroller (`glassmere-embedded`, checked in CI against `thumbv7em-none-eabihf`), and a reader auditing the workspace for `unsafe` has one crate to read.

## Try it

```sh
cargo run -p glassmere-examples --example counter   # press F12
cargo run -p glassmere-examples --example ide
```

[`docs/architecture.md`](../architecture.md) is the long version of this post. The [guide](../../book/src/introduction.md) builds an app from nothing, and every program in it is compiled and tested with the workspace.
