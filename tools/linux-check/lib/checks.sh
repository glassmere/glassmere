# The checks. Each is a function check_<name> that prints its verdicts through
# result or gpu_result and stops every example it started.

CHECKS=(gpu-backend smoke-all gpu-vs-cpu idle-cpu animation-cpu resize input clipboard
    notify tray signals window-size popups shutdown-clean)
INPUT_CHECKS=" input clipboard notify "

describe() {
    case $1 in
    gpu-backend) echo "examples paint on a real GPU adapter and never fall back to the CPU renderer" ;;
    smoke-all) echo "every example starts, lives 6 s, logs no panic or error and paints a non-blank window" ;;
    gpu-vs-cpu) echo "GPU and CPU renderer pictures agree, and GPU path fills have anti-aliased edges" ;;
    idle-cpu) echo "an idle window uses under 3% of a core" ;;
    animation-cpu) echo "an animating window uses under 25% of a core, on both renderers and both window systems" ;;
    resize) echo "a window resized on X11 repaints at the new size and survives" ;;
    input) echo "clicks, typing and Tab reach counter, editor and controls (X11; Wayland with ydotool)" ;;
    clipboard) echo "copy and cut in the richtext editors reach the system clipboard" ;;
    notify) echo "posting a notification from platform keeps the UI answering, and Notify is called" ;;
    tray) echo "platform has one tray item whose Id stays the same while the UI changes" ;;
    signals) echo "SIGTERM, SIGINT and SIGHUP end an example with exit code 0 within 3 s" ;;
    window-size) echo "platform's client area is the 640x460 it asks for, on Wayland and on X11" ;;
    popups) echo "dialogs, a second window and a menu open (seen through AT-SPI)" ;;
    shutdown-clean) echo "no example process or tray item is left after the run" ;;
    esac
}

# Where the GPU renderer can run: a private (headless) kwin cannot take GPU
# buffers, so in the private session only X11 has it.
gpu_targets() { [[ $MODE == private ]] && echo x11 || echo wayland x11; }

# The adapter line the diagnostics feature prints, or the CPU fallback.
adapter_of() {
    local log=$1
    if grep -q 'Falling back to the CPU renderer' "$log"; then
        echo "fallback: $(grep -m1 'Falling back' "$log" | cut -c1-160)"
    elif grep -q '^GPU_ADAPTER' "$log"; then
        grep -m1 '^GPU_ADAPTER' "$log" |
            sed -E 's/.*name: "([^"]*)".*device_type: ([A-Za-z]+).*backend: ([A-Za-z0-9]+).*/\1 | \2 | \3/'
    else
        echo "unknown"
    fi
}

check_gpu-backend() {
    local target verdict='' evidence=() line pid
    for target in $(gpu_targets); do
        launch "$target" counter "gpu-backend-$target"
        pid=$LAUNCHED
        sleep 4
        line=$(adapter_of "$OUT/logs/gpu-backend-$target.log")
        stop "$pid"
        evidence+=("$target: $line")
        case $line in
        fallback*) verdict=FAIL ;;
        unknown) [[ $verdict == FAIL ]] || verdict=WARN ;;
        *llvmpipe* | *lavapipe* | *SwiftShader* | *"| Cpu |"*) verdict=FAIL ;;
        *) [[ -n $verdict ]] || verdict=PASS ;;
        esac
    done
    if grep -l 'Falling back to the CPU renderer' "$OUT"/logs/smoke-*.log > /dev/null 2>&1; then
        verdict=FAIL
        evidence+=("smoke-all logs with the CPU fallback: $(grep -l 'Falling back' "$OUT"/logs/smoke-*.log | xargs -n1 basename | tr '\n' ' ')")
    fi
    if [[ $verdict == WARN ]]; then
        result WARN gpu-backend "no GPU_ADAPTER line; the examples were built without the diagnostics feature (run without --no-build)"
    else
        gpu_result "$verdict" gpu-backend "$(IFS=';'; echo "${evidence[*]}")"
    fi
}

