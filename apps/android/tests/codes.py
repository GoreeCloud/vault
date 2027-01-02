# SPDX-License-Identifier: GPL-3.0-only
"""One-time codes on a phone that does not exist. Usage: codes.py <API level>

The camera of this phone sees a positioned test picture that lies beside this file. As in
`phone.py`: only for a throwaway computer, with made-up accounts and keys.
"""
import base64
import hashlib
import hmac
import pathlib
import re
import shutil
import subprocess
import tempfile
import time

from phone import APK, APP, OTHER, PHRASE, PIN, main

ROOT = pathlib.Path(__file__).resolve().parents[3]
PICTURES = pathlib.Path(__file__).resolve().parent / "pictures-for-the-camera"
SEEN = pathlib.Path(tempfile.mkdtemp()) / "seen.png"
KEY = "JBSWY3DPEHPK3PXPJBSWY3DP"
CLUB = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ"
LINK = f"otpauth://totp/Photo%20club:ada?secret={CLUB}&digits=8"
# Those of core/moving/tests/files/codes.csv.
LIBRARY = "MFRGGZDFMZTWQ2LKMFRGGZDFMZTWQ2LK"
SCHOOL = "JBSWY3DPEHPK3PXPKRSXG5CT"
THIRD = "the third made-up words"


def code(key, at, digits=6, seconds=30):
    """RFC 6238, written down from its text, so that Vault does not check itself."""
    signed = hmac.new(base64.b32decode(key), (at // seconds).to_bytes(8, "big"), hashlib.sha1).digest()
    start = signed[-1] & 15
    return str((int.from_bytes(signed[start:start + 4], "big") & 0x7FFFFFFF) % 10**digits).zfill(digits)


def check(phone):
    broken = []

    def passed(what, good=True):
        assert good, what
        print(f"API {phone.api}: {what}", flush=True)

    def part(run):
        """One part that fails must not hide what the others say."""
        try:
            run()
        except Exception as why:  # everything is said again at the end
            broken.append(f"{run.__name__}: {type(why).__name__}: {why}")
            phone.picture(f"broken-{run.__name__}")
            print("BROKEN", broken[-1][:1500], "Last tapped:", phone.tapped, flush=True)

    def back():
        phone.key("KEYCODE_BACK")

    def again(phrase=PHRASE):
        """From the locked door."""
        phone.stop()
        phone.start()
        phone.see("Your vault is locked")
        if phone.look("Use the passphrase"):
            phone.tap("Use the passphrase")
        phone.open(phrase)
        phone.see("Your profile", 60)

    def codes(phrase=PHRASE):
        """The list, with its lock open."""
        phone.place("TOTP")
        if phone.look("Use the passphrase"):
            phone.tap("Use the passphrase")
        phone.see("Open your codes")
        phone.type("Passphrase", phrase)
        phone.tap("Open the codes")

    def is_right(key, digits=6):
        """The code on the screen is the one of this moment, or of the one before."""
        # Reading the accessibility tree can take several seconds on a busy
        # emulator. If its capture straddles a rollover, sample again inside
        # one 30-second interval rather than guessing which code was shown.
        # A stable sample with the wrong code still fails immediately.
        for _ in range(3):
            before = int(phone.shell("date", "+%s"))
            words = "".join(phone.said()).replace(" ", "")
            after = int(phone.shell("date", "+%s"))
            if before <= after and before // 30 == after // 30:
                return any(code(key, at, digits) in words for at in (after, after - 30))
        raise AssertionError("could not read the code within a single 30-second interval")

    def settled(name, seconds=6):
        """Not in the last seconds of a code, for pictures that can be compared."""
        while int(phone.shell("date", "+%s")) % 30 > 30 - seconds - 5:
            time.sleep(2)
        phone.picture(name)

    phone.shell("mkdir", "-p", "/sdcard/Pictures")
    phone.adb("push", str(PICTURES / "website.png"), "/sdcard/Pictures/website.png")
    phone.shell("content", "call", "--uri", "content://media", "--method", "scan_volume", "--arg", "external_primary", ok=False)
    phone.adb("install", str(APK))
    facts = phone.shell("dumpsys", "package", APP)
    granted = re.search(r"android\.permission\.CAMERA: granted=(\w+)", facts)
    passed("it may not use the camera", not granted or granted[1] == "false")
    phone.start()
    phone.stop()
    phone.files('echo "screenshots always" > files/vault/settings.txt; echo "secret-screenshots always" >> files/vault/settings.txt; echo "lock 15" >> files/vault/settings.txt; echo "clear 60" >> files/vault/settings.txt')
    phone.start()
    phone.begin()
    papers = {PHRASE: phone.paper(PHRASE)}
    phone.check(papers[PHRASE])
    phone.see("Your vault is ready.", 60)
    phone.open()
    phone.through()
    phone.add("Example Mail", "ada@mail.example")
    phone.add("Garden camera", "admin")
    passed("the codes have a file of their own", "codes.db" in phone.files("ls files/vault"))

    def typing():
        phone.place("TOTP")
        phone.see("Open your codes")
        phone.picture("closed-passphrase")
        phone.type("Passphrase", OTHER)
        phone.tap("Open the codes")
        phone.see("That passphrase does not open your codes.", 90)
        phone.tap("Passphrase")
        phone.shell("input", "keyevent", *["KEYCODE_DEL"] * 40)
        phone.put_keyboard_away()
        phone.type("Passphrase", PHRASE)
        phone.tap("Open the codes")
        phone.see("There are no codes yet", 60)
        passed("the codes need the passphrase once more")
        phone.picture("empty")
        phone.tap("Add a code")
        phone.see("Turn on “two-step sign-in”")
        phone.picture("add")
        phone.tap("Type the key")
        phone.see("Only if the website says so")
        phone.type("Service", "Example Bank")
        phone.type("Key from the website", "not a key 1")
        phone.tap("Go on")
        phone.see("That is not a whole key.")
        phone.tap("Key from the website")
        phone.shell("input", "keyevent", *["KEYCODE_DEL"] * 40)
        phone.put_keyboard_away()
        phone.type("Key from the website", "jbsw y3dp ehpk 3pxp jbsw y3dp")
        phone.picture("type")
        phone.tap("Go on")
        phone.see("Is this right?")
        passed("a typed key makes the right code", is_right(KEY))
        back()
        phone.see("Turn on “two-step sign-in”")
        phone.tap("Back")
        phone.see("There are no codes yet")
        passed("nothing is stored before somebody agrees")

    def camera():
        phone.tap("Add a code")
        phone.tap("Scan with the camera")
        # Android 11 uses uppercase labels; newer versions use sentence case.
        # Require both the permission grant and denial options before refusing it.
        end = time.monotonic() + 20
        while True:
            words = phone.said()
            yes = next((word for word in words if word.casefold() == "while using the app"), None)
            no = next((word for word in words if word.casefold() in ("don’t allow", "don't allow", "deny")), None)
            if yes and no:
                break
            assert time.monotonic() < end, f"camera permission dialog did not appear: {words}"
            time.sleep(0.5)
        phone.tap(no)
        phone.see("Vault may not use the camera")
        phone.picture("no-camera")
        phone.shell("pm", "grant", APP, "android.permission.CAMERA")
        phone.start()
        if phone.look("Your vault is locked"):
            phone.open()
            phone.see("Your profile", 60)
            codes()
            phone.tap("Add a code")
        else:
            back()
        phone.tap("Scan with the camera")
        phone.see("Hold the square code in the frame")
        time.sleep(4)
        phone.see("Hold the square code in the frame")
        phone.picture("scan")
        back()
        for name, says in (("wifi", "This is a code for a Wi-Fi"), ("website", "Is this right?")):
            shutil.copy(PICTURES / f"camera-{name}.png", SEEN)
            phone.tap("Scan with the camera")
            phone.see(says, 60)
            if name == "wifi":
                phone.picture("wrong")
                back()
        passed("the camera reads the code of a website, and names another one")
        assert is_right(KEY), phone.said()
        settled("check")
        phone.tap("Keep it")
        phone.see("Now give the website this code")
        assert is_right(KEY), phone.said()
        settled("kept")
        # UI dumps and navigation can consume the default 30-second clipboard window.
        # Use the supported 60-second setting for this synthetic paste check.
        copied_at = int(phone.shell("date", "+%s"))
        phone.tap("Copy the code")
        phone.see("Code copied.")
        phone.tap("Done")
        phone.see("Tap a code to copy it.")
        pasted = phone.pasted()
        now = int(phone.shell("date", "+%s"))
        passed("a copied code can be pasted", pasted in {code(KEY, at) for at in range(copied_at - 30, now + 1)})
        phone.place("TOTP")
        phone.see("Tap a code to copy it.")
        passed("what was scanned is on the list", is_right(KEY))

    def link():
        def arrives(text):
            phone.shell("am", "start", "-W", "-a", "android.intent.action.VIEW", "-d", f"'{text}'", APP)
            time.sleep(1.5)

        phone.stop()
        arrives(LINK)
        phone.see("Your vault is locked")
        phone.see("Open it, and check the new code.")
        phone.picture("locked-with-a-link")
        phone.open()
        phone.see("Open your codes", 60)
        phone.type("Passphrase", PHRASE)
        phone.tap("Open the codes")
        phone.see("Is this right?", 60)
        passed("a link waits for both locks", is_right(CLUB, 8))
        phone.tap("Keep it")
        phone.see("Now give the website this code")
        phone.tap("Done")
        phone.see("Tap a code to copy it.")
        arrives("otpauth://totp/a?secret=1")
        phone.see("Vault cannot use this code")
        phone.picture("unclear")
        phone.tap("Choose another way")
        phone.see("Turn on “two-step sign-in”")
        passed("a broken link does nothing")

    def steady_detail_actions():
        """At 1.8 text scale, the next-code line must not move an action."""
        positions = {}
        end = time.monotonic() + 100
        while len(positions) < 2 and time.monotonic() < end:
            before = int(phone.shell("date", "+%s"))
            nodes = phone.nodes()
            after = int(phone.shell("date", "+%s"))
            if before <= after and before // 30 == after // 30:
                low, high = before % 30, after % 30
                phase = "normal" if high < 25 else "next" if low >= 25 else None
                if phase and phase not in positions:
                    edit = phone.look("Edit code", nodes=nodes)
                    remove = phone.look("Remove code", nodes=nodes)
                    assert edit and remove, f"management actions not visible: {phone.said(nodes)}"
                    positions[phase] = (edit[:2], remove[:2])
            time.sleep(0.15)
        assert set(positions) == {"normal", "next"}, "could not read both countdown phases"
        passed("large text actions stay still when the next code appears",
               positions["normal"] == positions["next"])

    def pictures():
        again()
        phone.logins()
        phone.tap("Example Mail")
        phone.see("Has a lock of its own")
        phone.picture("login-closed")
        phone.tap("Show the one-time code")
        phone.see("Open your codes")
        phone.type("Passphrase", PHRASE)
        phone.tap("Open the codes")
        phone.see("Code of Example Mail", 60)
        passed("a login shows its code", is_right(KEY))
        settled("login-open")
        back()
        for name in ("light", "dark"):
            phone.place("TOTP")
            phone.see("Tap a code to copy it.")
            settled(f"{name}-list")
            phone.tap("Manage code: Example Mail")
            phone.see("One-time code")
            settled(f"{name}-code-detail")
            phone.tap("Edit code")
            phone.see("Service")
            phone.see("Account (optional)")
            phone.picture(f"{name}-code-edit")
            phone.tap("Cancel")
            phone.see("Copy code")
            phone.tap("Remove code")
            phone.see("Remove code?")
            phone.picture(f"{name}-code-remove")
            phone.tap("Cancel")
            phone.see("Copy code")
            back()
            phone.see("Tap a code to copy it.")
            end = time.time() + 45
            while int(phone.shell("date", "+%s")) % 30 != 26 and time.time() < end:
                time.sleep(0.2)
            phone.picture(f"{name}-list-almost-over")
            phone.tap("Add a code")
            phone.picture(f"{name}-add")
            back()
            phone.place("Settings")
            phone.tap("Appearance")
        phone.shell("settings", "put", "system", "font_scale", "1.8")
        time.sleep(2)
        phone.place("TOTP")
        phone.see("Tap a code to copy it.")
        phone.picture("list-large")
        phone.tap("Manage code: Example Mail")
        phone.see("One-time code")
        phone.picture("code-detail-large")
        steady_detail_actions()
        phone.tap("Edit code")
        phone.see("Service")
        phone.see("Account (optional)")
        phone.find("Linked login")
        phone.picture("code-edit-large")
        phone.tap("Cancel")
        phone.tap("Remove code")
        phone.see("Remove code?")
        phone.picture("code-remove-large")
        phone.tap("Cancel")
        back()
        phone.tap("Add a code")
        phone.picture("add-large")
        phone.tap("Type the key")
        phone.scroll()
        phone.scroll()
        phone.picture("type-large")
        phone.shell("settings", "put", "system", "font_scale", "1.0")

    def manage():
        again()
        codes()
        phone.see("Tap a code to copy it.", 60)
        phone.tap("Manage code: Photo club")
        phone.see("Copy code")
        passed("the detail gives the same code", is_right(CLUB, 8))
        phone.tap("Edit code")
        phone.tap("Service")
        phone.shell("input", "keyevent", "KEYCODE_MOVE_END", *["KEYCODE_DEL"] * 40)
        phone.put_keyboard_away()
        phone.type("Service", "Renamed club", check_mask=False)
        phone.tap("Garden camera")
        phone.tap("Save changes")
        phone.see("Tap a code to copy it.", 60)
        phone.tap("Manage code: Renamed club")
        phone.see("Garden camera")
        passed("the new name and login keep the same code", is_right(CLUB, 8))
        phone.tap("Remove code")
        phone.see("Earlier backups may still contain this code.")
        back()
        phone.see("Copy code")
        passed("Back cancels removal", is_right(CLUB, 8))
        phone.tap("Remove code")
        phone.see("Remove code?")
        phone.go_home()
        phone.wait_until_stopped()
        phone.start()
        phone.see("Tap a code to copy it.", 60)
        phone.tap("Manage code: Renamed club")
        phone.see("Copy code")
        passed("leaving Vault cancels confirmation", not phone.look("Remove code?"))
        passed("the detail has no destructive confirmation", not phone.look("Confirm removal of code"))
        phone.tap("Remove code")
        phone.see("Remove code?")
        phone.see("Earlier backups may still contain this code.")
        # Unlike the detail link, only the confirmation button has this
        # accessible name. Never tap a stale coordinate from the old page.
        phone.tap("Confirm removal of code")
        phone.see("Tap a code to copy it.", 60)
        passed("removing one code leaves the other", not phone.look("Manage code: Renamed club") and is_right(KEY))
        phone.logins()
        phone.tap("Garden camera")
        phone.see("Garden camera")
        passed("removing a code does not remove its login", not phone.look("One-time code"))

    def older_vault():
        """A fresh synthetic vault with a login, but no codes or prior code links."""
        # This runs LAST: the app's external counter cannot be rewound by copying
        # back its files. Opening a fresh codes chamber reconciles login links,
        # which may advance the main chamber. Never restore a stale fixture over it.
        phone.shell("pm", "clear", APP)
        phone.start()
        phone.stop()
        phone.files('echo "screenshots always" > files/vault/settings.txt; echo "secret-screenshots always" >> files/vault/settings.txt')
        phone.start()
        phone.begin()
        paper = phone.paper(PHRASE)
        phone.check(paper)
        phone.see("Your vault is ready.", 60)
        phone.open()
        phone.through()
        phone.add("Example Mail", "ada@mail.example")
        phone.stop()
        phone.files("rm files/vault/codes.db")
        again()
        phone.place("TOTP")
        phone.see("There are no codes yet")
        phone.tap("Add a code")
        phone.see("A lock for your codes")
        phone.type("Your passphrase", PHRASE)
        phone.type("The recovery key from your paper", "0000" * 8, check_mask=False)
        phone.tap("Make the lock")
        phone.see("One of the two is not right.", 90)
        phone.tap("The recovery key from your paper")
        phone.shell("input", "keyevent", "KEYCODE_MOVE_END", *["KEYCODE_DEL"] * 40)
        phone.put_keyboard_away()
        phone.type("The recovery key from your paper", paper.lower(), check_mask=False)
        phone.picture("older")
        phone.tap("Make the lock")
        phone.see("Turn on “two-step sign-in”", 90)
        # Reopen without rolling back either the file or its Android counter.
        again()
        phone.logins()
        phone.see("Example Mail")
        codes()
        phone.see("There are no codes yet", 60)
        passed("a vault from before gets a lock for its codes")

    def moving_file():
        """A file of another password manager. Its codes go behind their lock at once."""
        if phone.api < 34:
            return  # this one has no app for choosing files
        phone.adb("push", str(ROOT / "core/moving/tests/files/codes.csv"), "/sdcard/Download/made-up-codes.csv")

        def choose():
            again()
            phone.place("Settings")
            phone.tap("Move in from another app")
            phone.tap("Choose the file")
            time.sleep(2)
            if not phone.look("made-up-codes"):
                phone.tap("Show roots")
                phone.tap("Downloads")
            phone.tap("made-up-codes")
            phone.see("What was found", 30)

        def bring_in(things, pictures=False):
            """A finger if there is one, and otherwise the passphrase."""
            phone.tap(f"Bring in {things} things")
            end = time.time() + 60
            while not phone.look("Show your codes") and not phone.look("Open the lock of your codes"):
                assert time.time() < end, phone.said()
            if not phone.look("Show your codes"):
                phone.type("Passphrase", PHRASE)
                phone.tap(f"Open it and bring in {things} things")
                return
            if pictures:
                back()
                phone.see(f"Touch to bring in {things} things")
                phone.picture("moving-touch")
                back()
                phone.see(f"{things} things found")
                phone.tap(f"Bring in {things} things")
                phone.see("Show your codes", 60)
            phone.finger(1)

        choose()
        # Five logins, three codes, and the one that Vault cannot make.
        phone.see("9 things found")
        phone.picture("moving-found")
        bring_in(9, pictures=True)
        phone.see("9 things are in your vault", 90)
        phone.see("3 one-time codes are at TOTP, behind their own lock.")
        phone.picture("moving-done")
        phone.tap("Look at the vault")
        phone.place("TOTP")
        phone.find("Town library")
        passed("codes of a file go to their place at once", is_right(LIBRARY, 8))
        choose()
        bring_in(3)
        phone.see("Nothing is new. Go back", 90)
        passed("the same file again has nothing new", phone.look("All of it is here already."))
        phone.tap("Nothing is new. Go back")

    def moving_covered():
        """A vault from before, in which such codes lie covered beside their logins."""
        make = ROOT / "apps/shared/target/debug/examples/covered_codes"
        with tempfile.TemporaryDirectory() as there:
            paper = subprocess.run([make, f"{there}/vault"], check=True, timeout=120, capture_output=True, text=True).stdout.strip()
            subprocess.run(["tar", "-cf", f"{there}/covered.tar", "-C", there, "vault"], check=True)
            phone.adb("push", f"{there}/covered.tar", "/data/local/tmp/covered.tar")
        phone.shell("pm", "clear", APP)
        phone.start()
        phone.stop()
        phone.files("rm -r files/vault")
        phone.shell(f"cat /data/local/tmp/covered.tar | run-as {APP} sh -c 'cd files && tar xf -'")
        phone.files('echo "screenshots always" > files/vault/settings.txt; echo "secret-screenshots always" >> files/vault/settings.txt; echo "lock 15" >> files/vault/settings.txt')
        phone.start()
        phone.open()
        end = time.time() + 90
        while not phone.look("3 codes need a lock of their own"):
            # A phone that keeps its counter outside of the folder does not know this
            # vault. The tips come once.
            for button in ("Restore this copy", "No more tips", "Not now"):
                if phone.look(button):
                    phone.tap(button)
                    break
            assert time.time() < end, phone.said()
            time.sleep(1)
        phone.see("3 codes need a lock of their own")
        phone.picture("moving-dashboard")
        phone.tap("3 codes need a lock of their own")
        phone.see("Move these codes to TOTP")
        phone.see("These 3 move")
        words = phone.said()
        passed("codes that lie covered are named and not shown", "parent@mail.example" in words and not any("KRSX" in word.upper() for word in words))
        phone.picture("moving-codes")
        phone.find("Stays covered. Vault cannot make this kind.")
        phone.tap("Move 3 codes")
        phone.see("A lock for your codes")
        back()
        phone.see("These 3 move")
        phone.tap("Move 3 codes")
        phone.type("Your passphrase", PHRASE)
        phone.type("The recovery key from your paper", paper.replace("-", "").lower(), check_mask=False)
        phone.tap("Make the lock")
        phone.see("3 codes are at TOTP now", 90)
        phone.see("Backups from before still have them")
        phone.picture("moving-codes-done")
        phone.tap("See the codes")
        phone.see("Tap a code to copy it.", 60)
        phone.picture("moving-codes-list")
        passed("they make the right codes", is_right(LIBRARY, 8))
        passed("with the names of their logins", is_right(SCHOOL))
        # A restored vault can offer its Search tip on the next opening.
        # Dismiss that specific optional tip, then verify the dashboard and
        # the separate codes lock as before. Do not accept recovery prompts.
        phone.stop()
        phone.start()
        phone.see("Your vault is locked")
        if phone.look("Use the passphrase"):
            phone.tap("Use the passphrase")
        phone.open()
        end = time.time() + 60
        while not phone.look("Your profile"):
            nodes = phone.nodes()
            if phone.look("Look for anything", nodes=nodes) and phone.look("No more tips", nodes=nodes):
                phone.tap("No more tips")
            elif phone.look("Search for", nodes=nodes) and phone.look("Open the sidebar", nodes=nodes):
                phone.place("Dashboard")
            assert time.time() < end, phone.said()
            time.sleep(0.5)
        phone.see("Your profile")
        passed("nothing is left to move", not any("need a lock of their own" in word for word in phone.said()))
        codes()
        phone.see("Tap a code to copy it.", 60)
        passed("moved codes survive reopening both locks", is_right(LIBRARY, 8) and is_right(SCHOOL))

    def old_file():
        again()
        phone.place("Settings")
        phone.tap("Backups")
        phone.tap("Make a backup on this phone")
        phone.see("Backup made.", 60)
        phone.stop()
        phone.files("cp files/vault/codes.db files/earlier.db")
        again()
        codes()
        phone.see("Tap a code to copy it.", 60)
        phone.tap("Add a code")
        phone.tap("Type the key")
        phone.type("Service", "Made up later")
        phone.type("Key from the website", "mfrggzdfmztwq2lk")
        phone.tap("Go on")
        phone.tap("Keep it")
        phone.tap("Done")
        phone.see("Tap a code to copy it.")
        phone.stop()
        phone.files("mv files/earlier.db files/vault/codes.db")
        again()
        codes()
        phone.see("These are not your latest codes", 60)
        phone.picture("old-codes")
        phone.tap("Restore this copy")
        phone.see("Tap a code to copy it.", 60)
        passed("an old file of codes is noticed, and can be restored on purpose", not phone.look("Made up later"))

    def finger():
        phone.shell("locksettings", "set-pin", PIN)
        phone.add_finger(1)
        again()
        phone.place("Settings")
        phone.tap("Open with fingerprint")
        phone.type("Passphrase", PHRASE)
        phone.tap("Turn it on")
        phone.see("Turn on opening with your fingerprint", 60)
        phone.finger(1)
        phone.see("Your fingerprint opens Vault now.")
        phone.lock()
        phone.tap("Open with your fingerprint")
        phone.see("Open your vault")
        phone.finger(1)
        phone.see("Your profile", 60)
        codes()
        phone.see("Touch once more", 60)
        phone.finger(1)
        phone.see("From now on, a touch opens your codes.")
        phone.lock()
        phone.tap("Open with your fingerprint")
        phone.see("Open your vault")
        phone.finger(1)
        phone.see("Your profile", 60)
        phone.place("TOTP")
        phone.see("Touch to see your codes")
        phone.picture("closed")
        phone.tap("Show your codes with your fingerprint")
        phone.see("Show your codes")
        phone.finger(1)
        phone.see("Tap a code to copy it.", 60)
        passed("a second touch opens the codes")
        keys = set(re.findall(r"finger[\w-]*", phone.files("ls files/vault")))
        passed("each has a secret of its own", {"finger", "finger-codes"} <= keys)
        phone.place("Settings")
        phone.tap("Appearance")
        phone.lock()
        phone.tap("Open with your fingerprint")
        phone.finger(1)
        phone.see("Your profile", 60)
        phone.place("TOTP")
        phone.see("Touch to see your codes")
        phone.picture("dark-closed")
        phone.place("Settings")
        phone.tap("Appearance")

    def new_passphrase():
        again()
        phone.place("Settings")
        phone.tap("Passphrase and recovery key")
        phone.see("First open your codes")
        phone.picture("first-open")
        if phone.look("Use the passphrase"):
            phone.tap("Use the passphrase")
        phone.type("Passphrase", PHRASE)
        phone.tap("Open the codes")
        phone.see("Choose a new passphrase", 60)
        papers[THIRD] = phone.paper(THIRD)
        phone.check(papers[THIRD])
        phone.see("Done. From now on only the new passphrase", 90)
        phone.open(THIRD)
        phone.see("Your profile", 60)
        phone.place("TOTP")
        phone.see("Open your codes")
        phone.type("Passphrase", THIRD)
        phone.tap("Open the codes")
        phone.see("Tap a code to copy it.", 60)
        passed("a new passphrase is for both")

    def picture():
        if phone.api < 34:
            return  # this one has no page for choosing pictures
        phrase = THIRD if THIRD in papers else PHRASE
        again(phrase)
        codes(phrase)
        phone.see("Tap a code to copy it.", 60)
        phone.tap("Add a code")
        phone.tap("Choose a picture")
        time.sleep(4)
        phone.picture("picker")
        nodes = phone.nodes()
        hit = next((hit for hit in (phone.look(word, nodes=nodes) for word in ("Photo taken", "Media item", "Photo", "website")) if hit and "Photos" not in hit[2]), None)
        assert hit, phone.said(nodes)
        phone.shell("input", "tap", str(hit[0]), str(hit[1]))
        time.sleep(2)
        for word in ("Done", "Add (1)", "Add"):
            if phone.look(word):
                phone.tap(word, last=True)
                break
        phone.see("Is this right?", 60)
        passed("a chosen picture is read", is_right(KEY))

    def new_phone():
        """A backup is one file, and brings back both."""
        if phone.api < 34:
            return
        phrase = THIRD if THIRD in papers else PHRASE
        again(phrase)
        phone.place("Settings")
        phone.tap("Backups")
        phone.tap("Make a backup somewhere else")
        phone.see("GoreeCloud Vault 2", 30)
        for name in ("SAVE", "Save"):
            if phone.look(name):
                phone.tap(name, last=True)
        phone.see("Backup made, there and on this phone.", 90)
        phone.shell("pm", "clear", APP)
        phone.start()
        phone.stop()
        phone.files('echo "screenshots always" > files/vault/settings.txt; echo "secret-screenshots always" >> files/vault/settings.txt')
        phone.start()
        phone.begin()
        phone.tap("Bring back a backup instead")
        time.sleep(2)
        if not phone.look("GoreeCloud Vault 2"):
            phone.tap("Show roots")
            phone.tap("Downloads")
        phone.tap("GoreeCloud Vault 2")
        phone.see("Open your backup")
        phone.open(phrase)
        phone.see("Your vault is back, and so are the codes.", 90)
        codes(phrase)
        phone.see("Tap a code to copy it.", 60)
        passed("a new phone gets the codes back", is_right(KEY))

    for run in (typing, camera, link, pictures, manage, old_file, finger, moving_file, new_passphrase, picture, new_phone, moving_covered, older_vault):
        part(run)
    crash = phone.shell("logcat", "-d", "-b", "crash")
    if APP in crash:
        broken.append(f"it crashed: {crash[-2500:]}")
    assert not broken, "\n".join(broken)
    passed("nothing crashed")


if __name__ == "__main__":
    shutil.copy(PICTURES / "camera-nothing.png", SEEN)
    main(check, "-camera-back", f"imagefile:{SEEN}")
