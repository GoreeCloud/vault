# SPDX-License-Identifier: GPL-3.0-only
"""Synthetic-only tests; never print generated values."""
import base64
import contextlib
import hashlib
import io
import itertools
import pickle
import string
import unittest
from unittest.mock import patch
import local_generator as g

WORDS = b"\n".join("".join(chars).encode("ascii") for chars in itertools.islice(itertools.product(string.ascii_lowercase, repeat=3), 2048)) + b"\n"
PIN = hashlib.sha256(WORDS).hexdigest()

class GeneratorTests(unittest.TestCase):
    def test_password_default_and_class_coverage(self):
        value = g.password().reveal()
        self.assertTrue(len(value) == 24 and all(any(c in group for c in value) for group in (string.ascii_lowercase, string.ascii_uppercase, string.digits, string.punctuation)))

    def test_password_exclusions(self):
        value = g.password(32, symbols=False, exclude="O0Il1").reveal()
        self.assertTrue(len(value) == 32 and all(c in string.ascii_letters + string.digits and c not in "O0Il1" for c in value))

    def test_password_bounds_and_exact_types(self):
        for length in (11, 257, True, 12.0):
            with self.assertRaisesRegex(g.GenerationError, "^invalid_length$"):
                g.password(length)
        self.assertTrue(len(g.password(12).reveal()) == 12)
        self.assertTrue(len(g.password(256).reveal()) == 256)

    def test_impossible_policies_refused_before_entropy(self):
        with patch.object(g.secrets, "choice") as entropy:
            for options in (
                {"lower": False, "upper": False, "digits": False, "symbols": False},
                {"lower": 1},
                {"exclude": string.ascii_lowercase},
                {"exclude": "\n"},
                {"exclude": "123456789", "lower": False, "upper": False, "symbols": False},
            ):
                with self.assertRaises(g.GenerationError):
                    g.password(**options)
            entropy.assert_not_called()

    def test_rejection_budget_is_bounded(self):
        with patch.object(g.secrets, "choice", return_value="a") as entropy:
            with self.assertRaisesRegex(g.GenerationError, "^generation_budget_exhausted$"):
                g.password(12)
            self.assertEqual(entropy.call_count, 128 * 12)

    def test_pin_bounds_and_leading_zero(self):
        with patch.object(g.secrets, "choice", return_value="0"):
            self.assertTrue(g.pin(4).reveal() == "0000")
        for length in (4, 6, 12):
            value = g.pin(length).reveal()
            self.assertTrue(len(value) == length and all(c in string.digits for c in value))
        for length in (3, 13, True):
            with self.assertRaises(g.GenerationError):
                g.pin(length)

    def test_random_secret_encodings(self):
        for size in (16, 32, 64):
            h = g.random_secret(size, encoding="hex").reveal()
            u = g.random_secret(size).reveal()
            self.assertTrue(len(bytes.fromhex(h)) == size)
            self.assertTrue("=" not in u and len(base64.urlsafe_b64decode(u + "=" * (-len(u) % 4))) == size)

    def test_invalid_random_requests_before_entropy(self):
        with patch.object(g.secrets, "token_bytes") as entropy:
            for size in (15, 65, True):
                with self.assertRaises(g.GenerationError):
                    g.random_secret(size)
            with self.assertRaises(g.GenerationError):
                g.random_secret(encoding="external-provider")
            entropy.assert_not_called()

    def test_passphrase_exact_pin_and_membership(self):
        value = g.passphrase(WORDS, PIN, word_count=6, separator="_").reveal()
        words = value.split("_")
        self.assertTrue(len(words) == 6 and all(word.encode("ascii") in WORDS.splitlines() for word in words))

    def test_passphrase_independent_sampling_with_replacement(self):
        with patch.object(g.secrets, "choice", side_effect=lambda population: population[0]) as entropy:
            value = g.passphrase(WORDS, PIN, word_count=4).reveal()
            self.assertTrue(value == "aaa-aaa-aaa-aaa")
            self.assertEqual(entropy.call_count, 4)

    def test_wordlist_tampering_and_invalid_lists(self):
        with patch.object(g.secrets, "choice") as entropy:
            with self.assertRaisesRegex(g.GenerationError, "^wordlist_pin_mismatch$"):
                g.passphrase(WORDS + b"zzz\n", PIN)
            for data in (b"aaa\n", WORDS + b"aaa\n", WORDS + b"BAD\n"):
                with self.assertRaisesRegex(g.GenerationError, "^invalid_wordlist$"):
                    g.passphrase(data, hashlib.sha256(data).hexdigest())
            with self.assertRaises(g.GenerationError):
                g.passphrase(WORDS, "not-a-pin")
            entropy.assert_not_called()

    def test_passphrase_policy_refusal(self):
        for count in (3, 13, True):
            with self.assertRaises(g.GenerationError):
                g.passphrase(WORDS, PIN, word_count=count)
        with self.assertRaises(g.GenerationError):
            g.passphrase(WORDS, PIN, separator=":")

    def test_entropy_failure_is_sanitized(self):
        with patch.object(g.secrets, "choice", side_effect=OSError("synthetic sensitive diagnostic")):
            for call in (g.password, g.pin, lambda: g.passphrase(WORDS, PIN)):
                with self.assertRaisesRegex(g.GenerationError, "^entropy_unavailable$"):
                    call()
        with patch.object(g.secrets, "token_bytes", side_effect=RuntimeError("synthetic sensitive diagnostic")):
            with self.assertRaisesRegex(g.GenerationError, "^entropy_unavailable$"):
                g.random_secret()

    def test_no_implicit_output_or_pickle(self):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            result = g.random_secret()
            self.assertTrue(str(result) == repr(result) == "<GeneratedSecret redacted>")
            with self.assertRaises(TypeError):
                pickle.dumps(result)
        self.assertTrue(not out.getvalue() and not err.getvalue())

if __name__ == "__main__":
    unittest.main()
