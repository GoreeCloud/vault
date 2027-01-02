# SPDX-License-Identifier: GPL-3.0-only
"""Moves in from another password manager, and gives a Wi-Fi to somebody, in the
real window. The file is chosen by `chooser.py`, which plays the desktop.
Made-up data only.

Usage: moving.py <goreecloud-vault>
With VAULT_PICTURES=<folder> it also stores what the window looks like. With
`zbarimg` it reads the code for a Wi-Fi from such a picture, as a camera would.
"""
import datetime
import json
import os
import pathlib
import shutil
import subprocess
import sys
import time

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from desk import Desk, inside  # noqa: E402
from window import characters, clipboard, covered, focused, rows, set_up, settings, through, unlock  # noqa: E402

EXPORTS = HERE.parents[2] / "core/moving/tests/files"
NAME, PASSWORD = "Example home", "maple7.river3.cloud8"


class Chooser:
    """The desktop, while somebody chooses this file, or nothing."""

    def __init__(self, *files):
        self.files = [str(file) for file in files]

    def __enter__(self):
        self.program = subprocess.Popen([sys.executable, "-I", "-B", str(HERE / "chooser.py"), *self.files], stdout=subprocess.PIPE, text=True)
        assert self.program.stdout.readline() == "ready\n"
        return self

    def __exit__(self, *_):
        self.program.terminate()
        self.program.wait(10)


def nothing_came(desk, why):
    desk.sees(why, begins=True)
    desk.sees("Choose the file")
    desk.sees("Where the file comes from")


def move_in(desk, phrase):
    settings(desk, "Your vault")
    desk.press("Move in from another app, Open")
    desk.sees("An export is not protected. Everyone who gets the file can read all of your passwords.")
    desk.picture("70-move-in")

    # Without the part of the desktop that lets somebody choose.
    desk.press("Choose the file")
    nothing_came(desk, "This desktop has no window for choosing a file.")

    folder = desk.home / "Made up downloads"
    folder.mkdir()
    export = folder / "bitwarden export.json"
    # Keep the card outside the 123-day dashboard warning window, whatever
    # day CI runs. Reuse these exact synthetic bytes for the duplicate check.
    fixture = json.loads((EXPORTS / "bitwarden.json").read_text())
    for item in fixture["items"]:
        if item.get("card"):
            item["card"]["expYear"] = str(datetime.date.today().year + 2)
    export_bytes = json.dumps(fixture).encode("utf-8")
    export.write_bytes(export_bytes)
    with Chooser():
        desk.press("Choose the file")
        desk.sees("Choose it in the other window")
        desk.wait(lambda: desk.find("any", "Choose the file"), "nobody can try again")
    with Chooser(folder):
        desk.press("Choose the file")
        nothing_came(desk, "That is not a file.")
    sealed = folder / "sealed.json"
    sealed.write_text('{"encrypted": true, "passwordProtected": true, "data": "made up"}')
    with Chooser(sealed):
        desk.press("Choose the file")
        nothing_came(desk, "This export is protected with a password")
        desk.picture("71-sealed")
    assert sealed.exists() and export.exists()

    with Chooser(export):
        desk.press("Choose the file")
        desk.sees("8 things found")
    desk.sees("From Bitwarden or Vaultwarden")
    desk.sees("Login, 1")
    desk.sees("Good to know")
    secrets = [item["login"]["password"] for item in json.loads(export.read_text())["items"] if not item["deletedDate"] and item.get("login", {}).get("password")]
    assert secrets and not any(secret in line for secret in secrets for line in desk.outline()), "a secret is told"
    desk.picture("72-found")
    # Going back keeps nothing.
    desk.press("Cancel")
    desk.sees("Choose the file")
    desk.press("Dashboard")
    desk.sees("Your vault is empty")

    settings(desk, "Your vault")
    desk.press("Move in from another app, Open")
    with Chooser(export):
        desk.press("Choose the file")
        desk.sees("8 things found")
    desk.press("Keep the folders, Home", "check-box")
    desk.wait(lambda: not desk.has(desk.find("check-box", "Keep the folders, Home"), "CHECKED"), "it cannot be turned off")
    desk.press("Keep the folders, Home", "check-box")
    # There is a one-time code in it, so their lock comes first, and somebody can
    # still go back.
    desk.press("Bring in 8 things")
    first = "Your passphrase, once more"
    desk.sees("Open the lock of your codes")
    desk.sees("The file has 1 one-time code.", begins=True)
    desk.wait(lambda: focused(desk) == first, "the passphrase cannot be typed at once")
    desk.press("Cancel")
    desk.sees("8 things found")
    desk.press("Bring in 8 things")
    desk.wait(lambda: focused(desk) == first, "the passphrase cannot be typed at once")
    desk.type("not the right words")
    desk.key("Return")
    desk.sees("That passphrase does not open your codes.")
    desk.picture("79-codes-first")
    desk.click(*desk.place_of(desk.find("entry text password-text", first)))
    desk.type(phrase)
    desk.press("Open it and bring in 8 things")
    desk.sees("8 things are in your vault")
    desk.sees("1 one-time code is at TOTP, behind its own lock.")
    desk.sees("bitwarden export.json")
    desk.picture("73-moved")
    # Somebody puts another file in its place meanwhile. That one stays.
    export.rename(folder / "aside.json")
    export.write_text("something else")
    desk.press("Delete the file")
    desk.sees("There is another file with this name now", begins=True)
    assert export.read_text() == "something else"
    (folder / "aside.json").rename(export)
    desk.press("Delete the file")
    desk.sees("The file is deleted.")
    assert not export.exists(), "it is still there"
    assert not desk.find("any", "Delete the file")
    desk.picture("74-deleted")
    desk.press("Look at the vault")
    desk.sees("The other 6 in your vault are fine.")
    desk.press("Folders")
    desk.sees("Home")
    desk.press("TOTP")
    desk.sees("Copy the code: Home router, made-up", begins=True)

    # The same file again, with nothing new, and Vault locks while it is open.
    export.write_bytes(export_bytes)
    settings(desk, "Your vault")
    desk.press("Move in from another app, Open")
    with Chooser(export):
        desk.press("Choose the file")
        desk.sees("Nothing is new. Go back")
    desk.sees("7 are here already")
    desk.sees("1 code is at TOTP already")
    desk.press("Lock now")
    desk.sees("Your vault is locked")
    unlock(desk, phrase)
    desk.sees("The other 6 in your vault are fine.")


