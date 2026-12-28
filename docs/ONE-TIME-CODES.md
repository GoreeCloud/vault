# One-time codes, sealed apart

| Document control | Value |
| --- | --- |
| Internal revision | rev.1 |
| Last edited | 2026-12-27T19:20:00-06:00 |
| External edition | Not assigned |

Status: December 27, 2026, a proposal. Nothing of it is built. Only [the engine that makes the codes](INTEGRATIONS.md) is in the repository. The owner decided on December 25 that codes are [sealed apart from the passwords, with a key of their own](SCOPE.md#protected-apart). This says how, for Android first and then Linux.

## In short

1. **The codes get a sealed file of their own,** beside the vault: a second [chamber](CHAMBER-FORMAT.md) with its own key, its own counter and the same format. No new cryptography.
2. **Opening the passwords does not open the codes.** Vault asks once more, for a finger or for the passphrase. The codes then stay open until Vault locks.
3. **Nobody has to remember or write down more.** The same passphrase and the same sheet of paper open both files.
4. **The two files know little of each other.** The passwords hold no key to the codes. A login only says that it has a code.
5. **A code can be read with the camera, from a picture, from a link, or typed.** Vault does it on the phone and asks nobody.

## What it protects against

| If | Then |
| --- | --- |
| Somebody gets hold of an open Vault | They see the passwords, and no code without a finger or the passphrase |
| A mistake, a program or an assistant gets at everything in the open passwords | The codes are not among it, and neither is a key to them |
| A backup or a copy of both files is stolen | Both are sealed. Whoever guesses the passphrase has both |
| Somebody knows the passphrase and has the files | **They have the passwords and the codes** |
| Somebody controls the phone while the codes are open | Nothing helps |

The fourth line is the honest limit. A code is a second proof for the website, but if it lies beside the password and one passphrase opens both, it is one secret less for a thief to find. Whoever wants more can give the codes [a passphrase of their own](#later), or keep them on another device.

## Ways that were compared

| Way | Good | Bad |
| --- | --- | --- |
| Codes among the passwords | Least to build | Not what was decided. Everything that opens the passwords gives away the codes |
| A second file whose key lies in the vault, as proposed for [passkeys](PASSKEY-APP.md) | Opens by itself with the vault | The same: whoever has the open passwords has the key to the codes |
| **A second file, opened by the same passphrase or a finger, asked for once more (proposed)** | The open passwords give away nothing. No second passphrase | One more touch. Two files that have to be changed and backed up together |
| A second file with a passphrase of its own | The strongest | A second passphrase to remember, and one to lose. Possible later, because the file is the same |

## The second file

It is called `codes` and lies beside the vault. It is made together with a new vault, in the moment in which Vault has the passphrase and the recovery key in hand. So it exists in every vault, and its being there says nothing. Its size tells, to the nearest 4 KiB, about how many codes it holds.

- Both files have their own random key, store label and [counter](CHAMBER-FORMAT.md#counter-contract). An old `codes` file that was put back is noticed like an old vault.
- Both have locks for the same passphrase and the same recovery key, each with its own random salt. Making them takes twice as long as today, once.
- **A preview vault from before** has no such file. With the first code Vault asks for the passphrase and the recovery key from the paper, and makes it.

### Opening

| How | What happens |
| --- | --- |
| A finger | A second key in the phone's protected storage, made and guarded like [the first one](FINGERPRINT.md). It opens the codes and nothing else. Each of the two needs a touch of its own |
| The passphrase | Always works. After a restart of the phone and every three days it is the only way, as for the vault |
| The recovery key | Opens both files, and both get a new passphrase and a new recovery key at once |

The codes close when Vault locks. An open vault with closed codes shows where the codes are, never one of them.

### Changing the passphrase

Both files get new locks and a new key. Two files cannot change in one step, so the order is fixed: first the vault, then the codes.

| The phone stops | Then |
| --- | --- |
| before the vault has changed | Nothing has changed |
| between the two | The new passphrase opens the vault, and the earlier one still opens the codes. The dashboard says so at once and asks for the earlier one, to finish the change |
| afterwards | Everything is changed |

Vault never says "done" before both are. Changing needs the codes to be open first, so that nobody finds out later that it stopped halfway.

### Backups

A backup becomes one file with both sealed files in it, so that nobody can forget one. It says how many parts it has and how long each is, in this order: `GCVBACK` and the version 1, then for each part its kind and its length, then the parts. Whatever does not fit exactly is refused. Backups from before hold only the vault. They can still be brought back, and Vault says that no codes are in them.

Bringing back opens both with the secrets of that time. If only one part can be read, Vault brings that one back and says what is missing.

## What a code holds

One item of kind 3 in the `codes` chamber, in a new part, `core/codes`:

| Bytes | Content |
| --- | --- |
| 4 | `GCVC` |
| 1 | The version, 1 |
| 1 | The way. 1 is TOTP. 2 is set aside for HOTP, and 3 for Steam |
| 1 | The function: 1 is SHA-1, 2 is SHA-256, 3 is SHA-512 |
| 1 | How many digits, 6 to 8 |
| 2 | How many seconds a code lasts, 15 to 300, lowest byte first |
| 8 | When it was last changed: seconds since 1970, lowest byte first |
| 2 and the text | Service, 1 to 200 bytes |
| 2 and the text | Account, up to 200 bytes |
| 2 and the content | The key, 10 to 128 bytes |
| 2 and the content | The login that it belongs to: its item ID of 24 bytes, or nothing |

A length has 2 bytes, lowest first. Texts are UTF-8 without characters that nobody can see. Nothing follows. Whatever breaks a rule is refused, never repaired.

Nearly every website uses SHA-1, 6 digits and 30 seconds. SHA-1 is safe for this: the known attacks do not reach a code. RFC 4226 wants a key of at least 16 bytes. Many websites give only 10, and Vault takes them, because the person has no choice.

**Beside its login.** The code knows its login, and the login only says that it has a code. If the phone stops between the two, the next opening of the codes puts the missing word in. If a login is removed, its code stays and says that it belongs to nothing.

## Adding a code

| Way | What it needs |
| --- | --- |
| The camera | Android's permission for the camera. **Vault asks for it when somebody taps "Scan", and never before.** No picture is stored. Everything else works without it |
| A picture | Android's own window for choosing pictures. Vault sees only the chosen one |
| A link `otpauth://`, from a browser on the phone | Android offers Vault for such links. Nothing is stored until a person agrees |
| Typing the key | Spaces and small letters do not matter |

Then Vault shows what it found, with the code of this moment, and a person says to which login it belongs. After that it shows the code large, because the website now asks for it, and offers to keep the website's recovery codes too.

**Whatever is read is foreign.** A code on a website can carry a wrong name. So Vault shows the name, and refuses another kind of code, a setting that comes twice and an unknown function. A setting that Vault does not know, such as the address of a picture, is left out and never followed. A code for a Wi-Fi or a website is named as what it is.

The reading is done by [rqrr](https://github.com/WanzenBug/rqrr), which only the tests use today. It gets a part of its own in the review before it may read foreign pictures. The camera is used through Android itself, without a further library and without Google's services.

## Using a code

- The page "TOTP" and the login show the code with a ring that empties. A tap copies it, and the clipboard is cleared as for a password. In the last five seconds the next code is shown beside it.
- A code counts as a secret: the page is covered when Vault is left, and screenshots follow the setting for passwords.
- A screen reader says the digits one by one, and once how long the code still lasts. It does not count down aloud.
- Codes need the right time. Vault has no way to ask for it, so the page for trouble says how to turn on Android's automatic time.

**The command line and assistants** see the passwords only. A code will be a request of its own that a person agrees to each time, like [showing a secret](CREDENTIAL-BROKER.md).

## Moving in

Codes that came along from another product lie in the record "Name, more" today, covered. Vault offers to move them to their place, together with their login. It says that they stay in earlier backups. New imports ask for the finger or the passphrase first, and then put the codes where they belong.

## Accepted when

With made-up accounts only:

- The examples of RFC 6238 match, and so do the codes of another program for each function, 6 to 8 digits and several lengths.
- With the passwords open and the codes closed, neither the memory of `apps/shared` nor any answer to the app holds a key or a code.
- Every line of the tables above was tried, also by stopping at each point in between, with an old file, a changed byte, a finger that was added and a backup with one part.
- Foreign codes: broken, too long, twice the same setting, invisible characters, other kinds, and pictures made to make the reader fail.
- Without the camera's permission everything else works, and Vault asks only once by itself.
- The pages match the approved drawings in light and dark, with large letters and with what a screen reader hears.
- Each check is broken on purpose once, and a test notices.

## Order

1. `core/codes`: the bytes, reading links and the codes themselves, from the engine that is here already.
2. The second file in `apps/shared`: making, opening, changing, backups, and the way for older preview vaults.
3. The pages on Android, typing and links first, then pictures and the camera.
4. Linux.

## Later

- A passphrase of their own for the codes, as a choice in the settings.
- HOTP, which has to store a new count for each code, and Steam.
- Taking over from Google Authenticator, Aegis, 2FAS and others, and moving out.
- [Vault Auth](PLANNED%20FEATURES.md#the-apps), the app of its own. It asks Vault, as [Vault Passkey](PASSKEY-APP.md) does, and reaches this file only.

Sources: [RFC 6238](https://www.rfc-editor.org/rfc/rfc6238), [RFC 4226](https://www.rfc-editor.org/rfc/rfc4226), [how the links are written](https://github.com/google/google-authenticator/wiki/Key-Uri-Format), and [a proposal to make that a standard](https://datatracker.ietf.org/doc/draft-andesco-otpauth-uri/), which is not finished. Read on December 27, 2026.
