# Releasing

How a release is made, from `release/vX.Y.Z` to crates.io. The branches, the tags and the pull request rules are in [CONTRIBUTING.md](../CONTRIBUTING.md); this is the order of the steps and what to do when one fails.

## Before

On the head of `release/vX.Y.Z`, with CI green:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo semver-checks --workspace --baseline-version <previous>   # a patch release adds, never breaks
cargo publish --workspace --dry-run --locked
```

CI's `package` job runs the same command with `--no-verify`, which is what catches a dev-dependency that closes a cycle.

CI does not run `cargo semver-checks`, so this run by hand is the only one. `<previous>` is the last published version; `--baseline-rev vX.Y.Z`, with its tag, compares with the repository instead of crates.io.

## Prepare

One pull request into `release/vX.Y.Z`, `chore: Prepare X.Y.Z`:

- `Cargo.toml`: `version` in `[workspace.package]` and the `version` of every crate in `[workspace.dependencies]`.
- `Cargo.lock`: `cargo update --workspace`.
- The version in `docs/embedded.md` and `editors/vscode/package.json`.
- `CHANGELOG.md`: `## [Unreleased]` becomes `## [X.Y.Z] - YYYY-MM-DD`.

## Release

1. Open a pull request from `release/vX.Y.Z` into `main` and merge it with a merge commit: `gh pr merge <number> --merge`.
2. Tag the merge commit with an annotated tag and push it:
   ```bash
   git switch main && git pull
   git tag -a vX.Y.Z -m "X.Y.Z"
   git push origin vX.Y.Z
   ```
   The `Release` workflow (`release.yml`) then checks that the tag is `v` plus the version in `Cargo.toml` and that `CHANGELOG.md` has a section for it. Look at it before you publish.
3. Make the GitHub release from the changelog section of that version, saved to a file:
   ```bash
   gh release create vX.Y.Z --verify-tag --notes-file notes.md
   ```
4. Publish from the tagged commit. Cargo 1.90 and later publishes the crates in dependency order and waits for each to reach the index, and skips members with `publish = false`. It takes about ten minutes.
   ```bash
   git switch --detach vX.Y.Z
   cargo publish --workspace --locked
   ```
5. Move the tags once the publish has succeeded: `rollback` to what `latest` points at, then `latest` to the release commit.
   ```bash
   git tag -f rollback "$(git rev-list -n 1 latest)"
   git tag -f latest vX.Y.Z^{commit}
   git push origin -f latest rollback
   ```
6. Propagate `main` into every open `release/*` branch with a `merge/main-into-release-vX.Y.Z` pull request, as CONTRIBUTING.md describes. If the release branch is gone, point `.github/dependabot.yml` at the next one through a hotfix to `main`.

## When something fails

**A partial publish.** Some crates are on crates.io and the command stopped. Fix the cause (the network, the token, a crate that does not verify), then publish the rest: run the command again, or `cargo publish -p <crate> --locked` for each missing crate in dependency order. A published version cannot be replaced, so never move or re-create `vX.Y.Z`; if the tagged commit is the problem, release a patch.

**A bad release.** Yank the affected versions, so that nothing new resolves to them while existing lock files keep building, and fix forward:

```bash
cargo yank --version X.Y.Z <crate>   # for each affected crate
```

Fix it on a `hotfix/*` branch into `main`, release X.Y.(Z+1) the same way, and move `latest` to it. `rollback` then points at the last version that was good: set it by hand if it is not what `latest` held.

## Settings outside the repository

A file cannot set these. Each is a one-time change for the repository's owner.

- **Required checks.** Settings, Rules, Rulesets, New branch ruleset: target `main` and `release/**`, and require `workflows` (the `Desktop` workflow, which parses every file under `.github`) and the jobs of the `Rust` workflow. A required check that is never reported blocks the merge, so a workflow file that does not parse can no longer pass as green; the ruleset "Integration branches" is set up this way, and a repository admin can merge past it only through a pull request.
- **A rule for the version tags.** Settings, Rules, Rulesets, New tag ruleset: target `v*`, enforcement active, and restrict deletions and updates, so that a version that was pushed cannot move (set up as "Version tags"; creating a tag is allowed). `latest` and `rollback` do not match `v*` and stay movable.
- **Signed tags.** With a signing key set (`git config user.signingkey <key>`), tag with `git tag -s vX.Y.Z -m "X.Y.Z"` in place of `-a`, and check one with `git tag -v vX.Y.Z`.
- **A second owner on crates.io.** Run `cargo owner --add <login> <crate>` for every published crate, and `cargo owner --list <crate>` to see the result.
- **Only pinned actions.** Settings, Actions, General: "Require actions to be pinned to a full-length commit SHA", which is on. Every `uses:` in the workflows is already a SHA with its tag in a comment, and Dependabot keeps them current.
- **Publishing from CI.** Not set up. It takes a Trusted Publishing entry for `release.yml` on crates.io, an environment with a required reviewer in the repository's settings, and a publish job that uses both; until then the publish is the manual step above, and no workflow holds a token.
