# An immediate-style view on a retained tree

Glassmere's `view` is a function the framework runs after a batch of input:

```rust,ignore
fn view(&self, ui: &mut Ui<'_, Msg>) {
    ui.label(format!("Count: {}", self.count));
    ui.button(Button::new("Increase").on_click(Msg::Increase));
}
```

There is no widget tree for you to hold, and no diffing to write. Yet a text field declared this way keeps its caret, selection and undo history from one call to the next (as long as the text you declare is the text it holds: if they differ, the field takes yours and clears its undo history), a scroll area keeps its offset, an animation keeps its clock, and a changed label repaints a changed label. This post is about how that works, what it costs, and where it can go wrong. It is a description of the code in this repository, so the numbers and names are the ones you will find in it.

## The two things a retained UI needs that immediate mode does not give you

An immediate-style view is pleasant because it is just code: a function of your state, nothing to synchronise. The catch is that anything that has to outlive a declaration (focus, a half-typed IME composition, the accessibility tree, a running transition) needs an identity, and that identity has to come from somewhere.

A retained tree gives each widget an identity and a place to keep that state; written by hand, it is a tree you build, hold and patch.

Glassmere keeps the retained tree and removes the building and patching: the view declares, and the framework reconciles the declaration against the tree.

## Identity comes from the call site

When the view calls `ui.button(..)`, the method is `#[track_caller]`. Its identity is the source location of the call (file, line and column), plus how many widgets the same location declared before it in the same container. So:

```rust,ignore
if self.show_banner {
    ui.label("Welcome back");      // identity: this line, first
}
ui.text_input("Name", &self.name, Msg::Name);   // identity: this line, first
```

hiding the banner does not shift the text field's identity, because the field is identified by its own line and not by its index among the siblings. Its focus ring, caret and undo history stay with it.

That rule is not enough in a loop, where one line declares many widgets that differ only in their order. Delete the first item and every row below it would inherit the state of the row above. For that case there is `ui.keyed(item.id.to_string(), |ui| ..)`, which names the first widget declared inside it from your data. Explicit keys and call-site keys live in separate namespaces, and a helper function that declares widgets can be `#[track_caller]` itself, so that its widgets are identified by where the helper was called.

The failure mode is a key that changes every frame, which throws all retained state away on each declaration. The framework notices: when a container puts new children in the places of as many removed ones (at least one) in each of `UNSTABLE_ID_FRAMES` (8) consecutive declarations, the container gets an `UnstableIds` diagnostic, shown in the inspector and printed once on stderr by the desktop host (diagnostics are collected in debug builds).

## Handlers do not live in the elements

An immediate-style view creates closures every frame. If comparing the new declaration with the old one had to compare those closures, nothing could ever be equal. So the element carries only an index, and the handler itself is kept in a slot beside the node, outside what is compared. Comparing two elements never looks at it, and the slot is overwritten with the newest handler.

Input is turned into messages through those slots. Events that land between frames are queued against the node they hit. At the end of the batch, the queue is resolved through the handlers into messages, the whole batch goes to `App::update`, and then the view runs **at most once**. A view therefore never sees state that is half-updated, and it is never run again inside the same batch (a view can ask for another frame with `Ui::request_redraw`, which is declared in a later batch).

## What a change costs

After reconciliation, the framework knows which properties of which nodes changed, and each kind of change asks for only the work it needs:

| Change | Work requested |
| --- | --- |
| Nothing changed | Reconciliation only |
| Colour, radius, hover or pressed state | Affected paint chunks, then scene flattening |
| Text or font size | Text measurement and paint; layout only if the measured size changed |
| Width, padding, gap, grow | Layout and scene |
| Scroll offset | Bounds, clips and paint; **no** layout request |
| Theme switch | Paint caches dropped and repainted, and the view declared again; layout only if resolved fonts change |

Paint is stored as a tree of chunks, one per node, each holding the chunks of its children. Invalidation walks the ancestors, and clean chunks are reused without regenerating their descendants. The flat scene a renderer reads is written over the previous one, copying only the commands of chunks that were regenerated or moved.

