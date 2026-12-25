# Scripts

Run them from the repository root.

## Checks that run in CI

| Script | What it does |
| --- | --- |
| `check.sh` | The main checks of `ci.yml`, with the stable toolchain, in one command: the two Python checks below, `cargo fmt`, clippy, the tests and doc tests, and rustdoc. Run it before you push. |
| `check-workflows.py` | Fails when a file under `.github` is not valid YAML or repeats a key. Needs PyYAML. The `desktop.yml` workflow runs it, so that a broken `ci.yml` turns a check red instead of removing it. |
| `check-crate-metadata.py` | Fails when a published crate would show an empty page on crates.io, when the lint list of a crate with its own table differs from the workspace's, and when `dependabot.yml` targets a branch that does not exist. |
| `check-template.sh` | Renders `templates/app` as `cargo generate` would, points it at this checkout, and builds, tests and lints the result. |

## Windows desktop scripts

`desktop.yml` runs these on a Windows runner; each takes `-Executable` to run against another build, as [docs/host-testing.md](../docs/host-testing.md) shows. They drive an example through UI Automation, and some send real pointer, touch or key input to whatever is on screen, so leave the machine alone while one runs.

| Script | What it does |
| --- | --- |
| `test-controls.ps1` | The controls gallery, by keyboard and pointer. |
| `test-theming.ps1` | Switches themes in the theming example and edits its stylesheet on disk to exercise hot reload. |
| `test-titlebar.ps1` | A window that draws its own title bar: moves, maximizes, resizes and minimizes it. |
| `test-inspector.ps1` | The inspector window, opened with `GLASSMERE_INSPECT=1`. |
| `test-cross-window-drag.ps1` | Drags a ticket from the application workbench into its details window. |
| `test-desktop.ps1` | The architecture workbench. |
| `test-file-dialog.ps1` | The save dialog of the platform example: the window is blocked and idle while it is open, and hears what was chosen. |
| `test-touch.ps1` | Injected touch input: a tap, a slider drag and a swipe in the controls gallery; a pinch and two sliders at once in the gestures example. |

## Tools for a developer

| Script | What it does |
| --- | --- |
| `screenshot.ps1` | Launches an example, optionally focuses, hovers, clicks or types, and saves `target/<Name>.png`. |
| `measure-window-memory.ps1` | Starts an executable and reports its private, shared and committed memory. With `-TraceStages` it reports at each checkpoint of a `--smoke` run, or with `-Stress` as well of a `--stress --frames` run; the build needs `--features glassmere/diagnostics`. |