def give(desk):
    desk.press("Types")
    desk.press("Wi-Fi, 0", begins=True)
    desk.press("Add: Wi-Fi")
    desk.wait(lambda: focused(desk) == "Name", "the name can be typed at once")
    desk.type("Home network")
    for name, text in (("Network (SSID)", NAME), ("Password", PASSWORD)):
        desk.key("Tab")
        desk.wait(lambda: focused(desk) == name, f"the next field is not {name!r}")
        desk.type(text)
    desk.press("Save in your vault")
    desk.sees("Saved.")
    desk.wait(lambda: rows(desk) == [(f"Home network, {NAME}", True)], "it is not on its list")
    desk.picture("75-wifi")
    desk.press("Share this Wi-Fi")
    desk.sees("A code that another phone can scan to join")
    desk.sees(NAME)
    desk.wait(lambda: characters_of(desk) == PASSWORD, "nobody can read the password")
    desk.picture("76-share")
    if shutil.which("zbarimg"):
        shot = desk.shot(desk.home / "share.png")
        read = subprocess.run(["zbarimg", "--quiet", "--raw", str(shot)], capture_output=True, text=True, check=True).stdout.strip()
        assert read == f"WIFI:T:WPA;S:{NAME};P:{PASSWORD};;", read
        print("A camera reads the code.")
    else:
        assert not os.environ.get("CI"), "nothing reads the code"
    for name, says, text in (("Copy the name of the network", "Name copied.", NAME), ("Copy the password", "Password copied.", PASSWORD),
                             ("Copy both as a message", "Name and password copied.", f"Wi-Fi: {NAME}\nPassword: {PASSWORD}")):
        desk.press(name)
        desk.sees(says, begins=True)
        assert clipboard() == text, clipboard()
    # It is a secret, so it is covered whenever another window is in front.
    desk.leave()
    assert covered(desk), "everybody can see it"
    desk.focus()
    desk.press("Back to Home network")
    desk.sees("Changed", begins=True)
    assert not desk.find("any", "A code that another phone can scan to join")

    desk.resize(1080, 680)
    desk.press("Share this Wi-Fi")
    desk.sees("A code that another phone can scan to join")
    desk.picture("77-small-share")
    started = time.monotonic()
    settle = desk.find("push-button button", "Copy both as a message")
    assert desk.edges(settle)[1] < 680, "a part of it is outside"
    desk.wait(lambda: desk.find("any", "The page for sharing closed by itself."), "it stays open", 140)
    assert time.monotonic() - started > 110, "it closed too early"
    desk.sees("Share this Wi-Fi")
    desk.resize(1280, 800)
    settings(desk, "This app")
    desk.press("Appearance, Light")
    desk.press("Types")
    desk.press("Wi-Fi, 1", begins=True)
    desk.press("Share this Wi-Fi")
    desk.sees("A code that another phone can scan to join")
    desk.picture("78-share-dark")
    # Going elsewhere ends it too.
    desk.press("Dashboard")
    desk.sees("The other 7 in your vault are fine.")
    desk.press("Types")
    desk.press("Wi-Fi, 1", begins=True)
    desk.sees("Share this Wi-Fi")


def characters_of(desk):
    """The password, one character after the other."""
    text = "".join(name for name in (node.get_name() for node in desk.all("label")) if len(name) == 1)
    return text if len(text) == len(PASSWORD) else characters(desk)


def main():
    program = str(pathlib.Path(sys.argv[1]).resolve())
    sys.argv[1] = program
    inside()
    desk = Desk(program)
    try:
        phrase, _ = set_up(desk)
        unlock(desk, phrase)
        through(desk)
        move_in(desk, phrase)
        give(desk)
        desk.program.terminate()
        desk.program.wait(10)
        assert "panicked" not in desk.said(), desk.said()
        print("Somebody can move in, and give a Wi-Fi to somebody.")
    finally:
        desk.close()


if __name__ == "__main__":
    main()
