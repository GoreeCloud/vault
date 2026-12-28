# Opening with a fingerprint

| Document control | Value |
| --- | --- |
| Internal revision | rev.3 |
| Last edited | 2026-12-27T20:08:47-06:00 |
| External edition | Not assigned |

On Android a person can open Vault with a finger in place of the passphrase. It is off until somebody turns it on. This says how it works and what it protects against. It is part of [the preview](../apps/android/README.md), for made-up data only, and no real phone has run it yet.

## In short

- The phone keeps a key in its protected storage. The key never leaves there, works once for each finger that Android checked, and stops working for good when a fingerprint is added.
- That key seals a random secret. The secret opens a third lock that holds a copy of the vault's key. The lock is in a file beside the vault, never in the vault or in a backup.
- So a finger needs three things together: this phone, the file, and a finger that was known when it was turned on.
- Vault itself decides whether a finger is enough. After a restart of the phone, and three days after the passphrase was used last, it is not.

## What a person sees

Turning it on is in the settings and needs the passphrase, and then the finger. Otherwise somebody who picks up an open vault could make their own finger open it from then on. Only while [a new vault is set up](SETUP-AND-TIPS.md#why-the-finger-needs-no-passphrase-here) it is not asked for once more. Turning it off needs one tap.

The locked vault shows a button for the fingerprint, and Android asks for the finger in its own box. The passphrase and the recovery key always work as well.

## What it protects against

| If | Then |
| --- | --- |
| Somebody copies all files of the app | They still need the protected storage of this phone, and the finger |
| Somebody knows the PIN of the phone and adds a finger | The key is gone. Vault says that the fingerprints changed and wants the passphrase |
| Somebody finds the phone switched off | Vault wants the passphrase |
| Somebody sets the clock back | Nothing changes. Vault counts the time since the phone was started, which nobody can set |
| Somebody changed the passphrase, because the old one was known | Every fingerprint ends with it, and a copy of the old file is worthless |
| An old file of the vault is put back | It is noticed as with the passphrase |
| The phone has no protected storage that insists on the finger itself | It cannot be turned on. Only the copy for tests makes an exception, because phones that do not exist have no such storage |

It does not protect against somebody who makes you put your finger on the phone, or against a phone that was tampered with while the vault is open. The three days and the restart are rules of the program: whoever can change the program can remove them, but still needs the finger. Android calls some ways of recognizing a face as safe as a fingerprint. On such a phone the face works too.

## One-time codes

[They have a lock of their own](ONE-TIME-CODES.md#opening), and so a second key in the protected storage, a second secret and a second file, `finger-codes`, with the same form. It is offered when somebody opens the codes with the passphrase and a finger opens the vault already. Turning off the fingerprint ends both.

## Bytes

The third lock has 72 bytes:

| Offset | Size | Field |
| --- | --- | --- |
| 0 | 24 | Nonce, random |
| 24 | 48 | The chamber key under XChaCha20-Poly1305, with its tag |

The key for this is the secret itself, 32 random bytes. It needs no slow derivation, because nobody can guess it. The associated data is `GCVLOCK3` and then [both other locks](CHAMBER-FORMAT.md#locks). They are made anew with every chamber key, so the third lock fits only the one that it was made for.

The file `finger` beside the vault:

| Size | Field |
| --- | --- |
| 5 | `GCVF` and the version, 1 |
| 8 | How many times the phone was started, when the passphrase was used last. Lowest byte first |
| 8 | Seconds since that start. Lowest byte first |
| 72 | The third lock |
| 1 to 256 | The secret, sealed by the phone. For Android 12 bytes of nonce, then the secret under AES-256-GCM with its tag |

A file that is not exactly like this counts as none. It is replaced as a whole.

The key in the phone is made with these rules of Android's keystore: AES-256-GCM, only after a check that Android calls strong, for a single use, void when a fingerprint is added, and in a chip of its own where the phone has one.

## Tests

- `core/chamber`: the lock opens with its own secret and for its own key only, and each changed byte is noticed.
- `apps/shared`: turning on needs the passphrase, except in the first minutes of a new vault; restarts, three days, a clock that was set back, a new passphrase, an old file, and copies of earlier `finger` files.
- `apps/android/tests/phone.py`, on phones that do not exist, with Android 11 and 16: turning it on, a known and an unknown finger, a finger that is added later, a restart, and turning it off.

## Limits

- No real phone was tried, and so no real protected storage and no real sensor.
- The secret passes through the app's memory for a moment, like a passphrase does. Android's programming language cannot clear every copy.
- [Vault Passkey](PASSKEY-APP.md) will use a key of its own, and a new secret for every use.
