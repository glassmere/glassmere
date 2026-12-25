#!/usr/bin/env bash
# Renders templates/app the way `cargo generate` would, points it at the
# checkout instead of crates.io, and builds and tests the result.
#
#     scripts/check-template.sh
set -euo pipefail

# Cargo reads this path from Cargo.toml, where Git Bash does not turn /d/... into D:/...
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && { pwd -W 2>/dev/null || pwd; })"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

cp -r "$root/templates/app/." "$work/"
cd "$work"

find . -type f -print0 | xargs -0 sed -i \
  -e 's/{{project-name}}/notes-app/g' \
  -e 's/{{crate_name}}/notes_app/g' \
  -e 's/{{description}}/A template check./g'

if grep -rn '{{' . ; then
  echo "an unrendered placeholder is left in the template" >&2
  exit 1
fi

sed -i \
  -e "s#^glassmere = \".*\"#glassmere = { path = \"$root/crates/glassmere\" }#" \
  -e "s#^glassmere-testing = \".*\"#glassmere-testing = { path = \"$root/crates/glassmere-testing\" }#" \
  Cargo.toml
# Without both path dependencies the build would use crates.io, not this checkout.
for crate in glassmere glassmere-testing; do
  grep -q "^$crate = { path = \"$root/crates/$crate\" }" Cargo.toml || {
    echo "templates/app does not depend on $crate by a line this script rewrites" >&2
    exit 1
  }
done
printf '\n[workspace]\n' >> Cargo.toml
# Same dependency versions as the workspace, so that this builds what CI already built.
cp "$root/Cargo.lock" Cargo.lock

CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target}" cargo test
CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target}" cargo clippy --all-targets -- -D warnings
echo "templates/app renders, builds and passes its tests"
