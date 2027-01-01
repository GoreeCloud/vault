# SPDX-License-Identifier: GPL-3.0-only
"""Opens the app in a GNOME session on Wayland, without a monitor, and looks at
the pictures that GNOME itself takes of the whole screen. Made-up data only.

Usage: gnome.py <goreecloud-vault>
Only for a throwaway computer: the session runs in its unsafe mode, so that this
script can ask it questions. Needs gnome-shell 46, dbus-run-session, a software
renderer, and Python's Pillow and GTK 3. With VAULT_PICTURES=<folder> the
pictures are kept.
"""
import ast
import json
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile
import time

from PIL import Image

VAULT, OTHER = "Vault (preview)", "Another window"
DOOR = (0x1B, 0x2A, 0x52)  # of `theme.slint`: the color of the cover
WINDOWS = "global.get_window_actors().map(a => a.meta_window)"
OTHER_WINDOW = f"""
import gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk
window = Gtk.Window(title="{OTHER}")
window.set_default_size(300, 160)
window.add(Gtk.Label(label="Somebody types here"))
window.show_all()
Gtk.main()
"""
KEYBOARD_PROBE = """
import gi
gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, GLib, Gtk
window = Gtk.Window(title="Keyboard probe")
entry = Gtk.Entry()
window.add(entry)
entry.connect("key-press-event", lambda _entry, event: print(
    "KEY", event.keyval, flush=True) or False)
window.show_all()
entry.grab_focus()
last = None

def report_focus():
    global last
    seat = Gdk.Display.get_default().get_default_seat()
    state = (window.is_active(), entry.has_focus(), bool(seat and seat.get_keyboard()))
    if state != last:
        print("FOCUS", *(int(v) for v in state), flush=True)
        last = state
    return GLib.SOURCE_CONTINUE

GLib.timeout_add(100, report_focus)
Gtk.main()
"""


def inside():
    """Start this script again with a bus and a home folder of its own."""
    if os.environ.get("VAULT_GNOME"):
        return
    home = tempfile.mkdtemp(prefix="vault-gnome-")
    keep = {name: os.environ[name] for name in ("PATH", "LANG", "VAULT_PICTURES") if name in os.environ}
    settings = {"VAULT_GNOME": home, "HOME": home, "XDG_RUNTIME_DIR": home, "XDG_SESSION_TYPE": "wayland", "XDG_CURRENT_DESKTOP": "GNOME",
                "LIBGL_ALWAYS_SOFTWARE": "1", "NO_AT_BRIDGE": "1"}
    command = ["dbus-run-session", "--", sys.executable, "-I", "-B", *sys.argv]
    code = subprocess.run(command, env={**keep, **settings}, check=False).returncode
    shutil.rmtree(home, ignore_errors=True)
    sys.exit(code)


class Session:
    def __init__(self):
        self.home = pathlib.Path(os.environ["VAULT_GNOME"])
        self.programs = {}

    def start(self, name, *command, **more):
        with open(self.home / f"{name}.log", "w") as log:
            self.programs[name] = subprocess.Popen(command, stdout=log, stderr=log, env={**os.environ, **more})
        return self.programs[name]

    def said(self, name):
        return (self.home / f"{name}.log").read_text()

    def call(self, path, method, *arguments):
        command = ["gdbus", "call", "--session", "--dest", "org.gnome.Shell", "--object-path", path, "--method", method, *arguments]
        done = subprocess.run(command, capture_output=True, text=True, timeout=30, check=False)
        return done.stdout.strip() if done.returncode == 0 else ""

    def ask(self, code):
        """Let the desktop work something out."""
        answer = self.call("/org/gnome/Shell", "org.gnome.Shell.Eval", code)
        if not answer.startswith("(true, "):
            return None
        text = ast.literal_eval(answer[len("(true, "):-1])
        return json.loads(text) if text else None

    def wait(self, check, why, seconds=60):
        until = time.monotonic() + seconds
        while time.monotonic() < until:
            found = check()
            if found:
                return found
            time.sleep(0.2)
        for name in self.programs:
            print(f"== {name}\n{self.said(name)[-2500:]}")
        raise AssertionError(why)

    def windows(self):
        """Every window: its name, whether it is in use, and 0 for Wayland."""
        return self.ask(WINDOWS + ".map(w => [w.title, w.has_focus(), w.get_client_type()])") or []

    def each(self, title, do):
        self.ask(f"{WINDOWS}.filter(w => w.title == '{title}').forEach(w => {{ {do} }})")

    def use(self, title):
        def in_front():
            # A desktop that is still busy can miss it once.
            self.each(title, "if (!w.has_focus()) w.activate(global.get_current_time());")
            return [title, True] in [window[:2] for window in self.windows()]

        self.wait(in_front, f"{title} does not come to the front")
        time.sleep(1.2)

    def plug_in_a_keyboard(self):
        """Without one, Wayland does not tell a program that it was left."""
        made = self.ask("global.vaultKeys = imports.gi.Clutter.get_default_backend().get_default_seat()"
                        ".create_virtual_device(imports.gi.Clutter.InputDeviceType.KEYBOARD_DEVICE); "
                        "global.vaultKeys != null")
        assert made is True, "GNOME did not create its virtual keyboard"

    def key(self, code):
        # A successful D-Bus call merely queues input in the compositor. Give
        # the headless Wayland seat a chance to deliver the press before the
        # release; do not silently count a failed Eval as a sent key.
        for how, settle in (("PRESSED", 0.15), ("RELEASED", 0.05)):
            delivered = self.ask(
                f"global.vaultKeys.notify_keyval(imports.gi.GLib.get_monotonic_time(), {code}, "
                f"imports.gi.Clutter.KeyState.{how}); 1")
            assert delivered == 1, f"GNOME refused the virtual key event ({how})"
            time.sleep(settle)

    def type(self, text):
        for c in text:
            self.key(ord(c))
        time.sleep(0.5)

    def picture(self, name):
        path = self.home / f"{name}.png"
        said = self.call("/org/gnome/Shell/Screenshot", "org.gnome.Shell.Screenshot.Screenshot", "false", "false", str(path))
        assert said.startswith("(true"), f"GNOME takes no picture: {said}"
        if folder := os.environ.get("VAULT_PICTURES"):
            shutil.copy(path, folder)
        return Image.open(path).convert("RGB")

    def close(self):
        for program in reversed(self.programs.values()):
            if program.poll() is None:
                program.terminate()
                try:
                    program.wait(10)
                except subprocess.TimeoutExpired:
                    program.kill()


