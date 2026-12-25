# SPDX-License-Identifier: GPL-3.0-only
"""Lets two foreign programs that websites use judge Vault's passkeys.

py_webauthn is from Duo Labs and python-fido2 from Yubico. Neither shares code
with Vault or with the other one. This file plays the browser. Everything is
made up: `python3 -B test_websites.py <the example made_up_phone>`
"""

import base64
import json
import subprocess
import sys
import unittest

from fido2.server import Fido2Server, reject_cross_origin
from fido2.webauthn import (
    AttestedCredentialData,
    PublicKeyCredentialRpEntity,
    PublicKeyCredentialUserEntity,
    UserVerificationRequirement,
)
from webauthn import (
    generate_authentication_options,
    generate_registration_options,
    options_to_json,
    verify_authentication_response,
    verify_registration_response,
)
from webauthn.helpers.exceptions import WebAuthnException
from webauthn.helpers.structs import PublicKeyCredentialDescriptor

PHONE = sys.argv.pop()
PAGE = "login.example.org"
SITE = "example.org"
ORIGIN = f"https://{PAGE}"


def text(data):
    return base64.urlsafe_b64encode(data).rstrip(b"=").decode()


def data(value):
    return base64.urlsafe_b64decode(value + "=" * (-len(value) % 4))


def yubico():
    site = PublicKeyCredentialRpEntity(name="Example", id=SITE)
    return Fido2Server(site, verify_top_origin=reject_cross_origin)


class Phone:
    def __init__(self):
        self.program = subprocess.Popen(
            [PHONE], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True
        )

    def close(self):
        self.program.stdin.close()
        self.program.wait(10)
        self.program.stdout.close()

    def ask(self, make, asked, page=PAGE, checked=True, copied=False, bound=False):
        """What the browser does: it adds which page is open."""
        asked = asked if isinstance(asked, str) else json.dumps(asked)
        about = {
            "type": "webauthn.create" if make else "webauthn.get",
            "challenge": json.loads(asked)["challenge"],
            "origin": f"https://{page}",
            "crossOrigin": False,
        }
        request = {
            "make": make,
            "page": page,
            "asked": asked,
            "text": json.dumps(about),
            "checked": checked,
            "copied": copied,
            "bound": bound,
        }
        self.program.stdin.write(json.dumps(request) + "\n")
        self.program.stdin.flush()
        return json.loads(self.program.stdout.readline())


