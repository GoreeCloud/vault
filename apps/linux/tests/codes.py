# SPDX-License-Identifier: GPL-3.0-only
"""One-time codes in the real window: their lock, adding one in each way, changing
and removing it, and the code on its login. Made-up data only.

Usage: codes.py <goreecloud-vault>
With VAULT_PICTURES=<folder> it also stores what the window looks like.
"""
import base64
import hmac
import pathlib
import shutil
import struct
import subprocess
import sys
import time

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from desk import Desk, inside  # noqa: E402
from moving import Chooser  # noqa: E402
from window import clipboard, covered, focused, rows, set_up, settings, through, unlock  # noqa: E402

WEBSITES = HERE.parents[1] / "android/tests/pictures-for-the-camera"
MAIL = "JBSWY3DPEHPK3PXPJBSWY3DP"  # what the square code in website.png says
CLUB = "KRSXG5CTMVRXEZLUKRSXG5CT"
# Those of core/moving/tests/files/codes.csv.
LIBRARY = "MFRGGZDFMZTWQ2LKMFRGGZDFMZTWQ2LK"
SCHOOL = "JBSWY3DPEHPK3PXPKRSXG5CT"
DOOR = "That passphrase does not open your codes."
COPIED = """
import gi, sys
gi.require_version("Gtk", "3.0"); gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, GdkPixbuf, Gtk
clipboard = Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD)
what, text = sys.argv[1:]
if what == "picture":
    clipboard.set_image(GdkPixbuf.Pixbuf.new_from_file(text))
else:
    clipboard.set_text(text, -1)
print("ready", flush=True)
Gtk.main()
"""


class Copied:
    """Another program, from which somebody copied this."""

    def __init__(self, what, text):
        self.words = [what, str(text)]

    def __enter__(self):
        self.program = subprocess.Popen([sys.executable, "-I", "-c", COPIED, *self.words], stdout=subprocess.PIPE, text=True)
        assert self.program.stdout.readline() == "ready\n"

    def __exit__(self, *_):
        self.program.terminate()
        self.program.wait(10)


