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

    def ask(self, options, make, how="browser", who=KNOWN, page=PAGE):
        self.options, self.make, self.page = options, make, page
        text = base64.b64encode(options_to_json(options).encode()).decode()
        self.phone.shell("logcat", "-c")
        words = ["am", "start", "-W", "-n", f"{who}/com.goreecloud.vault.madeup.Browser"]
        words += ["--es", "ask", text, "--ez", "make", str(make).lower(), "--es", "origin", page, "--es", "how", how]
        self.phone.shell(*words)
        if how == "page":
            self.phone.see("Made-up website")
            time.sleep(1)
            self.phone.tap("Go on")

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


def tap_android(phone, *words):
    """A button of Android's own list, which has other words in each version."""
    end = time.time() + 40
    while True:
        nodes = phone.nodes()
        for word in words:
            hit = phone.look(word, last=True, nodes=nodes)
            if hit and hit[2].lower().startswith(word.lower()):
                phone.shell("input", "tap", str(hit[0]), str(hit[1]))
                time.sleep(1.5)
                return
        assert time.time() < end, f"not in Android's list: {words}. There is: {phone.said()}"
        time.sleep(1)


def check(phone):
    def passed(what, good=True):
        assert good, what
        print(f"API {phone.api}: {what}", flush=True)

    site = Website(phone)
    for file in (APK, apk("known"), apk("stranger")):
        phone.adb("install", str(file))
    phone.start()
    phone.stop()
    phone.files('echo "screenshots always" > files/vault/settings.txt; echo "secret-screenshots always" >> files/vault/settings.txt')
    phone.start()
    key = phone.paper(PHRASE)
    phone.check(key)
    phone.see("Your vault is ready.", 60)
    service = f"{APP}/com.goreecloud.vault.Websites"
    phone.shell("settings", "put", "secure", "credential_service", service)
    phone.shell("settings", "put", "secure", "credential_service_primary", service)
    phone.key("KEYCODE_HOME")
    time.sleep(3)

    site.register("ada")
    phone.picture("android-list-new")
    print(phone.said(), flush=True)
    tap_android(phone, "Create", "Continue", "Save", "Next")
    phone.see("Your vault is locked")
    passed("the vault has to be opened first")
    phone.picture("locked-over-the-website")
    phone.open()
    phone.see("Save a new passkey", 60)
    phone.tap("Save passkey")
    phone.see("Give this phone a screen lock")
    passed("a phone without a screen lock cannot check anybody")
    phone.shell("locksettings", "set-pin", PIN)
    phone.tap("Save passkey")
    phone.see("For id.example.org")
    phone.picture("android-checks")
    print(phone.said(), flush=True)


if __name__ == "__main__":
    main(check)