def cover(picture, box):
    """How much of this part has the color of the cover, from 0 to 1."""
    part = picture.crop(box)
    return sum(count for count, color in part.getcolors(1 << 24) if color == DOOR) / (part.width * part.height)


def main():
    program = str(pathlib.Path(sys.argv[1]).resolve())
    sys.argv[1] = program
    if os.environ.get("VAULT_PICTURES"):
        os.environ["VAULT_PICTURES"] = str(pathlib.Path(os.environ["VAULT_PICTURES"]).resolve())
    inside()
    gnome = Session()
    try:
        gnome.start("gnome", "gnome-shell", "--headless", "--wayland", "--no-x11", "--unsafe-mode", "--virtual-monitor", "1600x1000")
        gnome.wait(lambda: gnome.ask("1 + 1") == 2, "GNOME does not start", 90)
        # A compositor may answer Eval while its startup animation still
        # holds the keyboard. Wait for its real Wayland socket, then for the
        # independent client's focus rather than private Shell startup flags.
        def wayland_sockets():
            return [path.name for path in gnome.home.glob("wayland-*") if not path.name.endswith(".lock")]
        sockets = gnome.wait(wayland_sockets, "GNOME did not expose a private Wayland socket", 30)
        assert len(sockets) == 1, "GNOME exposed more than one private Wayland socket"
        gnome.ask("Main.overview.hide(); Main.messageTray.bannerBlocked = true; 1")
        gnome.plug_in_a_keyboard()
        # Prove that the independent client has actual focus and a GDK keyboard,
        # not just that Mutter has marked its window active. The probe carries
        # no account data; retry only here, before launching Vault. Each attempt
        # must receive both genuine key events in its own log range.
        probe = gnome.start("probe", "/usr/bin/python3", "-c", KEYBOARD_PROBE,
                            WAYLAND_DISPLAY=sockets[0], GDK_BACKEND="wayland")
        delivered = False
        for attempt in range(3):
            until = time.monotonic() + 12
            while time.monotonic() < until:
                # Early hide requests can be ignored during Shell startup.
                # Only inspect the probe's own focus and real Wayland window;
                # never change the focus/cover checks of the app under test.
                gnome.ask("Main.overview.hide(); 1")
                gnome.each("Keyboard probe", "if (!w.has_focus()) w.activate(global.get_current_time());")
                focus = [line for line in gnome.said("probe").splitlines() if line.startswith("FOCUS ")]
                if focus and focus[-1] == "FOCUS 1 1 1" and ["Keyboard probe", True, 0] in gnome.windows():
                    break
                if probe.poll() is not None:
                    raise AssertionError(f"keyboard probe stopped: {gnome.said('probe')[-1500:]}")
                time.sleep(0.2)
            else:
                print(f"Probe attempt {attempt + 1}: no client keyboard focus.", flush=True)
                continue
            start = len(gnome.said("probe"))
            gnome.key(0xFF0D)
            gnome.key(ord("a"))
            until = time.monotonic() + 5
            while time.monotonic() < until:
                seen = gnome.said("probe")[start:].splitlines()
                if all(f"KEY {value}" in seen for value in (0xFF0D, ord("a"))):
                    delivered = True
                    break
                time.sleep(0.2)
            if delivered:
                break
            print(f"Probe attempt {attempt + 1}: compositor did not deliver both keys.", flush=True)
        if not delivered:
            print("Probe log:\n" + gnome.said("probe")[-1500:])
            print("Shell focus:", gnome.ask("[Main.overview.visible, Main.modalCount, global.stage.get_key_focus() != null]"))
            print("Window focus:", gnome.windows())
            gnome.picture("gnome-keyboard-probe-failure")
        assert delivered, "the virtual keyboard does not reach a Wayland GTK client"
        print("Return and a printable key reached a separate Wayland GTK client.", flush=True)
        probe.terminate()
        probe.wait(10)
        gnome.wait(lambda: "Keyboard probe" not in [window[0] for window in gnome.windows()],
                   "the keyboard probe did not close", 10)
        vault = gnome.start("vault", program, WAYLAND_DISPLAY=sockets[0])
        gnome.wait(lambda: [VAULT, 0] in [[window[0], window[2]] for window in gnome.windows()], "Vault shows no Wayland window")
        gnome.ask("Main.overview.hide(); Main.messageTray.bannerBlocked = true; 1")
        gnome.use(VAULT)
        x, y, width, height = gnome.ask(f"{WINDOWS}.filter(w => w.title == '{VAULT}').map(w => w.get_frame_rect()).map(r => [r.x, r.y, r.width, r.height])[0]")
        # The empty part beside the door is dark on the welcome, and light on the page after it.
        beside = (x + 700, y + 90, x + 1180, y + 180)
        gnome.wait(lambda: cover(gnome.picture("gnome-0-welcome"), beside) > 0.9, "it does not greet anybody", 30)
        time.sleep(1)
        presses = 0

        def begun():
            # A desktop that is still busy can lose a key. Press again only while the greeting is still there.
            nonlocal presses
            if presses < 3 and cover(gnome.picture("gnome-1-in-front"), beside) > 0.9:
                presses += 1
                # Confirm the Wayland window is still in front before sending
                # another real Return. The picture still has to change.
                gnome.use(VAULT)
                gnome.key(0xFF0D)  # Begin
            until = time.monotonic() + 10
            while time.monotonic() < until:
                if cover(gnome.picture("gnome-1-in-front"), beside) < 0.1:
                    return True
                time.sleep(0.2)
            return False

        gnome.wait(begun, "it does not begin", 40)
        if presses > 1:
            print(f"The desktop lost a key: Begin was pressed {presses} times.")
        time.sleep(2)
        # Inside the window, without its frame and what the other one hides.
        box = (x + 20, y + 80, min(x + width - 20, 1270), min(y + height - 20, 810))
        before = gnome.picture("gnome-1-in-front")
        gnome.type("made up words here")
        gnome.wait(lambda: gnome.picture("gnome-2-typed").crop(box).tobytes() != before.crop(box).tobytes(), "nothing was typed", 15)
        time.sleep(3)  # until the last letter is there too
        typed = gnome.picture("gnome-2-typed")
        assert cover(typed, box) < 0.7, "it is covered while somebody uses it"

        gnome.start("other", "/usr/bin/python3", "-c", OTHER_WINDOW, WAYLAND_DISPLAY=sockets[0], GDK_BACKEND="wayland")
        gnome.wait(lambda: OTHER in [window[0] for window in gnome.windows()], "there is no other window")
        gnome.each(OTHER, "w.move_frame(true, 1290, 830);")
        gnome.use(OTHER)
        # This desktop draws everything without a graphics card, on a computer that is busy
        # with other things. So wait for the cover, and say how long it took.
        since = time.monotonic()
        gnome.wait(lambda: cover(gnome.picture("gnome-3-another-window"), box) > 0.9, "it is not covered", 15)
        print(f"Covered at most {time.monotonic() - since + 1.2:.1f} seconds after another window came to the front.")
        gnome.type("not for vault")

        gnome.use(VAULT)
        gnome.wait(lambda: cover(gnome.picture("gnome-4-back"), box) < 0.7, "the cover stays", 15)
        time.sleep(1)
        back = gnome.picture("gnome-4-back")
        # The line under the field counts what was typed. The field itself blinks.
        counted = (x + 655, y + 550, x + 1180, y + 584)
        assert back.crop(counted).tobytes() == typed.crop(counted).tobytes(), "the page is not as it was"
        assert back.crop(counted).tobytes() != before.crop(counted).tobytes(), "the counting line was not looked at"

        # The overview shows a small live picture of every window.
        gnome.ask("Main.overview.show(); 1")
        time.sleep(2)
        overview = gnome.picture("gnome-5-overview")
        white = [count for count, color in overview.getcolors(1 << 24) if color == (0xF3, 0xF5, 0xFB)]
        assert not white or white[0] < 500, "the overview shows the page"
        gnome.ask("Main.overview.hide(); 1")
        time.sleep(1)

        gnome.each(VAULT, "w.delete(global.get_current_time());")
        gnome.wait(lambda: vault.poll() is not None, "it does not end with its window", 20)
        assert vault.returncode == 0 and "panicked" not in gnome.said("vault"), gnome.said("vault")
        print("The window works on GNOME, and is covered while another one is used.")
    finally:
        gnome.close()


if __name__ == "__main__":
    main()
