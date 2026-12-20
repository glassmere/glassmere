# Writing a renderer

A renderer takes a `Scene` and produces pixels. Everything above it is done: layout (which measures text), hit testing and paint order all happen before the scene exists, and the scene is a flat display list. The text in it is still to be shaped for drawing; see Text below.

## The contract

```rust
pub struct Scene {
    pub size: Size,               // logical
    pub primitives: Vec<Primitive>,
}
```

Primitives are drawn in order. They are:

| Primitive | What it means |
| --- | --- |
| `Quad` | A rounded rectangle in one colour. `radius` is limited to half the shorter side, which on a square is a circle. |
| `RoundedQuad` | A rectangle in one colour with a radius of its own at each corner, limited as `Corners::limited` says: as CSS limits them, and no more than half the shorter side. The kernel sends a `Quad` where the four are equal, and the renderers draw four equal corners as the `Quad` is drawn. Its square edges are tiled like a `Quad`'s when both corners at the ends of an edge are square, and anti-aliased along the whole edge otherwise. |
| `Gradient` | A rounded rectangle filled with a ramp, linear or radial, in the rectangle's own units. At most eight stops: a ramp given more keeps the first eight, in both renderers. |
| `Path` | Lines and curves, filled by the non-zero or even-odd rule with a colour or a linear or radial ramp laid over the path's bounds, and stroked with a width, joins, caps and a dash pattern. The outline is drawn over the fill. |
| `Shadow` | A blurred rounded rectangle, outside the shape or inset. `blur` is a Gaussian standard deviation in logical pixels. |
| `Text`, `StyledText`, `RichText` | A block of text to shape and draw. The measurer the framework used is the one to shape with, or the geometry will not match the layout. |
| `Image` | A part of an image into a rectangle, with an optional tint and rounded corners. |
| `PushClip` / `PopClip` | A rectangular clip, nested and balanced. |
| `PushLayer` / `PopLayer` | A group drawn to an offscreen image, then composited with an opacity and an affine transform. Renderers may draw a plain one inline. |
| `Custom` | A rectangle the renderer does not draw. See below. |

Coordinates are logical; the renderer multiplies by the scale factor. Nothing in the scene knows about devices.

## Colour

This is the part that takes a day to find. Surfaces are sRGB, and blending happens in **linear light**: half of red over blue is 188, not 128. A renderer that blends in sRGB space comes out visibly wrong wherever anything is translucent.

Images are premultiplied in **sRGB** space: `Image::from_rgba8` multiplies the sRGB-encoded channels of straight pixels by alpha. Both renderers convert them to the sRGB encoding of their premultiplied *linear* colour before sampling; skipping that makes translucent images dark. An image drawn at under half its pixel size is first box-filtered down, in linear light, to the smallest halving that still covers the pixels it fills; that is once per image and size, so sampling never shrinks it by more than two. An image made with `Image::smooth(false)` skips both: each pixel takes the texel its centre falls in, in every renderer, the embedded one included whatever its `image_filter`.

The CPU renderer does it by hand through a twelve-bit gamma table, which round-trips exactly, and uses tiny-skia for the coverage of shapes and for resampling images and transformed layers, not for blending, because tiny-skia filters on sRGB-encoded values.

## Damage

`Context::damage_regions` gives the rectangles that changed. A renderer that can, paints only those: the wgpu one keeps a canvas texture, loads it, clears and draws each region under its own scissor and blits; the CPU one clears and paints each region in turn, with its clip stack seeded with that region. Both join rectangles that overlap or lie within 8 logical pixels and keep at most eight regions, so two changes far apart cost two small passes and not the box between them. A custom draw is called once for each region it meets. Both paint the whole surface when no damage is given, on the first frame, and when the target's size or scale differs from the last frame's.

The way to be sure damage is complete is not to reason about it. `glassmere-render-cpu/tests/damage.rs` paints every frame twice, once incrementally and once in full, and compares byte for byte.