def made(key, at, digits=6, seconds=30, way="sha1"):
    """What another program makes of this key."""
    mac = hmac.digest(base64.b32decode(key + "=" * (-len(key) % 8)), struct.pack(">Q", int(at) // seconds), way)
    start = mac[-1] & 15
    return str((struct.unpack(">I", mac[start:start + 4])[0] & 0x7FFFFFFF) % 10**digits).zfill(digits)


def shown(desk, begins):
    """The digits that somebody hears."""
    node = desk.sees(begins, begins=True)
    said = node.get_name()[len(begins):].split(". About")[0]
    return said.replace(" ", "")


def right(desk, begins, key, **how):
    def same():
        now = time.time()
        return shown(desk, begins) in (made(key, now, **how), made(key, now - 1, **how))
    desk.wait(same, "it is another code")


def label(desk, key, **how):
    """The same where the code is all that is said."""
    def there():
        now = time.time()
        codes = {" ".join(made(key, at, **how)) for at in (now, now - 1)}
        return any((node.get_name() or "").startswith(tuple(codes)) for node in desk.all("label"))
    desk.wait(there, "the code is not there")


def field(desk, name):
    node = desk.wait(lambda: desk.find("entry text password-text", name), f"there is no field {name!r}")
    desk.click(*desk.place_of(node))
    desk.wait(lambda: focused(desk) == name, f"{name!r} cannot be typed into")


def chosen(desk):
    return [name for name, on in rows(desk) if on]


def login(desk, name, user):
    desk.press("Logins")
    time.sleep(0.5)  # what is pressed while the page changes can be lost
    desk.press("Add a login")
    desk.wait(lambda: focused(desk) == "Name", "the name can be typed at once")
    desk.type(name)
    desk.key("Tab")
    desk.type(user)
    desk.press("Save in your vault")
    desk.sees("Saved.")


def no_secret(desk, *keys):
    """A screen reader and the errors never get a key."""
    lines = desk.outline() + [desk.said()]
    assert not any(key in line for key in keys for line in lines), "a key is told"


def lock_of_their_own(desk, phrase):
    desk.press("TOTP")
    desk.sees("Open your codes")
    desk.wait(lambda: focused(desk) == "Your passphrase, once more", "the passphrase cannot be typed at once")
    desk.picture("90-codes-shut")
    desk.type("certainly not this one")
    desk.key("Return")
    desk.sees(DOOR)
    # Both get the new passphrase, so Vault leads here first.
    settings(desk, "Security")
    desk.press("Passphrase and recovery key, Change", begins=True)
    desk.sees("Open your codes first. They get the new passphrase too.")
    desk.sees("Open your codes")
    desk.wait(lambda: focused(desk) == "Your passphrase, once more", "the passphrase cannot be typed at once")
    desk.type(phrase)
    desk.key("Return")
    desk.sees("There are no codes yet")
    desk.picture("91-codes-empty")


def nothing_found(desk, why):
    desk.sees(why)
    desk.sees("Turn on “two-step sign-in” on the website. It then shows a square code, and a key to type.")


def add(desk):
    desk.press("Add a code")
    desk.sees("Add a code")
    desk.picture("92-codes-add")
    choose = "Choose a picture, A screenshot or a photo of the square code. Vault sees only that file."
    paste = "Paste what you copied, A picture of the square code, or its link. Vault looks only when you click here."
    desk.press(choose)
    nothing_found(desk, "This desktop has no window for choosing a file. Copy the picture, or type the key.")
    with Chooser():
        desk.press(choose)
        desk.sees("Looking for the square code")
        desk.wait(lambda: not desk.find("any", "Looking for the square code"), "it goes on looking")
    for name, why in (("nothing.png", "Vault found no square code in that picture, or more than one."),
                      ("../codes.py", "Vault cannot read that picture. Choose a PNG or JPEG file.")):
        with Chooser(WEBSITES / name):
            desk.press(choose)
            nothing_found(desk, why)
    with Chooser(WEBSITES / "wifi.png"):
        desk.press(choose)
        desk.sees("This is a code for a Wi-Fi")
    desk.picture("93-codes-wrong")
    assert not any("maple7" in line for line in desk.outline()), "the password of the Wi-Fi is told"
    desk.press("Choose another way")

    # Somebody goes elsewhere while the desktop still shows its window.
    with Chooser(WEBSITES / "website.png"):
        desk.press(choose)
        desk.press("Dashboard")
        time.sleep(1.5)
        desk.press("TOTP")
        desk.sees("There are no codes yet")
        desk.press("Add a code")
        desk.press(choose)
        desk.sees("Is this right?")
    desk.sees("Example Mail")
    label(desk, MAIL)
    # The login that is like it is offered. A person has the last word.
    assert chosen(desk) == ["Example Mail. ada@mail.example"], rows(desk)
    desk.picture("94-codes-found")
    no_secret(desk, MAIL)
    desk.press("Cancel")
    desk.sees("There are no codes yet")

    desk.press("Add a code")
    with Copied("picture", WEBSITES / "website.png"):
        desk.press(paste)
        desk.sees("Is this right?")
    desk.press("Keep it")
    desk.sees("Now give the website this code")
    label(desk, MAIL)
    desk.picture("95-codes-kept")
    desk.press("Copy the code")
    desk.sees("Code copied. Vault clears the clipboard after 30 seconds.")
    now = time.time()
    assert clipboard() in (made(MAIL, now), made(MAIL, now - 3)), clipboard()
    desk.press("Done")
    right(desk, "Copy the code: Example Mail, ada@mail.example. ", MAIL)

    # The same one again, by its link, and then something that is no link.
    desk.press("Add a code")
    with Copied("text", f"  otpauth://totp/Example%20Mail:ada?secret={MAIL}\n"):
        desk.press(paste)
        desk.sees("Is this right?")
    desk.press("Keep it")
    desk.sees("You have this code already.")
    desk.press("Back to Add a code")
    with Copied("text", "a shopping list"):
        desk.press(paste)
        desk.sees("This is a code for something else")
    desk.press("Type the key")
    desk.sees("Only if the website says so")
    desk.wait(lambda: focused(desk) == "Service", "the service cannot be typed at once")
    desk.press("Go on")
    desk.sees("That is not a whole key.", begins=True)
    desk.type("Photo club")
    field(desk, "Key from the website")
    desk.type("not a key")
    desk.key("Return")
    desk.wait(lambda: desk.find("any", "Type the key") and not desk.find("any", "Is this right?"), "a wrong key is taken")
    desk.picture("96-codes-type")
    desk.press("Cancel")
    desk.press("Type the key, If there is no square code.")
    desk.wait(lambda: focused(desk) == "Service", "the service cannot be typed at once")
    desk.type("Photo club")
    field(desk, "Key from the website")
    desk.type(" ".join(CLUB[at:at + 4].lower() for at in range(0, len(CLUB), 4)))
    desk.press("Digits, 8", "list-item")
    desk.press("Function, SHA-256", "list-item")
    desk.key("Return") if focused(desk) == "Key from the website" else desk.press("Go on")
    desk.sees("Is this right?")
    label(desk, CLUB, digits=8, way="sha256")
    assert chosen(desk) == ["No login. It stands by itself"], rows(desk)
    desk.press("Keep it")
    desk.press("Done")
    right(desk, "Copy the code: Photo club. ", CLUB, digits=8, way="sha256")
    desk.picture("97-codes-list")


def time_goes_by(desk):
    """The code changes by itself, and whoever uses the keyboard keeps their place."""
    name = "Copy the code: Example Mail, ada@mail.example. "
    for _ in range(40):
        if (focused(desk) or "").startswith(name):
            break
        desk.key("Tab")
    assert (focused(desk) or "").startswith(name), "the keyboard does not reach the code"
    before = shown(desk, name)
    desk.wait(lambda: shown(desk, name) != before, "the code stays", 40)
    right(desk, name, MAIL)
    assert (focused(desk) or "").startswith(name), "the keyboard lost its place"
    desk.key("Return")
    desk.sees("Code copied. Vault clears the clipboard after 30 seconds.")
    desk.picture("98-codes-copied")


def on_a_login(desk, phrase):
    desk.press("Lock now")
    desk.sees("Your vault is locked")
    left = [line for line in desk.outline() if "Example Mail" in line or "About" in line]
    assert not left, left
    unlock(desk, phrase)
    desk.press("Logins")
    desk.press("Example Mail, ada@mail.example", "list-item")
    desk.sees("Has a lock of its own")
    desk.picture("99-login-shut")
    desk.press("Show the one-time code")
    desk.wait(lambda: focused(desk) == "Your passphrase, once more", "the passphrase cannot be typed at once")
    desk.type(phrase)
    desk.key("Return")
    # Back to where somebody came from.
    desk.sees("The password is hidden")
    label(desk, MAIL)
    desk.picture("100-login-open")
    desk.press("Copy the one-time code")
    desk.sees("Code copied. Vault clears the clipboard after 30 seconds.")
    desk.press("Town library, made-up-user", "list-item")
    desk.wait(lambda: not desk.find("any", "Copy the one-time code"), "another login has the code")
    desk.press("Example Mail, ada@mail.example", "list-item")
    desk.press("Manage code: Example Mail, ada@mail.example")
    desk.sees("Edit code")


def change(desk):
    desk.sees("Linked login")
    label(desk, MAIL)
    desk.picture("101-code")
    desk.press("Edit code")
    desk.wait(lambda: focused(desk) == "Service", "the service cannot be typed at once")
    desk.picture("102-code-edit")
    desk.type("Example Mail and more")
    desk.press("Cancel")
    desk.sees("Remove code")
    assert not desk.find("any", "Example Mail and more"), "cancelling changed it"
    desk.press("Edit code")
    desk.wait(lambda: desk.text("Service") == "Example Mail", "what was cancelled is still there")
    desk.type("Example Mail and more")
    field(desk, "Find a login")
    desk.type("library")
    desk.wait(lambda: len(rows(desk)) == 2, f"it does not find one login: {rows(desk)}")
    row = rows(desk)[0][0]
    assert row.startswith("Town library"), row
    desk.press(row, "list-item")
    desk.press("Save changes")
    desk.sees("Code saved.")
    right(desk, "Copy the code: Example Mail and more, ada@mail.example. ", MAIL)
    desk.press("Manage code: Example Mail and more, ada@mail.example")
    desk.press("Open the login Town library")
    desk.sees("The password is hidden")
    label(desk, MAIL)


def remove(desk):
    desk.press("TOTP")
    manage = "Manage code: Photo club"
    desk.press(manage)
    desk.press("Remove code")
    desk.sees("This removes the code from Vault. It does not turn off two-step sign-in at the website.")
    desk.sees("Earlier backups may still contain this code.")
    desk.wait(lambda: focused(desk) == "Cancel", "Return would remove it")
    desk.picture("103-code-remove")
    desk.key("Return")
    desk.sees("Edit code")
    # Nobody comes back to the question by mistake.
    desk.press("Remove code")
    desk.sees("Remove code?")
    desk.leave()
    assert covered(desk), "everybody can see the code"
    desk.focus()
    desk.sees("Edit code")
    assert not desk.find("any", "Confirm removal of code"), "the question is still there"
    desk.press("Remove code")
    desk.press("Confirm removal of code")
    desk.sees("Code removed. Your password is unchanged.")
    desk.wait(lambda: not desk.find("any", manage), "it is still there")
    desk.sees("Copy the code: Example Mail and more", begins=True)


def small_and_dark(desk):
    settings(desk, "This app")
    desk.press("Appearance, Light")
    desk.press("TOTP")
    desk.picture("104-codes-list-dark")
    desk.press("Manage code: Example Mail and more, ada@mail.example")
    desk.sees("Edit code")
    desk.picture("105-code-dark")
    desk.press("Remove code")
    desk.sees("Remove code?")
    desk.picture("106-code-remove-dark")
    desk.press("Cancel")
    desk.resize(1080, 680)
    desk.press("Edit code")
    desk.sees("The key and code settings stay the same.")
    desk.picture("107-small-edit-dark")
    desk.press("Cancel")
    settings(desk, "This app")
    desk.press("Appearance, Dark")
    desk.press("TOTP")
    desk.press("Add a code")
    desk.sees("Type the key, If there is no square code.")
    desk.picture("108-small-add")
    with Chooser(WEBSITES / "website.png"):
        desk.press("Choose a picture", begins=True)
        desk.sees("Is this right?")
    desk.picture("109-small-found")
    keep, other = (desk.edges(desk.find(*what))[1] for what in (("push-button button", "Keep it"), ("list-item", None)))
    assert keep < 680 and other < 680, "a part of it is outside"
    desk.press("Back to Add a code")
    desk.press("Type the key, If there is no square code.")
    desk.sees("Only if the website says so")
    desk.picture("110-small-type")
    assert desk.edges(desk.find("push-button button", "Go on"))[1] < 680, "the button is outside"
    desk.press("TOTP")
    desk.sees("Copy the code: Example Mail and more", begins=True)
    desk.picture("111-small-list")
    desk.resize(1280, 800)


def recovery_codes(desk):
    desk.press("Add a code")
    desk.press("Type the key, If there is no square code.")
    desk.wait(lambda: focused(desk) == "Service", "the service cannot be typed at once")
    desk.type("Swimming")
    field(desk, "Key from the website")
    desk.type(CLUB)
    desk.key("Return")
    desk.press("Keep it")
    desk.press("Keep the recovery codes too, Most websites show some now. Each works once.")
    desk.sees("New recovery codes")
    desk.press("Cancel")
    desk.press("TOTP")
    desk.sees("Copy the code: Swimming", begins=True)


def old_file(desk, phrase):
    """Somebody puts an old file of the codes back. Vault asks, and goes on with none."""
    folder = desk.home / "data/goreecloud-vault-preview"
    settings(desk, "Your vault")
    desk.press("Backups, Open")
    desk.press("Make a backup")
    desk.sees("Backup made.")
    desk.press("TOTP")
    desk.press("Manage code: Swimming")
    desk.press("Remove code")
    desk.press("Confirm removal of code")
    desk.sees("Code removed. Your password is unchanged.")
    desk.press("Lock now")
    desk.sees("Your vault is locked")
    backup = sorted((folder / "backups").glob("*codes*"))[-1]
    (folder / "codes.db").write_bytes(backup.read_bytes())
    unlock(desk, phrase)
    desk.press("TOTP")
    desk.wait(lambda: focused(desk) == "Your passphrase, once more", "the passphrase cannot be typed at once")
    desk.type(phrase)
    desk.key("Return")
    desk.sees("These are not your latest codes")
    assert rows(desk), "there is nothing to choose"
    desk.picture("112-codes-old")
    desk.press("Restore this copy")
    desk.sees("Copy the code: Example Mail and more", begins=True)
    desk.sees("Restored. The earlier file is kept beside it.")


def older_vault(desk, phrase, paper):
    """A vault that was made before there were codes gets the second lock."""
    folder = desk.home / "data/goreecloud-vault-preview"
    desk.press("Lock now")
    desk.sees("Your vault is locked")
    for file in [folder / "codes.db", *folder.glob("restored-codes*"), *(folder / "backups").glob("*codes*")]:
        file.unlink(missing_ok=True)
    unlock(desk, phrase)
    desk.press("TOTP")
    desk.sees("There are no codes yet")
    desk.press("Add a code")
    desk.sees("A lock for your codes")
    desk.wait(lambda: focused(desk) == "Your passphrase", "the passphrase cannot be typed at once")
    desk.picture("113-codes-older")
    desk.type(phrase)
    desk.key("Tab")
    desk.wait(lambda: focused(desk) == "The recovery key from your paper", "the key cannot be typed next")
    desk.type("wrong")
    desk.key("Return")
    time.sleep(2)
    desk.sees("A lock for your codes")
    for _ in "wrong":
        desk.key("BackSpace")
    desk.type(paper)
    desk.key("Return")
    desk.sees("Choose a picture", begins=True)
    no_secret(desk, MAIL, CLUB, paper)


def moving_in(desk):
    """Codes that lie covered since before, and the same accounts in a file."""
    phrase = "made-up words for a test"
    maker = HERE.parents[1] / "shared/target/debug/examples/covered_codes"
    old = desk.home / "covered"
    paper = subprocess.run([maker, old], check=True, capture_output=True, text=True).stdout.strip()
    folder = desk.home / "data/goreecloud-vault-preview"
    desk.program.terminate()
    desk.program.wait(10)
    for name in ("chamber.db", "codes.db", "counter.txt", "backups"):
        shutil.rmtree(folder / name, ignore_errors=True) if (folder / name).is_dir() else (folder / name).unlink(missing_ok=True)
        if (old / name).exists():
            shutil.move(old / name, folder / name)
    desk.start()
    unlock(desk, phrase)
    look = "3 codes need a lock of their own, Covered beside your passwords"
    desk.sees(look)
    desk.picture("120-moving-dashboard")
    desk.press(look)
    desk.sees("Move these codes to TOTP")
    desk.sees("These 3 move")
    desk.sees("School portal, parent@mail.example")
    desk.sees("Stays covered. Vault cannot make this kind.")
    no_secret(desk, LIBRARY, SCHOOL)
    desk.picture("121-moving-codes")
    desk.press("Not now")
    desk.press(look)
    desk.press("Move 3 codes")
    desk.sees("A lock for your codes")
    desk.press("Back to Codes")
    desk.sees("These 3 move")
    desk.press("Move 3 codes")
    desk.wait(lambda: focused(desk) == "Your passphrase", "the passphrase cannot be typed at once")
    desk.type(phrase)
    desk.key("Tab")
    desk.type(paper)
    desk.key("Return")
    desk.sees("3 codes are at TOTP now")
    desk.sees("Backups from before still have them beside the passwords. Make a new one.")
    desk.picture("122-moving-done")
    desk.press("See the codes")
    right(desk, "Copy the code: Town library, card 000-000. ", LIBRARY, digits=8)
    right(desk, "Copy the code: School portal, parent@mail.example. ", SCHOOL)
    desk.picture("123-moving-list")
    desk.press("Dashboard")
    # The previous accessibility tree is disposed while the dashboard opens.
    # A vanished node is not proof that the migration offer has gone away:
    # wait for a complete fresh tree with the dashboard present and no offer.
    def moved_from_dashboard():
        names = []
        on_dashboard = False
        for _, node in desk.everything():
            name = node.get_name()
            names.append(name)
            if name == "Dashboard" and node.get_role_name() == "page tab":
                on_dashboard = desk.has(node, "SELECTED")
        return on_dashboard and "6 things in your vault." in names and "Changed lately" in names and look not in names
    desk.wait(moved_from_dashboard, "they can move once more, or the dashboard did not open")
    desk.press("Logins")
    desk.press("Town library, card 000-000")
    label(desk, LIBRARY, digits=8)

    # Nobody has to open them for a file while they are open. All of it is here.
    def choose(title):
        settings(desk, "Your vault")
        desk.press("Move in from another app, Open")
        with Chooser(HERE.parents[2] / "core/moving/tests/files/codes.csv"):
            desk.press("Choose the file")
            desk.sees(title)
    choose("Nothing is new. Go back")
    desk.sees("3 codes are at TOTP already")
    desk.press("Lock now")
    unlock(desk, phrase)
    choose("Bring in 3 things")
    desk.picture("124-moving-found")
    settings(desk, "This app")
    desk.press("Appearance, Light")
    desk.resize(1080, 680)
    choose("Bring in 3 things")
    desk.picture("125-moving-found-dark")
    desk.press("Bring in 3 things")
    desk.wait(lambda: focused(desk) == "Your passphrase, once more", "the passphrase cannot be typed at once")
    desk.picture("126-moving-first-dark")
    desk.type(phrase)
    desk.key("Return")
    desk.sees("All of it is here already.")
    desk.press("Nothing is new. Go back")
    desk.resize(1280, 800)


def main():
    program = str(pathlib.Path(sys.argv[1]).resolve())
    sys.argv[1] = program
    inside()
    desk = Desk(program)
    try:
        phrase, paper = set_up(desk)
        unlock(desk, phrase)
        through(desk)
        login(desk, "Town library", "made-up-user")
        login(desk, "Example Mail", "ada@mail.example")
        login(desk, "Water company", "made-up-user")
        lock_of_their_own(desk, phrase)
        add(desk)
        time_goes_by(desk)
        on_a_login(desk, phrase)
        change(desk)
        remove(desk)
        small_and_dark(desk)
        recovery_codes(desk)
        old_file(desk, phrase)
        older_vault(desk, phrase, paper)
        moving_in(desk)
        unnamed = [line for line in desk.outline() if line.strip().startswith(("push button ''", "button ''", "entry ''", "check box ''"))]
        assert not unnamed, unnamed
        desk.program.terminate()
        desk.program.wait(10)
        assert "panicked" not in desk.said(), desk.said()
        print("One-time codes work in the window, behind a lock of their own.")
    finally:
        desk.close()


if __name__ == "__main__":
    main()
