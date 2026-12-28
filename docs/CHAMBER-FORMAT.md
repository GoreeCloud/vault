# Sealed chamber format and counter contract

| Document control | Value |
| --- | --- |
| Internal revision | rev.4 |
| Last edited | 2026-12-27T20:08:47-06:00 |
| External edition | Not assigned |

Status: file version 2, sealed value version 4 and counter contract version 2, candidates, implemented in `core/chamber` for synthetic data. It carries no compatibility promise until it is admitted for real credentials. Decision and test evidence: [storage qualification](STORAGE-QUALIFICATION.md).

One chamber is one authenticated value, replaced as a whole. A trusted counter outside the file says which save is current. Copies from other devices use the same sealed value; [one chamber on several devices](SHARED-CHAMBERS.md) explains the rules for them.

## File

An SQLite database whose only object is this table:

```sql
CREATE TABLE chamber (slot INTEGER PRIMARY KEY CHECK (slot IN (1, 2)), sealed BLOB NOT NULL) STRICT
```

Normally one slot is in use. During a save, or after an interrupted one, both are: one holds the current save and the other a save that is not current. Only the counter says which is which; the slot number and the higher generation mean nothing. Two slots with different store labels are refused.

A reader refuses any other schema, including the single-slot table of file version 1, which held only test data. SQLite provides atomic, durable writes and exclusion only. It is not trusted for secrecy or authenticity.

A chamber is held by one program for as long as it is open. A program must not open and close the file a second time by other means, such as to copy it, while it holds the chamber: on many systems that silently drops the lock.

## Sealed value

All numbers are unsigned and big-endian.

| Offset | Size | Field |
| --- | --- | --- |
| 0 | 8 | `GCVCHMBR` |
| 8 | 2 | Sealed value version, 4 |
| 10 | 2 | Suite, 1 = XChaCha20-Poly1305 with the Argon2id setting below |
| 12 | 16 | Store label, random, fixed for the life of the store |
| 28 | 8 | Chamber ID, not zero |
| 36 | 8 | Generation, not zero |
| 44 | 24 | Outer save label, random for every save; also the nonce |
| 68 | 16 | Key label, random for every chamber key |
| 84 | 88 | Passphrase lock |
| 172 | 88 | Recovery lock |
| 260 | rest | Encrypted body, then the 16-byte tag |

The first 260 bytes are the associated data, so the locks cannot be exchanged for those of another save. The decrypted text is an 8-byte length, the body, then the fewest zero bytes that reach a multiple of 4096. Unknown versions and suites are refused, never guessed.

The key label says which key a copy needs, so that a device can tell an unknown key from a damaged copy. It proves nothing by itself.

Version 1 had no locks, version 2 had numbered records, and version 3 had no list of devices. All held only test data and are refused.

## Locks

Contents are encrypted under a random 32-byte chamber key. Each lock holds a copy of that key.

| Offset | Size | Field |
| --- | --- | --- |
| 0 | 16 | Salt, random |
| 16 | 24 | Nonce, random |
| 40 | 48 | The chamber key under XChaCha20-Poly1305, with its tag |

