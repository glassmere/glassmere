# Linux check

`run.sh` builds the examples, runs them on a Linux desktop and decides from
logs, `/proc`, AT-SPI, D-Bus and pixel statistics whether Glassmere works
there as expected. It is Linux only, and is written for a KDE Plasma 6 Wayland
session with a real GPU.

## Needs

- bash, coreutils, `cargo`, `gdbus`, `dbus-monitor`, `kwin_wayland` (it prints
  the compositor version), `spectacle` (Wayland screenshots), `ffmpeg` (X11
  screenshots), `vulkaninfo` (GPU list), python3 with `gi` (Atspi, Gtk 3) and
  PIL.
- Optional, each enables a check or a reader: `xdotool` (X11 input, resize and
  window sizes), `ydotool` with `ydotoold` running (native Wayland keyboard
  input), `wl-paste` or `xclip` (clipboard; without them the klipper D-Bus
  interface or GTK through Xwayland is read).
- For `--private` also `Xvfb` and `dbus-run-session`.

The script installs nothing. Its preflight lists every missing tool with the
`emerge` line that installs it.

## Running

```sh
tools/linux-check/run.sh                   # --live: on this desktop, all checks
tools/linux-check/run.sh --no-input        # without the checks that click and type
tools/linux-check/run.sh --only signals,tray --no-build
tools/linux-check/run.sh --private         # on a private Xvfb :79 and headless kwin
tools/linux-check/run.sh --list            # the checks and what each proves
```

`--live` (the default) opens the examples on the session it is started from,
on native Wayland and, with `WAYLAND_DISPLAY` removed so winit picks X11, on
Xwayland. Windows open and take the focus. The `input`, `clipboard` and
`notify` checks move the pointer, click, type, replace the clipboard, answer a
save dialog and post two notifications, so leave the mouse and keyboard alone
until the run ends. The script warns and waits 8 s before it starts.
`--no-input` skips those three checks. Native Wayland input needs `ydotool`;
that path has not been tried yet.

The run turns on accessibility (`org.a11y.Status IsEnabled`) so the examples
publish their AT-SPI tree, and puts the old value back at the end.

`--private` touches nothing of the desktop: it runs inside its own
`dbus-run-session`, with `HOME` and `XDG_RUNTIME_DIR` of its own, an `Xvfb :79`
for X11 and a headless `kwin_wayland --virtual --xwayland --socket
glassmere-check` for Wayland, and stops all of it at the end. A headless kwin
cannot take GPU buffers, so its Wayland windows paint with the CPU renderer and
the GPU checks run on Xvfb only. Xvfb has no DRI3, so the GPU presents there
unlike on a desktop: a GPU verdict that would fail becomes SKIP.

The build is `cargo build --release -p glassmere-examples --examples --features
icu,platform,glassmere/diagnostics`. The `diagnostics` feature makes each window
print the adapter it got (`GPU_ADAPTER ...`), which `gpu-backend` reads.
`--no-build` uses what is in `target/release/examples`.

## Reading the report

Each check prints `PASS|FAIL|SKIP|WARN <check>: <evidence>` as it goes, then a
table. The exit status is non-zero when any check gave FAIL or WARN, or
stopped before it recorded a verdict (that is a FAIL). Everything lands in
`target/linux-check/<timestamp>/` (or `--out DIR`):

- `report.md`: the machine (session, compositor, GPUs, versions, tools) and
  every verdict with its evidence;
- `results.tsv`: the same verdicts, one per line;
- `logs/`: standard output and error of every example run, the build, the
  D-Bus monitor and, in private mode, Xvfb and kwin;
- `shots/`: the screenshots the pixel checks measured.

FAIL is a defect. WARN means the check could not decide: the environment is
missing something (a build without the diagnostics feature, a window that was
hidden, input that never arrived) and the evidence says what. A WARN fails the
run like a FAIL, because a check that decided nothing proved nothing; fix what
it names and run again. SKIP is the only verdict that does not fail the run,
and is for a check that cannot run in this session or was left out on purpose:
`--no-input`, `--private` (no `/dev/uinput`, no real GPU), an optional tool
that is not installed (the preflight names it), or outputs of different scales
for `window-size`. A run with SKIPs checked less than a full run: read them.

