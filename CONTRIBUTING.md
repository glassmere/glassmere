# Contributing

Everyone taking part is expected to follow the [code of conduct](CODE_OF_CONDUCT.md).

## Where to start

- Look for issues labelled `good first issue`. The issue form for them asks for the files to look at and for what makes it done. [docs/community/good-first-issues.md](docs/community/good-first-issues.md) explains how the label is used, and lists the first batch of tasks.
- Read [the guide](book/src/introduction.md) and build the task list in it. Anything that confused you is a documentation bug, and a pull request that fixes it is a good first contribution.
- Changing the framework itself? [docs/extending.md](docs/extending.md) lists the files to touch for a widget, a style property, a renderer primitive, a platform request and a message string.
- Built something? Add it to the [showcase](SHOWCASE.md).
- Not sure it is a bug, or just have a question? Open an issue with the **Question** form instead of the bug form. Maintainers answer there, and the answer stays searchable.

## Branching model

Glassmere uses a release-based flow. There is no `develop` branch: `main` is the single source of truth and holds released code only.

```
main ──●──────────────────●────────────────●──►
       │                  ▲                ▲
       ├─ release/v0.2.0 ─┤                │
       │   ├─ feature/path-styles  → PR    │
       │   └─ fix/grid-gap         → PR    │
       │                                   │
       └─ hotfix/yanked-dependency ── PR ──┘   (then merged into every open release/*)
```

| Branch | Created from | Merges into | Use |
|--------|--------------|-------------|-----|
| `main` | | | Released code. Protected, no direct pushes. Tagged on every release. |
| `release/vX.Y.Z` | `main` | `main` | One release cycle. Feature and fix branches for that version target it. |
| `feature/<description>` | `release/*` | the same `release/*` | New functionality. |
| `fix/<description>` | `release/*` | the same `release/*` | A bug found while the release is in development. |
| `hotfix/<description>` | `main` | `main` | A bug in a published version that cannot wait for the next release. |

Branch names are `<type>/<kebab-case-description>`, with the description at most about 40 characters, for example `feature/windows-menu-bar` or `fix/caption-first-hover`.

Breaking changes go only into a release branch for a new minor version (`release/v0.2.0`). A patch release branch (`release/v0.1.3`) takes additive, compatible changes only; `crates/glassmere/tests/api.rs` may show additions only.

### Propagation

Everything merged into `main` (a release or a hotfix) is merged into every open `release/*` branch. Everything merged into an older release branch is merged forward into the newer ones:

```
main ──► every open release/*
release/v0.1.3 ──► release/v0.2.0
```

Propagation goes through a pull request too, from a branch named `merge/<source>-into-<target>` (for example `merge/main-into-release-v0.2.0`) that carries any conflict resolution.

## Tags

| Tag | Points at | Set |
|-----|-----------|-----|
| `vX.Y.Z` | the release commit on `main` | when the release is merged into `main` |
| `latest` | the version published on crates.io | after `cargo publish` succeeds |
| `rollback` | the previously published version | just before `latest` moves |

```bash
git tag -a v0.2.0 -m "0.2.0"
git tag -f rollback "$(git rev-list -n 1 latest)"
git tag -f latest
git push origin v0.2.0
git push origin -f latest rollback
```

## Developing