A device can have a [third lock for a fingerprint](FINGERPRINT.md#bytes). It is never part of this file.

The wrapping key is Argon2id version 1.3 of the secret and the salt: 256 MiB of memory, 3 passes, 1 lane, 32 bytes out. This is libsodium's "moderate" setting. The associated data is `GCVLOCK1` for the passphrase and `GCVLOCK2` for the recovery key. The cost belongs to the suite number and is not stored, so a file cannot ask for a weaker or an exhausting one. A higher cost needs a new suite number.

**Passphrase.** At least 15 characters and at most 1,024 bytes of text. It is put in Unicode form NFC and encoded as UTF-8. Characters that Unicode has not assigned are refused. Spaces count. Both rules follow NIST SP 800-63B-4.

**Recovery key.** 16 random bytes; these raw bytes are the secret. It is written as 32 symbols in groups of four: the 16 bytes, then the first 4 bytes of BLAKE2b-512 over `GCVRECOV` and the 16 bytes, in Crockford's Base32 (`0123456789ABCDEFGHJKMNPQRSTVWXYZ`), highest bit first. Reading ignores case, spaces and dashes, and takes O as 0 and I or L as 1. The last symbols only find typing mistakes.

**Changing them.** New secrets always come with a new chamber key and both locks remade. The change is an ordinary save, so the counter switches passphrase and contents together. Without a new chamber key, an old copy of the file and the old passphrase would open every later save. No earlier passphrase of the chamber is accepted again. Checking that opens the lock of every earlier key in turn, so it takes about as long as unlocking once for each of them.

## Body

A list is an 8-byte count followed by its entries. Every number is 8 bytes. A yes or no is the number 1 or 0. A label is 16 bytes. An item ID is the label of the save that added the item, then a number below 2^32 that counts the items added by that save.

| Part | Content |
| --- | --- |
| Ended keys | A list of key label, passphrase lock (88 bytes), and whether a lost device had the key |
| Open question | Whether a copy under an unknown key was seen and nobody has explained it yet |
| Other current keys | A list of key label, passphrase lock, and a list of the keys which that one ended, as above |
| Saves | A list of the labels of all saves that this state includes |
| Items | A list of item ID and a list of values. A value is save label, kind code, whether a lost device may have it, payload length, payload |
| Links | A list of two item IDs, the lower one first, and a list of the labels of the saves that linked them |
| Names | A list of text length, text, and a list of item ID and whether the name was retired for that item |
| Devices | A list of store label, count, whether a person took it off the list, seconds since 1970, key label, name length, name |

Every list is strictly ascending by what comes first in its entries: labels, item IDs and texts by their bytes. Equal states therefore have equal bytes.

A reader refuses the body unless all of this holds:

- Every item has at least one value, every link at least one save and every name at least one item.
- The save of every value and of every link is in the list of saves. The save in an item ID need not be: after a loss, only values are taken over from an ended key.
- A link joins two different items. They need not be present, because another device can remove one meanwhile. Such a link counts for nothing until both are there. The same holds for the items of a name.
- Every name is a canonical `vault://chamber/record` text.
- No current key is in any list of ended keys, and this key is not among the other current keys.
- Every device name is 1 to 64 bytes of UTF-8, has no spaces around it, and has no control, invisible or direction-changing characters.
- At most 65,536 items; at most 1,048,576 saves, links, names and devices each; a payload of at most 65,536 bytes; a body of at most 64 MiB.

More than one value is a conflict that a person has to settle. What a name stands for follows from its list: one item that is present and not retired, or nothing. A name with two items is disputed for good.

**Save labels are secret.** They are random, unrelated to the outer save label, and must not appear in logs or on screen.

**The list of devices is for showing only.** Each device writes its own entry, with its own clock and a count that only it raises. The one exception is a chamber that was restored after its counter was lost: it marks the old store as taken off and raises that count by 2^32, so that later saves which the copy did not know do not bring it back. Of two entries for one store label, the later one by count counts; if the counts are equal, one that was taken off, then the greater time, key label and name. The rules after a loss are in [one chamber on several devices](SHARED-CHAMBERS.md#seeing-when-each-device-last-saved).

**The first part belongs to the key.** It is fixed when the key is made and is the same in every save under that key. The question and the other current keys belong to one device. A copy for other devices has neither, and one that does is refused.

Kind codes are permanent: 1 password, 2 passkey, 3 TOTP, 4 HOTP, 5 recovery code, 6 secure note, 7 username, 8 PIN, 9 SSH key, 10 API key, 11 access token, 12 OAuth credential, 13 webhook secret, 14 database credential, 15 VPN credential, 16 service account, 17 signing key, 18 encryption key, 19 certificate, 20 recovery key, 21 identity document, 22 payment record, 23 software license, 24 custom record.

## Counter contract

Vault needs this from Keyring. A **mark** is a generation and its save label. For each store label the counter keeps one mark, the current save.

| Call | Allowed when | Result |
| --- | --- | --- |
| `read` | Always | The current mark, or "unknown store" |
| `register(first)` | The store is unknown and the generation is 1 | `first` is current |
| `advance(current, next)` | `current` matches and `next` is exactly one higher | `next` is current |
| `wear` | Always | Changes left and whether to warn, or "does not wear out". Without an answer it says so and never guesses |

Every other call is refused and changes nothing. A counter that has reached its write limit answers "exhausted" to `register` and `advance`: nothing changed, and `read` keeps working. It may say so only when it is certain. A counter may also slow down a program that changes it too often. It then answers "later": nothing changed, and the same request is accepted after a while. A counter without room for another store answers `register` with "full": nothing changed, and the other stores are not affected. A lost or unclear reply is reported as unavailable, never as success. An implementation must:

1. make each change atomic and durable before it replies;
2. keep its state where someone who can replace the chamber file cannot also roll it back;
3. never lower a generation, and never forget a store without a deliberate decision by its owner;
4. accept calls only from the authorized Vault for that store;
5. never let a request take effect after it has answered a later one. Opening a chamber deletes the save that is not current, so a late change would name a save that is gone.

The save label matters: two saves can share a number, for example after a copied file is used on another machine. Hardware counters may wear out; a save makes one change here, and opening makes none. The changes left are shared by every store that uses the counter. The shared cases are in `core/chamber/tests/fixtures/counter-contract-v2.txt`.

## Saving and opening

Save:

1. Write the new save into the free slot and commit. The current save is untouched.
2. Check that the path still leads to the same file, then `advance`. This single change makes the new save current.
3. Clear the other slot. If this fails, the next save or opening does it.

A failure in step 1 changes nothing. After an unclear reply in step 2, the handle stops accepting saves until the chamber is reopened.

If the counter is exhausted or answers "later" in step 2, Vault reads it again. If it still names the old save, the new one is removed and the save is reported as refused, with the reason; the chamber stays open and unchanged. After "later", saving again works once some time has passed. Otherwise the reply counts as unclear.

Open: take the file, find the slot whose header claims the counter's current mark, open its lock, and authenticate it. Nothing is removed before that succeeds.

| A slot holds | Outcome |
| --- | --- |
| The current mark, and the secret opens it | Opens; the other slot is cleared |
| The current mark, but it does not open | Refused: wrong secret or damage |
| Only other marks | Refused as stale |
| A store the counter does not know | Refused; needs a deliberate restore |
| Any mark, and the counter does not answer | Refused |

A damaged slot is ignored. If it was the current one, the chamber is refused rather than falling back to the other save.

### Two chambers with the same secrets

[One-time codes](ONE-TIME-CODES.md) lie in a second chamber that the passphrase and the recovery key of the first one open too. Each has its own key, salts, store label and counter entry, so neither holds anything about the other. A change of the secrets has to reach both, and nothing can change two files at once:

1. In the second chamber, do step 1 of saving with the new key. It holds two saves then, and the counter still names the earlier one.
2. Save the first chamber with its new key, completely.
3. In the second one, do steps 2 and 3.

If this stops after step 2, the secret that opens the first chamber does not open the current save of the second one, but it opens the one beside it. Opening may then do the missing steps, and only if all of this holds: the save beside it has the next number, its key is another one, and the secret opens it and proves it to be whole. Nobody without a secret of this chamber can make such a save. If the secret opens the current save, the one beside it is dropped as always.

Any other save in between, or one that was only tried, makes the prepared one worthless, and step 3 is refused.

### Restoring

Restoring a backup never overwrites a chamber. A backup opens with the secrets it was made with, and the restored chamber keeps them. A copy made in the middle of a save can hold two saves, and both are shown. A person accepts one exact mark after seeing its age, and the contents become a new store with a new label. [When the counter is lost](LOST-COUNTER.md) explains how copies are compared.

If the restored chamber takes the place of an earlier one, the earlier store has to end, or its very last file would still open. Vault reads its mark and calls `advance` to the next number with a random save label that it does not keep. If the reply is unclear, it reads again and calls the store ended only if the counter names that label. [Ending the old vault](ENDING-OLD-VAULTS.md) explains why.

## What this does not cover

Protected key custody, authorization, memory protection, power loss, and a real counter. A person holding the key can write any valid state. Someone who copies the file can guess passphrases for as long as they like; only the passphrase's strength and the Argon2id cost slow them down. The store label, chamber ID, generation, key label and size to the nearest 4 KiB are readable without the key. The generation in a copy tells the server how often that device has saved.