## The checks

| Check | What it proves | How it decides |
| --- | --- | --- |
| `gpu-backend` | The examples paint on a real GPU adapter. | `GPU_ADAPTER` line of `counter` on Wayland and X11: not llvmpipe, lavapipe, SwiftShader or a CPU device; no `Falling back to the CPU renderer` there or in any `smoke-all` log. |
| `smoke-all` | Every example starts and paints. | Each of `examples/*.rs` on Wayland for 6 s: still alive, no panic or `ERROR` in its log, screenshot with at least 16 colours and some spread, and no two examples with the same picture (the screenshot is of the active window, so identical ones mean another window was captured). |
| `gpu-vs-cpu` | The GPU renderer draws what the CPU renderer draws. | `counter`, `controls` and `paths` on both window systems, once with `GLASSMERE_RENDERER=cpu`: at most 4% of the pixels differ by more than 48. |
| `path-aa` (part of `gpu-vs-cpu`) | GPU path fills are anti-aliased. | In `paths`, the pixels that blend the light blue star fill into the background must be at least 10% of the full fill pixels; the CPU picture is the control. |
| `idle-cpu` | An idle window costs nothing. | `counter` CPU time from `/proc/<pid>/stat` over 10 s, on Wayland and X11: under 3% of a core. |
| `animation-cpu` | Animation is paced to the display. | `animations` over 10 s with each renderer on each window system: under 25% of a core, and above 0.5% (else the window was hidden and nothing was measured). |
| `resize` | A resized window repaints. | `controls` on X11 resized by `xdotool` to four sizes: alive, the window has the size that was asked for, screenshot as large as the window and not blank. Wayland has no resize tool. |
| `input` | Real input reaches the widgets. | X11 through `xdotool`: a click on `counter`'s + Increase (AT-SPI then shows "Counter 1"), typing into `editor` (AT-SPI text), five Tabs in `controls` (AT-SPI focus at 3 or more controls). Native Wayland the same by keyboard through `ydotool`. |
| `clipboard` | Copy and cut in the `richtext` editors reach the clipboard. | On X11, select all and copy in the rich editor, then in the Markdown pane, then cut in the rich editor (and undo it); each time the clipboard must start with the first line of that editor's AT-SPI text. |
| `notify` | Posting a notification never freezes the UI. | `platform` saved through its dialog, then "Say it was saved" twice: "Notifications posted: 2" within 1 s, and two `Notify` calls on `org.freedesktop.Notifications` (`dbus-monitor`). The private run answers each call after 4 s, as a slow daemon does. |
| `tray` | The tray icon is not rebuilt as the UI changes. | `platform`'s `org.kde.StatusNotifierItem-<pid>-<n>`: exactly one, with the same name and `Id` through five view runs (the `Menu` dropdown opened and closed). |
| `signals` | The examples end cleanly on signals. | `counter` given SIGTERM, SIGINT and SIGHUP: exit code 0 within 3 s each. |
| `window-size` | The window has the size it asks for. | `platform` asks for 640x460: on Wayland its screenshot without decoration divided by the output scale (`kscreen-doctor`), on X11 its geometry (`xdotool`, `WINIT_X11_SCALE_FACTOR=1`). |
| `popups` | Dialogs, windows and menus open. | `dialogs`: the confirm dialog and the native modal window; `windows`: the second window; `platform`: the Menu dropdown; all seen through AT-SPI. |
| `shutdown-clean` | Nothing is left behind. | No process of the run's examples and no tray item of theirs remain. |

Wayland screenshots are of the active window, which is the example that
opened last; `smoke-all` and `window-size` rely on that. With outputs of
different scales `window-size` gives SKIP for Wayland (`window-size-wayland`)
and judges X11 alone.
