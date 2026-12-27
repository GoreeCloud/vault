# SPDX-License-Identifier: GPL-3.0-only
"""Saves passkeys and signs in with them, on a phone that does not exist.
Usage: websites.py <API level>

The browser and the websites are made up, and nothing goes over a network. What the
website gets is judged by py_webauthn from Duo Labs, which shares no code with Vault.
Only for a throwaway computer. Not a check on a real phone.
"""
import base64
import json
import pathlib
import re
import subprocess
import sys
import tempfile
import time

from webauthn import (
    generate_authentication_options,
    generate_registration_options,
    options_to_json,
    verify_authentication_response,
    verify_registration_response,
)
from webauthn.helpers.structs import (
    AuthenticatorSelectionCriteria,
    PublicKeyCredentialDescriptor,
    ResidentKeyRequirement,
    UserVerificationRequirement,
)

sys.path.insert(0, str(pathlib.Path(__file__).parent))
from phone import APK, APP, HERE, PHRASE, PIN, SDK, main  # noqa: E402

SITE, PAGE = "id.example.org", "https://id.example.org"
KNOWN, STRANGER = "com.goreecloud.vault.madeup.browser", "com.goreecloud.vault.madeup.stranger"
MUST = UserVerificationRequirement.REQUIRED


def apk(who):
    return HERE / f"browser/build/outputs/apk/{who}/debug/browser-{who}-debug.apk"


class Website:
    """Keeps what a website keeps, and believes nothing."""

    def __init__(self, phone):
        self.phone, self.keys = phone, {}

    def ask(self, options, make, who=KNOWN, page=PAGE):
        self.options, self.make, self.page = options, make, page
        text = base64.b64encode(options_to_json(options).encode()).decode()
        self.phone.shell("logcat", "-c")
        words = ["am", "start", "-W", "-n", f"{who}/com.goreecloud.vault.madeup.Browser"]
        words += ["--es", "ask", text, "--ez", "make", str(make).lower()]
        self.phone.shell(*words, *(["--es", "origin", page] if page else []))

    def register(self, user, known=(), **how):
        known = [PublicKeyCredentialDescriptor(id=one) for one in known]
        choose = AuthenticatorSelectionCriteria(resident_key=ResidentKeyRequirement.REQUIRED, user_verification=MUST)
        self.ask(generate_registration_options(
            rp_id=SITE, rp_name="Made up", user_id=user.encode(), user_name=user,
            exclude_credentials=known, authenticator_selection=choose), True, **how)

    def sign_in(self, only=(), **how):
        only = [PublicKeyCredentialDescriptor(id=one) for one in only]
        self.ask(generate_authentication_options(rp_id=SITE, allow_credentials=only, user_verification=MUST), False, **how)

    def told(self, seconds=30):
        """What the page got: an answer, or the name of an error."""
        end = time.time() + seconds
        while time.time() < end:
            lines = self.phone.shell("logcat", "-d", "-v", "raw", "-s", "MadeUp:I").splitlines()
            told = [line for line in lines if line.startswith("TOLD ")]
            if told:
                return json.loads(told[-1][5:])
            time.sleep(1)
        raise AssertionError(f"the website heard nothing. There is: {self.phone.said()}. {lines}")

    def new(self):
        """The website checks a new passkey, and keeps the public key."""
        told = self.told()
        assert "answer" in told, told
        done = verify_registration_response(
            credential=told["answer"], expected_challenge=self.options.challenge, expected_rp_id=SITE,
            expected_origin=self.page, require_user_verification=True)
        self.keys[done.credential_id] = done.credential_public_key
        return done

    def signed(self):
        told = self.told()
        assert "answer" in told, told
        name = base64.urlsafe_b64decode(told["answer"]["id"] + "==")
        return verify_authentication_response(
            credential=told["answer"], expected_challenge=self.options.challenge, expected_rp_id=SITE,
            expected_origin=self.page, credential_public_key=self.keys[name], credential_current_sign_count=0,
            require_user_verification=True)


GO_ON = ("Create", "Continue", "Save", "Sign in", "Next", "Use")


