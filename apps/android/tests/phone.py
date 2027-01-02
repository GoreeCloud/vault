# SPDX-License-Identifier: GPL-3.0-only
"""Uses the real app on a phone that does not exist. Usage: phone.py <API level>

It taps and types like a person, and reads what a screen reader is told. Only for
a throwaway computer, with made-up data. Not a check on a real phone.
"""
import os
import pathlib
import re
import struct
import subprocess
import sys
import tempfile
import time
import xml.etree.ElementTree as ET

HERE = pathlib.Path(__file__).resolve().parents[1]
APK = HERE / "app/build/outputs/apk/debug/app-debug.apk"
APP = "com.goreecloud.vault.preview"
SDK = pathlib.Path(os.environ["ANDROID_HOME"])
SERIAL = "emulator-5556"
PHRASE, OTHER = "made-up words for a test", "quite different made-up words"
PIN = "1357"


def main_activity_states(dump):
    """Read lifecycle states only from the preview's MainActivity history records."""
    states = []
    for page in re.split(r"(?m)^[ \t]*\*[ \t]+Hist[ \t]+#\d+:[ \t]+", dump)[1:]:
        header = page.splitlines()[0]
        if not re.search(r"\b" + re.escape(APP) + r"/(?:com\.goreecloud\.vault)?\.MainActivity\b", header):
            continue
        match = re.search(r"\b(?:mState|state)=([A-Z_]+)\b", page)
        states.append(match.group(1) if match else "UNKNOWN")
    return states


