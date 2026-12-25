# SPDX-License-Identifier: GPL-3.0-only
"""Uses the real window as somebody does who cannot see it: with the keyboard
and with what a screen reader is told. Made-up data only.

Usage: window.py <goreecloud-vault>
With VAULT_PICTURES=<folder> it also stores what the window looks like.
"""
import pathlib
import subprocess
import sys
import time

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from desk import Desk, inside  # noqa: E402

PHRASE = "made up words for a test"
NAMES = ["Home router", "Town library", "Water company"]
CLIPBOARD = """
import gi, sys
gi.require_version("Gtk", "3.0"); gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, Gtk
print(Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).wait_for_text() or "", end="")
"""


def clipboard():
    return subprocess.run([sys.executable, "-I", "-c", CLIPBOARD], capture_output=True, text=True, timeout=20, check=True).stdout


def focused(desk):
    names = [node.get_name() for _, node in desk.everything() if desk.has(node, "FOCUSED") and node.get_role_name() not in ("frame", "window")]
    return names[-1] if names else None


def key_groups(desk):
    names = [node.get_name() for node in desk.all("label")]
    groups = [name for name in names if len(name) == 4 and name == name.upper()]
    return groups if len(groups) == 8 else None


def characters(desk):
    """The password, as somebody hears it one character at a time."""
    text = "".join(name for name in (node.get_name() for node in desk.all("label")) if len(name) == 1)
    return text if len(text) == 20 else None


def set_up(desk):
    desk.sees("Choose your passphrase")
    desk.sees("The vault door")
    desk.wait(lambda: focused(desk) == "Passphrase", "the passphrase can be typed at once")
    desk.type("too short")
    desk.key("Return")
    desk.sees("Use at least 15 characters. Spaces count.")
    desk.type(" made up words")
    desk.sees("23 characters. Long enough.")
    desk.picture("1-passphrase")
    desk.key("Return")
    desk.sees("Write this down on paper")
    groups = desk.wait(lambda: key_groups(desk), "the recovery key is not read aloud")
    desk.picture("2-paper")
    desk.key("Return")  # the main button has the focus
    desk.sees("Check your paper")
    assert not any(desk.find("any", group) for group in groups), "the key is still there"
    desk.type(groups[0].lower())
    desk.sees("Right so far, 1 of 8 groups.")
    desk.type("-".join(["", *groups[1:]]).lower())
    desk.sees("It matches.")
    desk.picture("3-check")
    desk.key("Return")
    desk.sees("Your vault is ready. Open it with your passphrase.")
    return "too short made up words", "-".join(groups)


def unlock(desk, phrase):
    desk.wait(lambda: focused(desk) == "Passphrase", "the passphrase can be typed at once")
    desk.type(phrase)
    said = desk.text("Passphrase")
    assert said is None or not any(word in said for word in phrase.split()), f"the passphrase is read aloud: {said}"
    desk.key("Return")


def nobody_looks_in(desk):
    """Another program of the same person, which even started Vault, cannot read its memory."""
    def read(process, name):
        try:
            with open(f"/proc/{process.pid}/{name}", "rb"):
                return True
        except PermissionError:
            return False

    names = ("mem", "maps", "environ")
    usual = subprocess.Popen(["sleep", "60"])
    try:
        assert all(read(usual, name) for name in names), "this computer protects every program, so this proves nothing"
    finally:
        usual.kill()
        usual.wait()
    assert not any(read(desk.program, name) for name in names), "another program can read the memory of Vault"


DOOR, PAPER = "1B2A52", "FFFFFF"  # of `theme.slint`: the cover, and the page by day
COVER = "Covered while you use another window"
EVERYTHING = ["Block as far as possible. Vault is covered whenever another window is in front.", "Always allow. Vault is never covered."]
SECRETS = ["Block as far as possible. Vault is covered while one of them can be on the screen.", "Always allow. They get no cover of their own."]


def covered(desk):
    """Whether a picture of the screen shows nothing but the cover."""
    said = desk.find("any", COVER) is not None
    door, paper = desk.share(DOOR), desk.share(PAPER)
    # The pointer of the mouse has a few white dots.
    assert said == (paper < 0.0001) == (door > 0.9), (said, door, paper)
    return said


def pictures_of_the_screen(desk, name):
    """Somebody takes pictures of the whole screen, with Vault in the background."""
    def choose(row):
        desk.press("Settings")
        desk.press("Screenshots, Choose")
        desk.press(row)
        desk.wait(lambda: desk.has(desk.find("list-item", row), "SELECTED"), f"it is not chosen: {row}")

    desk.press(name + ", made-up-user")
    desk.press("Show the password")
    desk.sees("Hide the password")
    time.sleep(0.5)
    assert not covered(desk)
    before = desk.pixels()
    desk.leave()
    assert covered(desk), "it is not covered from the start"
    desk.picture("17-covered")
    cover = desk.pixels()
    desk.focus()
    time.sleep(0.3)
    assert not covered(desk) and desk.pixels() == before, "it is not as it was"
    desk.leave()
    desk.glance()
    assert covered(desk), "it stays open after a short look"
    desk.focus()
    desk.press("Settings")
    desk.sees("Appearance, Light")
    desk.leave()
    assert desk.pixels() == cover, "the cover tells what is under it"
    desk.focus()
    desk.press("Passwords")
    desk.press(name + ", made-up-user")
    time.sleep(0.5)

    # The click that brings the window back presses nothing.
    remove = desk.place_of(desk.sees("Remove " + name))
    desk.leave()
    desk.click(*remove, first_focus=True)
    assert not covered(desk)
    asked = name + " will be gone for good."
    assert not desk.find("any", asked, begins=True), "a click that nobody could aim did something"
    desk.click(*remove)
    desk.sees(asked, begins=True)

    desk.press("Settings")
    desk.press("Screenshots, Choose")
    desk.sees("Everything in Vault")
    desk.picture("18-screenshots")
    chosen = [row.get_name() for row in desk.all("list item") if desk.has(row, "SELECTED")]
    assert chosen == [EVERYTHING[0], SECRETS[0]], chosen
    choose(EVERYTHING[1])
    desk.leave()
    assert not covered(desk), "nothing secret is there"
    desk.press("Passwords")
    desk.sees("The password is hidden")
    assert not covered(desk)
    # It works at once, also while the window is in the background.
    desk.press("Show the password")
    desk.sees(COVER)
    time.sleep(0.3)
    assert covered(desk)
    choose(SECRETS[1])
    desk.press("Passwords")
    desk.press("Show the password")
    desk.sees("Hide the password")
    time.sleep(0.3)
    assert not covered(desk), "both were allowed"
    desk.focus()
    choose(EVERYTHING[0])
    choose(SECRETS[0])
    desk.press("Back to the settings")
    desk.sees("Appearance, Light")
    desk.press("Passwords")


