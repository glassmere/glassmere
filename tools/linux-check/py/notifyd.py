"""A slow notification server for the private session: it owns
org.freedesktop.Notifications, answers each Notify after DELAY seconds, the way a
busy or starting daemon does, and appends the summary of each call to LOG.

usage: notifyd.py DELAY LOG
"""

import sys

from gi.repository import Gio, GLib

INTERFACE = """
<node><interface name="org.freedesktop.Notifications">
  <method name="Notify">
    <arg type="s" direction="in"/><arg type="u" direction="in"/><arg type="s" direction="in"/>
    <arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="as" direction="in"/>
    <arg type="a{sv}" direction="in"/><arg type="i" direction="in"/>
    <arg type="u" direction="out"/>
  </method>
  <method name="GetCapabilities"><arg type="as" direction="out"/></method>
  <method name="GetServerInformation">
    <arg type="s" direction="out"/><arg type="s" direction="out"/>
    <arg type="s" direction="out"/><arg type="s" direction="out"/>
  </method>
  <method name="CloseNotification"><arg type="u" direction="in"/></method>
</interface></node>
"""

delay, log = float(sys.argv[1]), sys.argv[2]
counter = [0]


def call(connection, sender, path, interface, method, parameters, invocation):
    if method == "Notify":
        counter[0] += 1
        with open(log, "a", encoding="utf-8") as file:
            file.write(f"Notify app={parameters[0]} summary={parameters[3]}\n")
        reply = GLib.Variant("(u)", (counter[0],))
        GLib.timeout_add(int(delay * 1000), lambda: invocation.return_value(reply))
    elif method == "GetCapabilities":
        invocation.return_value(GLib.Variant("(as)", (["body"],)))
    elif method == "GetServerInformation":
        invocation.return_value(GLib.Variant("(ssss)", ("check", "glassmere", "1", "1.2")))
    else:
        invocation.return_value(None)


def acquired(connection, _name):
    info = Gio.DBusNodeInfo.new_for_xml(INTERFACE).interfaces[0]
    connection.register_object("/org/freedesktop/Notifications", info, call, None, None)


Gio.bus_own_name(Gio.BusType.SESSION, "org.freedesktop.Notifications", 0, acquired, None, None)
GLib.MainLoop().run()
