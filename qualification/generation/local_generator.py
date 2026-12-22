# SPDX-License-Identifier: GPL-3.0-only
"""Offline generator qualification component; not an admitted Vault runtime."""
import base64
import hashlib
import re
import secrets
import string

class GenerationError(Exception):
    """Sanitized generation refusal."""

class GeneratedSecret:
    """Redacted display wrapper, not secure memory or an authorization boundary."""
    __slots__ = ("__value",)

    def __init__(self, value):
        self.__value = value

    def __repr__(self):
        return "<GeneratedSecret redacted>"

    __str__ = __repr__

    def __reduce_ex__(self, protocol):
        raise TypeError("secret serialization refused")

    def reveal(self):
        """Explicit test-only reveal. A production caller needs authorization."""
        return self.__value

def _bounded_int(value, minimum, maximum):
    if type(value) is not int or not minimum <= value <= maximum:
        raise GenerationError("invalid_length")

def _choice(population):
    try:
        return secrets.choice(population)
    except (OSError, RuntimeError):
        raise GenerationError("entropy_unavailable") from None

def password(length=24, *, lower=True, upper=True, digits=True, symbols=True, exclude=""):
    """Sample uniformly from the allowed alphabet, conditioned on class coverage."""
    _bounded_int(length, 12, 256)
    flags = (lower, upper, digits, symbols)
    if any(type(flag) is not bool for flag in flags) or not any(flags):
        raise GenerationError("invalid_character_policy")
    if type(exclude) is not str or len(exclude) > 94 or any(c not in string.ascii_letters + string.digits + string.punctuation for c in exclude):
        raise GenerationError("invalid_exclusions")
    groups = tuple(
        "".join(c for c in group if c not in exclude)
        for enabled, group in zip(flags, (string.ascii_lowercase, string.ascii_uppercase, string.digits, string.punctuation))
        if enabled
    )
    if any(len(group) < 2 for group in groups):
        raise GenerationError("impossible_character_policy")
    alphabet = "".join(groups)
    if len(alphabet) < 10:
        raise GenerationError("insufficient_alphabet")
    for _ in range(128):
        candidate = "".join(_choice(alphabet) for _ in range(length))
        if all(any(c in group for c in candidate) for group in groups):
            return GeneratedSecret(candidate)
    raise GenerationError("generation_budget_exhausted")

def pin(length=6):
    """Short numeric secret; not a standalone high-entropy credential."""
    _bounded_int(length, 4, 12)
    return GeneratedSecret("".join(_choice(string.digits) for _ in range(length)))

def random_secret(byte_count=32, *, encoding="base64url"):
    """Operator-controlled random value, not an issued provider credential."""
    _bounded_int(byte_count, 16, 64)
    if type(encoding) is not str or encoding not in ("hex", "base64url"):
        raise GenerationError("unsupported_encoding")
    try:
        raw = secrets.token_bytes(byte_count)
    except (OSError, RuntimeError):
        raise GenerationError("entropy_unavailable") from None
    value = raw.hex() if encoding == "hex" else base64.urlsafe_b64encode(raw).decode("ascii").rstrip("=")
    return GeneratedSecret(value)

def passphrase(wordlist_bytes, expected_sha256, *, word_count=6, separator="-"):
    """Sample independently from an externally reviewed, exact pinned wordlist."""
    _bounded_int(word_count, 4, 12)
    if type(separator) is not str or separator not in ("-", "_", ".", " "):
        raise GenerationError("unsupported_separator")
    if type(wordlist_bytes) is not bytes or not 0 < len(wordlist_bytes) <= 270336:
        raise GenerationError("invalid_wordlist")
    if type(expected_sha256) is not str or re.fullmatch(r"[0-9a-f]{64}", expected_sha256) is None:
        raise GenerationError("invalid_wordlist_pin")
    if hashlib.sha256(wordlist_bytes).hexdigest() != expected_sha256:
        raise GenerationError("wordlist_pin_mismatch")
    words = wordlist_bytes.removesuffix(b"\n").split(b"\n")
    if not 2048 <= len(words) <= 8192 or len(set(words)) != len(words):
        raise GenerationError("invalid_wordlist")
    if any(re.fullmatch(rb"[a-z]{2,32}", word) is None for word in words):
        raise GenerationError("invalid_wordlist")
    decoded = tuple(word.decode("ascii") for word in words)
    return GeneratedSecret(separator.join(_choice(decoded) for _ in range(word_count)))
