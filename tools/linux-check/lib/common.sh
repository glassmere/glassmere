# Shared helpers of run.sh: results, launching examples, CPU time, screenshots.
# Sourced; expects OUT, BIN, PY, MODE, RUN_ID, W_DISPLAY, X_DISPLAY to be set.

PIDS=()
STARTED_PIDS=''

# result VERDICT CHECK EVIDENCE...: one line on the terminal and in results.tsv.
result() {
    local verdict=$1 check=$2
    shift 2
    printf '%-4s %s: %s\n' "$verdict" "$check" "$*"
    printf '%s\t%s\t%s\n' "$verdict" "$check" "$*" >> "$OUT/results.tsv"
}

# gpu_result: as result, but a verdict that only a real GPU can give becomes
# SKIP in the private session, where the only Vulkan device is lavapipe: the
# session cannot decide it.
gpu_result() {
    local verdict=$1 check=$2
    shift 2
    if [[ $MODE == private && $verdict == FAIL ]]; then
        result SKIP "$check" "(would be FAIL; the private session presents through Xvfb without DRI3, not as a desktop does) $*"
    else
        result "$verdict" "$check" "$@"
    fi
}

note() { printf '     %s\n' "$*"; }

# launch TARGET EXAMPLE TAG [VAR=value...] [-- ARGS...]
# Starts an example on TARGET (wayland or x11) with its output in logs/TAG.log
# and sets LAUNCHED to its pid. winit takes Wayland when WAYLAND_DISPLAY is set
# and X11 otherwise, so x11 runs without it.
launch() {
    local target=$1 example=$2 tag=$3
    shift 3
    local vars=() args=()
    while (($#)); do
        if [[ $1 == -- ]]; then
            shift
            args=("$@")
            break
        fi
        vars+=("$1")
        shift
    done
    local session=()
    if [[ $target == wayland ]]; then
        session=(WAYLAND_DISPLAY="$W_DISPLAY" DISPLAY="$W_XDISPLAY")
        # A headless kwin cannot import the buffers of a GPU: the GPU renderer
        # dies there with a protocol error, so the private Wayland paints on CPU.
        [[ $MODE == private ]] && session+=(GLASSMERE_RENDERER=cpu)
    else
        session=(-u WAYLAND_DISPLAY DISPLAY="$X_DISPLAY")
    fi
    # An adaptive window starts on the CPU renderer. The checks are of the GPU
    # one unless they ask for the CPU's with GLASSMERE_RENDERER.
    session+=(WGPU_BACKEND="${WGPU_BACKEND:-vulkan,gl}")
    # bash starts background jobs with SIGINT ignored; --default-signal gives
    # the example the dispositions it has when started from a terminal.
    (cd "$ROOT/examples" && exec env --default-signal "${session[@]}" GLASSMERE_CHECK_RUN="$RUN_ID" \
        "${vars[@]}" nice -n 10 "$BIN/$example" "${args[@]}") > "$OUT/logs/$tag.log" 2>&1 &
    LAUNCHED=$!
    PIDS+=("$LAUNCHED")
    STARTED_PIDS+=" $LAUNCHED"
}

alive() { kill -0 "$1" 2> /dev/null; }

# stop PID: SIGTERM, then SIGKILL after 3 s. Prints nothing.
stop() {
    local pid=$1 i
    alive "$pid" || { wait "$pid" 2> /dev/null; return 0; }
    kill -TERM "$pid" 2> /dev/null
    for i in {1..30}; do
        alive "$pid" || break
        sleep 0.1
    done
    alive "$pid" && kill -KILL "$pid" 2> /dev/null
    wait "$pid" 2> /dev/null
    return 0
}

stop_all() {
    local pid
    for pid in "${PIDS[@]}"; do stop "$pid"; done
    PIDS=()
}

# exit_code PID SECONDS: waits for PID to end and sets EXIT_CODE to its exit
# status, or to "alive" when it still runs after SECONDS. Not in a subshell:
# only this shell can wait for its children.
exit_code() {
    local pid=$1 tenths=$(($2 * 10)) i
    for ((i = 0; i < tenths; i++)); do
        alive "$pid" || break
        sleep 0.1
    done
    if alive "$pid"; then
        EXIT_CODE=alive
    else
        wait "$pid" 2> /dev/null
        EXIT_CODE=$?
    fi
}

# ticks PID: user plus system CPU time in clock ticks, from /proc/PID/stat.
ticks() {
    local stat
    read -r stat < "/proc/$1/stat" || return 1
    set -- ${stat##*) }
    echo $((${12} + ${13}))
}

# cpu_percent SECONDS PID...: prints "pid=percent" per process, the share of
# one core each used over SECONDS.
cpu_percent() {
    local seconds=$1 hz pid
    shift
    hz=$(getconf CLK_TCK)
    local -A before
    for pid in "$@"; do before[$pid]=$(ticks "$pid"); done
    sleep "$seconds"
    for pid in "$@"; do
        local after
        after=$(ticks "$pid") || { echo "$pid=dead"; continue; }
        awk -v p="$pid" -v d=$((after - before[$pid])) -v hz="$hz" -v s="$seconds" \
            'BEGIN { printf "%s=%.1f\n", p, 100 * d / (hz * s) }'
    done
}

# x11_window PID: the largest mapped X window of PID, waiting up to 10 s.
x11_window() {
    local pid=$1 i id best='' area=0
    for i in {1..40}; do
        for id in $(DISPLAY=$X_DISPLAY xdotool search --onlyvisible --pid "$pid" 2> /dev/null); do
            eval "$(DISPLAY=$X_DISPLAY xdotool getwindowgeometry --shell "$id")"
            if ((WIDTH * HEIGHT > area)); then
                area=$((WIDTH * HEIGHT))
                best=$id
            fi
        done
        [[ -n $best ]] && { echo "$best"; return 0; }
        sleep 0.25
    done
    return 1
}

# x11_size WINDOW: "w h" of an X window's client area.
x11_size() {
    eval "$(DISPLAY=$X_DISPLAY xdotool getwindowgeometry --shell "$1")"
    echo "$WIDTH $HEIGHT"
}

# shot TARGET PID FILE: a picture of the window of PID. On X11 the window's
# own contents through ffmpeg; on Wayland the active window through spectacle,
# which is the window that opened last.
shot() {
    local target=$1 pid=$2 file=$3 window
    rm -f "$file"
    if [[ $target == x11 ]]; then
        window=$(x11_window "$pid") || return 1
        DISPLAY=$X_DISPLAY ffmpeg -loglevel error -f x11grab -window_id "$window" -i "$X_DISPLAY" \
            -frames:v 1 -y "$file" < /dev/null
    else
        has spectacle || return 1
        WAYLAND_DISPLAY=$W_DISPLAY QT_QPA_PLATFORM=wayland timeout 20 spectacle -b -n -a -e -o "$file" \
            < /dev/null > /dev/null 2>&1
    fi
    [[ -s $file ]]
}

has() { command -v "$1" > /dev/null 2>&1; }

atspi() { DISPLAY=${ATSPI_DISPLAY:-$X_DISPLAY} python3 "$PY/atspi.py" "$@"; }
image() { python3 "$PY/image.py" "$@"; }

# Lines of a log that tell of a crash or an error.
errors_in() { grep -E 'panicked|\bERROR\b|^Error|Segmentation|core dumped' "$1" | head -3; }
