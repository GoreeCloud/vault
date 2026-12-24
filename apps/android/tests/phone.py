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


class Phone:
    def __init__(self, api):
        self.api, self.pictures = api, HERE / f"pictures/{api}"
        self.pictures.mkdir(parents=True, exist_ok=True)
        self.home = tempfile.TemporaryDirectory()
        words = dict(os.environ, ANDROID_AVD_HOME=self.home.name)
        make = [next(SDK.glob("cmdline-tools/*/bin/avdmanager")), "create", "avd", "-n", "vault", "-d", "pixel_5"]
        make += ["-k", f"system-images;android-{api};default;x86_64"]
        subprocess.run(make, input=b"no\n", env=words, check=True, capture_output=True)
        run = [SDK / "emulator/emulator", "-avd", "vault", "-port", "5556", "-no-window", "-no-audio", "-no-boot-anim"]
        run += ["-no-snapshot", "-no-metrics", "-gpu", "software", "-memory", "3072", "-cores", "2"]
        self.log = open(self.pictures / "emulator.txt", "wb")
        self.program = subprocess.Popen(run, env=words, stdout=self.log, stderr=subprocess.STDOUT)
        self.wait_for_start()
        for speed in ("window_animation_scale", "transition_animation_scale", "animator_duration_scale"):
            self.shell("settings", "put", "global", speed, "0")
        # Like on most phones, the keyboard is on the screen.
        self.shell("settings", "put", "secure", "show_ime_with_hard_keyboard", "1")
        self.shell("input", "keyevent", "82")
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
                # On Android 11 this tool cuts off the lowest part of the screen. What
                # is only there has no place, but what it is a part of has one.
                for node in nodes:
                    for part in node:
                        if part.get("bounds") == "[0,0][0,0]":
                            part.set("bounds", node.get("bounds"))
                return nodes
            time.sleep(1)
        raise RuntimeError("nothing can be read on the screen")

    def said(self, nodes=None):
        parts = [part for node in nodes or self.nodes() for part in (node.get("text"), node.get("content-desc"))]
        return [part for part in parts if part]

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
                if hit and (self.high * 0.05 < hit[1] < self.high * 0.86 or now == before and hit[1] < self.high * 0.97):
                    return hit
                # A busy phone can miss a swipe, so one that did nothing is not the end yet.
                still = still + 1 if now == before else 0
                if still == 2:
                    break
                before = now
                self.scroll(down)
        raise AssertionError(f"not found by scrolling: {text!r}. There is: {self.said()}")

    def tap(self, text, last=False):
        x, y, *_ = self.see(text) if last else self.find(text)
        if last:
            x, y, *_ = self.see(text, last=True)
        self.shell("input", "tap", str(x), str(y))
        time.sleep(0.7)

    def hold(self, text):
        x, y, *_ = self.find(text)
        self.shell("input", "swipe", str(x), str(y), str(x), str(y), "900")
        time.sleep(0.7)

    def key(self, name):
        self.shell("input", "keyevent", name)
        time.sleep(1)

    def type(self, field, text):
        self.tap(field)
        self.shell("input", "text", text.replace(" ", "%s"))
        time.sleep(0.5)
        self.put_keyboard_away()

    def put_keyboard_away(self):
        if "mInputShown=true" in self.shell("dumpsys", "input_method"):
            self.key("KEYCODE_BACK")

    def start(self):
        self.shell("am", "start", "-W", "-n", f"{APP}/com.goreecloud.vault.MainActivity")
        time.sleep(1.5)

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
        self.tap("Search passwords")
        self.key("KEYCODE_PASTE")
        self.last = self.nodes()
        text = next(node.get("text") for node in self.last if node.get("class") == "android.widget.EditText")
        self.shell("input", "keyevent", *["KEYCODE_DEL"] * 45)
        time.sleep(1)
        self.put_keyboard_away()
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
        self.tap("Add a password")
        self.type("Name", name)
        self.type("User name", user)
        self.tap("Save")
        self.see("Saved.")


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
    phone.see("Choose your passphrase")
    passed("a new one cannot be photographed", phone.light() < 0.01)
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
    phone.see("There are no passwords yet.", 60)
    passed("setting up and opening work")

    for name, user in [("Home router", "admin"), ("School portal", "parent@mail.example"), ("Town library", "card 000")]:
        phone.add(name, user)
    phone.tap("Home router")
    phone.see("The password is hidden")
    phone.tap("Show")
    secret = max((part for part in phone.said() if " " not in part), key=len)
    passed("a password can be shown", len(secret) == 20)
    phone.key("KEYCODE_BACK")
    phone.see("Search passwords")
    start = time.time()
    phone.hold("Home router")
    phone.see("Password copied.")
    copied = phone.pasted()
    assert copied == secret, f"pasted {copied!r} instead of {secret!r} after {time.time() - start:.0f} seconds"
    passed("holding a row copies its password")
    phone.tap("Got it")
    passed("a tip goes away", not phone.look("Tip: hold"))

    phone.tap("Settings", last=True)
    phone.tap("Clear the clipboard")
    phone.tap("Clear the clipboard")
    phone.see("15 seconds")
    phone.tap("Passwords", last=True)
    phone.hold("Home router")
    phone.see("Password copied. Vault clears the clipboard after 15 seconds.")
    phone.key("KEYCODE_HOME")
    time.sleep(24)
    phone.start()
    phone.see("Search passwords")
    passed("the clipboard is cleared while Vault is not in front", phone.pasted() != secret)

    phone.tap("Settings", last=True)
    phone.tap("Screenshots")
    passed("an open one cannot be photographed", phone.light() < 0.01)
    phone.tap("Allow until Vault locks")
    time.sleep(1)
    passed("it can once somebody allows it", phone.light() > 0.3)
    phone.key("KEYCODE_BACK")
    phone.tap("Passwords", last=True)
    phone.tap("Home router")
    phone.see("The password is hidden")
    passed("a page without a secret on it too", phone.light() > 0.05)
    phone.tap("Show")
    phone.see("Hide")
    passed("but not a password", phone.light() < 0.01)
    phone.key("KEYCODE_BACK")
    phone.tap("Lock")
    phone.see("Your vault is locked")
    phone.open()
    phone.see("Search passwords", 60)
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

    phone.tap("Settings", last=True)
    phone.tap("Screenshots")
    phone.tap("Always allow")
    phone.scroll()
    phone.tap("Always allow", last=True)  # the one for secrets
    phone.key("KEYCODE_BACK")
    phone.see("Lock after")
    walk(phone, "light")
    phone.tap("Settings", last=True)
    phone.tap("Appearance")
    walk(phone, "dark")

    phone.tap("Backups", last=True)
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
        inside = phone.files("sha256sum files/vault/backups/backup-2.db").split()[0]
        passed("a backup can be stored somewhere else", outside == inside)
    phone.tap("Passwords", last=True)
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

    with_a_finger(phone, passed)

    phone.tap("Settings", last=True)
    phone.tap("Support")
    phone.picture("support")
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
    phone.see("Choose your passphrase")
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
        phone.see("Your vault is back.", 90)
        passed("a new phone opens a backup from the old one", phone.look("Home router"))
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
    phone.tap("Settings", last=True)
    phone.tap("Lock after")
    phone.tap("Lock after")
    phone.see("15 minutes")
    phone.see("Add a fingerprint in Android's settings first.")
    phone.shell("locksettings", "set-pin", PIN)
    phone.add_finger(1)
    phone.start()
    phone.tap("Settings", last=True)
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
        phone.tap("Passwords", last=True)
        phone.tap("Lock")
        phone.see(button)

    locked()
    phone.picture("finger-locked")
    touched(2)
    passed("a finger that Android does not know opens nothing", not phone.look("Search passwords"))
    phone.finger(1)
    phone.see("Search passwords", 60)
    phone.stop()
    phone.start()
    touched()
    phone.see("Search passwords", 60)
    passed("a fingerprint opens it, also after Android ended the app")

    locked()
    phone.add_finger(2)
    phone.start()
    phone.tap(button)
    phone.see("The fingerprints on this phone changed")
    phone.picture("finger-changed")
    passed("a fingerprint that was added opens nothing", not phone.look(button))
    phone.open(OTHER)
    phone.see("Search passwords", 60)
    phone.tap("Settings", last=True)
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
    phone.see("Search passwords", 60)
    locked()
    touched()
    phone.see("Search passwords", 60)
    passed("and after that a fingerprint is enough again")

    phone.tap("Settings", last=True)
    phone.tap("Open with fingerprint")
    phone.see("Your fingerprint no longer opens Vault.")
    phone.tap("Passwords", last=True)
    phone.tap("Lock")
    phone.see("Your vault is locked")
    passed("it can be turned off", not phone.look(button))
    phone.open(OTHER)
    phone.see("Search passwords", 60)
    phone.shell("locksettings", "clear", "--old", PIN)