def main():
    program = str(pathlib.Path(sys.argv[1]).resolve())
    sys.argv[1] = program
    inside()
    desk = Desk(program)
    try:
        phrase, _ = set_up(desk)
        unlock(desk, "certainly not this one")
        desk.sees("That passphrase does not open the vault.")
        desk.picture("4-locked")
        unlock(desk, phrase)
        desk.sees("Your vault is empty")
        desk.picture("5-empty")
        nobody_looks_in(desk)

        for name in NAMES:
            desk.press("Add a password")
            desk.wait(lambda: focused(desk) == "Name", "the name can be typed at once")
            desk.type(name)
            for text in ("made-up-user", "site.example", "A made up note"):
                desk.key("Tab")
                desk.type(text)
            if name == NAMES[-1]:
                desk.picture("6-new-password")
            desk.press("Save in your vault")
            desk.sees("Saved.")
        rows = [(name + ", made-up-user", name == NAMES[-1]) for name in NAMES]
        desk.wait(lambda: [(row.get_name(), desk.has(row, "SELECTED")) for row in desk.all("list item")] == rows, "the list is not as expected")
        desk.picture("7-passwords")

        # The arrow keys go through the list, and the stars stay until somebody asks.
        desk.press(NAMES[1] + ", made-up-user")
        desk.wait(lambda: desk.has(desk.find("list-item", NAMES[1] + ", made-up-user"), "SELECTED"), "the row is not picked")
        desk.sees("The password is hidden")
        desk.press("Show the password")
        desk.sees("Hide the password")
        shown = desk.wait(lambda: characters(desk), "the password is not read aloud")
        desk.picture("8-shown")
        desk.press("Copy the password")
        desk.sees("Password copied. Vault clears the clipboard after 30 seconds.")
        assert clipboard() == shown, "something else is on the clipboard"

        desk.press("Settings")
        desk.press("Clear the clipboard after, 30 seconds")
        desk.press("Clear the clipboard after, 60 seconds")
        desk.sees("Clear the clipboard after, 15 seconds")
        desk.press("Appearance, Light")
        desk.sees("Appearance, Dark")
        desk.picture("9-settings-dark")
        desk.press("Passwords")
        desk.press("Copy the password")
        desk.sees("Password copied. Vault clears the clipboard after 15 seconds.")
        desk.picture("10-passwords-dark")
        assert clipboard() == shown
        time.sleep(16)
        assert clipboard() == "", "the password is still on the clipboard"

        desk.press("Settings")
        desk.press("Appearance, Dark")
        desk.press("Backups")
        desk.press("Make a backup")
        desk.sees("Backup made.")
        desk.picture("11-backups")
        desk.press("Lock now")
        desk.sees("Your vault is locked")
        left = [line for line in desk.outline() if any(name in line for name in NAMES)]
        assert not left, left

        # Somebody puts an old file back.
        folder = desk.home / "data/goreecloud-vault-preview"
        unlock(desk, phrase)
        desk.press("Remove " + NAMES[0])
        desk.press("Remove " + NAMES[0])
        desk.sees("Removed.")
        desk.press("Lock now")
        desk.sees("Your vault is locked")
        (folder / "chamber.db").write_bytes((folder / "backups/backup-1.db").read_bytes())
        unlock(desk, phrase)
        desk.sees("This file is not your latest save")
        desk.picture("12-old-file")
        desk.press("Restore this copy")
        desk.sees("Restored. The earlier file is kept beside it.")

        pictures_of_the_screen(desk, NAMES[1])

        # The smallest window still has room for everything.
        desk.resize(1080, 680)
        desk.press("Show the password")
        desk.sees("Hide the password")
        desk.picture("13-small-passwords")
        print("\n".join(desk.outline()))
        desk.press("Add a password")
        desk.sees("New password")
        desk.picture("14-small-new-password")
        desk.press("Settings")
        desk.sees("Appearance, Light")
        desk.picture("15-small-settings")
        desk.press("Screenshots, Choose")
        desk.sees("Everything in Vault")
        desk.picture("19-small-screenshots")
        desk.press("Lock now")
        desk.sees("Your vault is locked")
        desk.press("Use the recovery key")
        desk.picture("16-small-locked")

        unnamed = [line for line in desk.outline() if line.strip().startswith(("push button ''", "button ''", "entry ''", "check box ''"))]
        assert not unnamed, unnamed
        desk.program.terminate()
        desk.program.wait(10)
        assert "panicked" not in desk.said(), desk.said()
        print("The window works with the keyboard and a screen reader's view of it.")
    finally:
        desk.close()


if __name__ == "__main__":
    main()
