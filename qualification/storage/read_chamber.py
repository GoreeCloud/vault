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
head, rest = sealed[:260], sealed[260:]
assert head[:12] == b"GCVCHMBR" + bytes([0, 4, 0, 1])

symbols = recovery.replace("-", "")
assert len(symbols) == 32 and [len(group) for group in recovery.split("-")] == [4] * 8
typed = sum("0123456789ABCDEFGHJKMNPQRSTVWXYZ".index(s) << 5 * (31 - at) for at, s in enumerate(symbols))
secret, check = typed.to_bytes(20, "big")[:16], typed.to_bytes(20, "big")[16:]
assert hashlib.blake2b(b"GCVRECOV" + secret).digest()[:4] == check


def unlock(lock, given, kind):
    wrapping = argon2id.kdf(32, given, lock[:16], opslimit=3, memlimit=256 * 1024 * 1024)
    return Aead(wrapping).decrypt(lock[40:], kind, lock[16:40])


key = unlock(head[84:172], passphrase, b"GCVLOCK1")
assert key == unlock(head[172:260], secret, b"GCVLOCK2") and len(key) == 32
key_label = head[68:84]
chamber, generation = (int.from_bytes(head[at:at + 8], "big") for at in (28, 36))
text = Aead(key).decrypt(rest, head, head[44:68])
assert len(text) % 4096 == 0
length = int.from_bytes(text[:8], "big")
body, padding = text[8:8 + length], text[8 + length:]
assert len(padding) < 4096 and not any(padding)


def take(size):
    global body
    assert size <= len(body)
    value, body = body[:size], body[size:]
    return value


def number():
    return int.from_bytes(take(8), "big")


def flag():
    value = number()
    assert value in (0, 1)
    return value == 1


def label():
    return take(16)


def item():
    return label(), number()


def entries(read):
    """A list of (key, value), strictly ascending by key."""
    found = [read() for _ in range(number())]
    keys = [key for key, _ in found]
    assert keys == sorted(set(keys))
    return dict(found)


def ended_keys():
    return entries(lambda: (label(), (take(88), flag())))


def saves():
    return entries(lambda: (label(), None))


ended = ended_keys()
asking = flag()
others = entries(lambda: (label(), (take(88), ended_keys())))
known = saves()
items = entries(lambda: (item(), entries(lambda: (label(), (number(), flag(), take(number()))))))
links = entries(lambda: ((item(), item()), saves()))
names = entries(lambda: (take(number()), entries(lambda: (item(), flag()))))
devices = entries(lambda: (label(), (number(), flag(), number(), label(), take(number()).decode())))
assert not body

# The rules that hold for every chamber.
assert all(values and set(values) <= set(known) for values in items.values())
assert all(1 <= kind <= 24 for values in items.values() for kind, _, _ in values.values())
assert all(a < b and made and set(made) <= set(known) for (a, b), made in links.items())
current = {key_label, *others}
assert len(current) == 1 + len(others)
assert all(name and len(name.encode()) <= 64 and name.isprintable() and name == name.strip() for *_, name in devices.values())
assert not any(current & set(history) for history in [ended, *(o[1] for o in others.values())])

# What the `write_sample` test put into this one. The thief may have
# everything from before the report, and what the phone brought along.
texts = sorted((value[2].decode(), value[0], value[1]) for values in items.values() for value in values.values())
assert texts == [("laptop", 1, True), ("new", 1, False), ("note", 6, True), ("phone", 1, True)]
bank, = (at for at, values in items.items() if len(values) == 2)
note, = (at for at, values in items.items() if any(v[2] == b"note" for v in values.values()))
assert list(links) == [tuple(sorted([bank, note]))]
assert names[b"vault://home/bank"] == {bank: False}
assert list(names) == [b"vault://home/bank", b"vault://home/code"] and list(names[b"vault://home/code"].values()) == [True]
(old, (old_lock, lost)), = ended.items()
(other, (_, other_ended)), = others.items()
assert lost and not asking and other_ended == {old: (old_lock, False)}
# The laptop saved last, under this key. The phone's word is from another one.
at = 1766448000
assert sorted((name, time, gone, key == key_label) for _, gone, time, key, name in devices.values()) == [
    ("laptop", at, False, True), ("phone", at, False, False)]
assert devices[head[12:28]][4] == "laptop"
print(f"independent reader: chamber {chamber}, generation {generation}, {len(items)} items, {len(known)} saves, {len(devices)} devices, all as written; both secrets open it")
