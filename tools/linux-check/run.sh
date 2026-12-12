#!/usr/bin/env bash
# Checks Glassmere's examples on a Linux desktop and reports what works.
# Linux only. See tools/linux-check/README.md.
#
# usage: run.sh [--live|--private] [--only CHECK[,CHECK]] [--no-build] [--no-input] [--out DIR] [--list]

set -u
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
PY=$HERE/py
# shellcheck source=lib/common.sh
source "$HERE/lib/common.sh"
# shellcheck source=lib/session.sh
source "$HERE/lib/session.sh"
# shellcheck source=lib/checks.sh
source "$HERE/lib/checks.sh"

# Names the examples give the widgets the checks drive.
EDITOR_NAME='Rust source'
RICH_NAME='Release notes'
CODE_NAME='Markdown output'
CONFIRM_TEXT='Delete file?'
MENU_ITEM='Open...'

[[ $(uname -s) == Linux ]] || { echo "run.sh checks a Linux desktop and runs only on Linux" >&2; exit 2; }

MODE=live
ONLY=''
BUILD=1
NO_INPUT=''
OUT=''
INNER=''
ARGS=("$@")
while (($#)); do
    case $1 in
    --live) MODE=live ;;
    --private) MODE=private ;;
    --only) ONLY=$2; shift ;;
    --no-build) BUILD='' ;;
    --no-input) NO_INPUT=1 ;;
    --out) OUT=$2; shift ;;
    --list)
        for check in "${CHECKS[@]}"; do printf '%-15s %s\n' "$check" "$(describe "$check")"; done
        exit 0
        ;;
    --inside-private-bus) INNER=1 ;;
    -h | --help) sed -n '2,6p' "$0"; exit 0 ;;
    *) echo "unknown argument $1; see --help" >&2; exit 2 ;;
    esac
    shift
done

SELECTED=("${CHECKS[@]}")
if [[ -n $ONLY ]]; then
    IFS=',' read -r -a SELECTED <<< "$ONLY"
    for check in "${SELECTED[@]}"; do
        [[ " ${CHECKS[*]} " == *" $check "* ]] || { echo "no check named $check; see --list" >&2; exit 2; }
    done
fi

OUT=${OUT:-$ROOT/target/linux-check/$(date +%Y%m%d-%H%M%S)}
BIN=${CARGO_TARGET_DIR:-$ROOT/target}/release/examples
mkdir -p "$OUT/logs" "$OUT/shots"

if [[ -z $INNER ]]; then
    if [[ -n $BUILD ]]; then
        echo "building the examples (release, features icu, platform and diagnostics): $OUT/logs/build.log"
        (cd "$ROOT" && cargo build --release -p glassmere-examples --examples \
            --features icu,platform,glassmere/diagnostics) > "$OUT/logs/build.log" 2>&1 ||
            { echo "the build failed, see $OUT/logs/build.log" >&2; exit 2; }
    fi
    if [[ $MODE == private ]]; then
        # A session bus, runtime directory and home of the run's own.
        export XDG_RUNTIME_DIR=/tmp/xdg-check-$UID
        mkdir -p -m 700 "$XDG_RUNTIME_DIR"
        mkdir -p "$OUT/home"
        exec env -u WAYLAND_DISPLAY -u DISPLAY -u DBUS_SESSION_BUS_ADDRESS -u XDG_SESSION_TYPE \
            HOME="$OUT/home" XDG_CONFIG_HOME="$OUT/home/.config" XDG_DATA_HOME="$OUT/home/.local/share" \
            XDG_CACHE_HOME="$OUT/home/.cache" XDG_STATE_HOME="$OUT/home/.local/state" \
            dbus-run-session -- bash "$0" "${ARGS[@]}" --inside-private-bus --out "$OUT"
    fi
fi

RUN_ID="$$-$RANDOM"
echo "results: $OUT"
: > "$OUT/results.tsv"

if [[ $MODE == private ]]; then
    session_private
else
    session_live
    if [[ -z $NO_INPUT ]]; then
        cat <<'EOF'

  WARNING: --live runs on the desktop you are using. Examples open windows
  that take the focus, and the input, clipboard and notify checks MOVE THE
  POINTER, CLICK, TYPE, replace the clipboard and post notifications.
  Do not touch the mouse or keyboard until the run ends. Ctrl+C now to stop;
  --no-input skips those checks.

