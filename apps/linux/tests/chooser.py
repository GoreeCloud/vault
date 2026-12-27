# SPDX-License-Identifier: GPL-3.0-only
"""Plays the part of the desktop that lets somebody choose a file. It chooses
the file that it was started with, or nothing.

Usage: chooser.py [<file>]
"""
import pathlib
import sys

from gi.repository import Gio, GLib

SPEAKS = """<node><interface name="org.freedesktop.portal.FileChooser"><method name="OpenFile">
<arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="a{sv}" direction="in"/><arg type="o" direction="out"/>
</method></interface></node>"""


def main():
    chosen = [pathlib.Path(name).absolute().as_uri() for name in sys.argv[1:]]
    bus = Gio.bus_get_sync(Gio.BusType.SESSION)

    def asked(_bus, who, _path, _interface, _method, given, answer):
        _window, title, options = given.unpack()
        print("asked for:", title, flush=True)
        handle = f"/org/freedesktop/portal/desktop/request/{who[1:].replace('.', '_')}/{options['handle_token']}"
        answer.return_value(GLib.Variant("(o)", (handle,)))
        told = GLib.Variant("(ua{sv})", (0 if chosen else 1, {"uris": GLib.Variant("as", chosen)} if chosen else {}))
        # Somebody needs a moment.
        GLib.timeout_add(300, lambda: bus.emit_signal(who, handle, "org.freedesktop.portal.Request", "Response", told) and False)

    node = Gio.DBusNodeInfo.new_for_xml(SPEAKS)
    bus.register_object("/org/freedesktop/portal/desktop", node.interfaces[0], asked, None, None)
    Gio.bus_own_name_on_connection(bus, "org.freedesktop.portal.Desktop", Gio.BusNameOwnerFlags.NONE, lambda *_: print("ready", flush=True), None)
    GLib.MainLoop().run()


if __name__ == "__main__":
    main()
