# SPDX-License-Identifier: GPL-3.0-only
"""A desktop of its own for one program: a screen that nobody sees, a private
message bus with the interface that screen readers use, and a keyboard.

Needs Xvfb, dbus-run-session, at-spi2-core and the introspection data of Atspi.
Nothing of the real desktop is used or changed.
"""
import ctypes
import os
import pathlib
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import zlib

WIDTH, HEIGHT = 1280, 800
BUS = """<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=/tmp</listen>
  <servicedir>{services}</servicedir>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/><allow eavesdrop="true"/><allow own="*"/>
  </policy>
</busconfig>
"""


def inside():
    """Start this script again with a bus and a home folder of its own."""
    if os.environ.get("VAULT_DESK"):
        return
    home = tempfile.mkdtemp(prefix="vault-desk-")
    os.chmod(home, 0o700)
    keep = {name: os.environ[name] for name in ("PATH", "LANG", "CI", "SLINT_BACKEND", "VAULT_PICTURES") if name in os.environ}
    settings = {"VAULT_DESK": home, "HOME": home, "XDG_RUNTIME_DIR": home, "XDG_DATA_HOME": home + "/data", "TZ": "America/Chicago", "GSETTINGS_BACKEND": "memory"}
    # A bus that starts nothing but the screen reader interface.
    services = pathlib.Path(home, "services")
    services.mkdir()
    shutil.copy("/usr/share/dbus-1/services/org.a11y.Bus.service", services)
    bus = pathlib.Path(home, "bus.conf")
    bus.write_text(BUS.format(services=services))
    command = ["dbus-run-session", f"--config-file={bus}", "--", sys.executable, "-I", "-B", *sys.argv]
    code = subprocess.run(command, env={**keep, **settings}, check=False).returncode
    shutil.rmtree(home, ignore_errors=True)
    sys.exit(code)


