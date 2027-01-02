# One-time codes, sealed apart

| Document control | Value |
| --- | --- |
| Internal revision | rev.12 |
| Last edited | 2027-01-02T01:22:19-06:00 |
| External edition | Not assigned |

Status: January 1, 2027. Built in the previews for Android and Linux, with made-up data only. Tested on an emulator and on a screen that nobody sees. The owner decided on December 25 that codes are [sealed apart from the passwords, with a key of their own](SCOPE.md#protected-apart), approved this way and its drawings for Android on December 27, and those for Linux on January 1, 2027.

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

It is called `codes.db` and lies beside the vault. It is made together with a new vault, in the moment in which Vault has the passphrase and the recovery key in hand. So it exists in every vault, and its being there says nothing. Its size tells, to the nearest 4 KiB, about how many codes it holds.

- Both files have their own random key, store label and [counter](CHAMBER-FORMAT.md#counter-contract). An old `codes` file that was put back is noticed like an old vault.
- Both have locks for the same passphrase and the same recovery key, each with its own random salt. Making them takes twice as long as today, once.
- **A preview vault from before** has no such file. With the first code Vault asks for the passphrase and the recovery key from the paper, and makes it. If the phone stops while a new vault is made, after the first file and before the second, it counts as such a vault too.

### Opening

| How | What happens |
| --- | --- |
| A finger | A second key in the phone's protected storage, made and guarded like [the first one](FINGERPRINT.md). It opens the codes and nothing else. Each of the two needs a touch of its own. Where a finger opens the vault, Vault offers this after the codes were opened with the passphrase once |
| The passphrase | Always works. After a restart of the phone and every three days it has to come first. Once is enough for both, because it is the same one |
| The recovery key | Opens both files, and both get a new passphrase and a new recovery key at once |

The codes close when Vault locks. An open vault with closed codes shows where the codes are, never one of them. As long as they are open, the whole app counts as a page with a secret, because a code can be on any login.

**An old or lost file of codes** is treated like an old vault: Vault compares it with the backups, and a person chooses the copy to go on with. The passwords stay open meanwhile.

### Changing the passphrase

Both files get new locks and a new key. Two files cannot change in one step, so there are three:

1. The changed codes are written beside the present ones. They do not count yet.
2. The vault changes. From here on the new passphrase is the right one.
3. The changed codes count.

| The phone stops | Then |
| --- | --- |
| before 2 | Nothing has changed. What was written beside the codes is dropped |
| between 2 and 3 | The next opening of the vault with the new passphrase does step 3. Nobody has to do anything or remember the earlier one |
| after 3 | Everything is changed |

[The chamber format](CHAMBER-FORMAT.md#two-chambers-with-the-same-secrets) says why this is safe. The proposal wanted to ask for the earlier passphrase in the second case. That is not needed any more, and so is the page that was drawn for it.

Changing needs the codes to be open first. There is one exception: whoever opens the vault with the recovery key, while the codes have another one after an older vault was brought back, changes the vault alone. Otherwise somebody who forgot the passphrase of the codes could never change that of the vault. When somebody opens the codes later, Vault says that they still have another passphrase.

### Backups

Each declared part must be nonempty. The native reader checks the total length before extracting either part and still checks each copy. The browser checks only the version 1 table and file size. Older files need the native app. The [round-trip check](../README.md#check-a-sample-android-backup) uses a synthetic export from the Android bridge. Only the native restore tests whether both chambers open and the code still belongs to the original login.

The phone may already have a sealed second file before anyone adds a code. Its presence says nothing about the number of saved codes. The browser reports only the sections and whether their lengths fit.

A backup becomes one file with both sealed files in it, so that nobody can forget one. It says how many parts it has and how long each is, in this order: `GCVBACK`, the version 1 and the number of parts, then for each part its kind (1 is the vault, 2 are the codes, in this order) and its length in 8 bytes, lowest first, then the parts. Whatever does not fit exactly is refused. Backups from before hold only the vault. They can still be brought back, and Vault says that no codes are in them. On the phone itself, a backup is two files beside each other.

Bringing back opens both with the secrets of that time. If the codes need another passphrase, the vault comes back and Vault says so. The codes then wait in the backup.

While the codes are closed, Vault can tell only from a file that is the same whether a backup has all of them. If it is not, the dashboard says that they may be newer.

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
| 2 and the text | Service, 1 to 200 bytes. If a website gives only one name, it is this one |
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

**On Linux** there is no camera yet. Three ways are left:

| Way | What it needs |
| --- | --- |
| A picture | The desktop's own window for choosing a file. Vault sees only the chosen one: PNG or JPEG, at most 64 MiB. One with more points is made smaller |
| What was copied | A picture of the square code, such as a screenshot, or its link. Vault looks at the clipboard only when somebody clicks there, and never by itself |
| Typing the key | As on Android |

Then Vault shows what it found, with the code of this moment, and a person says to which login it belongs. After that it shows the code large, because the website now asks for it, and offers to keep the website's recovery codes too.

**Whatever is read is foreign.** A code on a website can carry a wrong name. So Vault shows the name, and refuses another kind of code, a setting that comes twice and an unknown function. A setting that Vault does not know, such as the address of a picture, is left out and never followed. A code for a Wi-Fi or a website is named as what it is.

The reading is done by [rqrr](https://github.com/WanzenBug/rqrr) in Rust, without unsafe code. If it stumbles over a picture, that counts as "nothing found". A picture has at most 16 million points, and one with several codes gives nothing, because nobody can say which one was meant. The camera is used through Android itself, without a further library and without Google's services. No picture is stored, and what was looked at is cleared.

## Using a code

- The page "TOTP" and the login show the code with a ring that empties. A tap copies it, and the clipboard is cleared as for a password. In the last five seconds the next code is shown beside it.
- A code counts as a secret: the page is covered when Vault is left, and screenshots follow the setting for passwords.
- A screen reader says the digits one by one, and once how long the code still lasts. It does not count down aloud.
- Codes need the right time. Vault has no way to ask for it, so the page for support leads to Android's page for it.
- [A page for one code](ONE-TIME-CODE-DETAIL.md) keeps tap-to-copy and adds a separate Manage action; names and links may change, the key stays the same, and removal needs a fresh confirmation. Old backups are not deleted.

**Different on Linux:**

- The codes open with the passphrase, because this app has no fingerprint. Somebody who came from a login returns to it afterwards.
- The sidebar says how many codes there are only while they are open.
- A page for one code stays while another window is in front, because that is where the website is. Vault is covered meanwhile. Only the question about removing a code is taken back.
- Few logins are offered at once, and typing a part of a name finds the others.

**The command line and assistants** see the passwords only. A code will be a request of its own that a person agrees to each time, like [showing a secret](CREDENTIAL-BROKER.md).

## Moving in

Another password manager keeps the keys of its codes beside the passwords. Vault gives them their own place, as the owner approved the drawings on January 1, 2027.

**From a file.** What was found names the codes as things of their own. If the codes are closed, Vault asks for the finger or the passphrase before it stores anything. Then the codes are stored first, each with the number that its login is about to get, and the logins after that. So a key that Vault can use never reaches the file of the passwords. If the logins cannot be stored, the new codes are taken out again. If the device goes off in between, the codes are there without their login. Bringing in the same file once more gives them their login.

**Codes that came along before.** They lie covered in the record "Name, more". The dashboard says how many there are. A page shows which ones move, which are at their place already, and which stay. They are stored behind their own lock first, and only those that are there then are taken out of the record. A record that has nothing else goes. If it stops in between, a code is at both places, and Vault offers the same again. A vault that has no second lock yet makes it on the way.

What Vault takes as a code: a secret field called `totp`, as each of the readers names it, or a secret field that begins with `otpauth://`. A key alone gets the name and user name of its login. A link keeps its own names, and what is missing comes from the login.

What stays where it is, and is said:

- **Kinds that Vault cannot make,** such as Steam and codes that count. They stay covered.
- **Codes of a login that somebody hid.** Vault does not mention them, because a name at TOTP would give the login away.
- **Earlier backups.** They still have the keys beside the passwords. Vault asks for a new backup.

If a code is at TOTP already in two versions that do not make the same codes, nothing moves. Vault says so, and changes nothing. Choosing between the two [is not built yet](PLANNED%20FEATURES.md).

If two logins have the same name, the user name in the link decides. If that does not help, the code stands by itself. In a file the login is known, because it stands right before.

The command line has no place for codes, so `gc-vault import` still keeps them covered. The apps offer to move them later.

## Accepted when

With made-up accounts only:

- The examples of RFC 6238 match, and so do the codes of another program for each function, 6 to 8 digits and several lengths.
- With the passwords open and the codes closed, neither the memory of `apps/shared` nor any answer to the app holds a key or a code.
- Every line of the tables above was tried, also by stopping at each point in between, with an old file, a changed byte, a finger that was added and a backup with one part.
- Foreign codes: broken, too long, twice the same setting, invisible characters, other kinds, and pictures made to make the reader fail.
- Without the camera's permission everything else works, and Vault asks only once by itself.
- The pages match the approved drawings in light and dark, with large letters and with what a screen reader hears.
- Each check is broken on purpose once, and a test notices.

What was tested, and where:

| Test | What it does |
| --- | --- |
| `core/codes` | RFC 6238, links, typed keys, bytes, pictures, spoiled pictures |
| `qualification/codes` | Compares 3,000 codes with those that Python works out by itself |
| `core/chamber/tests/pair.rs` | Two chambers with the same secrets, stopped at each point of a change |
| `apps/shared/tests/codes.rs` | The lock, the finger, a change that stops anywhere, backups, old files, a vault from before, and moving in, also stopped at each point |
| `apps/linux`, in Rust | Which page each state has, when the next code counts, and pictures: dark ones, clear ones, too large ones, and files that are none |
| `apps/linux/tests/codes.py` | The real window on X11 with the keyboard and what a screen reader is told: each page above, with codes that Python works out by itself |
| `apps/android/tests/codes.py` | The real app on a phone that does not exist, whose camera sees a picture of a website |

Hosted Android 11 and 16 runs on December 28 passed the typed-key and incoming-link checks but did not pass the whole suite. The older-vault test retried the unmasked paper field against the masked passphrase length, and a failure left the synthetic codes file removed for later checks. The test now handles the paper field separately and restores its fixture even on failure. On December 29 the Android 11 run then passed older-vault migration, rollback, fingerprint isolation and passphrase change. The synthetic camera screenshot showed the Wi-Fi QR cut off at the right edge; the camera decoder did not recognize it. The camera-only fixture now places the same QR modules, reduced by an integer factor of two, inside the observed viewfinder, as if the page were held further away and moved into view. The original pictures remain unchanged for the picture-picker check. The camera acceptance and exact-code checks are unchanged. The general Android 16 backup test still waited for the old one-file success message, although the earlier export check verifies two sealed parts. The test now requires the paired-restore success message, a restored login, and a separately unlocked empty codes chamber; a missing or mismatched codes file cannot satisfy this test. Hosted verification is still needed; no camera or backup qualification is claimed. The next hosted run decoded and classified both camera pictures on Android 11 and 16. Android 16 still failed the clipboard paste check. The synthetic test now selects the supported 60-second clipboard setting, pastes before the additional list check, and compares against the code at copy time. The former migration fixture copied the old main chamber back after reconciliation had advanced its separate Android counter; subsequent tests correctly refused that stale chamber. Migration now uses a fresh synthetic vault as the final test and checks that the original login and empty codes chamber survive reopening. Both explicit old-code rollback and wrong recovery-key checks remain. Further hosted verification was completed on December 29 at exact revision `a3855cb50670777634dc871ff4f653d5599e22ba`. [Android run 52515787532](https://github.com/GoreeCloud/vault/actions/runs/52515787532) passed all eight jobs including both camera/code and both general app suites; [MFA qualification run 52515787518](https://github.com/GoreeCloud/vault/actions/runs/52515787518) passed, including 3,000 codes compared with Python. Linux, moving-in, simulated TPM, and command-line runs also passed at this revision. This is synthetic hosted evidence only. No real phone, no real camera and no real website was tried yet.

## Order

1. Done: `core/codes`, the second file in `apps/shared`, and the pages on Android.
2. Done: [a page for one code](ONE-TIME-CODE-DETAIL.md): another name, another login, removing it.
3. Done: the pages on Linux, with everything above except the camera.
4. Done: moving in, on both.

## Later

- A passphrase of their own for the codes, as a choice in the settings.
- HOTP, which has to store a new count for each code, and Steam.
- Taking over from Google Authenticator, Aegis, 2FAS and others, and moving out.
- [Vault Auth](PLANNED%20FEATURES.md#the-apps), the app of its own. It asks Vault, as [Vault Passkey](PASSKEY-APP.md) does, and reaches this file only.

Sources: [RFC 6238](https://www.rfc-editor.org/rfc/rfc6238), [RFC 4226](https://www.rfc-editor.org/rfc/rfc4226), [how the links are written](https://github.com/google/google-authenticator/wiki/Key-Uri-Format), and [a proposal to make that a standard](https://datatracker.ietf.org/doc/draft-andesco-otpauth-uri/), which is not finished. Read on December 27, 2026.
