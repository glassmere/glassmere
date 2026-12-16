#!/usr/bin/env bash
# The desktop without the GPU renderer (`desktop-cpu`): it compiles and lints
# clean, and nothing of wgpu is in its dependency tree. `--all-features`, which
# the other checks use, never builds it.
#
#     scripts/check-desktop-cpu.sh
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

cargo clippy -p glassmere-winit --no-default-features --all-targets --locked -- -D warnings
cargo clippy -p glassmere-winit --no-default-features --test cpu_only_window --locked -- -D warnings
cargo test -p glassmere-winit --no-default-features --locked
cargo clippy -p glassmere-winit --no-default-features --features diagnostics,images --all-targets --locked -- -D warnings

minimal=(-p glassmere-perf-minimal --no-default-features --features desktop-cpu --locked)
cargo clippy "${minimal[@]}" -- -D warnings
tree="$(cargo tree "${minimal[@]}" -e normal,build --prefix none)"
if grep -E '^(wgpu|naga|glyphon|glassmere-render-wgpu)' <<< "$tree"; then
    echo "the crates above are in the desktop-cpu build, which has no GPU renderer" >&2
    exit 1
fi
echo "the desktop-cpu build holds no wgpu"
