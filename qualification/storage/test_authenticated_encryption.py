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


    def test_independent_chamber_fixture_keys(self):
        other = Aead(random(Aead.KEY_SIZE))
        other_context = b"synthetic-chamber-2/record-1/revision-1"
        first = self.provider.encrypt(self.message, self.context)
        second = other.encrypt(self.message, other_context)
        self.assertEqual(self.provider.decrypt(first, self.context), self.message)
        self.assertEqual(other.decrypt(second, other_context), self.message)
        with self.assertRaises(CryptoError):
            other.decrypt(first, self.context)
        with self.assertRaises(CryptoError):
            self.provider.decrypt(second, other_context)

    def test_rotated_fixture_rejects_previous_key(self):
        replacement = Aead(random(Aead.KEY_SIZE))
        next_context = b"synthetic-chamber-1/record-1/revision-2"
        old = self.provider.encrypt(self.message, self.context)
        new = replacement.encrypt(self.message, next_context)
        self.assertEqual(replacement.decrypt(new, next_context), self.message)
        with self.assertRaises(CryptoError):
            self.provider.decrypt(new, next_context)
        with self.assertRaises(CryptoError):
            replacement.decrypt(old, self.context)
        # Retaining an old key and ciphertext still permits old-state decryption.
        self.assertEqual(self.provider.decrypt(old, self.context), self.message)

    def test_in_memory_transaction_keeps_fixture_generation_and_payload_together(self):
        replacement = Aead(random(Aead.KEY_SIZE))
        next_context = b"synthetic-chamber-1/record-1/revision-2"
        old = bytes(self.provider.encrypt(self.message, self.context))
        new = bytes(replacement.encrypt(self.message, next_context))
        with contextlib.closing(sqlite3.connect(":memory:")) as db:
            db.execute("CREATE TABLE sample (generation INTEGER CHECK(generation > 0), payload BLOB NOT NULL)")
            db.execute("INSERT INTO sample VALUES (1, ?)", (old,))
            db.commit()
            with self.assertRaises(sqlite3.IntegrityError):
                with db:
                    db.execute("UPDATE sample SET payload=?", (new,))
                    db.execute("UPDATE sample SET generation=0")
            self.assertEqual(db.execute("SELECT generation, payload FROM sample").fetchone(), (1, old))
            with db:
                db.execute("UPDATE sample SET generation=2, payload=?", (new,))
            self.assertEqual(db.execute("SELECT generation, payload FROM sample").fetchone(), (2, new))

    def test_in_memory_snapshot_retains_separate_chamber_ciphertexts(self):
        other = Aead(random(Aead.KEY_SIZE))
        other_context = b"synthetic-chamber-2/record-1/revision-1"
        first = bytes(self.provider.encrypt(self.message, self.context))
        second = bytes(other.encrypt(b"PUBLIC-SECOND-SYNTHETIC-FIXTURE", other_context))
        with contextlib.closing(sqlite3.connect(":memory:")) as db, contextlib.closing(sqlite3.connect(":memory:")) as snapshot:
            db.execute("CREATE TABLE sample (id INTEGER PRIMARY KEY, payload BLOB NOT NULL)")
            db.executemany("INSERT INTO sample VALUES (?, ?)", [(1, first), (2, second)])
            db.commit()
            db.backup(snapshot)
            self.assertEqual(snapshot.execute("PRAGMA integrity_check").fetchone(), ("ok",))
            rows = snapshot.execute("SELECT id, payload FROM sample ORDER BY id").fetchall()
            self.assertEqual(rows, [(1, first), (2, second)])
            self.assertEqual(self.provider.decrypt(rows[0][1], self.context), self.message)
            self.assertEqual(other.decrypt(rows[1][1], other_context), b"PUBLIC-SECOND-SYNTHETIC-FIXTURE")
            with self.assertRaises(CryptoError):
                self.provider.decrypt(rows[1][1], other_context)
            with self.assertRaises(CryptoError):
                other.decrypt(rows[0][1], self.context)


if __name__ == "__main__":
    unittest.main()
