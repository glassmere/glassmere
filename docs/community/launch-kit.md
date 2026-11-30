# Telling people about a release

Rust developers choosing a GUI toolkit read changelogs, architecture notes and examples, not announcements. Everything here points them at those, and none of it should read like marketing. Reviewed by a maintainer before anything is posted anywhere.

## Every release

1. **This Week in Rust.** Send a pull request to [rust-lang/this-week-in-rust](https://github.com/rust-lang/this-week-in-rust) following its README: the entry goes under the right heading of the next issue's draft (Project/Tooling Updates for a release, Observations/Thoughts for a post). Suggested entry:

   > [Glassmere 0.2.0](https://github.com/glassmere/glassmere/releases/tag/v0.2.0): a native GUI framework whose view is plain function calls every frame, backed by an automatically retained widget tree. This release: _the three things from the changelog that someone choosing a toolkit cares about_.

   Nominate for Crate of the Week only when there is a release or post worth reading.
2. **Release notes.** Lead with what a user can now do, link the changelog entries, and name anything breaking in the first screen.
3. **Check the front doors still work:** `cargo generate` the template against the new version, run the guide's programs, and make sure the crates.io pages render (CI runs `scripts/check-crate-metadata.py`; look at one by hand after publishing).

## When there is something worth reading

- **r/rust** and **Hacker News (Show HN)**: post the technical write-up, not the project. [An immediate-style view on a retained tree](../blog/an-immediate-view-on-a-retained-tree.md) is the one to start with. Title it for the engineering (for example, _How an immediate-style view keeps a retained widget tree_), not the product. Be present for the first few hours and answer questions with links into the code. Say what it does not do yet, and link [known limitations](../limitations.md); people who find them unprompted stop believing the rest.
- Disclose that you are the author, once, plainly.

## Listings

Each list has its own rules, which change, so read the current contributing notes before sending anything. Typical requirements are a working crates.io release, CI, and a short factual description.

| List | Where | Entry |
| --- | --- | --- |
| Are We GUI Yet? | [areweguiyet.com](https://areweguiyet.com/) (its repository takes entries as pull requests) | Name, crates.io and repository links, and a one-line description |
| awesome-rust | [rust-unofficial/awesome-rust](https://github.com/rust-unofficial/awesome-rust), under the GUI section | `Glassmere`, with the same line |

One line to use everywhere:

> A native GUI framework for Rust: Elm-style `update` and `view`, with the view as plain function calls every frame over an automatically retained widget tree. Built-in inspector, headless test harness, Fluent/ICU localization and custom wgpu drawing.

## Community channels

- **GitHub Discussions** for questions, ideas and showcase posts. Enable it in the repository settings; the issue chooser already links to it.
- **A chat server** (Discord or Matrix) for fast feedback while people hit layout or borrow-checker friction. Create it, then add its invite link to `.github/ISSUE_TEMPLATE/config.yml` and to the README's "Get started" table. Pin the code of conduct and the guide's first page, and answer newcomers within a day: the first week decides whether they stay.
