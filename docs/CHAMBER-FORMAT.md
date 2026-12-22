# Sealed chamber format and counter contract

Status: version 1 candidate, implemented in `core/chamber` for synthetic data. It carries no compatibility promise until it is admitted for real credentials. Decision and test evidence: [storage qualification](STORAGE-QUALIFICATION.md).

One chamber is one authenticated value, replaced as a whole. A trusted counter outside the file says which save is current.

## File

An SQLite database whose only object is this table, with one row:

```sql
CREATE TABLE chamber (one INTEGER PRIMARY KEY CHECK (one = 1), sealed BLOB NOT NULL) STRICT
```

A reader refuses any other schema. SQLite provides atomic, durable replacement and writer exclusion only. It is not trusted for secrecy or authenticity.

## Sealed value

All numbers are unsigned and big-endian.

| Offset | Size | Field |
| --- | --- | --- |
| 0 | 8 | `GCVCHMBR` |
| 8 | 2 | Format version, 1 |
| 10 | 2 | Suite, 1 = XChaCha20-Poly1305 |
| 12 | 16 | Store label, random, fixed for the life of the store |
| 28 | 8 | Chamber ID, not zero |
| 36 | 8 | Generation, not zero |
| 44 | 24 | Save label, random for every save; also the nonce |
| 68 | rest | Encrypted contents, then the 16-byte tag |

The first 68 bytes are the associated data. The decrypted text is an 8-byte length, the contents, then the fewest zero bytes that reach a multiple of 4096. Unknown versions and suites are refused, never guessed.

## Contents

Four lists, each an 8-byte count followed by its items. Every number inside is 8 bytes.

| List | Item | Rules |
| --- | --- | --- |
| Records | ID, kind code, payload length, payload | At most 65,536; payload at most 65,536 bytes; ID appears in the issued list |
| Issued IDs | ID | Every record ever issued here, including removed ones |
| Links | Lower ID, higher ID | Both records are active |
| References | Text length, text, record ID, retired (0 or 1) | Canonical `vault://chamber/record`, with one chamber name throughout; record was issued; not retired only if the record is active |

Every list is strictly ascending, references by the bytes of their text. Record and link IDs are not zero. The contents may not exceed 64 MiB. A reader refuses anything else, so equal contents always have equal bytes.

Kind codes are permanent: 1 password, 2 passkey, 3 TOTP, 4 HOTP, 5 recovery code, 6 secure note, 7 username, 8 PIN, 9 SSH key, 10 API key, 11 access token, 12 OAuth credential, 13 webhook secret, 14 database credential, 15 VPN credential, 16 service account, 17 signing key, 18 encryption key, 19 certificate, 20 recovery key, 21 identity document, 22 payment record, 23 software license, 24 custom record.

## Counter contract

Vault needs this from Keyring. A **mark** is a generation and its save label. For each store label the counter keeps the current mark and at most one pending mark.

| Call | Allowed when | Result |
| --- | --- | --- |
| `read` | Always | Current and pending marks, or "unknown store" |
| `register(first)` | The store is unknown and the generation is 1 | `first` is current |
| `prepare(current, next)` | `current` matches, nothing is pending, `next` is exactly one higher | `next` is pending |
| `settle(landed)` | `landed` is the current or the pending mark | `landed` is current, nothing is pending |

Every other call is refused and changes nothing. A lost or unclear reply is reported as unavailable, never as success. An implementation must:

1. make each change atomic and durable before it replies;
2. keep its state where someone who can replace the chamber file cannot also roll it back;
3. never lower a generation, and never forget a store without a deliberate decision by its owner;
4. accept calls only from the authorized Vault for that store.

The save label matters: two saves can share a number, for example after a copied file is used on another machine. Hardware counters may wear out; a save makes two changes here.

## Saving and opening

Save: lock the file, check it still holds the expected save, `prepare`, write and commit, `settle`. If anything after `prepare` is uncertain, the handle stops accepting saves until the chamber is reopened.

Open: lock the file, authenticate it, then compare it with the counter.

| The file holds | Outcome |
| --- | --- |
| The current mark | Opens; a pending save is abandoned |
| The pending mark | Opens; that save becomes current |
| Anything else | Refused as stale |
| A store the counter does not know | Refused; needs a deliberate restore |
| Any mark, and the counter does not answer | Refused |

Restoring a backup never overwrites a chamber. A person accepts one exact mark after seeing its age, and the contents become a new store with a new label.

## What this does not cover

Key custody, unlock, authorization, memory protection, power loss, and a real counter. A person holding the key can write any valid state. The store label, chamber ID, generation and size to the nearest 4 KiB are readable without the key.
