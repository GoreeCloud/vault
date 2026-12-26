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


def begin(desk, picture=None):
    desk.sees("A vault of your own")
    desk.sees("Three bolts lock it. Then come three choices that you can skip")
    desk.wait(lambda: focused(desk) == "Begin", "it cannot begin at once")
    if picture:
        desk.picture(picture)
    desk.key("Return")


def set_up(desk, again=False):
    if again:
        # The welcome was read before. Somebody goes back to it.
        desk.sees("Choose your passphrase")
        desk.key("Escape")
    begin(desk, None if again else "20-welcome")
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


def restart(desk, phrase):
    desk.program.terminate()
    desk.program.wait(10)
    desk.start()
    unlock(desk, phrase)


def through(desk):
    """Past the choices and the tips, without wanting anything."""
    desk.sees("When should it lock?")
    desk.press("Not now")
    desk.sees("Who may look at it?")
    desk.press("Not now")
    desk.press("Start with an empty vault. Look around first")
    desk.press("Go to my vault")
    desk.press("No more tips")
    desk.wait(lambda: not desk.find("any", "Got it"), "the tips do not end")


def rows(desk):
    return [(row.get_name(), desk.has(row, "SELECTED")) for row in desk.all("list item")]


def take(desk, row):
    """Choose it, and wait until it is told: what is pressed at that moment can be lost."""
    desk.press(row)
    desk.wait(lambda: desk.has(desk.find("list-item", row), "SELECTED"), f"it is not chosen: {row}")
    time.sleep(0.2)


def step_back(desk):
    """The buttons of both pages have the same names, so wait until the others are gone."""
    desk.key("Escape")
    time.sleep(0.7)


def no_tip(desk, seconds=1.0):
    time.sleep(seconds)
    assert not desk.find("any", "Got it"), "there is a tip"


def choices(desk, phrase):
    """Somebody uses the choices, is interrupted, and goes back and forth."""
    desk.sees("Make it yours, 1 of 3")
    desk.wait(lambda: focused(desk) == "Go on", "it cannot go on at once")
    assert [on for _, on in rows(desk)] == [False, True, False], rows(desk)
    desk.picture("21-lock")
    take(desk, "After 1 minute. For a room where others come by.")
    desk.press("Not now")
    desk.sees("Make it yours, 2 of 3")
    desk.sees("Always show it. For showing Vault to somebody, for example. A password stays covered.")
    desk.picture("22-cover")
    step_back(desk)
    desk.sees("When should it lock?")
    assert [on for _, on in rows(desk)] == [False, True, False], "what was not taken is chosen"
    take(desk, "After 15 minutes. Only where nobody else can reach the computer.")
    desk.press("Go on")
    desk.sees("Who may look at it?")
    restart(desk, phrase)
    desk.sees("Who may look at it?")
    take(desk, "Always show it. For showing Vault to somebody, for example. A password stays covered.")
    desk.press("Go on")
    desk.sees("What goes in first?")
    desk.sees("Make it yours, 3 of 3")
    desk.leave()
    assert not desk.find("any", COVER) and desk.share(DOOR) < 0.5, "the choice does nothing"
    desk.focus()
    time.sleep(0.4)
    desk.picture("23-first")
    desk.press("Add one password. A name, a user name and a password that Vault makes")
    desk.wait(lambda: focused(desk) == "Name", "the form is not there")
    desk.type("School portal")
    desk.press("Save in your vault")
    desk.sees("It is yours now")
    for said in ("Checked", "After 15 minutes", "Shown", "None yet"):
        desk.sees(said)
    desk.picture("24-done")
    restart(desk, phrase)
    desk.sees("It is yours now")
    desk.press("Look at the setup again")
    desk.sees("Your vault and your passphrase stay as they are")
    desk.picture("25-welcome-again")
    desk.press("Begin")
    desk.sees("Make it yours, 1 of 2")
    assert [on for _, on in rows(desk)] == [False, False, True], "it does not show what is so"
    take(desk, "After 5 minutes. Fits most desks.")
    desk.press("Go on")
    take(desk, "Cover it when I use another window. A picture then shows only the closed door.")
    desk.press("Go on")
    # Something is in the vault, so nothing has to go in first.
    desk.sees("It is yours now")
    desk.sees("After 5 minutes")
    desk.sees("Covered")
    desk.press("Go to my vault")


def whole(desk, width=1280, height=800):
    """Everything about a tip is in the window, and close together."""
    places = [desk.place_of(desk.sees(name)) for name in ("Got it", "No more tips")]
    first = next(node for node in desk.all("label") if node.get_name().startswith("Tip "))
    places.append(desk.place_of(first))
    assert all(20 < x < width - 20 and 20 < y < height - 20 for x, y in places), places
    assert places[0][1] - places[2][1] < 260, places


