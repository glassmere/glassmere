#!/usr/bin/env bash
# The main checks of ci.yml, with the stable toolchain and the Linux packages
# of README.md ("Building"), in one command, so that a push does not find out
# what this machine could have said first.
#
#     scripts/check.sh
#
# Left to CI: the MSRV, bare-metal and WebAssembly builds (other toolchains and
# targets), the smoke runs and the GPU tests (a display and an adapter), the
# release-profile tests (a second full build), the benchmark scenarios, the
# builds with single features or without default features, and cargo-deny,
# mdbook and scripts/check-template.sh (tools of their own).
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

python3 scripts/check-workflows.py
python3 scripts/check-crate-metadata.py
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-targets --all-features --locked
cargo test --workspace --doc --all-features --locked
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --all-features --no-deps --locked
echo "the checks of scripts/check.sh pass"
