#!/usr/bin/env bash
# Instructions executed by each scenario's steps, counted by callgrind: the
# same on every run of the same build, so a change of a fraction of a percent
# shows, where a timing cannot. Linux or WSL, with valgrind installed.
#
#     performance/callgrind.sh OUT_DIR [--steps N] [--jobs N] [scenario...]
#
# Builds the `profile` runner with the `profiling` profile into $TARGET_DIR
# (default ~/glassmere-perf-target, off a Windows drive that WSL reads slowly;
# give each checkout its own) and writes OUT_DIR/callgrind.csv and one
# callgrind output per scenario.
set -euo pipefail

out=${1:?usage: callgrind.sh OUT_DIR [--steps N] [--jobs N] [scenario...]}
shift
steps=100
jobs=$(( ($(nproc) + 1) / 2 )) # 0 would tell xargs to run all at once
names=()
while (($#)); do
  case $1 in
    --steps) steps=$2; shift 2 ;;
    --jobs) jobs=$2; shift 2 ;;
    *) names+=("$1"); shift ;;
  esac
done

# ROOT counts another checkout with this script, e.g. the base of an A/B.
root=${ROOT:-"$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"}
target=${TARGET_DIR:-$HOME/glassmere-perf-target}
cargo build -q --manifest-path "$root/Cargo.toml" -p glassmere-bench --profile profiling \
  --bin profile --locked --target-dir "$target"
exe="$target/profiling/profile"
if ((${#names[@]} == 0)); then
  # Not `< <(...)`, whose failure set -e does not see.
  list=$("$exe" --list | awk '{print $1}')
  mapfile -t names <<< "$list"
fi

mkdir -p "$out/callgrind"
count() {
  local name=$1 file
  file="$out/callgrind/${name//\//_}.out"
  valgrind --tool=callgrind --toggle-collect='profile::run' --callgrind-out-file="$file" \
    "$exe" "$name" --steps "$steps" > /dev/null 2> "$file.log" ||
    { echo "$name failed; see $file.log" >&2; return 1; } # bash -c has no set -e
  # `totals:` is what was collected inside `profile::run`.
  awk -v name="$name" -v steps="$steps" \
    '/^totals:/ { printf "%s,%d,%.0f,%.0f\n", name, steps, $2, $2 / steps }' "$file"
}
export -f count
export out steps exe
{
  echo "scenario,steps,ir_total,ir_per_step"
  printf '%s\n' "${names[@]}" | xargs -P "$jobs" -I{} bash -c 'count "$1"' _ {} | sort
} > "$out/callgrind.csv"
# A worktree made on Windows has a .git file WSL cannot follow; the Windows
# side records the commit then.
echo "commit=$(git -C "$root" rev-parse HEAD 2>/dev/null || echo unknown) valgrind=$(valgrind --version) rustc=$(rustc --version)" \
  > "$out/callgrind-environment.txt"
cat "$out/callgrind.csv"
