"""Prints the text on the CLIPBOARD selection of the X display in DISPLAY, through GTK.

On a KDE session Xwayland shares the Wayland clipboard, so this reads both.
"""

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, Gtk  # noqa: E402

print(Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).wait_for_text() or "", end="")