class Phone:
    def __init__(self, api, more=()):
        self.api, self.pictures = api, HERE / f"pictures/{api}"
        self.pictures.mkdir(parents=True, exist_ok=True)
        self.home = tempfile.TemporaryDirectory()
        words = dict(os.environ, ANDROID_AVD_HOME=self.home.name)
        make = [next(SDK.glob("cmdline-tools/*/bin/avdmanager")), "create", "avd", "-n", "vault", "-d", "pixel_5"]
        make += ["-k", f"system-images;android-{api};default;x86_64"]
        subprocess.run(make, input=b"no\n", env=words, check=True, capture_output=True)
        run = [SDK / "emulator/emulator", "-avd", "vault", "-port", "5556", "-no-window", "-no-audio", "-no-boot-anim"]
        run += ["-no-snapshot", "-no-metrics", "-gpu", "software", "-memory", "3072", "-cores", "2", *more]
        self.log = open(self.pictures / "emulator.txt", "wb")
        self.program = subprocess.Popen(run, env=words, stdout=self.log, stderr=subprocess.STDOUT)
        self.wait_for_start()
        for speed in ("window_animation_scale", "transition_animation_scale", "animator_duration_scale"):
            self.shell("settings", "put", "global", speed, "0")
        # Like on most phones, the keyboard is on the screen.
        self.shell("settings", "put", "secure", "show_ime_with_hard_keyboard", "1")
        self.shell("input", "keyevent", "82")
        self.tapped = "nothing"
        self.wide, self.high = map(int, re.findall(r"\d+", self.shell("wm", "size").splitlines()[-1]))

    def wait_for_start(self):
        end = time.time() + 360
        while self.adb("shell", "getprop", "sys.boot_completed", ok=False).strip() != "1":
            assert self.program.poll() is None and time.time() < end, "the phone did not start"
            time.sleep(3)
        time.sleep(10)

    def close(self):
        self.program.terminate()
        self.program.wait(60)
        self.log.close()

    # What the computer can ask the phone.

    def adb(self, *words, binary=False, ok=True):
        done = subprocess.run([SDK / "platform-tools/adb", "-s", SERIAL, *words], capture_output=True, timeout=120)
        if ok and done.returncode:
            raise RuntimeError(f"adb {words[:3]}: {done.stderr.decode()[-300:]}")
        return done.stdout if binary else done.stdout.decode(errors="replace").replace("\r", "")

    def shell(self, *words, ok=True):
        return self.adb("shell", *words, ok=ok)

    def files(self, command):
        """Only possible because this copy of the app was built for tests."""
        return self.shell(f"run-as {APP} sh -c '{command}'")

    def nodes(self):
        for _ in range(8):
            self.shell("rm", "-f", "/sdcard/ui.xml")
            self.shell("uiautomator", "dump", "/sdcard/ui.xml", ok=False)
            raw = self.adb("exec-out", "cat", "/sdcard/ui.xml", binary=True, ok=False)
            if raw.startswith(b"<?xml"):
                nodes = list(ET.fromstring(raw).iter("node"))
                # On Android 11 this tool cuts off the lowest part of the screen. What is
                # only there has no place, but the button that it is on has one. A page
                # that scrolls is no button: its middle is not where such a line is.
                for node in nodes:
                    for part in node if node.get("scrollable") != "true" else ():
                        if part.get("bounds") == "[0,0][0,0]":
                            part.set("bounds", node.get("bounds"))
                return nodes
            time.sleep(1)
        raise RuntimeError("nothing can be read on the screen")

    def said(self, nodes=None):
        parts = [part for node in nodes or self.nodes() for part in (node.get("text"), node.get("content-desc"))]
        return [part for part in parts if part]

    def switches(self):
        """Every switch on the screen, from top to bottom: whether it is on."""
        return [node.get("checked") == "true" for node in self.nodes() if node.get("checkable") == "true"]

    # What a person does.

    def look(self, text, last=False, nodes=None):
        """Where something is that begins like this: its middle, and its words."""
        found = []
        for node in nodes or self.nodes():
            for part in (node.get("text", ""), node.get("content-desc", "")):
                if part.startswith(text):
                    x1, y1, x2, y2 = map(int, re.findall(r"-?\d+", node.get("bounds")))
                    if x2 > x1 and y2 > y1:
                        found.append(((x1 + x2) // 2, (y1 + y2) // 2, node.get("text") or node.get("content-desc"), node))
        found = [hit for hit in found if hit[2] == text] or found
        return (max(found, key=lambda hit: hit[1]) if last else found[0]) if found else None

    def see(self, text, seconds=30, last=False):
        end = time.time() + seconds
        while True:
            hit = self.look(text, last)
            if hit:
                return hit
            assert time.time() < end, f"not on the screen: {text!r}. There is: {self.said()}"
            time.sleep(0.5)

    def scroll(self, down=True):
        ends = (0.62, 0.32) if down else (0.32, 0.62)
        start, end = (str(int(self.high * part)) for part in ends)
        self.shell("input", "swipe", str(self.wide // 2), start, str(self.wide // 2), end, "300")
        time.sleep(0.6)

    def find(self, text):
        """Scroll until it is there, and not under the bar if that is possible."""
        for down in (True, False):
            before, still = None, 0
            for _ in range(14):
                nodes = self.nodes()
                hit, now = self.look(text, nodes=nodes), self.said(nodes)
                if hit and (self.high * 0.05 < hit[1] < self.high * 0.82 or now == before and hit[1] < self.high * 0.97):
                    # On a busy phone the list can still be gliding. What is tapped then is what comes next.
                    again = self.look(text)
                    if again and again[:2] == hit[:2]:
                        return hit
                    before = None
                    continue
                # A busy phone can miss some swipes, so one that did nothing is not the end yet.
                still = still + 1 if now == before else 0
                if still == 4:
                    break
                time.sleep(still)
                before = now
                self.scroll(down)
        raise AssertionError(f"not found by scrolling: {text!r}. There is: {self.said()}")

    def tap(self, text, last=False):
        x, y, *_ = self.see(text) if last else self.find(text)
        if last:
            x, y, *_ = self.see(text, last=True)
        self.tapped = f"{text!r} at {x}, {y}"
        self.shell("input", "tap", str(x), str(y))
        time.sleep(0.7)

    def key(self, name):
        self.shell("input", "keyevent", name)
        time.sleep(1)

    def type(self, field, text, *, check_mask=True):
        for _ in range(3):
            self.tap(field)
            self.shell("input", "text", text.replace(" ", "%s"))
            time.sleep(0.5)
            if not check_mask:
                break  # This field is not masked; another field may be.
            covered = [node.get("text") for node in self.nodes() if re.fullmatch("•+", node.get("text", ""))]
            if not covered or len(covered[-1]) == len(text):
                break
            # A busy phone can miss the first letters. A person sees that there are too few dots.
            print(f"typed {len(text)} letters, and {len(covered[-1])} arrived. Once more.", flush=True)
            self.shell("input", "keyevent", *["KEYCODE_DEL"] * 60)
        self.put_keyboard_away()

    def put_keyboard_away(self):
        if "mInputShown=true" in self.shell("dumpsys", "input_method"):
            self.key("KEYCODE_BACK")

    def start(self):
        self.shell("am", "start", "-W", "-n", f"{APP}/com.goreecloud.vault.MainActivity")
        time.sleep(1.5)

    def go_home(self):
        """Leave through the actual Android launcher, not an assumed key delivery."""
        home = self.shell("cmd", "package", "resolve-activity", "--brief",
                          "-a", "android.intent.action.MAIN", "-c", "android.intent.category.HOME")
        component = home.strip().splitlines()[-1]
        package, sep, _ = component.partition("/")
        assert sep and package != APP, "no Android Home activity was resolved"
        self.key("KEYCODE_HOME")
        for attempt in range(2):
            end = time.monotonic() + 10
            while time.monotonic() < end:
                packages = {node.get("package") for node in self.nodes()}
                if package in packages and APP not in packages:
                    print("Android Home is on the screen.", flush=True)
                    return
                time.sleep(0.5)
            if attempt == 0:
                # A busy emulator can drop the Home key before the new window
                # is ready. Open the same real launcher through Android, not
                # by stopping Vault or telling it to discard anything.
                print("Home key did not leave Vault; opening Android Home.", flush=True)
                self.shell("am", "start", "-W", "-a", "android.intent.action.MAIN",
                           "-c", "android.intent.category.HOME")
        raise AssertionError("Android Home did not become the visible window")

    def wait_until_stopped(self, seconds=30):
        """Only come back after Android has really stopped Vault's main activity."""
        end = time.monotonic() + seconds
        previous = False
        states = []
        while time.monotonic() < end:
            dump = self.shell("dumpsys", "activity", "activities")
            states = main_activity_states(dump)
            stopped = bool(states) and all(state == "STOPPED" for state in states)
            # Do not let a different activity, a stopping transition, or a
            # timeout stand in for actually leaving. Confirm the settled state.
            if stopped and previous:
                print("Vault's main activity is stopped.", flush=True)
                return
            previous = stopped
            time.sleep(0.5)
        # Only this throwaway emulator's activity history; retain diagnostics
        # without collecting intent data or any application contents.
        print("Lifecycle headers:", [line.strip() for line in dump.splitlines()
              if "* Hist" in line or ("ActivityRecord{" in line and APP in line)], flush=True)
        raise AssertionError(f"Vault's main activity did not stop after Home: {states}")

    def stop(self):
        self.shell("am", "force-stop", APP)

    def light(self):
        """How much of a picture of the screen is not black. Older versions refuse to make one."""
        raw = self.adb("exec-out", "screencap", binary=True, ok=False)
        if len(raw) < 1000:
            return 0.0
        wide, high = struct.unpack("<II", raw[:8])
        pixels = raw[len(raw) - wide * high * 4:]
        middle = [max(pixels[at:at + 3]) for y in range(int(high * 0.3), int(high * 0.8), 9)
                  for x in range(0, wide, 9) for at in [(y * wide + x) * 4]]
        return sum(value > 24 for value in middle) / len(middle)

    def picture(self, name):
        (self.pictures / f"{name}.png").write_bytes(self.adb("exec-out", "screencap", "-p", binary=True))

    def pasted(self):
        """What is on the clipboard, by pasting it into the search field."""
        self.logins()
        self.tap("Search")
        self.tap("Search for")
        self.key("KEYCODE_PASTE")
        self.last = self.nodes()
        text = next(node.get("text") for node in self.last if node.get("class") == "android.widget.EditText")
        self.shell("input", "keyevent", *["KEYCODE_DEL"] * 45)
        time.sleep(1)
        self.put_keyboard_away()
        self.key("KEYCODE_BACK")
        self.see("Your profile")
        return text

    def finger(self, number, seconds=1.0):
        self.adb("emu", "finger", "touch", str(number))
        time.sleep(seconds)
        self.adb("emu", "finger", "remove", str(number))
        time.sleep(1)

    def fingers(self):
        """How many fingerprints Android knows."""
        return int((re.findall(r'"count":(\d+)', self.shell("dumpsys", "fingerprint")) or ["0"])[0])

    def add_finger(self, number):
        """Go through Android's own screens for this, which differ between versions."""
        before, end = self.fingers(), time.time() + 240
        if before:  # Android opens that screen only for the first one. This is the page in its settings.
            page = "com.android.settings/.biometrics.fingerprint.FingerprintSettings"
            self.shell("su", "0", "am", "start", "-W", "-n", page)
        else:
            self.shell("am", "start", "-W", "-a", "android.settings.FINGERPRINT_ENROLL")
        while self.fingers() == before:
            assert time.time() < end, f"no fingerprint was added. There is: {self.said()}"
            time.sleep(1)
            nodes = self.nodes()
            field = [node for node in nodes if node.get("class") == "android.widget.EditText"]
            words = {part.lower(): part for part in self.said(nodes)}
            button = next((words[word] for word in ("more", "i agree", "agree", "next", "start", "continue", "add fingerprint", "add new") if word in words), None)
            if field:
                self.shell("input", "text", PIN)
                self.key("KEYCODE_ENTER")
            elif button:
                x, y, *_ = self.look(button, last=True, nodes=nodes)
                self.shell("input", "tap", str(x), str(y))
            else:
                self.finger(number, 0.4)
        self.key("KEYCODE_HOME")

    def restart(self):
        self.adb("reboot")
        time.sleep(15)
        self.adb("wait-for-device")
        self.wait_for_start()
        self.shell("input", "keyevent", "82")
        time.sleep(2)
        self.shell("input", "text", PIN)
        self.key("KEYCODE_ENTER")
        time.sleep(3)

    # Things done more than once.

    def begin(self):
        self.see("A vault of your own")
        self.tap("Begin")
        self.see("Choose your passphrase")

    def through(self):
        """Past the choices and the tips that come once, when a new vault is open."""
        self.see("Make it yours, 1 of", 60)
        for _ in range(8):
            nodes = self.nodes()
            button = next((name for name in ("Not now", "Start with an empty vault", "Go to my vault", "No more tips") if self.look(name, nodes=nodes)), None)
            if button is None and self.look("Your profile", nodes=nodes):
                return
            if button:
                self.tap(button)
        raise AssertionError(f"there is no end to the setup. There is: {self.said()}")

    def paper(self, phrase):
        self.type("Passphrase", phrase)
        self.tap("Slide the first bolt")
        self.see("Write this on paper", 60)
        groups = [part for part in self.said() if re.fullmatch(r"[0-9A-Z]{4}", part)]
        assert len(groups) == 8, groups
        return "".join(groups)

    def check(self, key):
        self.tap("I wrote it down")
        self.see("Check your paper")
        assert not [part for part in self.said() if re.fullmatch(r"[0-9A-Z]{4}", part)], "the key is shown again"
        self.type("Recovery key", key.lower())
        self.see("It matches.")
        self.tap("Finish and lock")

    def open(self, phrase=PHRASE):
        self.type("Passphrase", phrase)
        assert phrase not in self.said(), "other programs are told the passphrase"
        self.tap("Open")

    def add(self, name, user):
        self.logins()
        self.tap("Add something")
        self.type("Name", name)
        self.type("User name", user)
        self.tap("Save")
        self.see("Saved.")
        self.key("KEYCODE_BACK")
        self.see("Add something")

    def add_other(self, kind, name, fields):
        self.tap("Dashboard", last=True)
        self.tap("Add something")
        self.tap(kind)
        self.type("Name", name)
        for field, text in fields.items():
            self.type(field, text)
        self.tap("Save", last=False)
        self.see("Saved.")

    def logins(self):
        self.tap("Logins", last=True)
        self.see("Add something")

    def place(self, name):
        self.tap("Open the sidebar")
        self.see("Lock now")
        self.tap(name)

    def lock(self):
        self.tap("Open the sidebar")
        self.tap("Lock now")


def check(phone):
    def passed(what, good=True):
        assert good, what
        print(f"API {phone.api}: {what}", flush=True)

    phone.adb("install", str(APK))
    facts = phone.shell("dumpsys", "package", APP)
    asked = set(re.findall(r"^ +(\S+\.permission\.\S+|\S+PERMISSION)(?=$|:)", facts, re.M))
    passed("it cannot use the network", "android.permission.INTERNET" not in facts and asked)
    passed("Android does not copy its files", "ALLOW_BACKUP" not in facts)

    phone.start()
    phone.see("A vault of your own")
    passed("a new one cannot be photographed", phone.light() < 0.01)
    phone.begin()
    phone.type("Passphrase", "too short")
    phone.tap("Slide the first bolt")
    phone.see("Use at least 15 characters.")
    phone.stop()
    phone.start()
    key = phone.paper(PHRASE)
    phone.key("KEYCODE_BACK")
    phone.see("Choose your passphrase")
    key, old = phone.paper(PHRASE), key
    passed("going back makes another key", key != old)
    phone.check(key)
    phone.see("Your vault is ready.", 60)
    phone.open(OTHER)
    phone.see("That passphrase does not open the vault.", 60)
    phone.stop()
    phone.start()
    phone.open()
    phone.through()
    phone.see("Your vault is empty")
    passed("setting up and opening work")

    for name, user in [("Home router", "admin"), ("School portal", "parent@mail.example"), ("Town library", "card 000")]:
        phone.add(name, user)
    phone.tap("Home router")
    phone.see("The password is hidden")
    phone.tap("Show")
    secret = max((part for part in phone.said() if " " not in part), key=len)
    passed("a password can be shown", len(secret) == 20)
    phone.key("KEYCODE_BACK")
    phone.see("Add something")
    start = time.time()
    phone.tap("Copy: Home router")
    phone.see("Password copied.")
    copied = phone.pasted()
    assert copied == secret, f"pasted {copied!r} instead of {secret!r} after {time.time() - start:.0f} seconds"
    passed("the button of a row copies its password")

    phone.place("Settings")
    phone.tap("Clear the clipboard")
    phone.tap("Clear the clipboard")
    phone.see("15 seconds")
    phone.key("KEYCODE_BACK")
    phone.tap("Copy: Home router")
    phone.see("Password copied. Vault clears the clipboard after 15 seconds.")
    phone.key("KEYCODE_HOME")
    time.sleep(24)
    phone.start()
    phone.see("Your profile")
    passed("the clipboard is cleared while Vault is not in front", phone.pasted() != secret)

    phone.place("Settings")
    phone.tap("Screenshots")
    passed("an open one cannot be photographed", phone.light() < 0.01)
    phone.tap("Allow until Vault locks")
    time.sleep(1)
    passed("it can once somebody allows it", phone.light() > 0.3)
    phone.key("KEYCODE_BACK")
    phone.logins()
    phone.tap("Home router")
    phone.see("The password is hidden")
    passed("a page without a secret on it too", phone.light() > 0.05)
    phone.tap("Show")
    phone.see("Hide")
    passed("but not a password", phone.light() < 0.01)
    phone.key("KEYCODE_BACK")
    phone.lock()
    phone.see("Your vault is locked")
    phone.open()
    phone.see("Your profile", 60)
    passed("and no longer after it was locked", phone.light() < 0.01)

    phone.shell("logcat", "-c")
    phone.key("KEYCODE_HOME")
    if phone.api >= 34:  # what a phone does with an app that nobody sees, but at once
        time.sleep(5)
        phone.shell("am", "freeze", APP)
    end = time.time() + 200
    while "Locked." not in phone.shell("logcat", "-d", "-s", "Vault:I"):
        assert time.time() < end, "it did not lock while it was not in front"
        time.sleep(5)
    phone.start()
    phone.see("Vault locked itself because nobody used it.")
    passed("it locks itself while it is not in front")

    phone.tap("Use the recovery key")
    phone.type("Recovery key", key.lower())
    phone.tap("Open")
    phone.see("Choose a new passphrase", 60)
    key = phone.paper(OTHER)
    phone.check(key)
    phone.see("Done. From now on only the new passphrase", 60)
    phone.open(PHRASE)
    phone.see("That passphrase does not open the vault.", 60)
    phone.stop()
    phone.start()
    phone.open(OTHER)
    phone.see("Home router", 60)
    passed("the recovery key opens it, and gives a new passphrase")

    phone.place("Settings")
    phone.tap("Screenshots")
    phone.tap("Always allow")
    phone.scroll()
    phone.tap("Always allow", last=True)  # the one for secrets
    phone.key("KEYCODE_BACK")
    phone.see("Lock after")
    walk(phone, "light")
    phone.place("Settings")
    phone.tap("Appearance")
    walk(phone, "dark")
    own_fields(phone, passed)
    everything(phone, passed)
    passkeys(phone, passed)
    moving_in(phone, passed)

    phone.place("Settings")
    phone.tap("Backups")
    phone.tap("Make a backup on this phone")
    phone.see("Backup made.", 60)
    if phone.api >= 34:
        phone.tap("Make a backup somewhere else")
        phone.see("GoreeCloud Vault 2", 30)
        for name in ("SAVE", "Save"):
            if phone.look(name):
                phone.tap(name, last=True)
        phone.see("Backup made, there and on this phone.", 60)
        there = phone.shell("ls /sdcard/Download/GoreeCloud*").strip()
        outside = phone.shell(f"sha256sum '{there}'").split()[0]
        # It is one file with two sealed parts, in this order, after a start of 27 bytes.
        whole = phone.files("cat files/vault/backups/backup-2.db files/vault/backups/codes-2.db | sha256sum").split()[0]
        parts = phone.shell(f"tail -c +28 '{there}' | sha256sum").split()[0]
        passed("a backup can be stored somewhere else", parts == whole and outside != whole)
    phone.key("KEYCODE_BACK")
    phone.add("Weather station", "made-up-owner")
    phone.stop()
    phone.files("cp files/vault/backups/backup-1.db files/vault/chamber.db")
    phone.start()
    phone.open(OTHER)
    phone.see("This is not your latest save", 60)
    phone.picture("old-file")
    phone.tap("Restore this copy")
    phone.see("Restored. The earlier file is kept beside it.", 60)
    passed("an old file is noticed, and can be restored on purpose", not phone.look("Weather station"))

    # The same with everything that Vault ever stored in its folder.
    phone.stop()
    phone.files("cp -r files/vault files/aside")
    passed("its counter is not among its files", "counter" not in phone.files("ls files/vault"))
    phone.start()
    phone.open(OTHER)
    phone.see("Your profile", 60)
    phone.add("Weather station", "made-up-owner")
    phone.stop()
    phone.files("rm -r files/vault && mv files/aside files/vault")
    phone.start()
    phone.open(OTHER)
    phone.see("This is not your latest save", 60)
    phone.tap("Restore this copy")
    phone.see("Restored. The earlier file is kept beside it.", 60)
    passed("putting back the whole folder is noticed too", not phone.look("Weather station"))
    lines = phone.shell("logcat", "-d", "-s", "Vault:W")
    passed("Android's storage for keys always answered", "did not answer" not in lines)

    with_a_finger(phone, passed)

    phone.place("Settings")
    phone.tap("GoreeCloud Labs")
    phone.see("Nothing to try right now")
    passed("Labs has nothing that is on", len(phone.switches()) == 1)
    passed("new ideas are told about at first", phone.switches() == [True])
    phone.tap("Tell me about new ones")
    time.sleep(1)
    passed("and not once somebody wants that", phone.switches() == [False])
    phone.stop()
    phone.start()
    phone.open(OTHER)
    phone.see("Your profile", 60)
    phone.place("Settings")
    phone.tap("GoreeCloud Labs")
    phone.see("Nothing to try right now")
    passed("Vault remembers it", phone.switches() == [False])
    phone.key("KEYCODE_BACK")
    phone.see("Settings")
    phone.tap("Support")
    phone.picture("support")
    phone.key("KEYCODE_BACK")
    phone.see("Settings")
    passed("going back finds a page as far down as it was", phone.look("Appearance"))
    phone.tap("Support")
    phone.tap("Report a problem")
    phone.see("Your report")
    phone.picture("report")
    phone.put_keyboard_away()
    phone.tap("Share the report")
    time.sleep(3)
    front = [line for line in phone.shell("dumpsys", "activity", "activities").splitlines() if "ResumedActivity" in line]
    passed("a report goes to the app that a person chooses", re.search("chooser|resolver", " ".join(front), re.I))
    phone.key("KEYCODE_BACK")

    phone.shell("pm", "clear", APP)
    phone.start()
    phone.stop()
    phone.files('echo "screenshots always" > files/vault/settings.txt; echo "secret-screenshots always" >> files/vault/settings.txt')
    phone.start()
    phone.begin()
    phone.picture("setup-1")
    phone.tap("Passphrase")
    phone.shell("input", "text", "made-up%swords")
    time.sleep(1)
    phone.picture("setup-1-keyboard")
    phone.put_keyboard_away()
    if phone.api >= 34:
        phone.tap("Bring back a backup instead")
        time.sleep(2)
        if not phone.look("GoreeCloud Vault 2"):
            phone.tap("Show roots")
            phone.tap("Downloads")
        phone.tap("GoreeCloud Vault 2")
        phone.see("Open your backup")
        phone.picture("brought")
        phone.open(OTHER)
        # This test already verified the exported container holds both sealed files.
        # A successful paired restore has its own full message, not the older
        # one-file message (which could also mean missing or mismatched codes).
        phone.see("Your vault is back, and so are the codes.", 90)
        phone.logins()
        passed("a new phone opens a backup from the old one", phone.look("Home router"))
        phone.place("TOTP")
        phone.see("Open your codes")
        phone.type("Passphrase", OTHER)
        phone.tap("Open the codes")
        # The export had one, so the backup that was made afterwards has it too.
        phone.see("Tap a code to copy it.", 60)
        passed("the restored codes have their own lock, and the code of the export is there", phone.look("Home router"))
    else:
        phone.stop()
        phone.start()
        phone.paper(PHRASE)
        phone.picture("setup-2")
        phone.tap("I wrote it down")
        phone.picture("setup-3")
    passed("nothing crashed", APP not in phone.shell("logcat", "-d", "-b", "crash"))


def with_a_finger(phone, passed):
    prompt, button = "Open your vault", "Open with your fingerprint"
    phone.place("Settings")
    phone.tap("Lock after")
    phone.tap("Lock after")
    phone.see("15 minutes")
    phone.see("Add a fingerprint in Android's settings first.")
    phone.shell("locksettings", "set-pin", PIN)
    phone.add_finger(1)
    phone.start()
    phone.place("Settings")
    phone.tap("Open with fingerprint")
    phone.see("Every fingerprint on this phone")
    phone.type("Passphrase", PHRASE)
    phone.tap("Turn it on")
    phone.see("That passphrase does not open the vault.", 60)
    phone.picture("finger-turn-on")
    phone.key("KEYCODE_BACK")
    phone.tap("Open with fingerprint")
    phone.type("Passphrase", OTHER)
    phone.tap("Turn it on")
    phone.see("Turn on opening with your fingerprint", 60)
    phone.finger(1)
    phone.see("Your fingerprint opens Vault now.")
    phone.picture("finger-settings")
    print(phone.shell("logcat", "-d", "-s", "Vault:I").splitlines()[-1], flush=True)

    def touched(number=1):
        phone.tap(button)
        phone.see(prompt)
        phone.finger(number)

    def locked():
        phone.lock()
        phone.see(button)

    locked()
    phone.picture("finger-locked")
    touched(2)
    passed("a finger that Android does not know opens nothing", not phone.look("Your profile"))
    phone.finger(1)
    phone.see("Your profile", 60)
    phone.stop()
    phone.start()
    touched()
    phone.see("Your profile", 60)
    passed("a fingerprint opens it, also after Android ended the app")

    locked()
    phone.add_finger(2)
    phone.start()
    phone.tap(button)
    phone.see("The fingerprints on this phone changed")
    phone.picture("finger-changed")
    passed("a fingerprint that was added opens nothing", not phone.look(button))
    phone.open(OTHER)
    phone.see("Your profile", 60)
    phone.place("Settings")
    phone.tap("Open with fingerprint")
    phone.type("Passphrase", OTHER)
    phone.tap("Turn it on")
    phone.see("Turn on opening with your fingerprint", 60)
    phone.finger(2)
    phone.see("Your fingerprint opens Vault now.")

    phone.restart()
    phone.start()
    phone.see("Your vault is locked")
    passed("after a restart it wants the passphrase", not phone.look(button) and phone.look("Passphrase"))
    phone.open(OTHER)
    phone.see("Your profile", 60)
    locked()
    touched()
    phone.see("Your profile", 60)
    passed("and after that a fingerprint is enough again")

    phone.place("Settings")
    phone.tap("Open with fingerprint")
    phone.see("Your fingerprint no longer opens Vault.")
    phone.lock()
    phone.see("Your vault is locked")
    passed("it can be turned off", not phone.look(button))
    phone.open(OTHER)
    phone.see("Your profile", 60)
    phone.shell("locksettings", "clear", "--old", PIN)


def walk(phone, name):
    """Pictures of what is inside, for a person to look at."""
    def back():
        phone.key("KEYCODE_BACK")

    phone.tap("Dashboard", last=True)
    phone.see("Your profile")
    phone.picture(f"{name}-dashboard")
    phone.tap("Open the sidebar")
    phone.see("Lock now")
    phone.picture(f"{name}-sidebar")
    back()
    phone.tap("Your profile")
    phone.see("Your vault")
    phone.picture(f"{name}-profile")
    back()
    phone.logins()
    phone.picture(f"{name}-logins")
    phone.tap("School portal")
    phone.see("The password is hidden")
    phone.picture(f"{name}-login")
    phone.tap("Show")
    phone.see("Hide")
    phone.picture(f"{name}-login-shown")
    back()
    phone.tap("Add something")
    phone.see("Make another")
    phone.picture(f"{name}-new")
    back()
    phone.tap("Generator", last=True)
    phone.see("Another")
    phone.picture(f"{name}-generator")
    phone.tap("Send", last=True)
    phone.see("Sending comes later")
    phone.picture(f"{name}-send")
    phone.place("Types")
    phone.see("Cards")
    phone.picture(f"{name}-types")
    phone.place("Settings")
    phone.see("Lock after")
    phone.picture(f"{name}-settings")
    phone.tap("Screenshots")
    phone.see("Everything in Vault")
    phone.picture(f"{name}-screenshots")
    back()
    phone.tap("Backups")
    phone.see("Make a backup on this phone")
    phone.picture(f"{name}-backups")
    back()
    phone.place("Settings")
    phone.tap("GoreeCloud Labs")
    phone.see("Nothing to try right now")
    phone.picture(f"{name}-labs")
    phone.shell("settings", "put", "system", "font_scale", "1.8")
    time.sleep(2)
    phone.see("Nothing to try right now")
    phone.picture(f"{name}-labs-large")
    back()
    phone.see("Settings")
    back()
    phone.picture(f"{name}-dashboard-large")
    phone.logins()
    phone.tap("School portal")
    phone.tap("Show")
    phone.picture(f"{name}-login-large")
    back()
    phone.shell("settings", "put", "system", "font_scale", "1.0")
    time.sleep(2)
    phone.lock()
    phone.see("Your vault is locked")
    phone.picture(f"{name}-locked")
    phone.open(OTHER)
    phone.see("Your profile", 60)


def own_fields(phone, passed):
    """Fields that a person adds to a login and names."""
    def back():
        phone.key("KEYCODE_BACK")

    # The earlier clipboard-expiry test intentionally left the 15-second setting.
    # Use the supported 60-second setting for the positive paste test, because
    # visiting the list and search through UI automation can take over 15 seconds.
    phone.place("Settings")
    phone.find("15 seconds")
    phone.tap("Clear the clipboard")
    phone.tap("Clear the clipboard")
    phone.find("60 seconds")
    back()
    phone.logins()
    phone.tap("School portal")
    phone.tap("Change")
    phone.tap("Add a field")
    phone.see("What is it called?")
    phone.tap("Add it")
    phone.see("Give the field a name first.")
    phone.type("What is it called?", "Student number")
    phone.type("What is in it?", "000-123")
    phone.tap("Add it")
    phone.find("More about: Student number")
    phone.tap("Add a field")
    phone.tap("PIN")
    passed("a PIN is covered from the start", phone.switches() == [True])
    phone.type("What is in it?", "0042")
    phone.picture("own-add")
    phone.tap("Add it")
    phone.find("More about: PIN")
    passed("a covered field is covered in the form too", "0042" not in phone.said())
    phone.picture("own-form")
    phone.tap("Add a field")
    phone.type("What is it called?", "student number")
    phone.tap("Add it")
    phone.see("This login has a field with this name already.")
    phone.picture("own-twice")
    back()
    phone.tap("More about: PIN")
    phone.picture("own-field")
    phone.tap("Move up")
    phone.see("Moved up.")
    phone.tap("Move up")
    phone.see("It is the first one.")
    phone.type("What is it called?", " for the door")
    phone.tap("Done")
    first = phone.find("More about: PIN for the door")
    passed("a field can be renamed and moved", phone.see("More about: Student number")[1] > first[1])
    phone.tap("Save")
    phone.see("Saved.")
    phone.find("Show: PIN for the door")
    passed("a login covers what somebody wanted covered", "0042" not in phone.said() and "000-123" in phone.said())
    phone.picture("own-login")
    phone.tap("Show: PIN for the door")
    passed("and shows it when somebody wants it", "0042" in phone.said())
    phone.tap("Hide: PIN for the door")
    start = time.monotonic()
    phone.tap("Copy: Student number")
    phone.see("Student number copied. Vault clears the clipboard after 60 seconds.")
    copied = phone.pasted()
    assert copied == "000-123", f"the copied test field did not arrive after {time.monotonic() - start:.0f} seconds"
    passed("a field can be copied")
    phone.tap("School portal")  # pasted() leaves us on the list
    phone.tap("Change")
    phone.tap("More about: Student number")
    phone.tap("Remove this field")
    passed("nothing is gone before somebody saves", not phone.look("More about: Student number"))
    back()
    phone.find("Copy: Student number")
    phone.tap("Change")
    phone.tap("More about: Student number")
    phone.tap("Remove this field")
    phone.tap("Save")
    phone.see("Saved.")
    phone.find("Copy: PIN for the door")
    passed("a field can be removed", not phone.look("Student number"))
    back()
    phone.see("Add something")
    # Restore the setting used by the rest of the suite.
    phone.place("Settings")
    phone.tap("Clear the clipboard")
    phone.find("15 seconds")
    back()
    phone.logins()


def everything(phone, passed):
    """Every kind of item, folders, favorites, hidden items, searching and the generator."""
    def back():
        phone.key("KEYCODE_BACK")

    number = "4111111111111111"  # made up, the kind that shops use for tests
    phone.add_other("Card", "Family card", {"Card number": number, "Valid until": "2027-02"})
    phone.see("Ends with 1111")
    passed("a card number is covered", number not in "".join(phone.said()))
    phone.picture("card")
    phone.tap("Show: Card number")
    passed("and shown when somebody wants it", number in phone.said())
    phone.tap("Favorite")
    phone.see("It is a favorite now.")
    phone.tap("Folders")
    phone.type("New folder", "Money")
    phone.tap("Make the folder")
    phone.see("The folder is made.")
    phone.tap("Money")
    time.sleep(1)
    phone.picture("folders-of-an-item")
    back()
    phone.see("Money")
    back()
    phone.place("Folders")
    phone.tap("Money")
    phone.see("Family card")
    phone.picture("in-a-folder")
    back()
    phone.place("Favorites")
    phone.see("Family card")
    passed("folders and favorites have what was put there")

    phone.tap("Search")
    phone.tap("Cards")
    phone.see("1 thing")
    phone.picture("search")
    phone.tap("Cards")
    phone.type("Search for", "fam")
    phone.see("1 thing")
    passed("searching finds it by name and by kind", phone.look("Family card"))
    back()
    phone.see("Your profile")

    # A Wi-Fi, for the camera of somebody who is there.
    network, password = "Example home", "maple7-river3-cloud8"
    phone.add_other("Wi-Fi", "Home network", {"Network (SSID)": network, "Password": password})
    phone.see("The password is hidden")
    phone.picture("wifi")
    phone.tap("Share this Wi-Fi")
    phone.see("A code that another phone can scan to join")
    phone.see(network)
    passed("a Wi-Fi can be read, scanned and typed", password in "".join(phone.said()))
    phone.picture("share-wifi")
    phone.tap("Copy both")
    phone.see("Name and password copied.")
    phone.tap("Send as a text")
    time.sleep(3)  # Android's own list of apps
    front = [line for line in phone.shell("dumpsys", "activity", "activities").splitlines() if "ResumedActivity" in line]
    passed("it can be sent with an app that a person chooses", re.search("chooser|resolver", " ".join(front), re.I))
    back()
    phone.see("Send as a text")
    back()
    phone.see("The password is hidden")
    back()
    phone.see("Your profile")
    # It closes by itself, unless Vault is set to lock even earlier.
    phone.place("Settings")
    phone.tap("Lock after")
    phone.see("5 minutes")
    phone.place("Types")
    phone.tap("Wi-Fi")
    phone.tap("Home network")
    phone.tap("Share this Wi-Fi")
    phone.see("A code that another phone can scan to join")
    phone.see("The password is hidden", 170)
    passed("the page for sharing closes by itself")
    back()
    phone.see("Copy: Home network")
    back()
    phone.see("Open the sidebar")
    phone.place("Settings")
    phone.tap("Lock after")
    phone.see("15 minutes")
    phone.tap("Lock after")
    phone.see("1 minute")

    phone.logins()
    phone.tap("Town library")
    phone.tap("Hide it")
    phone.see("Hidden. You find it only under Hidden Items.")
    passed("a hidden item is not on the list", not phone.look("Town library"))
    phone.place("Hidden Items")
    phone.see("Is it you?")
    phone.type("Passphrase", PHRASE)
    phone.tap("Show them")
    phone.see("That passphrase does not open the vault.", 60)
    phone.picture("hidden")
    phone.tap("Passphrase")
    phone.shell("input", "keyevent", *["KEYCODE_DEL"] * 40)
    phone.put_keyboard_away()
    phone.type("Passphrase", OTHER)
    phone.tap("Show them")
    phone.see("Town library", 60)
    passed("and is shown again with the passphrase")
    phone.tap("Town library")
    phone.tap("Put it back on the lists")
    phone.logins()
    phone.see("Town library")

    phone.tap("Generator", last=True)
    chips = phone.see("Password")[1]
    for name in ("Passphrase", "PIN", "User name", "Wi-Fi password", "SSH key", "Token"):
        for _ in range(6):
            hit = phone.look(name)
            if hit and hit[0] < phone.wide * 0.93:
                break
            phone.shell("input", "swipe", str(int(phone.wide * 0.8)), str(chips), str(int(phone.wide * 0.4)), str(chips), "300")
            time.sleep(0.6)
        phone.tap(name)
        time.sleep(1)
        phone.picture(f"generator-{name.lower().replace(' ', '-')}")
    phone.tap("Save it in the vault")
    phone.see("Token or API key")
    phone.type("Name", "Made-up token")
    phone.tap("Save")
    phone.see("Saved.")
    passed("what the generator made can be stored")
    back()
    for name, says in (("TOTP", "Open your codes"), ("Collections", "Sharing comes later")):
        phone.place(name)
        phone.see(says)
    phone.tap("Dashboard", last=True)
    phone.picture("dashboard-full")


def passkeys(phone, passed):
    """Several in one login. The vault with six of them is made on this computer, without any key."""
    def back():
        phone.key("KEYCODE_BACK")

    def login(name, user, site):
        phone.logins()
        phone.tap("Add something")
        for field, text in (("Name", name), ("User name", user), ("Website", site)):
            phone.type(field, text)
        phone.tap("Save")
        phone.see("Saved.")

    login("Photo club", "ada", "club.example")
    phone.tap("Add a passkey")
    phone.type("Name of the security key", "Blue key")
    phone.tap("Add the security key")
    phone.see("Added. Vault cannot use or copy its key.")
    phone.find("Passkeys (1)")
    phone.tap("Blue key")
    phone.see("Needs the security key")
    phone.tap("Rename")
    phone.type("Name of the passkey", "2")
    phone.tap("Save")
    phone.see("Saved.")
    named = next(part for part in phone.said() if "Blue key" in part)
    passed("a security key can be written down and renamed", named in ("2Blue key", "Blue key2"))
    passed("it cannot be removed before it is put aside", not phone.look("Remove"))
    phone.tap("Put aside")
    phone.see("Put aside. Vault offers it no more")
    phone.tap("Offer it again")
    phone.see("It is offered again.")
    back()
    phone.see("The password is hidden")
    back()
    phone.see("Add something")
    passed("the list says how many there are", phone.look("1 passkey"))

    login("Photo club on the tablet", "ada", "club.example")
    back()
    phone.tap("Two logins look like one account")
    phone.see("What it will have")
    passed("nothing happens before somebody agrees", phone.look("Make them one"))
    phone.tap("Not now")
    phone.see("Add something")
    phone.tap("Two logins look like one account")
    phone.see("What it will have")
    phone.tap("Make them one")
    phone.see("They are one login now.")
    phone.find("Also for Photo club on the tablet")
    back()
    phone.see("Add something")
    passed("two logins become one", not phone.look("Two logins look like one account"))
    phone.tap("Photo club")
    phone.tap("Remove")
    phone.see("Photo club will be gone for good. Its passkey stays in the vault.")
    phone.tap("Remove")
    phone.see("Add something")
    phone.find("Passkeys without a login")
    phone.tap(named)
    phone.tap("Put aside")
    phone.see("Put aside. Vault offers it no more")
    phone.find("Say which device it belongs to")
    phone.scroll()
    remove = next(node for node in phone.nodes() if "Remove" in (node.get("text"), node.get("content-desc")))
    x1, y1, x2, y2 = map(int, re.findall(r"\d+", remove.get("bounds")))
    middle = str((x1 + x2) // 2), str((y1 + y2) // 2)
    phone.shell("input", "tap", *middle)
    phone.see("Remove the passkey")
    # The question must not push the button away, or something else gets the second tap.
    x, y, *_ = next(hit for hit in [phone.look("Remove")] if hit[2] == "Remove")
    phone.shell("input", "tap", str(x), str(y))
    phone.see("Add something")
    passed("a passkey outlives its login, and goes in three steps", not phone.look("Passkeys without a login"))

    make = HERE.parent / "shared/target/debug/examples/six_passkeys"
    with tempfile.TemporaryDirectory() as there:
        subprocess.run([make, f"{there}/vault"], check=True, timeout=120)
        subprocess.run(["tar", "-cf", f"{there}/six.tar", "-C", there, "vault"], check=True)
        phone.adb("push", f"{there}/six.tar", "/data/local/tmp/six.tar")
    phone.stop()
    phone.files("mv files/vault files/before")
    phone.shell(f"cat /data/local/tmp/six.tar | run-as {APP} sh -c 'cd files && tar xf - && cp before/settings.txt vault/settings.txt'")
    phone.start()
    phone.open(OTHER)
    end = time.time() + 60
    while not phone.look("Your profile"):
        # A phone that keeps its counter outside of the folder does not know this vault.
        if phone.look("Restore this copy"):
            phone.tap("Restore this copy")
        assert time.time() < end, phone.said()
        time.sleep(1)
    for name in ("dark", "light"):
        phone.logins()
        phone.see("6 passkeys")
        phone.picture(f"passkeys-{name}-list")
        phone.tap("GoreeCloud Identity")
        phone.find("Passkeys (6)")
        phone.picture(f"passkeys-{name}-login")
        phone.scroll()
        phone.picture(f"passkeys-{name}-login-end")
        phone.find("Also for this account")
        phone.tap("Android Tablet")
        phone.see("Works on its own device only")
        phone.picture(f"passkeys-{name}-one")
        phone.tap("Move")
        phone.see("Which login is it for?")
        phone.picture(f"passkeys-{name}-move")
        back()
        phone.see("The password is hidden")
        back()
        phone.see("Add something")
        phone.tap("Two logins look like one account")
        phone.see("What it will have")
        phone.picture(f"passkeys-{name}-one-account")
        back()
        phone.place("Settings")
        phone.tap("Appearance")
    phone.stop()
    phone.files("rm -r files/vault && mv files/before files/vault")
    phone.start()
    phone.open(OTHER)
    phone.see("Your profile", 60)


def moving_in(phone, passed):
    """From the export of another password manager to deleting that file. All of it is made up."""
    export = pathlib.Path(__file__).resolve().parents[3] / "core/moving/tests/files/bitwarden.json"
    there = "/sdcard/Download/made-up-export.json"
    phone.adb("push", str(export), there)
    phone.place("Settings")
    phone.tap("Move in from another app")
    phone.see("Where the file comes from")
    phone.picture("move-in")
    if phone.api < 34:  # this one has no app for choosing files
        phone.key("KEYCODE_BACK")
        phone.see("Lock after")
        return

    def choose():
        phone.tap("Choose the file")
        time.sleep(2)
        if not phone.look("made-up-export"):
            phone.tap("Show roots")
            phone.tap("Downloads")
        phone.tap("made-up-export")
        phone.see("What was found", 30)

    choose()
    phone.see("8 things found")
    words = "".join(phone.said())
    passed("an export is shown before it is stored", "made-Up-1!" not in words)
    phone.picture("found")
    phone.scroll()
    if not phone.look("Keep the folders"):  # a busy phone does not scroll as far each time
        phone.scroll()
    phone.see("Keep the folders")
    phone.picture("found-end")
    phone.tap("Cancel")
    phone.see("Where the file comes from")
    choose()
    phone.tap("Bring in 8 things")
    # There is a one-time code in it. Its lock comes before anything is stored.
    phone.see("Open the lock of your codes")
    phone.type("Passphrase", OTHER)
    phone.picture("moving-codes-first")
    phone.tap("Open it and bring in 8 things")
    phone.see("8 things are in your vault", 90)
    phone.see("1 one-time code is at TOTP, behind its own lock.")
    phone.see("made-up-export.json")
    phone.picture("moved")
    phone.tap("Delete the file")
    phone.see("Deleted.")
    phone.picture("moved-and-deleted")
    left = phone.shell("ls", there, ok=False)
    passed("the export can be deleted from inside of Vault", "No such file" in left or not left.strip())
    phone.tap("Look at the vault")
    phone.see("Your profile")
    phone.place("Folders")
    phone.tap("Home")
    passed("what was brought in is in its folder", phone.see("Home router"))
    phone.key("KEYCODE_BACK")


def main(check, *more):
    if os.environ.get("GITHUB_ACTIONS") != "true":
        sys.exit("Only for a throwaway computer: it starts a phone, and removes and overwrites files on it.")
    phone = Phone(int(sys.argv[1]), more)
    try:
        check(phone)
    except Exception:
        phone.picture("failure")
        print("Last tapped:", phone.tapped)
        (phone.pictures / "failure.xml").write_bytes(phone.adb("exec-out", "cat", "/sdcard/ui.xml", binary=True, ok=False))
        (phone.pictures / "failure.txt").write_text(phone.shell("logcat", "-d", "-t", "600", ok=False))
        print(phone.shell("logcat", "-d", "-b", "crash", ok=False)[-3000:])
        raise
    finally:
        phone.close()
    print("The app works on this phone.")


if __name__ == "__main__":
    main(check)
