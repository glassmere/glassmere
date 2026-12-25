# Testing the desktop host

Most of Glassmere is tested without a window: the kernel, layout, styling, both renderers and the test harness run in `cargo test` on every platform. What those tests cannot see is the desktop host: how `glassmere-winit` turns the operating system's input into events, the accessibility tree the platform publishes, the window frame, the clipboard, IME and touch. This page says what checks the host automatically, and what a release needs checked by hand.

## What runs automatically

| Check | Where | What it covers |
| --- | --- | --- |
| Windowed smoke runs | `ci.yml` | `counter` on all three platforms, and `ide`, `dashboard` and `shader` on Linux under Xvfb with the CPU renderer, open a window, present frames and exit cleanly. |
| Desktop scripts | `desktop.yml`, Windows | The `scripts/test-*.ps1` scripts drive the examples through UI Automation: controls by keyboard and pointer, theming, the drawn title bar, the inspector, a drag between two windows, the workbench, touch, and a file dialog. |
| Accessibility snapshots | `cargo test`, all platforms | The accessibility trees of the `ide` and `dashboard` examples, as the kernel builds them. |

Each desktop script takes `-Executable` to run against another build, and runs by hand the same way:

```powershell
cargo build -p glassmere-examples --examples
./scripts/test-controls.ps1 -Executable target/debug/examples/controls.exe
```

The scripts take over the desktop they run on: the drag, title bar and touch scripts use the real pointer and touch input, and the others move focus. Run them on a spare desktop or a virtual machine, not where you are working. A script fails when it cannot make a check; the drag and touch scripts take `-AllowSkip` to print `SKIP` and end with exit code 0 instead when another window covers the point they would touch.

## Release checklist

Run these on each platform before tagging a release, and note anything new in [limitations](limitations.md). Use a release build: `cargo build -p glassmere-examples --examples --release --features platform`.

### Every platform

- [ ] `controls`: Tab moves through every control with a visible focus ring; Space and Enter activate; the combo box opens with Alt+Down or Down and closes with Escape.
- [ ] `controls`: typing in a text field with a non-Latin input method (Japanese, Chinese or Korean) shows the preedit under the caret and commits it.
- [ ] `controls`: a dead key (such as `´` then `e`) types `é`.
- [ ] `application`: copy text from a field to another application and paste it back.
- [ ] `application`: drag a tab from one window to the other.
- [ ] `theming`: switching themes repaints everything, including popups that are open.
- [ ] `titlebar`: the drawn title bar moves the window, double-click maximizes, the caption buttons work, and the edges resize.
- [ ] `docking`: drag a panel to each dock zone and float it.
- [ ] Move a window between monitors with different scale factors; text stays sharp and the layout keeps its size.

### Windows

- [ ] Windows 11: the snap layout flyout appears over the maximize button of `titlebar`.
- [ ] Narrator reads the name, role and state of a button, a checkbox, a text field and a combo box in `controls`.

### Linux

- [ ] Run once on Wayland and once on X11, and on a GNOME session as well as KDE Plasma.
- [ ] Clipboard on GNOME (Mutter has no data-control protocol).
- [ ] `platform` example: a file dialog opens through the desktop portal; a notification shows; the tray icon shows on a desktop that supports StatusNotifierItem.
- [ ] Orca reads the same controls as on Windows.

### macOS

- [ ] `controls`, `application` and `docking` by hand; no one has used them on macOS yet.
- [ ] `platform` example: file dialog, notification, menu bar and tray.
- [ ] VoiceOver reads the same controls as on Windows.

## Adding a check

A behaviour of the host that can be scripted belongs in a `scripts/test-*.ps1` script and a step of `desktop.yml`. Find controls by their accessible names rather than by coordinates, so the script also checks that the names are right. A behaviour that needs a person (a screen reader's speech, an input method's candidate window, a second monitor) belongs in the checklist above.
