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

CI's `package` job runs `cargo package --workspace --no-verify --locked` for the published crates, which is what catches a dev-dependency that closes a cycle.

## Prepare

One pull request into `release/vX.Y.Z`, `chore: Prepare X.Y.Z`:

- `Cargo.toml`: `version` in `[workspace.package]` and the `version` of every crate in `[workspace.dependencies]`.
- `Cargo.lock`, and `examples/embedded-firmware/Cargo.lock`, which has its own copy of the versions (`cargo update --workspace`, and the same with `--manifest-path`).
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
3. Make the GitHub release from the changelog section of that version, saved to a file:
   ```bash
   gh release create vX.Y.Z --verify-tag --notes-file notes.md
   ```
4. Publish from the tagged commit. Cargo 1.90 and later publishes the crates in dependency order and waits for each to reach the index, and skips members with `publish = false`. It takes about ten minutes.
   ```bash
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
