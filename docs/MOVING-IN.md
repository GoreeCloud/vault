# Moving in from other password managers

| Document control | Value |
| --- | --- |
| Internal revision | rev.5 |
| Last edited | 2027-01-01T19:47:40-06:00 |
| External edition | Not assigned |

Status: December 27, 2026. The previews for Android and Linux have the screens for it, which the owner approved, and the command line has `gc-vault import`. The part that reads the files is in [`core/moving`](../core/moving/src/lib.rs). All of it was tested with made-up exports in each form, and no real export was tried. **Do not bring a real vault into a preview of Vault.** The drawings for [Android](https://claude.ai/artifact/7HVSNP7DjDyerqJNyxSDqb) and [Linux](https://claude.ai/artifact/Stpx5ZcQhkhX3MmkF5tAhr) are private to the owner.

## What can be read

| From | File | What comes along |
| --- | --- | --- |
| Bitwarden, Vaultwarden | `.json`, or the `.zip` with files | Logins, notes, cards, personal details, SSH keys, folders, favorites, extra fields |
| Bitwarden, Vaultwarden | `.csv` | Logins and notes. The JSON file has more |
| 1Password | `.1pux` | Every category that has a kind in Vault. Others become a record with all of their fields |
| 1Password | `.csv` | Logins only |
| Proton Pass | `.zip` or `.json`, not encrypted | Logins, notes, cards, personal details, aliases, Wi-Fi, SSH keys |
| Proton Pass | `.csv` | Logins and notes |
| LastPass, Dashlane, NordPass, KeePassXC, Apple Passwords, Chrome and browsers like it, Firefox | `.csv` | What their file has |
| Anything else | A CSV file whose first line names the columns | Name, user name, password, website, note, one-time code, folder. Columns that Vault does not know come along by their name, covered |

Vault looks at what is in the file and not at its name.

Not yet: exports that are protected with a password, KeePass databases (`.kdbx`) and their XML. Vault says so and what to do instead. The exchange between apps that the FIDO Alliance describes, in which no file lies around, is worth more than all of these. It needs Vault to use the internet or Android's own way for it.

## Rules

1. **Nothing is lost without a word.** What does not come along is named, item by item: passkeys, files, links to other items, what was in the trash, earlier passwords.
2. **What has no place in a login is kept beside it.** A login of Vault has a name, a user name, a website, a note and a password. More websites and extra fields go into a record called "Name, more". In the apps, [one-time codes get a lock of their own](ONE-TIME-CODES.md#moving-in). The command line has no place for them and keeps them in that record, too.
3. **A password is never changed.** Not even a space at its end. If it has a sign that nobody can see, the item is not brought along, and Vault says which one. In names and notes such signs are taken out, and Vault says that too.
4. **First look, then store.** If there are one-time codes, their lock has to be open before anything is stored. A person sees how many there are of each kind, what is different and what is here already, and then agrees. All of it is stored in one step, or none of it. What is the same in every field is not added again, whatever its date. Until then nothing is written, and locking or going elsewhere forgets it.
5. **No secret is repeated** in what Vault says about a file, nor in an error.
6. **A file from elsewhere is not trusted.** At most 256 MB is read and 64 MB of text unpacked. A damaged archive or one that promises too much is refused.

## The file itself

An export shows every password to whoever opens it. Vault cannot protect it. It says so before a person chooses the file. Afterwards the app offers to delete it, and the command line says where it is. Vault makes no copy of the file. On Android, Vault reads it itself, so its text is never in the part of the app that draws the screens. On Linux the desktop shows its own window for choosing, and Vault gets only the file that was chosen. It deletes that file only if it is still the one that it read. A copy can still be in the trash, in a cloud or in the mail. While it is read, its text is in memory, and not all of that can be cleared.

The Linux window test uses a synthetic card whose expiry is set two calendar years ahead of each run, so the import and duplicate checks do not change when the fixed sample card reaches its warning window. The December 28 hosted run caught that date-dependent dashboard assertion; the corrected test awaits hosted requalification. This does not change expiry detection or import behavior.

## Order

1. The reading part, with made-up files. Done.
2. The owner agrees to the drawings: choosing the file, what was found, and deleting it. Done.
3. The screens for Android, and `gc-vault import` on the command line. Done.
4. The screens for Linux. Done.
5. Tried with real exports of test accounts that hold made-up data, one for each product.
6. Exports with a password, and KeePass databases.

Sources, read on December 24, 2026: [1Password about its format](https://support.1password.com/1pux-format/), which names only the first of its categories, so the others need a test account; [Bitwarden about its files](https://bitwarden.com/help/condition-bitwarden-import/) and [the source that writes them](https://sdk-api-docs.bitwarden.com/src/bitwarden_exporters/json.rs.html); [Proton about exporting](https://proton.me/support/pass-export); [the exchange format of the FIDO Alliance](https://fidoalliance.org/specs/cx/cxf-v1.0-ps-20250814.html).