check_smoke-all() {
    local example pid failed=() blank=() count=0 stats
    for example in $(cd "$ROOT/examples" && ls *.rs | sed 's/\.rs$//'); do
        count=$((count + 1))
        launch wayland "$example" "smoke-$example"
        pid=$LAUNCHED
        sleep 6
        if ! alive "$pid"; then
            exit_code "$pid" 0
            failed+=("$example exited with $EXIT_CODE")
            continue
        fi
        if shot wayland "$pid" "$OUT/shots/smoke-$example.png"; then
            stats=$(image blank "$OUT/shots/smoke-$example.png") || blank+=("$example ($stats)")
        else
            blank+=("$example (no screenshot)")
        fi
        stop "$pid"
        [[ -z $(errors_in "$OUT/logs/smoke-$example.log") ]] ||
            failed+=("$example: $(errors_in "$OUT/logs/smoke-$example.log" | head -1 | cut -c1-120)")
    done
    # The Wayland picture is of the active window, so two examples whose
    # pictures are identical were not each captured: another window was.
    local same
    same=$(sha256sum "$OUT"/shots/smoke-*.png 2> /dev/null |
        awk '{ n[$1]++; files[$1] = files[$1] " " $2 } END { for (h in n) if (n[h] > 1) print files[h] }')
    [[ -z $same ]] || blank+=("identical pictures, so a window other than the example's was captured:$(echo "$same" | xargs -n1 basename | tr '\n' ' ')")
    if ((${#failed[@]})); then
        result FAIL smoke-all "${#failed[@]} of $count failed: ${failed[*]}"
    elif ((${#blank[@]})); then
        result FAIL smoke-all "blank or missing pictures: ${blank[*]}"
    else
        result PASS smoke-all "$count examples ran 6 s on Wayland with clean logs and non-blank pictures (shots/smoke-*.png)"
    fi
}

check_gpu-vs-cpu() {
    local target example pid differ=() same=() renderer
    for target in $(gpu_targets); do
        for example in counter controls paths; do
            for renderer in gpu cpu; do
                if [[ $renderer == cpu ]]; then
                    launch "$target" "$example" "compare-$target-$example-cpu" GLASSMERE_RENDERER=cpu
                else
                    launch "$target" "$example" "compare-$target-$example-gpu"
                fi
                pid=$LAUNCHED
                sleep 4
                local file=$OUT/shots/compare-$target-$example-$renderer.png
                shot "$target" "$pid" "$file" || differ+=("$target/$example/$renderer: no screenshot")
                # A first frame can be late; a window that stays blank is not.
                if [[ -s $file ]] && ! image blank "$file" > /dev/null; then
                    sleep 3
                    shot "$target" "$pid" "$file"
                fi
                stop "$pid"
            done
            local gpu=$OUT/shots/compare-$target-$example-gpu.png cpu=$OUT/shots/compare-$target-$example-cpu.png
            [[ -s $gpu && -s $cpu ]] || continue
            local stats
            if ! stats=$(image blank "$gpu"); then
                differ+=("$target/$example GPU picture blank ($stats)")
            elif stats=$(image compare "$gpu" "$cpu"); then
                same+=("$target/$example $stats")
            else
                differ+=("$target/$example $stats")
            fi
        done
    done
    if ((${#differ[@]})); then
        result FAIL gpu-vs-cpu "${differ[*]}"
    else
        result PASS gpu-vs-cpu "${same[*]}"
    fi
    # Path anti-aliasing: the CPU picture is the control of the measurement.
    for target in $(gpu_targets); do
        local gpu=$OUT/shots/compare-$target-paths-gpu.png cpu=$OUT/shots/compare-$target-paths-cpu.png
        [[ -s $gpu && -s $cpu ]] || { result WARN path-aa "$target: no paths pictures, nothing was measured"; continue; }
        local control measured adapter
        adapter=$(adapter_of "$OUT/logs/compare-$target-paths-gpu.log")
        if ! control=$(image edges "$cpu"); then
            result WARN path-aa "$target: the CPU control has no blended edges either, the measurement is off: $control"
        elif [[ $adapter == fallback* ]]; then
            result SKIP path-aa "$target: the GPU run fell back to the CPU renderer"
        elif measured=$(image edges "$gpu"); then
            gpu_result PASS path-aa "$target ($adapter): GPU $measured; CPU $control"
        else
            gpu_result FAIL path-aa "$target ($adapter): GPU star fills have hard edges: $measured; CPU $control"
        fi
    done
}

check_idle-cpu() {
    local wayland x11 line evidence=() verdict=PASS
    launch wayland counter idle-wayland
    wayland=$LAUNCHED
    launch x11 counter idle-x11
    x11=$LAUNCHED
    sleep 4
    for line in $(cpu_percent 10 "$wayland" "$x11"); do
        local pid=${line%=*} value=${line#*=}
        local name=x11
        [[ $pid == "$wayland" ]] && name=wayland
        evidence+=("$name $value%")
        if [[ $value == dead ]] || awk -v v="$value" 'BEGIN { exit !(v >= 3) }'; then verdict=FAIL; fi
    done
    stop_all
    result "$verdict" idle-cpu "counter over 10 s: ${evidence[*]} (limit 3%)"
}

check_animation-cpu() {
    local target renderer pid value evidence=() verdict=PASS gpu_verdict=PASS
    for target in wayland x11; do
        for renderer in gpu cpu; do
            [[ $renderer == gpu && " $(gpu_targets) " != *" $target "* ]] && continue
            if [[ $renderer == cpu ]]; then
                launch "$target" animations "anim-$target-cpu" GLASSMERE_RENDERER=cpu
            else
                launch "$target" animations "anim-$target-gpu"
            fi
            pid=$LAUNCHED
            sleep 3
            value=$(cpu_percent 10 "$pid")
            value=${value#*=}
            stop "$pid"
            evidence+=("$target/$renderer $value%")
            if [[ $value == dead ]] || awk -v v="$value" 'BEGIN { exit !(v >= 25) }'; then
                if [[ $renderer == gpu ]]; then gpu_verdict=FAIL; else verdict=FAIL; fi
            elif awk -v v="$value" 'BEGIN { exit !(v < 0.5) }'; then
                # A window that draws nothing is hidden, not efficient.
                [[ $verdict == FAIL ]] || verdict=WARN
                evidence+=("($target/$renderer drew nothing: hidden window?)")
            fi
        done
    done
    if [[ $verdict == PASS && $gpu_verdict == FAIL ]]; then
        gpu_result FAIL animation-cpu "animations over 10 s: ${evidence[*]} (limit 25%)"
    else
        result "$verdict" animation-cpu "animations over 10 s: ${evidence[*]} (limit 25%)"
    fi
}

check_resize() {
    has xdotool || { result SKIP resize "no xdotool (emerge x11-misc/xdotool); Wayland has no resize tool"; return; }
    local pid window size problems=() done_sizes=() stats
    launch x11 controls resize WINIT_X11_SCALE_FACTOR=1
    pid=$LAUNCHED
    window=$(x11_window "$pid") || { stop "$pid"; result FAIL resize "controls opened no X11 window"; return; }
    for size in "900 600" "420 300" "1300 820" "700 500"; do
        DISPLAY=$X_DISPLAY xdotool windowsize "$window" ${size% *} ${size#* }
        sleep 1.5
        alive "$pid" || { problems+=("died after resizing to $size"); break; }
        local now
        now=$(x11_size "$window")
        local file=$OUT/shots/resize-${size/ /x}.png
        if ! shot x11 "$pid" "$file"; then
            problems+=("no picture at $size")
        elif ! stats=$(image blank "$file"); then
            problems+=("blank at $size: $stats")
        elif [[ $now != "$size" ]]; then
            problems+=("asked $size, the window stayed $now")
        elif [[ $stats != "${now/ /x} "* ]]; then
            problems+=("asked $size, window $now, picture ${stats%% *}")
        else
            done_sizes+=("${size/ /x}")
        fi
    done
    stop "$pid"
    local log_errors
    log_errors=$(errors_in "$OUT/logs/resize.log")
    [[ -z $log_errors ]] || problems+=("log: $log_errors")
    if ((${#problems[@]})); then
        result FAIL resize "${problems[*]}"
    else
        result PASS resize "X11 controls repainted at ${done_sizes[*]} (shots/resize-*.png); Wayland not resized: no tool"
    fi
}

# focus_x11 WINDOW: raise and focus a window, through the window manager when
# there is one.
focus_x11() {
    DISPLAY=$X_DISPLAY xdotool windowactivate --sync "$1" 2> /dev/null ||
        DISPLAY=$X_DISPLAY xdotool windowfocus --sync "$1" 2> /dev/null
    sleep 0.3
}

# click_x11 PID NAME: a real click on the centre of the node named NAME.
click_x11() {
    local at
    at=$(atspi center "$1" "$2") || return 1
    DISPLAY=$X_DISPLAY xdotool mousemove --sync ${at% *} ${at#* } click 1
}

check_input() {
    if [[ -n ${NO_INPUT:-} ]]; then result SKIP input "--no-input"; return; fi
    if ! has xdotool; then
        result SKIP input "no xdotool (emerge x11-misc/xdotool)"
    else
        input_x11
    fi
    if [[ $MODE == live ]] && has ydotool; then
        input_wayland
    elif [[ $MODE == live ]]; then
        result SKIP input-wayland "no ydotool (emerge x11-misc/ydotool, and run ydotoold)"
    else
        result SKIP input-wayland "the private session never uses /dev/uinput"
    fi
}

input_x11() {
    local pid window problems=() passed=() focused seen=() i
    # counter: a click on + Increase.
    launch x11 counter input-counter
    pid=$LAUNCHED
    window=$(x11_window "$pid") && focus_x11 "$window"
    if click_x11 "$pid" "+ Increase" && atspi wait "$pid" "Counter   1" 3 > /dev/null; then
        passed+=("counter click: Counter 1")
    else
        problems+=("counter: a click on + Increase did not count")
    fi
    stop "$pid"
    # editor: typed text lands in the document.
    launch x11 editor input-editor
    pid=$LAUNCHED
    window=$(x11_window "$pid") && focus_x11 "$window"
    atspi focus "$pid" "$EDITOR_NAME" 2> /dev/null || click_x11 "$pid" "$EDITOR_NAME"
    DISPLAY=$X_DISPLAY xdotool key --delay 60 ctrl+Home
    DISPLAY=$X_DISPLAY xdotool type --delay 60 "typedbycheck "
    if atspi wait "$pid" "typedbycheck" 3 > /dev/null; then
        passed+=("editor typing")
    else
        problems+=("editor: typed text not in the document")
    fi
    stop "$pid"
    # controls: Tab walks the focus through different controls.
    launch x11 controls input-controls
    pid=$LAUNCHED
    window=$(x11_window "$pid") && focus_x11 "$window"
    for i in 1 2 3 4 5; do
        DISPLAY=$X_DISPLAY xdotool key Tab
        sleep 0.3
        focused=$(atspi focused "$pid" 2> /dev/null) && seen+=("$focused")
    done
    stop "$pid"
    local distinct
    distinct=$(printf '%s\n' "${seen[@]}" | sort -u | grep -c .)
    if ((distinct >= 3)); then
        passed+=("controls Tab: $distinct focus stops (${seen[0]:-}, ${seen[1]:-}, ...)")
    else
        problems+=("controls: Tab reached $distinct focus stops: ${seen[*]}")
    fi
    if ((${#problems[@]} == 3)); then
        result WARN input "no input arrived at all; on KDE allow it under System Settings > Legacy X11 App Support: ${problems[*]}"
    elif ((${#problems[@]})); then
        result FAIL input "X11: ${problems[*]}; passed: ${passed[*]}"
    else
        result PASS input "X11 through xdotool, read back through AT-SPI: ${passed[*]}"
    fi
}

# Native Wayland through ydotool: keyboard only, since AT-SPI knows no screen
# position for a Wayland window. ydotool sends Linux key codes (15 Tab).
input_wayland() {
    local pid focused seen=() i
    ydotool key 0:0 > /dev/null 2>&1 || { result SKIP input-wayland "ydotool does not work (is ydotoold running?)"; return; }
    launch wayland controls input-wayland-controls
    pid=$LAUNCHED
    sleep 3
    for i in 1 2 3 4 5; do
        ydotool key 15:1 15:0 > /dev/null 2>&1
        sleep 0.3
        focused=$(atspi focused "$pid" 2> /dev/null) && seen+=("$focused")
    done
    stop "$pid"
    launch wayland editor input-wayland-editor
    pid=$LAUNCHED
    sleep 3
    atspi focus "$pid" "$EDITOR_NAME" 2> /dev/null
    ydotool type "typedbycheck " > /dev/null 2>&1
    local typed=no
    atspi wait "$pid" "typedbycheck" 3 > /dev/null && typed=yes
    stop "$pid"
    local distinct
    distinct=$(printf '%s\n' "${seen[@]}" | sort -u | grep -c .)
    if ((distinct >= 3)) && [[ $typed == yes ]]; then
        result PASS input-wayland "ydotool: Tab reached $distinct focus stops, typing reached the editor"
    else
        result FAIL input-wayland "ydotool: Tab reached $distinct focus stops (${seen[*]}), typing arrived: $typed"
    fi
}

# clipboard_text: what is on the clipboard now, through the first reader there is.
clipboard_reader() {
    if [[ $MODE == live ]] && has wl-paste; then
        echo wl-paste
    elif has xclip; then
        echo xclip
    elif [[ $MODE == live ]] && gdbus introspect --session --dest org.kde.klipper --object-path /klipper > /dev/null 2>&1; then
        echo klipper
    elif python3 -c 'import gi; gi.require_version("Gtk", "3.0")' 2> /dev/null; then
        echo gtk
    fi
}

clipboard_text() {
    case $CLIPBOARD_READER in
    wl-paste) WAYLAND_DISPLAY=$W_DISPLAY timeout 5 wl-paste --no-newline 2> /dev/null ;;
    xclip) DISPLAY=$X_DISPLAY timeout 5 xclip -o -selection clipboard 2> /dev/null ;;
    klipper)
        gdbus call --session --dest org.kde.klipper --object-path /klipper \
            --method org.kde.klipper.klipper.getClipboardContents | sed -E "s/^\('(.*)',\)$/\1/"
        ;;
    gtk) DISPLAY=$X_DISPLAY GDK_BACKEND=x11 timeout 5 python3 "$PY/clipboard.py" 2> /dev/null ;;
    esac
}

check_clipboard() {
    if [[ -n ${NO_INPUT:-} ]]; then result SKIP clipboard "--no-input"; return; fi
    has xdotool || { result SKIP clipboard "no xdotool (emerge x11-misc/xdotool)"; return; }
    CLIPBOARD_READER=$(clipboard_reader)
    [[ -n $CLIPBOARD_READER ]] || {
        result SKIP clipboard "no clipboard reader (emerge gui-apps/wl-clipboard or x11-misc/xclip)"
        return
    }
    local pid window problems=() passed=() got step name keys want
    launch x11 richtext clipboard
    pid=$LAUNCHED
    window=$(x11_window "$pid") && focus_x11 "$window"
    sleep 1
    # Each step changes what is on the clipboard: the rich text, then the
    # Markdown of the code pane, then the rich text again by cut. The first
    # line of the editor's own text (AT-SPI) is what must arrive.
    for step in "$RICH_NAME|ctrl+a ctrl+c" "$CODE_NAME|ctrl+a ctrl+c" "$RICH_NAME|ctrl+a ctrl+x"; do
        IFS='|' read -r name keys <<< "$step"
        want=$(atspi textof "$pid" "$name" | head -1)
        click_x11 "$pid" "$name" || atspi focus "$pid" "$name"
        sleep 0.3
        DISPLAY=$X_DISPLAY xdotool key --delay 80 $keys
        sleep 0.7
        got=$(clipboard_text)
        if [[ -n $want && ${got%%$'\n'*} == "$want" ]]; then
            passed+=("${keys##* } in $name ('${want:0:30}')")
        else
            problems+=("${keys##* } in $name: clipboard starts '${got:0:30}', the editor '${want:0:30}'")
        fi
    done
    DISPLAY=$X_DISPLAY xdotool key ctrl+z
    stop "$pid"
    if ((${#problems[@]})); then
        result FAIL clipboard "read with $CLIPBOARD_READER: ${problems[*]}"
    else
        result PASS clipboard "read with $CLIPBOARD_READER: ${passed[*]}"
    fi
}

check_notify() {
    if [[ -n ${NO_INPUT:-} ]]; then result SKIP notify "--no-input (it answers a save dialog)"; return; fi
    local pid monitor daemon='' took calls
    if [[ $MODE == private ]]; then
        # A daemon that takes 4 s to answer, as a busy or starting one does.
        python3 "$PY/notifyd.py" 4 "$OUT/logs/notifyd.log" > /dev/null 2>&1 &
        daemon=$!
        sleep 1
    fi
    dbus-monitor --session "type='method_call',interface='org.freedesktop.Notifications',member='Notify'" \
        > "$OUT/logs/notify-monitor.log" 2>&1 &
    monitor=$!
    launch wayland platform notify
    pid=$LAUNCHED
    sleep 3
    # The example says it was saved only after a save; answer its dialog with
    # its default button.
    atspi do "$pid" "Save as..." > /dev/null 2>&1
    local i saved=no
    for i in {1..20}; do
        sleep 0.5
        atspi default-button portal >> "$OUT/logs/notify-dialog.log" 2>&1 && break
    done
    for i in {1..10}; do
        atspi enabled "$pid" "Say it was saved" > /dev/null 2>&1 && { saved=yes; break; }
        sleep 0.5
    done
    if [[ $saved == no ]]; then
        stop "$pid"
        kill "$monitor" 2> /dev/null
        [[ -n $daemon ]] && kill "$daemon" 2> /dev/null
        result WARN notify "could not answer the save dialog, so nothing could be posted"
        return
    fi
    atspi do "$pid" "Say it was saved"
    atspi do "$pid" "Say it was saved"
    took=$(atspi wait "$pid" "Notifications posted: 2" 10 2> /dev/null) || took=never
    # The posts reach the bus one after the other, each after the last answer.
    for i in {1..24}; do
        (($(grep -c 'member=Notify' "$OUT/logs/notify-monitor.log") >= 2)) && break
        sleep 0.5
    done
    stop "$pid"
    kill "$monitor" 2> /dev/null
    [[ -n $daemon ]] && kill "$daemon" 2> /dev/null
    calls=$(grep -c 'member=Notify' "$OUT/logs/notify-monitor.log")
    if [[ $took == never ]] || awk -v t="$took" 'BEGIN { exit !(t > 1) }'; then
        result FAIL notify "the second post was answered after ${took} s (limit 1 s); Notify calls seen: $calls"
    elif ((calls < 2)); then
        result FAIL notify "the UI answered in $took s but only $calls Notify calls reached org.freedesktop.Notifications"
    else
        result PASS notify "two posts answered in $took s; $calls Notify calls seen on the bus${daemon:+ (private daemon answering after 4 s)}"
    fi
}

# tray_items PID: the bus names of PID's StatusNotifierItems.
tray_items() {
    gdbus call --session --dest org.freedesktop.DBus --object-path /org/freedesktop/DBus \
        --method org.freedesktop.DBus.ListNames | grep -oE "org\.kde\.StatusNotifierItem-$1-[0-9]+" | sort -u
}

tray_id() {
    gdbus call --session --dest "$1" --object-path /StatusNotifierItem \
        --method org.freedesktop.DBus.Properties.Get org.kde.StatusNotifierItem Id 2> /dev/null |
        sed -E "s/^\(<'(.*)'>,\)$/\1/"
}

check_tray() {
    local pid names first='' samples=() problems=() round
    launch wayland platform tray
    pid=$LAUNCHED
    sleep 4
    for round in 1 2 3 4 5; do
        names=$(tray_items "$pid" | tr '\n' ' ')
        local count id
        count=$(wc -w <<< "$names")
        id=$( ((count == 1)) && tray_id $names)
        samples+=("${names% }=${id:-?}")
        ((count == 1)) || problems+=("$count tray items: $names")
        if [[ -z $first ]]; then
            first="$names$id"
        elif [[ "$names$id" != "$first" ]]; then
            problems+=("changed to $names Id $id")
        fi
        # Opening or closing the dropdown runs the view again; 0.2.0
        # installed the tray anew on every such run.
        atspi do "$pid" "Menu" 2> /dev/null || problems+=("round $round: pressing Menu failed, so the view did not run again")
        sleep 0.8
    done
    stop "$pid"
    if [[ -z ${samples[0]%%=*} ]]; then
        result FAIL tray "platform exported no StatusNotifierItem"
    elif ((${#problems[@]})); then
        result FAIL tray "${problems[0]}; samples: ${samples[*]}"
    else
        result PASS tray "one item, the same name and Id through 5 view runs: ${samples[0]}"
    fi
}

check_signals() {
    local signal pid code evidence=() verdict=PASS
    for signal in TERM INT HUP; do
        launch wayland counter "signal-$signal"
        pid=$LAUNCHED
        sleep 3
        kill -"$signal" "$pid"
        exit_code "$pid" 3
        code=$EXIT_CODE
        [[ $code == alive ]] && stop "$pid"
        evidence+=("SIG$signal=$code")
        [[ $code == 0 ]] || verdict=FAIL
    done
    result "$verdict" signals "exit codes: ${evidence[*]} (0 wanted; 143/130/129 is death by the signal)"
}

# wayland_scale: the scale of the outputs, when they all share one.
wayland_scale() {
    if [[ $MODE == private ]]; then
        echo 1
        return
    fi
    WAYLAND_DISPLAY=$W_DISPLAY kscreen-doctor -j 2> /dev/null | python3 -c '
import json, sys
scales = {o.get("scale", 1) for o in json.load(sys.stdin)["outputs"] if o.get("enabled")}
print(scales.pop() if len(scales) == 1 else "mixed")'
}

check_window-size() {
    local pid size scale evidence=() verdict=PASS stats
    # On Wayland the picture of the window without its decoration is the
    # client area, in pixels of the output's scale.
    launch wayland platform size-wayland
    pid=$LAUNCHED
    sleep 5
    scale=$(wayland_scale)
    if [[ $scale == mixed || -z $scale ]]; then
        result SKIP window-size-wayland "outputs of different scales (or none read), the picture cannot be turned into a size"
    elif shot wayland "$pid" "$OUT/shots/size-wayland.png" && stats=$(image blank "$OUT/shots/size-wayland.png"); then
        size=$(awk -v s="$scale" -v p="${stats%% *}" 'BEGIN { split(p, a, "x"); printf "%dx%d", a[1] / s + 0.5, a[2] / s + 0.5 }')
        evidence+=("wayland ${size} (picture ${stats%% *} at scale $scale)")
        [[ $size == 640x460 ]] || verdict=FAIL
    else
        evidence+=("wayland: no picture")
        verdict=WARN
    fi
    stop "$pid"
    if has xdotool; then
        launch x11 platform size-x11 WINIT_X11_SCALE_FACTOR=1
        pid=$LAUNCHED
        local window
        if window=$(x11_window "$pid"); then
            sleep 1
            size=$(x11_size "$window")
            evidence+=("x11 ${size/ /x}")
            [[ $size == "640 460" ]] || verdict=FAIL
        else
            evidence+=("x11 no window")
            verdict=FAIL
        fi
        stop "$pid"
    fi
    if ((${#evidence[@]} == 0)); then
        result SKIP window-size "nothing could be measured: outputs of different scales and no xdotool"
        return
    fi
    result "$verdict" window-size "platform asks for 640x460: ${evidence[*]}"
}

check_popups() {
    local pid problems=() passed=() windows
    launch wayland dialogs popups-dialogs
    pid=$LAUNCHED
    sleep 3
    atspi do "$pid" "Delete file…"
    if atspi wait "$pid" "$CONFIRM_TEXT" 3 > /dev/null; then passed+=("confirm dialog"); else problems+=("confirm dialog did not open"); fi
    atspi do "$pid" "Cancel" 2> /dev/null
    sleep 0.5
    atspi do "$pid" "Native modal window…"
    sleep 1.5
    windows=$(atspi windows "$pid" | head -1)
    if ((windows >= 2)); then passed+=("native modal window"); else problems+=("native modal: $windows window(s)"); fi
    stop "$pid"
    launch wayland windows popups-windows
    pid=$LAUNCHED
    sleep 3
    atspi do "$pid" "Open second window"
    sleep 1.5
    windows=$(atspi windows "$pid" | head -1)
    if ((windows >= 2)); then passed+=("second window"); else problems+=("windows: $windows window(s) after Open second window"); fi
    stop "$pid"
    launch wayland platform popups-menu
    pid=$LAUNCHED
    sleep 3
    atspi do "$pid" "Menu"
    if atspi wait "$pid" "$MENU_ITEM" 3 > /dev/null; then passed+=("Menu dropdown"); else problems+=("platform Menu opened no menu"); fi
    stop "$pid"
    if ((${#problems[@]})); then
        result FAIL popups "${problems[*]}; opened: ${passed[*]}"
    else
        result PASS popups "opened: ${passed[*]}"
    fi
}

check_shutdown-clean() {
    stop_all
    sleep 1
    local leftovers=() pid exe
    for pid in $(marked_processes); do
        exe=$(readlink "/proc/$pid/exe" 2> /dev/null)
        [[ $exe == "$BIN"/* ]] && leftovers+=("$pid ${exe##*/}")
    done
    local items
    items=$(gdbus call --session --dest org.freedesktop.DBus --object-path /org/freedesktop/DBus \
        --method org.freedesktop.DBus.ListNames | grep -oE 'org\.kde\.StatusNotifierItem-[0-9]+-[0-9]+' | sort -u)
    local stale=()
    for name in $items; do
        pid=${name#org.kde.StatusNotifierItem-}
        pid=${pid%-*}
        [[ " $STARTED_PIDS " == *" $pid "* ]] && stale+=("$name")
    done
    if ((${#leftovers[@]} || ${#stale[@]})); then
        result FAIL shutdown-clean "left running: ${leftovers[*]:-none}; tray items: ${stale[*]:-none}"
    else
        result PASS shutdown-clean "no example process and no tray item of this run is left"
    fi
}
