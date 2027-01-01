# SPDX-License-Identifier: GPL-3.0-only
"""Compare Vault's one-time codes with those that Python works out by itself.

Usage: compare.py <path of the example codes_for>. Made-up keys only.
"""
import base64
import hashlib
import hmac
import random
import subprocess
import sys


def code(key, time, function, digits, seconds):
    """RFC 6238 on top of RFC 4226, written down from their text."""
    signed = hmac.new(key, (time // seconds).to_bytes(8, "big"), getattr(hashlib, function.lower())).digest()
    at = signed[-1] & 15
    number = int.from_bytes(signed[at:at + 4], "big") & 0x7FFFFFFF
    return str(number % 10**digits).zfill(digits)


def main():
    choice = random.Random(6238)
    asked, expected = [], []
    for _ in range(3000):
        key = choice.randbytes(choice.randint(10, 128))
        function = choice.choice(["SHA1", "SHA256", "SHA512"])
        digits, seconds = choice.randint(6, 8), choice.choice([15, 30, 60, 90, 300])
        time = choice.randint(0, 2**36)
        secret = base64.b32encode(key).decode().rstrip("=")
        asked.append(f"{time} otpauth://totp/Made%20up:ada?secret={secret}&algorithm={function}&digits={digits}&period={seconds}")
        expected.append(code(key, time, function, digits, seconds))
    done = subprocess.run([sys.argv[1]], input="\n".join(asked) + "\n", capture_output=True, text=True, check=True)
    found = done.stdout.splitlines()
    assert len(found) == len(expected), len(found)
    wrong = [n for n, pair in enumerate(zip(found, expected)) if pair[0] != pair[1]]
    assert not wrong, [(asked[n], found[n], expected[n]) for n in wrong[:3]]
    print(f"{len(found)} codes are the same.")


if __name__ == "__main__":
    main()