The context then reports damage: at most eight rectangles, with rectangles that overlap or lie within 8 logical pixels of each other merged, so that two changes far apart cost two small passes and not the box between them. Past eight, the pair whose union wastes the least area is joined. The wgpu renderer keeps a canvas texture, loads it, and redraws each damaged region under its own scissor. The CPU renderer does the same on its own buffer. The damage rectangles are not trusted by reasoning alone: a test in `glassmere-render-cpu` (`tests/damage.rs`) drives a window through scripted input and, after each step, paints once from the damage and once in full and compares the pixels.

## What it does not do

This is the honest part. **When the view runs, it declares every widget**, because that is what makes it plain code, and it runs on every batch unless you say otherwise. Reconciliation is linear over a sibling list (each child is looked for where it was last time, and only when one is not there is a hash map of the unmatched children built, so identity lookups do not go quadratic), but it is not free for a tree of a hundred thousand nodes. Two things reduce it:

- **Virtualization.** Lists, trees and the data grid take a *model* rather than data, and the view declares only the realised range: a million-row list keeps a few dozen nodes.
- **Declaring less.** `Ui::memo(&state, style, |ui| ..)` skips the content of a subtree whose state has not changed (and that has no input waiting inside it), and the retained subtree stays as it was, still painting, scrolling and animating. `App::view_state` goes further: if you return a value that covers everything the view reads and a message leaves it unchanged, the view is not run at all, and values bound with `bound_label` are patched into the retained tree directly.

Both are promises you make: state that the content reads but the memo key does not cover shows stale content. The framework cannot check that for you, which is why they are opt-in.

Some mistakes are visible only at run time, so debug builds run checks on the tree. One of them, `RELAYOUT_FRAMES`, counts consecutive frames in which layout ran and moved nothing; after 30 of them the offending node is reported, since layout that runs every frame and changes nothing means something is invalidating it needlessly. Others flag a tree of at least 20 nodes that repaints more than half of itself for 60 frames, containers that are not virtualized and have more than 500 direct children, and offscreen layers larger than about 4 million logical square pixels. They are collected in debug builds and off in release unless you ask (`Context::set_diagnostics`), and they appear in the inspector (F12) with the key path of the node.

## Where the `unsafe` is

`unsafe_code` is `forbid`den by the workspace lint table. The one library crate that uses `unsafe` is `glassmere-win32`, which opts out of that table, and it exists for one reason: on Windows 11, a window that draws its own title bar has to answer `WM_NCHITTEST` with the caption button codes (`HTMAXBUTTON` for its maximize button) over its own buttons, or the system will not show the snap layouts flyout. That message is *sent*, not posted, so no event loop can answer it. Only the window procedure can, and reaching it means subclassing the window. The crate holds that one procedure, a shared table of where the three caption buttons are (which it reads) and a list of what it saw; everything it learns is handed back as ordinary events for the framework to handle in its usual, safe way. Around it are a few more Win32 calls: giving the frameless window its shadow, reading whether the user turned animations off, and, with the `menu` feature, attaching a menu bar, which takes a raw window handle. The crate is empty on other platforms.

Keeping that boundary this small is a deliberate bet: the kernel crates (`glassmere-scene` and `glassmere-core`) also build without `std` and forbid `unsafe`, and CI checks them, `glassmere-embedded` and a firmware example against the microcontroller target `thumbv7em-none-eabihf`. A reader auditing the library crates for `unsafe` has one crate to read: `glassmere-win32`. Outside it, the only `unsafe` in the repository is in a counting allocator in one test of `glassmere-allocations` and in the bump allocator of the firmware example, which is outside the workspace.

## Try it

```sh
cargo run -p glassmere-examples --example counter   # press F12
cargo run -p glassmere-examples --example ide
```

[`docs/architecture.md`](../architecture.md) is the long version of this post. The [guide](../../book/src/introduction.md) builds an app from nothing, and every program in it is compiled and tested with the workspace.