class Desk:
    def __init__(self, program):
        self.home = pathlib.Path(os.environ["VAULT_DESK"])
        reading, writing = os.pipe()
        self.server = subprocess.Popen(
            ["Xvfb", "-displayfd", str(writing), "-screen", "0", f"{WIDTH}x{HEIGHT}x24", "-nolisten", "tcp", "-fbdir", str(self.home)],
            pass_fds=[writing], stderr=subprocess.DEVNULL)
        os.close(writing)
        with os.fdopen(reading) as answer:
            self.display = ":" + answer.readline().strip()
        os.environ["DISPLAY"] = self.display
        self.x = ctypes.CDLL("libX11.so.6")
        self.xtest = ctypes.CDLL("libXtst.so.6")
        self.x.XOpenDisplay.restype = ctypes.c_void_p
        self.link = ctypes.c_void_p(self.x.XOpenDisplay(self.display.encode()))
        # Say that a screen reader is there, so that programs describe themselves.
        for name in ("IsEnabled", "ScreenReaderEnabled"):
            subprocess.run(["gdbus", "call", "--session", "--dest", "org.a11y.Bus", "--object-path", "/org/a11y/bus", "--method",
                            "org.freedesktop.DBus.Properties.Set", "org.a11y.Status", name, "<true>"], check=True, stdout=subprocess.DEVNULL)
        import gi
        gi.require_version("Atspi", "2.0")
        from gi.repository import Atspi
        self.atspi = Atspi
        Atspi.init()
        self.command = [program]
        self.program = None
        try:
            self.start()
        except BaseException:
            self.close()
            raise

    def start(self):
        self.errors = open(self.home / "errors.txt", "a+")
        self.program = subprocess.Popen(self.command, stderr=self.errors)
        self.window = self.wait(self._window, "no window")
        self.wait(lambda: self.find("label", None), "the window does not describe itself")
        self.focus()

    def _window(self):
        """The only window there is, once it is shown."""
        root, parent, children, count = ctypes.c_ulong(), ctypes.c_ulong(), ctypes.POINTER(ctypes.c_ulong)(), ctypes.c_uint()
        self.x.XDefaultRootWindow.restype = ctypes.c_ulong
        top = self.x.XDefaultRootWindow(self.link)
        self.x.XQueryTree(self.link, ctypes.c_ulong(top), ctypes.byref(root), ctypes.byref(parent), ctypes.byref(children), ctypes.byref(count))
        for n in range(count.value):
            where = (ctypes.c_int * 64)()
            self.x.XGetWindowAttributes(self.link, ctypes.c_ulong(children[n]), where)
            if where[2] >= 900 and where[3] >= 600:  # width and height
                return children[n]
        return None

    def focus(self):
        """There is no window manager here to do it."""
        self.x.XSetInputFocus(self.link, ctypes.c_ulong(self.window), 1, 0)
        self.x.XSync(self.link, 0)
        time.sleep(0.2)

    def leave(self):
        """Another window, which nobody sees, comes to the front."""
        self.x.XSetInputFocus(self.link, ctypes.c_ulong(self.x.XDefaultRootWindow(self.link)), 1, 0)
        self.x.XSync(self.link, 0)
        time.sleep(0.4)

    def glance(self):
        """The window comes to the front and is left again at once."""
        self.x.XSetInputFocus(self.link, ctypes.c_ulong(self.window), 1, 0)
        self.leave()

    def resize(self, width, height):
        self.x.XResizeWindow(self.link, ctypes.c_ulong(self.window), width, height)
        self.x.XSync(self.link, 0)
        time.sleep(0.5)

    def wait(self, check, why, seconds=20):
        until = time.monotonic() + seconds
        while time.monotonic() < until:
            if self.program and self.program.poll() is not None:
                raise SystemExit(f"The program ended: {self.program.returncode} {self.said()}")
            try:
                found = check()
            except Exception as error:  # something vanished while it was looked at
                if "atspi" not in str(type(error)).lower() and "GLib" not in str(type(error)):
                    raise
                found = None
            if found:
                return found
            time.sleep(0.05)
        self.picture("failed")
        try:
            seen = "\n".join(self.outline())
        except Exception as error:
            seen = f"and nothing could be read: {error}"
        raise AssertionError(f"{why}\n{seen}")

    def said(self):
        self.errors.flush()
        return (self.home / "errors.txt").read_text()

    # What a screen reader gets

    def _walk(self, node, deep=0):
        for n in range(node.get_child_count()):
            child = node.get_child_at_index(n)
            if child is not None:
                yield deep, child
                yield from self._walk(child, deep + 1)

    def everything(self):
        top = self.atspi.get_desktop(0)
        for n in range(top.get_child_count()):
            program = top.get_child_at_index(n)
            if program is not None and program.get_process_id() == self.program.pid:
                yield from self._walk(program)

    def all(self, role):
        return [node for _, node in self.everything() if node.get_role_name() == role]

    def has(self, node, state):
        return node.get_state_set().contains(getattr(self.atspi.StateType, state))

    def find(self, roles, name, begins=False):
        """The first thing of these roles with this name."""
        for _, node in self.everything():
            found = (node.get_name() or "")
            if node.get_role_name().replace(" ", "-") in roles.split() or roles == "any":
                if name is None or found == name or (begins and found.startswith(name)):
                    return node
        return None

    def outline(self):
        states = ("FOCUSED", "SELECTED", "CHECKED")
        lines = []
        for deep, node in self.everything():
            on = [state.lower() for state in states if self.has(node, state)]
            lines.append("  " * deep + f"{node.get_role_name()} {node.get_name()!r} {' '.join(on)}".rstrip())
        return lines

    def press(self, name, roles="push-button button page-tab list-item check-box", begins=False):
        def act():
            node = self.find(roles, name, begins)
            action = node and node.get_action_iface()
            if node and not action:
                # The library remembers what it heard before the page changed.
                node.clear_cache_single()
                action = node.get_action_iface()
            if action:
                action.do_action(0)
            return bool(action)
        self.wait(act, f"there is no {name!r}")

    def sees(self, name, begins=False):
        return self.wait(lambda: self.find("any", name, begins), f"nobody says {name!r}")

    def text(self, name):
        node = self.wait(lambda: self.find("entry text password-text", name), f"there is no field {name!r}")
        if node.get_text_iface() is None:
            return None
        return self.atspi.Text.get_text(node, 0, self.atspi.Text.get_character_count(node))

    # The keyboard

    def key(self, name, shift=False, control=False):
        self.x.XStringToKeysym.restype = ctypes.c_ulong
        symbol = ctypes.c_ulong(self.x.XStringToKeysym(name.encode()))
        code = self.x.XKeysymToKeycode(self.link, symbol)
        assert code, name
        held = self.x.XKeysymToKeycode(self.link, ctypes.c_ulong(0xFFE3 if control else 0xFFE1))
        shift = shift or control
        for which, down in ([(held, 1)] if shift else []) + [(code, 1), (code, 0)] + ([(held, 0)] if shift else []):
            self.xtest.XTestFakeKeyEvent(self.link, code if which == code else held, down, 0)
        self.x.XSync(self.link, 0)
        time.sleep(0.02)

    def type(self, text):
        names = {" ": "space", "-": "minus", ".": "period", "@": "at"}
        for c in text:
            self.key(names.get(c, c), shift=c.isupper() or c == "@")
        time.sleep(0.1)

    # The mouse

    def edges(self, node):
        """Its upper and its lower edge."""
        box = node.get_component_iface().get_extents(self.atspi.CoordType.WINDOW)
        return box.y, box.y + box.height

    def place_of(self, node):
        """The middle of something. The window has no frame here."""
        box = node.get_component_iface().get_extents(self.atspi.CoordType.WINDOW)
        return box.x + box.width // 2, box.y + box.height // 2

    def click(self, x, y, first_focus=False):
        """With `first_focus` as a window manager does it for a window in the
        background: it brings the window to the front and passes the click on."""
        self.xtest.XTestFakeMotionEvent(self.link, -1, x, y, 0)
        if first_focus:
            self.x.XSetInputFocus(self.link, ctypes.c_ulong(self.window), 1, 0)
            self.x.XSync(self.link, 0)
            time.sleep(0.05)
        for down in (1, 0):
            self.xtest.XTestFakeButtonEvent(self.link, 1, down, 0)
        self.x.XSync(self.link, 0)
        time.sleep(0.4)

    def point(self, x, y):
        self.xtest.XTestFakeMotionEvent(self.link, -1, x, y, 0)
        self.x.XSync(self.link, 0)

    # The screen

    def pixels(self):
        data = (self.home / "Xvfb_screen0").read_bytes()
        head = struct.unpack(">25I", data[:100])
        assert (head[4], head[5], head[11]) == (WIDTH, HEIGHT, 32)
        start, line = head[0] + head[19] * 12, head[12]
        return [data[start + y * line:start + y * line + 4 * WIDTH] for y in range(HEIGHT)]

    def differs(self, before):
        """Where the screen changed: left, top, right and bottom, or nothing."""
        now = self.pixels()
        lines = [y for y in range(HEIGHT) if now[y] != before[y]]
        if not lines:
            return None
        spots = [x for y in lines for x in range(WIDTH) if now[y][4 * x:4 * x + 4] != before[y][4 * x:4 * x + 4]]
        return min(spots), lines[0], max(spots), lines[-1]

    def share(self, color):
        """How much of the screen has exactly this color, from 0 to 1. This is
        what a program gets that takes a picture of the whole screen."""
        wanted = bytes.fromhex(color)[::-1]
        rows = self.pixels()
        return sum(row[x:x + 3] == wanted for row in rows for x in range(0, 4 * WIDTH, 4)) / (WIDTH * HEIGHT)

    def picture(self, name):
        folder = os.environ.get("VAULT_PICTURES")
        if folder:
            self.shot(pathlib.Path(folder) / f"{name}.png")

    def shot(self, file):
        time.sleep(0.7)
        rows = b""
        for row in self.pixels():
            rgb = bytearray(3 * WIDTH)
            rgb[0::3], rgb[1::3], rgb[2::3] = row[2::4], row[1::4], row[0::4]
            rows += b"\0" + bytes(rgb)

        def part(kind, data):
            return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
        head = struct.pack(">2I5B", WIDTH, HEIGHT, 8, 2, 0, 0, 0)
        png = b"\x89PNG\r\n\x1a\n" + part(b"IHDR", head) + part(b"IDAT", zlib.compress(rows, 6)) + part(b"IEND", b"")
        file.write_bytes(png)
        return file

    def close(self):
        for process in (self.program, self.server):
            if process and process.poll() is None:
                process.terminate()
                process.wait(10)