def android(phone, *words):
    """A line or a button of Android's own list, which has other words in each version."""
    end = time.time() + 40
    while True:
        nodes = phone.nodes()
        # Android 14 explains passkeys once before its first list.
        intro = phone.look("Safer with passkeys", nodes=nodes)
        for word in ("Continue",) if intro else words:
            for node in nodes:
                text = node.get("text") or node.get("content-desc") or ""
                # The title of the list begins like its button, but it is a whole sentence.
                if text.lower().startswith(word.lower()) and len(text) < len(word) + 8:
                    x1, y1, x2, y2 = map(int, re.findall(r"-?\d+", node.get("bounds")))
                    phone.shell("input", "tap", str((x1 + x2) // 2), str((y1 + y2) // 2))
                    time.sleep(1.5)
                    if intro:
                        return android(phone, *words)
                    return None
        assert time.time() < end, f"not in Android's list: {words}. There is: {phone.said(nodes)}"
        time.sleep(1)


def check(phone):
    def passed(what, good=True):
        assert good, what
        print(f"API {phone.api}: {what}", flush=True)

    def finger(number=1):
        time.sleep(1)
        phone.finger(number)

    def nothing_offered():
        """Android had nothing to show, and says so to the browser."""
        told = site.told()
        return "NO_CREDENTIAL" in told.get("refused", "") or "NO_CREATE_OPTION" in told.get("refused", "")

    def at_vault(title):
        """Through Android's list to Vault's own sheet, and through the door if it is closed."""
        android(phone, *GO_ON, "Open GoreeCloud Vault")
        end = time.time() + 60
        while not phone.look(title):
            assert time.time() < end, f"Vault did not open. There is: {phone.said()}"
            if phone.look("Your vault is locked"):
                phone.open()
                time.sleep(3)
                if not phone.look(title):  # Android's list again, now with names on it
                    android(phone, *GO_ON)
            time.sleep(1)

    def save(pressed=True):
        phone.tap("Save passkey")
        phone.see("Save the passkey")
        if pressed:
            finger()

    site = Website(phone)
    for file in (APK, apk("known"), apk("stranger")):
        phone.adb("install", str(file))
    phone.start()
    phone.stop()
    phone.files('echo "screenshots always" > files/vault/settings.txt; echo "secret-screenshots always" >> files/vault/settings.txt')
    phone.shell("settings", "put", "global", "device_name", "Made-up%sPhone".replace("%s", "-"))
    phone.start()
    phone.begin()
    key = phone.paper(PHRASE)
    phone.check(key)
    phone.see("Your vault is ready.", 60)
    phone.open()
    phone.through()
    phone.lock()
    phone.see("Your vault is locked")
    service = f"{APP}/com.goreecloud.vault.Websites"
    phone.shell("settings", "put", "secure", "credential_service", service)
    phone.shell("settings", "put", "secure", "credential_service_primary", service)
    phone.key("KEYCODE_HOME")
    time.sleep(3)

    # The first passkey, in a vault that is locked, on a phone without a screen lock.
    site.register("ada")
    time.sleep(4)
    phone.picture("android-new")
    print(phone.said(), flush=True)
    android(phone, *GO_ON)
    phone.see("Your vault is locked")
    phone.picture("locked")
    phone.open()
    phone.see("Save a new passkey", 60)
    phone.see("ada at id.example.org")
    passed("the vault has to be opened first")
    phone.tap("Save passkey")
    phone.see("Give this phone a screen lock")
    passed("nothing is saved on a phone that cannot check anybody")
    phone.shell("locksettings", "set-pin", PIN)
    phone.tap("Save passkey")
    phone.see("Save the passkey")
    phone.picture("android-checks")
    phone.shell("input", "text", PIN)
    phone.key("KEYCODE_ENTER")
    first = site.new()
    passed("a passkey of this phone, checked with the screen lock", first.user_verified and first.credential_device_type == "single_device")
    phone.key("KEYCODE_HOME")
    phone.add_finger(1)

    # Signing in with it, with a finger. A locked vault gives away no name.
    phone.start()
    phone.see("Your profile")
    phone.lock()
    phone.key("KEYCODE_HOME")
    site.sign_in()
    time.sleep(4)
    phone.picture("android-locked")
    words = phone.said()
    print(words, flush=True)
    passed("a locked vault gives away no names", "ada" not in words and any("GoreeCloud Vault" in word for word in words))
    android(phone, "Open GoreeCloud Vault")
    phone.open()
    time.sleep(3)
    phone.picture("android-sign-in")
    print(phone.said(), flush=True)
    android(phone, *GO_ON)
    phone.see("Sign in with a passkey")
    phone.see("Belongs to this phone. Never used")
    phone.picture("sign-in-one")
    phone.tap("Sign in", last=True)
    finger(2)
    passed("a finger that Android does not know signs nothing", not [line for line in phone.shell("logcat", "-d", "-v", "raw", "-s", "MadeUp:I").splitlines() if "answer" in line])
    finger()
    done = site.signed()
    passed("signing in with a finger", done.user_verified and not done.credential_backed_up)

    # A second one, for all devices.
    site.register("ada")
    at_vault("Save a new passkey")
    phone.see("Add to id.example.org")
    phone.see("The one that is there stays as it is")
    phone.picture("save-add")
    phone.tap("All my devices")
    phone.see("It is in your vault and in your backups.")
    for _ in range(4):
        phone.tap("Name")
        phone.shell("input", "keyevent", "KEYCODE_MOVE_END", *["KEYCODE_DEL"] * 30)
        phone.shell("input", "text", "Everywhere")
        time.sleep(1)
        if phone.look("Everywhere"):
            break
        print("the name lost letters. Once more.", flush=True)  # as in type()
    phone.put_keyboard_away()
    phone.see("Everywhere", 5)
    save()
    second = site.new()
    passed("a passkey for all devices", second.credential_device_type == "multi_device")
    site.sign_in()
    at_vault("Sign in with a passkey")
    phone.see("In your vault. Never used")
    phone.picture("sign-in-two")
    phone.tap("Everywhere")
    phone.tap("Sign in", last=True)
    finger()
    passed("and signs in with it", site.signed().credential_id == second.credential_id)

    # Instead of an old one, in dark.
    phone.start()
    phone.place("Settings")
    phone.tap("Appearance")
    phone.key("KEYCODE_HOME")
    site.register("ada")
    at_vault("Save a new passkey")
    phone.tap("Instead of one of them")
    phone.tap("Everywhere")
    phone.picture("save-instead")
    phone.put_keyboard_away()
    save(pressed=False)
    phone.key("KEYCODE_BACK")
    phone.see("Save a new passkey")
    phone.tap("Cancel")
    time.sleep(2)
    print(phone.said(), flush=True)
    phone.picture("cancelled")
    android(phone, *GO_ON)
    phone.see("Save a new passkey")
    phone.tap("Instead of one of them")
    phone.tap("Everywhere")
    save()
    third = site.new()
    passed("cancelling keeps everything as it was, and a new one takes the place of an old one")
    site.sign_in(only=[second.credential_id])
    passed("the old one is not offered any more", nothing_offered())
    site.sign_in(only=[third.credential_id])
    at_vault("Sign in with a passkey")
    phone.picture("sign-in-dark")
    phone.tap("Sign in", last=True)
    finger()
    passed("and the new one works", site.signed().credential_id == third.credential_id)
    site.register("ada", known=[third.credential_id])
    android(phone, *GO_ON)
    passed("a website that knows it gets no second one", "INVALID_STATE" in json.dumps(site.told()).upper() or "InvalidState" in json.dumps(site.told()))

    # Another person at the same website.
    site.register("bob")
    at_vault("Save a new passkey")
    phone.see("bob at id.example.org")
    phone.picture("save-alone")
    save()
    site.new()
    site.sign_in()
    time.sleep(4)
    phone.picture("android-two-accounts")
    print(phone.said(), flush=True)
    android(phone, "bob")
    if not phone.look("Sign in with a passkey"):
        android(phone, *GO_ON)
    phone.see("bob at id.example.org")
    phone.tap("Sign in", last=True)
    finger()
    site.signed()
    passed("each account has a line of its own")

    # Those that get nothing.
    for what, how in [
        ("an app that is no browser", {"page": None}),
        ("a browser that Vault does not know", {"who": STRANGER}),
        ("a page with another address", {"page": "https://id.example.org.evil.example"}),
        ("a page without encryption", {"page": "http://id.example.org"}),
    ]:
        site.sign_in(**how)
        passed(f"{what} is offered nothing", nothing_offered())
    for what, how in [("an app that is no browser", {"page": None}), ("a browser that Vault does not know", {"who": STRANGER})]:
        site.register("eve", **how)
        passed(f"{what} cannot save anything", nothing_offered())
    with tempfile.TemporaryDirectory() as folder:
        keys, copy = pathlib.Path(folder, "keys"), pathlib.Path(folder, "copy.apk")
        make = ["keytool", "-genkeypair", "-keystore", keys, "-storepass", "made-up", "-alias", "a", "-keyalg", "RSA", "-dname", "CN=made up"]
        subprocess.run(make, check=True, capture_output=True)
        sign = [next(SDK.glob("build-tools/36*/apksigner")), "sign", "--ks", keys, "--ks-pass", "pass:made-up", "--out", copy, apk("known")]
        subprocess.run(sign, check=True, capture_output=True)
        phone.adb("uninstall", KNOWN)
        phone.adb("install", str(copy))
    site.sign_in()
    passed("a browser with the right name and a wrong certificate is offered nothing", nothing_offered())
    phone.adb("uninstall", KNOWN)
    phone.adb("install", str(apk("known")))

    # In Vault itself, and removing one with its key.
    phone.start()
    if phone.look("Your vault is locked"):
        phone.open()
    phone.logins()
    phone.picture("logins")
    phone.see("2 passkeys")
    phone.tap("id.example.org")
    phone.see("Passkeys (2)")
    phone.picture("login")
    phone.tap("Everywhere")
    phone.tap("Remove")
    phone.see("Remove the passkey Everywhere from the website first.")
    phone.tap("Remove")
    phone.see("Passkeys (2)")
    lines = phone.shell("logcat", "-d", "-b", "crash")
    passed("nothing crashed", APP not in lines)


if __name__ == "__main__":
    main(check)