def tips(desk, phrase):
    desk.sees("Look for anything")
    whole(desk)
    desk.wait(lambda: focused(desk) == "Got it", "the tip cannot be read at once")
    desk.picture("26-tip-search")
    for name in ("No more tips", "Got it"):
        desk.key("Tab")
        desk.wait(lambda: focused(desk) == name, "the keyboard goes behind the tip")
    # A click beside the button does nothing. The button itself works.
    desk.click(700, 700)
    desk.sees("Look for anything")
    x, y = desk.place_of(desk.find("entry text", "Search passwords"))
    desk.click(x, y)
    desk.wait(lambda: focused(desk) == "Search passwords" or desk.find("any", "Copy without looking"), "the button under the tip does nothing")
    desk.sees("Copy without looking")
    desk.sees("One click copies the password, even while it is hidden. After 30 seconds Vault clears it again.")
    whole(desk)
    desk.picture("27-tip-copy")
    desk.leave()
    assert covered(desk), "a tip is not covered"
    desk.focus()
    desk.sees("Copy without looking")
    time.sleep(0.4)
    before = time.monotonic()
    desk.click(*desk.place_of(desk.find("push-button button", "Copy the password")))
    desk.sees("Password copied. Vault clears the clipboard after 30 seconds.")
    assert clipboard() == "" or len(clipboard()) == 20
    desk.sees("Going away?")
    assert time.monotonic() - before > 4, "the tip comes before somebody can read that"
    desk.sees("Lock it with one click. If you forget, Vault locks by itself after 5 minutes.")
    whole(desk)
    desk.picture("28-tip-lock")
    restart(desk, phrase)
    desk.sees("Going away?")
    desk.click(*desk.place_of(desk.find("push-button button", "Lock now")))
    desk.sees("Your vault is locked")
    unlock(desk, phrase)
    desk.sees("School portal")
    no_tip(desk)

    # Again, from the page for support.
    desk.press("Settings")
    desk.press("Support, Open")
    desk.sees("Go through the setup again, Begin")
    desk.picture("29-support")
    desk.press("Report a problem, Copy the address")
    desk.sees("Address copied.")
    assert clipboard() == "https://github.com/GoreeCloud/vault/issues", clipboard()
    desk.press("Show the tips again, Show")
    desk.sees("The tips are back.")
    desk.press("Back to the settings")
    desk.sees("Appearance, Light")
    desk.press("Appearance, Light")
    desk.sees("Appearance, Dark")
    desk.press("Passwords")
    desk.sees("Look for anything")
    step_back(desk)
    desk.sees("Copy without looking")
    desk.picture("30-tip-copy-dark")
    # Another size: the tip finds its button again.
    desk.resize(1080, 680)
    desk.sees("Copy without looking")
    whole(desk, 1080, 680)
    desk.picture("31-small-tip")
    desk.press("Got it")
    desk.sees("Going away?")
    whole(desk, 1080, 680)
    desk.picture("32-small-tip-lock")
    desk.press("No more tips")
    no_tip(desk)
    desk.press("Settings")
    desk.press("Support, Open")
    desk.picture("33-small-support-dark")
    desk.press("Go through the setup again, Begin")
    desk.picture("34-small-welcome")
    desk.press("Begin")
    desk.sees("When should it lock?")
    desk.press("Not now")
    desk.sees("Who may look at it?")
    desk.picture("35-small-cover-dark")
    desk.resize(1280, 800)
    desk.picture("36-cover-dark")
    desk.press("Not now")
    desk.picture("37-done-dark")
    desk.press("Go to my vault")
    desk.press("Settings")
    desk.press("Appearance, Dark")
    desk.sees("Appearance, Light")
    desk.press("Passwords")
    no_tip(desk)
    folder = desk.home / "data/goreecloud-vault-preview"
    assert (folder / "guide.txt").read_text() == "step 0\ntip 3\nbegun true\n", "it stores something else"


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
        # A whole vault only for the beginning, and then a new one.
        phrase, _ = set_up(desk)
        unlock(desk, phrase)
        choices(desk, phrase)
        tips(desk, phrase)
        desk.program.terminate()
        desk.program.wait(10)
        folder = desk.home / "data/goreecloud-vault-preview"
        folder.rename(desk.home / "first")
        desk.start()
        begin(desk)
        desk.sees("Choose your passphrase")
        desk.program.terminate()
        desk.program.wait(10)
        desk.start()

        phrase, _ = set_up(desk, again=True)
        unlock(desk, "certainly not this one")
        desk.sees("That passphrase does not open the vault.")
        desk.picture("4-locked")
        unlock(desk, phrase)
        through(desk)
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
        expected = [(name + ", made-up-user", name == NAMES[-1]) for name in NAMES]
        desk.wait(lambda: rows(desk) == expected, "the list is not as expected")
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
