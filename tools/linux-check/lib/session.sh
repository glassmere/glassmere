# The two sessions run.sh can work in.
#
# live:    the desktop session run.sh is started from. Examples open on it, on
#          native Wayland and on Xwayland.
# private: everything of its own, started here and stopped at the end: a D-Bus
#          session bus (run.sh runs inside dbus-run-session), Xvfb :79 for X11,
#          and a headless kwin_wayland on the socket glassmere-check for Wayland.
#          Nothing reaches the desktop the script is started from.

PRIVATE_DISPLAY=:79
PRIVATE_SOCKET=glassmere-check
SESSION_PIDS=()
A11Y_BEFORE=''

session_live() {
    [[ -n ${WAYLAND_DISPLAY:-} ]] || { echo "--live needs a Wayland session (WAYLAND_DISPLAY is empty)" >&2; exit 2; }
    W_DISPLAY=$WAYLAND_DISPLAY
    W_XDISPLAY=${DISPLAY:-}
    X_DISPLAY=${DISPLAY:-}
}

session_private() {
    local i lock
    if [[ -e /tmp/.X11-unix/X${PRIVATE_DISPLAY#:} ]]; then
        echo "display $PRIVATE_DISPLAY is taken; stop whatever runs on it first" >&2
        exit 2
    fi
    # kwin locks the screen after 5 idle minutes by default; a locked session
    # shows no windows and paints none.
    local config=${XDG_CONFIG_HOME:-$HOME/.config}
    mkdir -p "$config"
    printf '[Daemon]\nAutolock=false\nLockOnResume=false\n' > "$config/kscreenlockerrc"
    Xvfb "$PRIVATE_DISPLAY" -screen 0 1920x1080x24 -nolisten tcp > "$OUT/logs/xvfb.log" 2>&1 &
    SESSION_PIDS+=($!)
    env -u DISPLAY -u WAYLAND_DISPLAY KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1 \
        kwin_wayland --virtual --xwayland --socket "$PRIVATE_SOCKET" --width 1600 --height 1000 \
        > "$OUT/logs/kwin.log" 2>&1 &
    local kwin=$!
    SESSION_PIDS+=("$kwin")
    for i in {1..100}; do
        [[ -S $XDG_RUNTIME_DIR/$PRIVATE_SOCKET && -e /tmp/.X11-unix/X${PRIVATE_DISPLAY#:} ]] && break
        sleep 0.2
    done
    W_DISPLAY=$PRIVATE_SOCKET
    X_DISPLAY=$PRIVATE_DISPLAY
    # kwin writes the lock file of its Xwayland display with its own pid.
    W_XDISPLAY=''
    for i in {1..50}; do
        for lock in /tmp/.X*-lock; do
            [[ $(tr -d ' \n' < "$lock" 2> /dev/null) == "$kwin" ]] || continue
            lock=${lock#/tmp/.X}
            W_XDISPLAY=:${lock%-lock}
        done
        [[ -n $W_XDISPLAY ]] && break
        sleep 0.2
    done
    # The services the bus starts (portals, the accessibility bus) show their
    # windows on the private X display.
    dbus-update-activation-environment DISPLAY="$X_DISPLAY" WAYLAND_DISPLAY= GDK_BACKEND=x11 \
        XDG_RUNTIME_DIR="$XDG_RUNTIME_DIR" HOME="$HOME" GLASSMERE_CHECK_RUN="$RUN_ID" 2> /dev/null
    [[ -S $XDG_RUNTIME_DIR/$PRIVATE_SOCKET ]] || { echo "private kwin_wayland did not start, see $OUT/logs/kwin.log" >&2; exit 2; }
}

# Keeps the screen from locking or blanking while the run lasts: the
# inhibition holds while the process that asked for it lives.
inhibit_idle() {
    python3 -c '
import time
from gi.repository import Gio, GLib
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
bus.call_sync("org.freedesktop.ScreenSaver", "/org/freedesktop/ScreenSaver",
    "org.freedesktop.ScreenSaver", "Inhibit", GLib.Variant("(ss)", ("glassmere-check", "checks running")),
    None, 0, 5000, None)
time.sleep(86400)' > /dev/null 2>&1 &
    SESSION_PIDS+=($!)
}

# Accessibility is off until a client asks for it; examples publish their tree
# over AT-SPI only while org.a11y.Status IsEnabled is true. The value before is
# put back at the end.
a11y_on() {
    A11Y_BEFORE=$(gdbus call --session --dest org.a11y.Bus --object-path /org/a11y/bus \
        --method org.freedesktop.DBus.Properties.Get org.a11y.Status IsEnabled 2> /dev/null)
    gdbus call --session --dest org.a11y.Bus --object-path /org/a11y/bus \
        --method org.freedesktop.DBus.Properties.Set org.a11y.Status IsEnabled '<true>' > /dev/null
}

a11y_restore() {
    [[ $A11Y_BEFORE == *false* ]] || return 0
    gdbus call --session --dest org.a11y.Bus --object-path /org/a11y/bus \
        --method org.freedesktop.DBus.Properties.Set org.a11y.Status IsEnabled '<false>' > /dev/null 2>&1
}

session_end() {
    stop_all
    a11y_restore
    local pid
    if [[ $MODE == private ]]; then
        # Whatever the private bus started for us carries the run's marker.
        for pid in $(marked_processes); do
            [[ $pid == "$$" ]] || kill -TERM "$pid" 2> /dev/null
        done
    fi
    for pid in "${SESSION_PIDS[@]}"; do stop "$pid"; done
}

# Pids of this user's processes that carry GLASSMERE_CHECK_RUN of this run.
marked_processes() {
    local environ pid
    for environ in /proc/[0-9]*/environ; do
        pid=${environ#/proc/}
        pid=${pid%/environ}
        [[ -O $environ ]] || continue
        { tr '\0' '\n' < "$environ"; } 2> /dev/null | grep -qx "GLASSMERE_CHECK_RUN=$RUN_ID" && echo "$pid"
    done
}
