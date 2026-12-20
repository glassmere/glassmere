"""Reads and drives an application's accessibility tree over AT-SPI.

usage: atspi.py <command> <pid> [args]
  tree                  print every node: depth, role, name, states
  has NAME              exit 0 when a node with this exact name exists
  wait TEXT SECONDS     wait until a node's name or text contains TEXT; print the seconds taken
  enabled NAME          exit 0 when the node named NAME is enabled
  do NAME               run the default action of the node named NAME
  focus NAME            give the node named NAME the keyboard focus
  center NAME           print the screen centre of the node named NAME: x y
  focused               print role|name of the focused node
  text ROLE             print the text of the first node with this role
  textof NAME           print the text of the node named NAME
  windows               print the number of top-level windows, then role|name of each
  frame                 print the size of the first top-level window: w h
usage: atspi.py default-button APP
  press the default button of a showing dialog of any application whose name
  contains APP (a file chooser of the desktop portal, say)
"""

import sys
import time
import warnings

import gi

warnings.filterwarnings("ignore", category=DeprecationWarning)
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi  # noqa: E402


def application(pid, timeout=15.0):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        desktop = Atspi.get_desktop(0)
        for index in range(desktop.get_child_count()):
            app = desktop.get_child_at_index(index)
            try:
                if app is not None and app.get_process_id() == pid:
                    app.clear_cache()
                    if app.get_child_count() > 0:
                        return app
            except Exception:
                pass
        time.sleep(0.25)
    sys.exit(f"no AT-SPI application for pid {pid}")


def walk(node, depth=0):
    yield node, depth
    try:
        count = node.get_child_count()
    except Exception:
        return
    for index in range(count):
        child = node.get_child_at_index(index)
        if child is not None:
            yield from walk(child, depth + 1)


def name(node):
    try:
        return node.get_name() or ""
    except Exception:
        return ""


def named(app, wanted):
    for node, _ in walk(app):
        if name(node) == wanted:
            return node
    sys.exit(f"no node named {wanted!r}")


def text_of(node):
    try:
        if "Text" not in node.get_interfaces():
            return ""
        return Atspi.Text.get_text(node, 0, Atspi.Text.get_character_count(node))
    except Exception:
        return ""


def default_button(wanted):
    desktop = Atspi.get_desktop(0)
    for index in range(desktop.get_child_count()):
        app = desktop.get_child_at_index(index)
        if app is None or wanted not in name(app):
            continue
        app.clear_cache()
        for node, _ in walk(app):
            found = states(node)
            if node.get_role_name() in ("button", "push button") and "is-default" in found and "showing" in found:
                node.get_action_iface().do_action(0)
                print(f"pressed {name(node)!r} of {name(app)!r}")
                return
    sys.exit(f"no default button in an application named like {wanted!r}")


def states(node):
    try:
        state_set = node.get_state_set()
    except Exception:
        return []
    return [
        Atspi.StateType(value).value_nick
        for value in range(int(Atspi.StateType.LAST_DEFINED))
        if state_set.contains(Atspi.StateType(value))
    ]


def main():
    if sys.argv[1] == "default-button":
        default_button(sys.argv[2])
        return
    command, pid = sys.argv[1], int(sys.argv[2])
    args = sys.argv[3:]
    if command == "wait":
        started = time.monotonic()
        end = started + float(args[1])
        while time.monotonic() < end:
            app = application(pid)
            if any(args[0] in name(node) or args[0] in text_of(node) for node, _ in walk(app)):
                print(f"{time.monotonic() - started:.2f}")
                return
            time.sleep(0.05)
        sys.exit(f"no node with {args[0]!r} within {args[1]} s")
    app = application(pid)
    if command == "tree":
        for node, depth in walk(app):
            text = text_of(node)[:60]
            print(f"{'  ' * depth}{node.get_role_name()} {name(node)!r} {','.join(states(node))}"
                  + (f" text={text!r}" if text else ""))
    elif command == "has":
        named(app, args[0])
    elif command == "enabled":
        if "enabled" not in states(named(app, args[0])):
            sys.exit(f"{args[0]!r} is disabled")
    elif command == "do":
        node = named(app, args[0])
        action = node.get_action_iface()
        if action is None or action.get_n_actions() == 0:
            sys.exit(f"{args[0]!r} has no action")
        action.do_action(0)
    elif command == "focus":
        named(app, args[0]).get_component_iface().grab_focus()
    elif command == "center":
        extents = named(app, args[0]).get_extents(Atspi.CoordType.SCREEN)
        print(extents.x + extents.width // 2, extents.y + extents.height // 2)
    elif command == "textof":
        print(text_of(named(app, args[0])))
    elif command == "focused":
        for node, _ in walk(app):
            if "focused" in states(node):
                print(f"{node.get_role_name()}|{name(node)}")
                return
        sys.exit("nothing focused")
    elif command == "text":
        for node, _ in walk(app):
            if node.get_role_name() == args[0] and "Text" in node.get_interfaces():
                print(text_of(node))
                return
        sys.exit(f"no {args[0]} with text")
    elif command == "windows":
        tops = [app.get_child_at_index(i) for i in range(app.get_child_count())]
        tops = [top for top in tops if top is not None]
        print(len(tops))
        for top in tops:
            print(f"{top.get_role_name()}|{name(top)}")
    elif command == "frame":
        extents = app.get_child_at_index(0).get_extents(Atspi.CoordType.WINDOW)
        print(extents.width, extents.height)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
