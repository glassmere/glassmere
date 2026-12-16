//! A native GUI framework: the view is plain function calls, made again when
//! something it reads may have changed, and a retained tree underneath keeps
//! what should survive them.
//!
//! You write an [`App`]: your own state, an `update` that changes it in
//! answer to a message, and a `view` that declares what the window looks like
//! now. The view reads `&self`. It runs at most once for a batch of input,
//! after the `update` of each of the batch's messages, and only when
//! something it reads may have changed. The framework matches each
//! declaration against a retained tree, so a widget declared again is the
//! same widget: it keeps its focus, scroll offset, selection and animation.
//! The tree records what each declaration changed, so a node that did not
//! change reuses what it painted before, and the renderers are given the
//! regions of the window that changed.
//!
//! ```no_run
//! # #[cfg(feature = "desktop")]
//! # mod example {
//! use glassmere::{run, App, AppOptions, Button, Effects, Label, Length, Style, Theme, Toast, Ui};
//!
//! #[derive(Clone)]
//! enum Msg {
//!     Increase,
//!     Save,
//!     Saved(u32),
//!     Light,
//! }
//!
//! struct Counter {
//!     count: u32,
//! }
//!
//! impl App for Counter {
//!     type Message = Msg;
//!
//!     // The only place the state changes. Anything else the framework is
//!     // asked for goes through `effects`: a job on another thread, a toast,
//!     // the clipboard, another window, the theme.
//!     fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
//!         match message {
//!             Msg::Increase => self.count += 1,
//!             Msg::Save => {
//!                 let count = self.count;
//!                 // Runs on its own thread; what it sends comes back as a message.
//!                 effects.spawn(
//!                     "save",
//!                     move |out| {
//!                         // ... slow work ...
//!                         let _ = out.send_blocking(count);
//!                     },
//!                     Msg::Saved,
//!                 );
//!             }
//!             Msg::Saved(count) => effects.toast(Toast::success(format!("Saved {count}"))),
//!             Msg::Light => effects.set_theme(Theme::light()),
//!         }
//!     }
//!
//!     // Plain calls, every time. Layout is flexbox through `Style`, and
//!     // colours are theme tokens that follow a switch between themes.
//!     fn view(&self, ui: &mut Ui<'_, Msg>) {
//!         let card = Style::default()
//!             .padding(16.0)
//!             .gap(8.0)
//!             .radius(8.0)
//!             .background(ui.theme().surface);
//!         ui.container(card, |ui| {
//!             ui.label(Label::new(format!("Count: {}", self.count)));
//!             ui.row(Style::default().gap(8.0), |ui| {
//!                 ui.button(Button::new("Increase").on_click(Msg::Increase));
//!                 ui.button(Button::new("Save").on_click(Msg::Save));
//!                 ui.button(Button::new("Light theme").on_click(Msg::Light));
//!             });
//!         });
//!     }
//! }
//!
//! fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     run(AppOptions::default(), Counter { count: 0 })?;
//!     Ok(())
//! }
//! # }
//! # fn main() {}
//! ```
//!
//! In a debug build, F12 in the running window opens the inspector.
//! `AppOptions::devtools` turns it off there, and on in a release build.
//!
//! # Where things are
//!
//! | You want | Look at |
//! | --- | --- |
//! | To declare widgets | [`Ui`]: `label`, `button`, `text_input`, `checkbox`, `row`, `column`, `grid`, `scroll`, and the collections `virtual_list`, `tree_view` and `data_grid` |
//! | To size, space and colour them | [`Style`], [`Length`], and [`Theme`] for the colour tokens |
//! | To ask the framework for something that is not a change to your state | [`Effects`]: jobs, toasts, the clipboard, windows, the theme, localization |
//! | To split a view up | a function; or a [`Component`] with its own state and messages |
//! | To start the window | `run` and `AppOptions`, with the `desktop` or `desktop-cpu` feature |
//! | To draw with wgpu yourself | [`Ui::gpu_view`] and [`GpuView`] |
//! | To test without a window | the `glassmere-testing` crate's `Harness` |
//! | To localize | with the `fluent` feature the `fluent` module, and with `icu` the `icu` one |
//!
//! # Misuse
//!
//! A call the framework does not support, such as a slider over an empty
//! range, a popover with no widget before it or two siblings with one key,
//! panics in a debug build, since a view that declares it is wrong every
//! frame. A release build leaves the widget out, keeps the rest of the view
//! and reports a [`DiagnosticKind::Misuse`] diagnostic; two commands with one
//! shortcut both stay, and only the diagnostic says so. The methods that check
//! say so under `# Panics`, and the [API stability
//! policy](https://github.com/glassmere/glassmere/blob/main/docs/api-stability.md)
//! has the whole rule.
//!
//! # Features
//!
//! On by default: `desktop` (the winit host and the GPU renderer), `derive`
//! and `images`. In place of `desktop`, `desktop-cpu` is the same host painted
//! by the CPU renderer alone, without wgpu and without what takes wgpu's types:
//! `render`, `GpuSetup`, `AppOptions::gpu` and `RunError::Render`. It makes a
//! much smaller program; a `Ui::gpu_view` there shows only what is painted
//! under it, and `AppOptions` is best built with `..Default::default()`, since
//! `desktop` anywhere in the dependency graph adds a field. Off by default: `syntax` (highlighting for the code editor),
//! `fluent` (message catalogs), `regex` (regular expressions in the code
//! editor's find bar), `icu` (CLDR numbers, dates and times, about a megabyte
//! of data), `markup` (views read from markup files), `platform` (native file
//! dialogs, notifications, tray and menus), `embedded`, `serde` and
//! `diagnostics`.
//!
//! The guide in the repository's `book/src` directory builds an application a
//! chapter at a time.
#![warn(missing_docs)]
pub use glassmere_core::*;
/// Derives `Properties`: property grid rows from a struct's fields, and
/// `PropertyChoice`: an enum as a choice among its variants. Also `tr!` and
/// `style_sheet!`, which check a message key and a stylesheet while the
/// crate compiles.
#[cfg(feature = "derive")]
pub use glassmere_derive::{Properties, PropertyChoice, style_sheet, tr};
pub use glassmere_devtools as devtools;
#[cfg(feature = "embedded")]
pub use glassmere_embedded as embedded;
#[cfg(feature = "fluent")]
pub use glassmere_fluent as fluent;
#[cfg(feature = "icu")]
pub use glassmere_icu as icu;
#[cfg(feature = "images")]
pub use glassmere_image as image;
/// The built-in widgets, and [`UiWidgets`], the trait that declares them on
/// [`Ui`]: `use glassmere::UiWidgets;` brings `ui.switch(..)` and the rest
/// into scope.
pub use glassmere_widgets::*;
#[cfg(feature = "images")]
pub mod icons;
#[cfg(feature = "markup")]
pub use glassmere_markup as markup;
/// Renders a scene to pixels without a graphics adapter.
pub use glassmere_render_cpu::{CpuRenderer, CpuStats};
/// The GPU renderer, for applications that draw with wgpu themselves through
/// `AppOptions::gpu`. See `Renderer::set_custom_draw`.
#[cfg(feature = "desktop")]
pub use glassmere_render_wgpu as render;
pub use glassmere_scene::{
    Affine, Affinity, Brush, Cap, Color, Dash, Fill, FillRule, Image, ImageFrame, Join, Path,
    Point, Primitive, Rect, Scene, Segment, Size, Stroke, VectorImage,
};
#[cfg(feature = "syntax")]
pub use glassmere_syntax as syntax;
#[cfg(feature = "desktop")]
pub use glassmere_winit::GpuSetup;
#[cfg(feature = "desktop-cpu")]
pub use glassmere_winit::hot;
#[cfg(feature = "desktop-cpu")]
pub use glassmere_winit::{
    AppOptions, DirectionChoice, Font, GpuMemoryPolicy, GpuPowerPreference, GpuPresentMode,
    GraphicsBackend, GraphicsOptions, Placement, RunError, ThemeChoice,
    follow_system_high_contrast, follow_system_reduced_motion, run, run_with,
};