class Websites(unittest.TestCase):
    def setUp(self):
        self.phone = Phone()
        self.addCleanup(self.phone.close)

    def duo_registers(self, name="ada", **how):
        options = generate_registration_options(
            rp_id=SITE, rp_name="Example", user_name=name, user_id=name.encode()
        )
        answer = self.phone.ask(True, options_to_json(options), **how)["answer"]
        result = verify_registration_response(
            credential=answer,
            expected_challenge=options.challenge,
            expected_rp_id=SITE,
            expected_origin=ORIGIN,
            require_user_verification=how.get("checked", True),
        )
        return result, json.loads(answer)

    def duo_signs_in(self, account, change=None, checked=True, **how):
        options = generate_authentication_options(rp_id=SITE)
        answer = self.phone.ask(
            False, options_to_json(options), checked=checked, **how
        )["answer"]
        answer = json.loads(answer)
        if change:
            change(answer["response"])
        result = verify_authentication_response(
            credential=answer,
            expected_challenge=options.challenge,
            expected_rp_id=SITE,
            expected_origin=ORIGIN,
            credential_public_key=account.credential_public_key,
            credential_current_sign_count=account.sign_count,
            require_user_verification=checked,
        )
        return result, answer

    def test_duo_accepts_a_passkey_and_signing_in_with_it(self):
        account, answer = self.duo_registers()
        self.assertEqual(account.credential_id, data(answer["id"]))
        self.assertEqual(account.sign_count, 0)
        self.assertEqual(account.fmt, "none")
        self.assertEqual(account.aaguid, "00000000-0000-0000-0000-000000000000")
        self.assertTrue(account.user_verified)
        self.assertEqual(account.credential_device_type, "multi_device")
        self.assertFalse(account.credential_backed_up)
        for copied in (False, True, True):
            result, answer = self.duo_signs_in(account, copied=copied)
            self.assertTrue(result.user_verified)
            self.assertEqual(result.new_sign_count, 0)
            self.assertEqual(result.credential_backed_up, copied)
            self.assertEqual(data(answer["response"]["userHandle"]), b"ada")

    def test_duo_accepts_a_passkey_that_belongs_to_one_device(self):
        account, _ = self.duo_registers(bound=True)
        self.assertEqual(account.credential_device_type, "single_device")
        self.assertFalse(account.credential_backed_up)
        for copied in (False, True):
            result, _ = self.duo_signs_in(account, bound=True, copied=copied)
            self.assertEqual(result.credential_device_type, "single_device")
            self.assertFalse(result.credential_backed_up)
        # One for each device, all for the same account.
        other, _ = self.duo_registers(bound=True)
        self.assertNotEqual(other.credential_id, account.credential_id)
        self.duo_signs_in(other, bound=True)
        with self.assertRaises(WebAuthnException):
            self.duo_signs_in(account, bound=True)

    def test_yubico_accepts_a_passkey_that_belongs_to_one_device(self):
        server = yubico()
        user = PublicKeyCredentialUserEntity(id=b"fay", name="fay")
        options, state = server.register_begin(user)
        options = dict(options)["publicKey"]
        answer = json.loads(self.phone.ask(True, options, bound=True)["answer"])
        account = server.register_complete(state, answer).credential_data
        options, state = server.authenticate_begin([account])
        options = dict(options)["publicKey"]
        answer = json.loads(self.phone.ask(False, options, bound=True)["answer"])
        found = server.authenticate_complete(state, [account], answer)
        self.assertEqual(found.credential_id, account.credential_id)

    def test_duo_learns_that_nobody_was_checked(self):
        account, _ = self.duo_registers(checked=False)
        self.assertFalse(account.user_verified)
        result, _ = self.duo_signs_in(account, checked=False)
        self.assertFalse(result.user_verified)

    def test_duo_refuses_an_answer_that_was_changed(self):
        account, _ = self.duo_registers()

        def flip(name, at):
            def change(response):
                changed = bytearray(data(response[name]))
                changed[at] ^= 1
                response[name] = text(bytes(changed))

            return change

        # The person, the counter, the signature.
        for name, at in (
            ("authenticatorData", 32),
            ("authenticatorData", 36),
            ("signature", -1),
        ):
            with self.subTest(name=name, at=at), self.assertRaises(WebAuthnException):
                self.duo_signs_in(account, flip(name, at))
        other, _ = self.duo_registers("ben")
        with self.assertRaises(WebAuthnException):
            self.duo_signs_in(account)
        self.duo_signs_in(other)

    def test_a_website_can_ask_for_one_passkey_and_against_a_second_one(self):
        account, _ = self.duo_registers()
        known = [PublicKeyCredentialDescriptor(id=account.credential_id)]
        options = generate_registration_options(
            rp_id=SITE,
            rp_name="Example",
            user_name="ada",
            exclude_credentials=known,
        )
        answer = self.phone.ask(True, options_to_json(options))
        self.assertEqual(answer, {"refused": "InvalidStateError"})
        self.duo_registers("ben")
        options = generate_authentication_options(rp_id=SITE, allow_credentials=known)
        answer = self.phone.ask(False, options_to_json(options))["answer"]
        self.assertEqual(data(json.loads(answer)["id"]), account.credential_id)

    def test_a_fake_website_gets_nothing(self):
        self.duo_registers()
        options = options_to_json(generate_authentication_options(rp_id=SITE))
        for page in ("example.org.evil.example", "evil-example.org"):
            answer = self.phone.ask(False, options, page=page)
            self.assertEqual(answer, {"refused": "SecurityError"})
        own = generate_authentication_options(rp_id="evil-example.org")
        answer = self.phone.ask(False, options_to_json(own), page="evil-example.org")
        self.assertEqual(answer, {"refused": "NotAllowedError"})

    def test_yubico_accepts_a_passkey_and_signing_in_with_it(self):
        server = yubico()
        must = UserVerificationRequirement.REQUIRED
        user = PublicKeyCredentialUserEntity(id=b"cleo", name="cleo")
        options, state = server.register_begin(user, user_verification=must)
        options = dict(options)["publicKey"]
        answer = json.loads(self.phone.ask(True, options)["answer"])
        about = server.register_complete(state, answer)
        self.assertEqual(about.counter, 0)
        account = about.credential_data
        self.assertEqual(account.credential_id, data(answer["id"]))
        # The key is there in two forms. Both have to be the same one.
        key = answer["response"]["publicKey"]
        point = account.public_key[-2] + account.public_key[-3]
        self.assertTrue(data(key).endswith(point))

        options, state = server.authenticate_begin([account], user_verification=must)
        options = dict(options)["publicKey"]
        answer = json.loads(self.phone.ask(False, options)["answer"])
        found = server.authenticate_complete(state, [account], answer)
        self.assertEqual(found.credential_id, account.credential_id)
        # The key of another account does not fit.
        user = PublicKeyCredentialUserEntity(id=b"dora", name="dora")
        options, other = server.register_begin(user, user_verification=must)
        options = dict(options)["publicKey"]
        dora = json.loads(self.phone.ask(True, options)["answer"])
        dora = server.register_complete(other, dora).credential_data
        wrong = AttestedCredentialData.create(
            account.aaguid, account.credential_id, dora.public_key
        )
        with self.assertRaisesRegex(ValueError, "Invalid signature"):
            server.authenticate_complete(state, [wrong], answer)

    def test_a_person_has_to_be_checked_where_that_is_required(self):
        server = yubico()
        user = PublicKeyCredentialUserEntity(id=b"emil", name="emil")
        must = UserVerificationRequirement.REQUIRED
        options, _ = server.register_begin(user, user_verification=must)
        options = dict(options)["publicKey"]
        answer = self.phone.ask(True, options, checked=False)
        self.assertEqual(answer, {"refused": "NotAllowedError"})


if __name__ == "__main__":
    unittest.main()
