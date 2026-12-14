# SPDX-License-Identifier: GPL-3.0-only
"""Local provider qualification only. Fixed synthetic data; no credential API.

Requires separately reviewed, installed PyNaCl and libsodium. No service,
configuration, external data, production keys or custom cryptographic format.
"""
import contextlib
import pathlib
import sqlite3
import tempfile
import unittest

from nacl.exceptions import CryptoError
from nacl.secret import Aead
from nacl.utils import random


class AuthenticatedEncryptionTests(unittest.TestCase):
    def setUp(self):
        self.provider = Aead(random(Aead.KEY_SIZE))
        self.message = b"PUBLIC-SYNTHETIC-FIXTURE-ONLY-0123456789"
        self.context = b"synthetic-chamber-1/record-1/revision-1"

    def test_round_trip(self):
        encrypted = self.provider.encrypt(self.message, self.context)
        self.assertEqual(self.provider.decrypt(encrypted, self.context), self.message)
        self.assertEqual(len(encrypted), len(self.message) + Aead.NONCE_SIZE + Aead.MACBYTES)

    def test_provider_generates_distinct_nonces(self):
        first = self.provider.encrypt(self.message, self.context)
        second = self.provider.encrypt(self.message, self.context)
        self.assertNotEqual(first.nonce, second.nonce)
        self.assertNotEqual(bytes(first), bytes(second))
        self.assertEqual(self.provider.decrypt(first, self.context), self.message)
        self.assertEqual(self.provider.decrypt(second, self.context), self.message)

    def test_unrelated_key_refused(self):
        encrypted = self.provider.encrypt(self.message, self.context)
        unrelated = Aead(random(Aead.KEY_SIZE))
        with self.assertRaises(CryptoError):
            unrelated.decrypt(encrypted, self.context)

    def test_different_contexts_refused(self):
        encrypted = self.provider.encrypt(self.message, self.context)
        for wrong in (b"", b"synthetic-chamber-2/record-1/revision-1",
                      b"synthetic-chamber-1/record-2/revision-1",
                      b"synthetic-chamber-1/record-1/revision-2"):
            with self.subTest(context=wrong), self.assertRaises(CryptoError):
                self.provider.decrypt(encrypted, wrong)

    def test_changed_nonce_ciphertext_and_tag_refused(self):
        encrypted = self.provider.encrypt(self.message, self.context)
        for offset in (0, Aead.NONCE_SIZE, len(encrypted) - 1):
            changed = bytearray(encrypted)
            changed[offset] ^= 1
            with self.subTest(offset=offset), self.assertRaises(CryptoError):
                self.provider.decrypt(bytes(changed), self.context)

    def test_truncation_refused(self):
        encrypted = self.provider.encrypt(self.message, self.context)
        with self.assertRaises(CryptoError):
            self.provider.decrypt(encrypted[:-1], self.context)

    def test_ciphertext_only_disposable_database_reopens(self):
        # Only a public synthetic ciphertext is written; keys stay in memory.
        encrypted = bytes(self.provider.encrypt(self.message, self.context))
        with tempfile.TemporaryDirectory(prefix="vault-encryption-fixture-") as scratch:
            path = pathlib.Path(scratch) / "fixture.sqlite"
            with contextlib.closing(sqlite3.connect(path)) as db:
                db.execute("CREATE TABLE sample (id INTEGER PRIMARY KEY, payload BLOB NOT NULL)")
                db.execute("INSERT INTO sample VALUES (1, ?)", (encrypted,))
                db.commit()
            self.assertNotIn(self.message, path.read_bytes())
            with contextlib.closing(sqlite3.connect(path)) as db:
                self.assertEqual(db.execute("PRAGMA integrity_check").fetchone(), ("ok",))
                stored = db.execute("SELECT payload FROM sample WHERE id=1").fetchone()[0]
                self.assertEqual(stored, encrypted)
                self.assertEqual(self.provider.decrypt(stored, self.context), self.message)

    def test_authenticated_old_state_is_not_freshness_evidence(self):
        old = self.provider.encrypt(self.message, self.context)
        newer = self.provider.encrypt(b"PUBLIC-SECOND-SYNTHETIC-FIXTURE",
                                      b"synthetic-chamber-1/record-1/revision-2")
        self.assertNotEqual(bytes(old), bytes(newer))
        # Authentication alone does not detect replay with the matching old context.
        self.assertEqual(self.provider.decrypt(old, self.context), self.message)


if __name__ == "__main__":
    unittest.main()