def walk(phone, name):
    """Pictures of what is inside, for a person to look at."""
    phone.tap("Passwords", last=True)
    phone.picture(f"{name}-list")
    phone.tap("School portal")
    phone.see("The password is hidden")
    phone.picture(f"{name}-item")
    phone.tap("Show")
    phone.see("Hide")
    phone.picture(f"{name}-item-shown")
    phone.key("KEYCODE_BACK")
    phone.tap("Add a password")
    phone.see("Make another")
    phone.picture(f"{name}-new")
    phone.key("KEYCODE_BACK")
    phone.tap("Backups", last=True)
    phone.see("Make a backup on this phone")
    phone.picture(f"{name}-backups")
    phone.tap("Settings", last=True)
    phone.see("Lock after")
    phone.picture(f"{name}-settings")
    phone.tap("Screenshots")
    phone.see("Everything in Vault")
    phone.picture(f"{name}-screenshots")
    phone.shell("settings", "put", "system", "font_scale", "1.8")
    time.sleep(2)
    phone.key("KEYCODE_BACK")
    phone.tap("Passwords", last=True)
    phone.picture(f"{name}-list-large")
    phone.tap("School portal")
    phone.tap("Show")
    phone.picture(f"{name}-item-large")
    phone.key("KEYCODE_BACK")
    phone.shell("settings", "put", "system", "font_scale", "1.0")
    time.sleep(2)
    phone.tap("Lock")
    phone.see("Your vault is locked")
    phone.picture(f"{name}-locked")
    phone.open(OTHER)
    phone.see("Search passwords", 60)


if __name__ == "__main__":
    if os.environ.get("GITHUB_ACTIONS") != "true":
        sys.exit("Only for a throwaway computer: it starts a phone, and removes and overwrites files on it.")
    phone = Phone(int(sys.argv[1]))
    try:
        check(phone)
    except Exception:
        phone.picture("failure")
        (phone.pictures / "failure.xml").write_bytes(phone.adb("exec-out", "cat", "/sdcard/ui.xml", binary=True, ok=False))
        (phone.pictures / "failure.txt").write_text(phone.shell("logcat", "-d", "-t", "600", ok=False))
        print(phone.shell("logcat", "-d", "-b", "crash", ok=False)[-3000:])
        raise
    finally:
        phone.close()
    print("The app works on this phone.")