/// What misusing the macros of `glassmere-derive` looks like. Each
/// `compile_fail` block below must not compile. rustdoc passes such a block on
/// any error, so it cannot check the message, or that the macro is what fails;
/// the unit tests of `glassmere-derive` pin the messages, and the block that
/// compiles is the same code with the mistakes fixed.
///
/// ```
/// use glassmere::{Properties, PropertyChoice};
///
/// #[derive(Clone, Copy, Debug, PartialEq, PropertyChoice)]
/// enum Side {
///     Left,
///     Right,
/// }
///
/// #[derive(Properties)]
/// struct Card {
///     #[property(min = 1, max = 9)]
///     size: u8,
///     #[property(choices("A", "B"))]
///     pick: usize,
///     side: Side,
///     title: String,
/// }
///
/// fn view(ui: &mut glassmere::Ui<'_, ()>) {
///     glassmere::tr!(ui, "title");
///     glassmere::tr!(ui, "files", count = 3);
/// }
///
/// let _sheet = glassmere::style_sheet!("../../examples/theming.style");
/// ```
///
/// A struct without named fields:
///
/// ```compile_fail
/// #[derive(glassmere::Properties)]
/// struct Card(u8, u8);
/// ```
///
/// A struct with generics:
///
/// ```compile_fail
/// #[derive(glassmere::Properties)]
/// struct Card<T> {
///     value: T,
/// }
/// ```
///
/// A number option on a field that is not a number:
///
/// ```compile_fail
/// #[derive(glassmere::Properties)]
/// struct Card {
///     #[property(min = 1)]
///     title: String,
/// }
/// ```
///
/// Choices on a field that is not a `usize`:
///
/// ```compile_fail
/// #[derive(glassmere::Properties)]
/// struct Card {
///     #[property(choices("A", "B"))]
///     pick: u8,
/// }
/// ```
///
/// A choice with a variant that holds data:
///
/// ```compile_fail
/// #[derive(glassmere::PropertyChoice)]
/// enum Side {
///     Left,
///     Right(u8),
/// }
/// ```
///
/// A text that the catalog (`examples/locales/en.ftl`) does not have:
///
/// ```compile_fail
/// fn view(ui: &mut glassmere::Ui<'_, ()>) {
///     glassmere::tr!(ui, "no-such-message");
/// }
/// ```
///
/// A text whose argument is missing:
///
/// ```compile_fail
/// fn view(ui: &mut glassmere::Ui<'_, ()>) {
///     glassmere::tr!(ui, "files");
/// }
/// ```
///
/// A stylesheet that is not there:
///
/// ```compile_fail
/// let _sheet = glassmere::style_sheet!("no-such-file.style");
/// ```
#[cfg(all(doctest, feature = "derive"))]
mod macro_diagnostics {}
