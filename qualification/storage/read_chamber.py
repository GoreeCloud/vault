# SPDX-License-Identifier: GPL-3.0-only
"""Independent reader written from docs/CHAMBER-FORMAT.md, using libsodium.

Checks the synthetic chamber made by the `write_sample` test. Needs PyNaCl, so
it is run locally rather than in the hosted workflow.

Usage: read_chamber.py <chamber.db> <synthetic passphrase> <recovery.txt>
"""
import hashlib
import pathlib
import sqlite3
import sys

from nacl.pwhash import argon2id
from nacl.secret import Aead

path, passphrase, recovery = sys.argv[1], sys.argv[2].encode(), pathlib.Path(sys.argv[3]).read_text()
db = sqlite3.connect(f"{pathlib.Path(path).resolve().as_uri()}?mode=ro", uri=True)
schema = [row[0] for row in db.execute("SELECT sql FROM sqlite_schema")]
assert schema == ["CREATE TABLE chamber (slot INTEGER PRIMARY KEY CHECK (slot IN (1, 2)), sealed BLOB NOT NULL) STRICT"]
(sealed,), = db.execute("SELECT sealed FROM chamber").fetchall()
head, rest = sealed[:244], sealed[244:]
assert head[:12] == b"GCVCHMBR" + bytes([0, 2, 0, 1])

symbols = recovery.replace("-", "")
assert len(symbols) == 32 and [len(group) for group in recovery.split("-")] == [4] * 8
typed = sum("0123456789ABCDEFGHJKMNPQRSTVWXYZ".index(s) << 5 * (31 - at) for at, s in enumerate(symbols))
secret, check = typed.to_bytes(20, "big")[:16], typed.to_bytes(20, "big")[16:]
assert hashlib.blake2b(b"GCVRECOV" + secret).digest()[:4] == check


def unlock(lock, given, kind):
    wrapping = argon2id.kdf(32, given, lock[:16], opslimit=3, memlimit=256 * 1024 * 1024)
    return Aead(wrapping).decrypt(lock[40:], kind, lock[16:40])


key = unlock(head[68:156], passphrase, b"GCVLOCK1")
assert key == unlock(head[156:244], secret, b"GCVLOCK2") and len(key) == 32
chamber, generation = (int.from_bytes(head[at:at + 8], "big") for at in (28, 36))
text = Aead(key).decrypt(rest, head, head[44:68])
assert len(text) % 4096 == 0
length = int.from_bytes(text[:8], "big")
body, padding = text[8:8 + length], text[8 + length:]
assert len(padding) < 4096 and not any(padding)


def number():
    global body
    value, body = int.from_bytes(body[:8], "big"), body[8:]
    return value


def blob():
    global body
    size = number()
    value, body = body[:size], body[size:]
    return value


records = [(number(), number(), blob()) for _ in range(number())]
issued = [number() for _ in range(number())]
links = [(number(), number()) for _ in range(number())]
references = [(blob().decode(), number(), number()) for _ in range(number())]
assert not body
assert [r[0] for r in records] == list(range(1, 21)) and {r[1] for r in records} == {1}
assert all(r[2].startswith(f"SYNTHETIC-CHAMBER-MARKER-{r[0]}-{generation}-".encode()) for r in records)
assert issued == list(range(1, 21 + generation)) and links == [(1, 2)]
assert references == [(f"vault://example/save-{generation}", 1, 0)]
print(f"independent reader: chamber {chamber}, generation {generation}, {len(records)} records, all as written; both secrets open it")