`scripts/check.sh` runs what CI runs on Linux with the stable toolchain: the YAML check of `.github`, the crate metadata check, `cargo fmt`, clippy with `-D warnings`, the tests and doc tests, and rustdoc with `-D warnings`. Run it before you push; Linux needs the packages under [Building](README.md#building) first. CI also builds for the MSRV and for the bare-metal and WebAssembly targets, runs the release-profile tests, the smoke runs, `cargo deny` and the template and book builds; the commands are in `.github/workflows/ci.yml`.

- **Toolchain.** The jobs that lint run on the release named in `RUST_STABLE` in `ci.yml`, so that a new stable cannot turn them red by itself; a newer compiler may report lints that CI does not yet. The MSRV is `rust-version` in `Cargo.toml`, and the `toolchain` of the `msrv` job must match it.
- **Dependencies.** Declare a dependency once in `[workspace.dependencies]` of the root `Cargo.toml` and inherit it with `workspace = true`. Commit the `Cargo.lock` change: CI builds with `--locked`. `cargo deny check` must pass, which means licences from the list in `deny.toml` and crates.io as the only source.
- **GPU tests.** The renderer comparisons need an adapter, so they are `#[ignore]`d. Run them where one exists with `cargo test -p glassmere-render-wgpu --test gpu -- --ignored --test-threads=1` and `cargo test -p glassmere-render-cpu --test compare_gpu -- --ignored --test-threads=1`; the `gpu` job in CI runs both on Mesa's software Vulkan driver.
- **Releases.** The steps, from the version bump to crates.io, are in [docs/releasing.md](docs/releasing.md).

## Pull requests

All changes go through pull requests, including propagation merges.

- `feature/*` and `fix/*` target their `release/*` branch; `hotfix/*` and a finished `release/*` target `main`.
- Title: a short description in the imperative, for example `Add a native Windows menu bar`.
- CI (`.github/workflows/ci.yml`) must pass, and no review comment may be left unresolved.
- In a [stack of pull requests](https://docs.github.com/en/pull-requests/get-started/about-stacked-prs), every job runs for the lowest pull request and for the top one. The ones between get the Linux tests and the checks that take seconds; their other checks are skipped, or pass without building, and each gets every job once it is the lowest. So merge one layer at a time, or the whole stack: a merge that stops in the middle lands a state that only Linux built.
- Squash-merge feature and fix branches. Merge a release into `main`, and `main` into release branches, with a merge commit so history is kept.
- Every feature updates or adds an example that shows it.
- A change a user can see adds a line under `## [Unreleased]` in [CHANGELOG.md](CHANGELOG.md), and a breaking one an entry in [MIGRATION.md](MIGRATION.md). Before a pull request into a patch release branch, run `cargo semver-checks` as [docs/releasing.md](docs/releasing.md) shows; CI does not.

## Lints

`[workspace.lints.clippy]` in `Cargo.toml` is the table every crate inherits, and CI runs clippy with `-D warnings`. On top of `clippy::all` it enforces `must_use` on pure results, no `let _ =` on a `#[must_use]` value, no `println!` or `eprintln!` outside tests, `# Errors` and `# Panics` sections on public functions, a reason on every `#[allow]`, a set of style lints (`semicolon_if_nothing_returned`, `default_trait_access`, `doc_markdown` and others, see the table) and, through `clippy.toml`, at most 100 lines per function.

To make an exception, put `#[expect(clippy::lint_name, reason = "why")]` on the smallest item that needs it. `expect` fails the build once the lint no longer fires, so an exception cannot outlive its cause. Use `#[allow(..., reason = "...")]` only where the lint fires on some targets or compiler versions and not others. `glassmere-win32`, `glassmere-allocations` and `examples/embedded-firmware` hold unsafe code and keep their own tables; copy a change to the clippy list into them, as `scripts/check-crate-metadata.py` checks.

A mistake a caller can make is a typed error, or, in a view or a `Context` call, a misuse that panics in debug builds and records a diagnostic in release ([docs/api-stability.md](docs/api-stability.md)). `.unwrap()` and `.expect(..)` are for an invariant the code has just established, and `expect` names it, as in `.expect("a tracking frame")`. No lint gates `unwrap`, `expect`, indexing or `as` casts; `cast_lossless` is on, so a widening conversion is written with `From` or `into`.

## Tests

- One test: `cargo test -p <crate> --test <file> <name>`. CI runs `cargo test --workspace --all-targets --all-features --locked`.
- An application's behaviour is tested with `glassmere_testing::Harness`, which runs the real frame loop with no window, finds nodes by label or role and sends input.
- The kernel and the widgets are tested without the harness, which depends on both: tests drive a `Context` through `crates/glassmere-core/tests/support/mod.rs` (`Driven`, `Host`, `act`, `center`, `key`, `bounds`). The widgets' tests include that file with `#[path]`. A helper that a second test file needs goes there.
- A snapshot (`assert_snapshot`, the API record, the CPU gallery) is accepted with `UPDATE_SNAPSHOTS=1`; read the diff before committing it.
- The GPU tests are `#[ignore]`d because they need an adapter: `cargo test -p glassmere-render-wgpu --test gpu -- --ignored --test-threads=1`, which CI's `gpu` job runs.
- A test finds files through `env!("CARGO_MANIFEST_DIR")`, not the working directory, and deletes what it leaves in the temp directory, passed or failed.

## Parser fuzzing

`crates/glassmere-markup/tests/parsers_never_panic.rs` damages real inputs at random and feeds them to the parsers of the text formats read at run time; CI runs 3000 rounds per parser. `GLASSMERE_FUZZ_ROUNDS=200000 cargo test --release -p glassmere-markup --test parsers_never_panic` runs more. A failure prints the input that panicked: fix the parser and keep that input as a test beside it.

## Commit messages

```
<type>: <Subject>

<optional body explaining why>
```

| Type | Use for |
|------|---------|
| `feat` | New feature |
| `fix` | Bug fix |
| `refactor` | Restructuring without a behavior change |
| `test` | Tests |
| `docs` | Documentation |
| `style` | Formatting only |
| `chore` | Build, CI, dependency updates |
| `perf` | Performance |

The subject is at most 72 characters, capitalized, in the imperative mood and without a trailing period.

## Workflows

Start a release:

```bash
git switch main && git pull
git switch -c release/v0.3.0
git push -u origin release/v0.3.0
```

Then point `.github/dependabot.yml` at the open release branches through a hotfix to `main` (Dependabot reads its configuration from the default branch only).

Work on a feature:

```bash
git switch release/v0.3.0 && git pull
git switch -c feature/offline-cache
git push -u origin feature/offline-cache
# open a PR into release/v0.3.0
```

Apply a hotfix:

```bash
git switch main && git pull
git switch -c hotfix/clipboard-crash
git push -u origin hotfix/clipboard-crash
# open a PR into main, then a merge/main-into-release-v0.3.0 PR for each open release
```

Finish a release: open a PR from `release/vX.Y.Z` into `main`, merge it with a merge commit, tag it, publish, move `latest` and `rollback`, and propagate `main` into the remaining release branches. The steps are in [docs/releasing.md](docs/releasing.md).
