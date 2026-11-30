# Built with Glassmere

Apps, widget crates and experiments made with Glassmere. If you made something, add it: a short pull request is all it takes, and it does not need to be finished or large. A weekend app and a half-built widget crate are both welcome here.

## Apps

_None listed yet. Yours could be the first._

| Project | What it is | Source |
| --- | --- | --- |
| | | |

## Widget and extension crates

Publish yours to crates.io with the keyword `glassmere` and a name that starts `glassmere-`, so that it is found by search. [`examples/dial-widget`](examples/dial-widget) is a complete custom widget built the way a third party would build one: only the public API, no access to the kernel's internals, with its own tests. Start from it.

| Crate | What it adds | Source |
| --- | --- | --- |
| | | |

## Reference apps in this repository

These are maintained with the framework and are the best place to see how larger pieces fit together.

| Example | What it shows |
| --- | --- |
| [`application`](examples/application.rs) | 50,000-row list, tree and grid, commands, drag and drop, two windows |
| [`docking`](examples/docking.rs) | Dockable panels, floating groups and detached OS windows |
| [`editor`](examples/editor.rs), [`richtext`](examples/richtext.rs) | A code editor with highlighting and diagnostics, and a WYSIWYG rich text editor |
| [`dial-widget`](examples/dial-widget) | A widget crate on the public API alone |

## How to add yours

1. Open a pull request against the current `release/*` branch (see [CONTRIBUTING](CONTRIBUTING.md)) that adds one row to the right table above, or open a [showcase issue](https://github.com/glassmere/glassmere/issues/new?template=showcase.yml) and a maintainer will add it for you.
2. One line says what it is. Link a screenshot or a short recording if you have one, because that is what people look at first.
3. Say which Glassmere version it builds against.

Nothing is required to be open source. A closed-source app can be listed with a link to its site. Listings that no longer build against any supported release are marked, not removed.
