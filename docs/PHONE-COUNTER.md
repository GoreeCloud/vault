# The counter on a phone

| Document control | Value |
| --- | --- |
| Internal revision | rev.1 |
| Last edited | 2026-12-25T09:50:22-06:00 |
| External edition | Not assigned |

Vault asks a counter which save is the newest, so that nobody can put back an old one unnoticed. Android offers apps no counter. This says what takes its place in [the preview for Android](../apps/android/README.md), and what that protects against. It is the first step of [the plan for making Vault safe for real passwords](REAL-PASSWORDS.md), for made-up data only, and no real phone has run it yet.

## In short

- Android keeps keys for an app in a place of its own, which is in no folder of the app. Each key has a name.
- For every save, Vault makes a key there whose name says which save is the newest, and then removes the one before.
- Making the key is the one moment in which a save becomes the newest. Before it, the earlier save counts. After it, the new one does.
- Nobody uses the key itself. It can sign, and never signs anything.

## The name

`mark.`, then the number of the vault's file, how many saves there were, and the label of the save, with dots between them:

```text
mark.01010101010101010101010101010101.2.020202020202020202020202020202020202020202020202
```

The first and the last part are small hexadecimal digits, for 16 and 24 bytes. The number between them has no zeros in front. Together they are what [the counter contract](CHAMBER-FORMAT.md#counter-contract) calls a mark. At most 107 characters are needed.

- The mark with the highest number counts. An older one beside it was left when the phone went off in between, and goes away with the next save.
- Two marks with the same highest number, or a name that begins like a mark and is none, make the whole answer worthless. Vault then opens nothing and says that the counter does not answer.
- After making a key, Vault looks whether it is really there before it calls the save done.
- A restored vault gets a number of its own, and [the marks of the vaults that it replaces are used up](ENDING-OLD-VAULTS.md).

## What it protects against

| If | Then |
| --- | --- |
| Somebody puts back an old file, or everything in Vault's folder | Vault notices and asks which copy counts |
| The phone goes off while Vault saves | Either the old save counts or the new one, and whatever Vault confirmed is there |
| Android loses the keys | Nothing is lost. Vault asks which copy counts, as after [a lost counter](LOST-COUNTER.md) |
| Somebody clears the app's storage in Android's settings, or removes the app | Android removes the keys with it. There is nothing left to put back |
| Somebody controls the whole phone, or puts back a picture of all of its storage | **Not noticed.** They can put back the place for keys too |

A phone with a chip that counts how often a key was used could notice even the last case. Not every phone has one, and Android then counts in software. That has to be tried on real phones first.

## On a computer

There the counter of the preview stays an ordinary file in Vault's folder, and whoever puts back the whole folder is not noticed. [Keyring's service](../qualification/keyring-counter/README.md) will take its place. What changed on Linux is only that other programs of the same person can no longer look into the memory of the window, and that a crash leaves no copy of it. The [command line](../apps/cli/README.md) had that already. **The swap file is still open:** Linux may write the memory of an open vault there. Keeping it out needs either a larger limit, which an installed package can set, or [memory for secrets](https://man7.org/linux/man-pages/man2/memfd_secret.2.html).

## Tests

- [`names.rs`](../apps/shared/src/names.rs): the 33 cases that Keyring's counter follows too, every way to be interrupted, and names that nobody understands.
- [`phone_counter.rs`](../apps/shared/tests/phone_counter.rs): a whole vault whose folder is put back, a phone that goes off while saving, and keys that are gone or cannot be read. The same with a counter in the folder shows that there nobody notices.
- [`phone.py`](../apps/android/tests/phone.py), on phones that do not exist, with Android 11 and 16: all files of the app are put back, and Android's own place for keys is not.

## Limits

- It was never tried on a real phone, where making a key takes longer and other things can go wrong. A trial with a hundred sudden stops comes before any real password.
- A vault of an earlier preview had its counter in a file. This version does not trust that file, so it asks once which copy counts.