## Two renderers, held to each other

`glassmere-render-cpu/tests/compare_gpu.rs` renders scenes with both renderers at scales of 1, 1.25 and 2, the whole scene at each, and asserts a bound on the mean difference, on the share of pixels that differ by more than 8, 32 and 96, on the mean difference inside any 8-pixel window, and on the difference where both pictures are flat. The main scene holds quads, gradients, shadows, text, images, clips and a layer; paths, shrunken images and images drawn without smoothing have scenes of their own, and the scene has no rich text or custom primitive.

A new renderer should be held to the same scene.

## Text

Shaping belongs to `glassmere-text`, which both renderers share: a `TextSystem` over cosmic-text, with the shaped buffers kept between frames. A renderer that shapes text differently from the measurer the framework used will draw text that does not match its own layout, so use the same `TextMeasurer`.

## An application's own drawing

`Primitive::Custom { rect, id }` is a hole. The wgpu renderer calls whatever `Renderer::set_custom_draw(id, ..)` registered, with the device, the queue, the render pass, the rectangle, the scale, the target size and the target's format, and the scissor already set. The CPU renderer leaves it empty. This is how an application puts its own 3D or shader work inside a window; `AppOptions::gpu` is where it registers.

Declare the hole with `Ui::gpu_view(style, GpuView::new(id))`. It is a leaf that lays out like any other, so its style gives it a size or `flex(1.0)` lets it take the room that is left, and its hole is a `Primitive::Custom` over all of it, so `CustomDraw::rect` is the view's rectangle in the window's logical pixels (not from 0, 0), which times `CustomDraw::scale` is where to set the viewport. The rectangle is the view's bounds as the layout has them when the scene is built, so it follows a resize at once. The builder adds what an application usually wants beside the hole:

- `label` names it for assistive technology, which knows it as an image. `size` is what it asks for when its style gives none, 320 by 240 unless set.
- `backdrop(color)` is the view's background, and `underlay(|size| primitives)` paints in the view's own coordinates under the hole. Both are all there is on the CPU renderer, and the underlay is what to change to make the renderer draw a view again: a scene that did not change has no damage, so it does not call the callback.
- `on_event(|event| ..)` sends what reaches the view (pointer, wheel and, with `keyboard(true)`, keys and text) with positions from the view's own top left corner. Without it the view hears nothing and the wheel over it scrolls what it is in. With it the view has the wheel, and a press on it holds the pointer until the release, so a drag that leaves the view is still heard.

The underlay is made for the size of the last layout, which a view that has just appeared does not have yet, so the first declaration of a view asks the host for one more frame; the hole does not wait for it. A view that has no room paints no hole and asks for that one frame only. `CustomDraw::format` is what the pipeline's colour target has to match; do not assume one. `examples/shader.rs` is a WGSL shader in a window beside ordinary controls.

## Plugging one in

The desktop host owns the two renderers it has, and chooses between them. By default a window is painted by the GPU renderer. With `GraphicsBackend::Adaptive` it starts on the CPU renderer and moves to the GPU once custom drawing or slow frames need it ([platform](platform.md#graphics)); the two pictures differ in the edge pixels of rounded corners and paths and in resampled images. `GraphicsBackend::Cpu` or `GLASSMERE_RENDERER=cpu` keep it on the CPU, as happens by itself when no adapter works or none can present to the window. A window whose device is lost (a driver reset, a removed GPU) makes a new one for itself once, applies `AppOptions::fonts` and `AppOptions::gpu` to the new renderer, and is painted by the CPU renderer from then on if that fails or the new device is lost before a frame is shown. A surface is sized to its window up to the device's `max_texture_dimension_2d` (the adapter's largest, up to 16,384 pixels), so a window past that shows a frame of that size. An application with a renderer of its own drives the loop itself: hold a `Context`, call `run` with a measurer and a view, take `context.scene()`, and present it however it likes. The headless tests do that with `CpuRenderer`, which needs nothing from the windowing crate.