EOF
        sleep 8
    fi
fi
trap session_end EXIT
trap 'exit 130' INT TERM
a11y_on
inhibit_idle

# Preflight: what this machine is, and what is missing.
preflight() {
    echo "## Machine"
    echo "- mode: $MODE"
    echo "- session: ${XDG_SESSION_TYPE:-none} (Wayland $W_DISPLAY, X11 ${X_DISPLAY:-none})"
    echo "- compositor: $(kwin_wayland --version 2> /dev/null || echo unknown)"
    echo "- kernel: $(uname -r)"
    echo "- glassmere: $(git -C "$ROOT" describe --tags --always --dirty 2> /dev/null)"
    echo "- rustc: $(rustc --version 2> /dev/null)"
    if has vulkaninfo; then
        vulkaninfo --summary 2> /dev/null | grep -E '^\s+(deviceName|deviceType|driverInfo)' |
            sed -E 's/^\s+/- gpu /; s/ += / = /'
    else
        echo "- gpu: unknown (emerge dev-util/vulkan-tools)"
    fi
    echo
    echo "## Tools"
    local tool package
    while read -r tool package; do
        if has "$tool"; then
            echo "- $tool: yes"
        else
            echo "- $tool: MISSING, \`emerge --ask $package\`"
        fi
    done <<'EOF'
xdotool x11-misc/xdotool
ydotool x11-misc/ydotool
wl-paste gui-apps/wl-clipboard
xclip x11-misc/xclip
spectacle kde-plasma/spectacle
ffmpeg media-video/ffmpeg
dbus-monitor sys-apps/dbus
gdbus dev-libs/glib
vulkaninfo dev-util/vulkan-tools
EOF
    python3 -c 'import gi; gi.require_version("Atspi", "2.0")' 2> /dev/null &&
        echo "- python3 gi with Atspi: yes" ||
        echo "- python3 gi with Atspi: MISSING, \`emerge --ask dev-python/pygobject app-accessibility/at-spi2-core\`"
    python3 -c 'import PIL' 2> /dev/null && echo "- python3 PIL: yes" ||
        echo "- python3 PIL: MISSING, \`emerge --ask dev-python/pillow\`"
    [[ -x $BIN/counter ]] || echo "- examples: NOT BUILT in $BIN (run without --no-build)"
}
preflight | tee "$OUT/preflight.md"
echo

for check in "${SELECTED[@]}"; do
    if [[ -n $NO_INPUT && $INPUT_CHECKS == *" $check "* ]]; then
        result SKIP "$check" "--no-input"
        continue
    fi
    echo "== $check: $(describe "$check")"
    recorded=$(wc -l < "$OUT/results.tsv")
    "check_$check"
    stop_all
    # A check that stopped on an error before it decided leaves no line, and
    # that must not read as a pass.
    (($(wc -l < "$OUT/results.tsv") > recorded)) ||
        result FAIL "$check" "recorded no verdict: it stopped before it could decide, see logs/"
done

# The table and the report.
{
    echo "# Glassmere Linux check, $(date '+%Y-%m-%d %H:%M')"
    echo
    cat "$OUT/preflight.md"
    echo
    echo "## Results"
    echo
    echo "| Verdict | Check | Evidence |"
    echo "| --- | --- | --- |"
    sed -E 's/\|/\\|/g; s/^([A-Z]+)\t([^\t]+)\t(.*)$/| \1 | \2 | \3 |/' "$OUT/results.tsv"
    echo
    echo "Logs are in \`logs/\`, screenshots in \`shots/\`."
} > "$OUT/report.md"

echo
printf '%-5s %s\n' VERDICT CHECK
cut -f1,2 "$OUT/results.tsv" | awk -F'\t' '{ printf "%-7s %s\n", $1, $2 }'
for verdict in PASS WARN SKIP FAIL; do
    printf '%s %s  ' "$verdict" "$(grep -c "^$verdict" "$OUT/results.tsv")"
done
echo
echo "report: $OUT/report.md"
# WARN is a check that could not decide, so it fails the run as FAIL does. SKIP
# is a check that cannot run in this session or was left out, and does not.
! grep -qE '^(FAIL|WARN)' "$OUT/results.tsv"
