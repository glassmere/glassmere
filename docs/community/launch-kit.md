# Telling people about a release

Someone choosing a GUI toolkit can be pointed at the changelog, the architecture notes and the examples. Everything here does that, and none of it should read like marketing. Reviewed by a maintainer before anything is posted anywhere.

## Every release

1. **Rust newsletters and release roundups.** Each has its own way of taking submissions, and it changes: check its current contributing notes before sending anything, and follow them. Suggested text for an entry, with the line in italics replaced by the real one:

   > [Glassmere X.Y.Z](https://github.com/glassmere/glassmere/blob/main/CHANGELOG.md): a native GUI framework whose view is plain function calls every frame, backed by an automatically retained widget tree. This release: _the three things from the changelog that someone choosing a toolkit cares about_.

2. **Release notes.** Lead with what a user can now do, link the changelog entries, and name anything breaking in the first screen.
3. **Check the front doors still work:** `cargo generate` the template against the new version, run the guide's programs, and make sure the crates.io pages render (CI runs `scripts/check-crate-metadata.py`; look at one by hand after publishing).

## When there is something worth reading

- **Forums and news sites where Rust projects are discussed**: each has its own rules about posting your own work, and they change, so check the current ones first. Post the technical write-up, not the project. [An immediate-style view on a retained tree](../blog/an-immediate-view-on-a-retained-tree.md) is the one to start with. Title it for the engineering (for example, _How an immediate-style view keeps a retained widget tree_), not the product. Be present for the first few hours and answer questions with links into the code. Say what it does not do yet, and link [known limitations](../limitations.md).
- Disclose that you are the author, once, plainly.

## Listings

Lists of Rust GUI toolkits and of Rust projects each have their own rules for adding an entry, and the rules change: find the current list, check its current contributing notes, and send what it asks for. What to have ready is the name, the crates.io and repository links and the one line below.

One line to use everywhere:

> A native GUI framework for Rust: Elm-style `update` and `view`, with the view as plain function calls every frame over an automatically retained widget tree. It has an inspector, a headless test harness, Fluent localization, ICU formatting and custom wgpu drawing.

## Community channels

- **Issue forms** for questions, ideas and showcase posts: the issue chooser has a Question form (`.github/ISSUE_TEMPLATE/question.yml`) and a Showcase form. GitHub Discussions is off on the repository. If you turn it on in the repository settings, add a `contact_links` entry for it to `.github/ISSUE_TEMPLATE/config.yml` and point the README's "Get started" table and CONTRIBUTING.md at it.
- **A chat server** (Discord or Matrix) for fast feedback while people hit layout or borrow-checker friction. Create it, then add its invite link to `.github/ISSUE_TEMPLATE/config.yml` and to the README's "Get started" table. Pin [CONTRIBUTING](../../CONTRIBUTING.md) and the guide's first page, and answer newcomers quickly.
