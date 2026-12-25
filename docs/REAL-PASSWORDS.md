# Making Vault safe for real passwords

| Document control | Value |
| --- | --- |
| Internal revision | rev.2 |
| Last edited | 2026-12-25T10:04:01-06:00 |
| External edition | Not assigned |

Status: December 25, 2026. The owner agreed to this plan. The first of its steps is built, for emulated phones and made-up data: [the counter on a phone](PHONE-COUNTER.md). No security chip was touched. Until every line of [the gate](#the-gate) is met, Vault holds made-up data only, and real passwords stay in the password manager that is in use today.

## In short

- **The phone first, Linux after that.** Android already keeps other apps away from Vault's files and memory, has a protected place for keys, and says for certain which app is asking. Linux does none of this between programs of the same person.
- **Three things are missing:** noticing an old copy of the vault that was put back, a key that the device protects, and a check of who is asking. On the phone the second is built, and the first is a small step.
- **They are not enough by themselves.** A format that stays readable, backups that were really brought back, and a properly signed app matter just as much.
- **Real passwords come in small steps.** First a few that do not matter, with the present password manager still in use.

## From whom

| Somebody who | On the phone | On Linux |
| --- | --- | --- |
| finds the device switched off or locked | Protected today by the passphrase | The same |
| copies the vault's file | Has to guess the passphrase, slowly | The same. The file is easier to reach |
| puts back an old file, to undo a changed password or a reported loss | Noticed today only if the counter's file was not put back with it. **To do** | The same. **To do** |
| runs another program on the device | Android keeps it away | It can try to read Vault's memory, and to look like Vault. **To do** |
| changes Vault itself | Android accepts only updates with the same signature. **To do:** a real signature | Possible where Vault is installed for one person only. **To do** |
| controls the whole device, or watches the screen while Vault is open | Nothing helps | Nothing helps |

## 1. Noticing an old copy

Vault asks a counter which save is the newest. The previews keep that counter in an ordinary file, and whoever puts back the whole folder puts it back too.

### On the phone

Android offers apps no counter. These ways could take its place:

| Way | Good | Bad |
| --- | --- | --- |
| **The phone's protected key storage (proposed)** | The system holds it, and not Vault's folder. For every save Vault makes a key there whose name says which save is the newest, and then deletes the one before. Works on every phone that the app allows | Whoever controls the whole phone can put back the key storage too |
| Keys that work only once, on top of that | Where the phone's own chip counts the uses, even that is noticed | Not every phone has it, and Android then counts in software only. Has to be tried on real phones |
| Another device or a server as the counter | Independent of the phone | Nobody could save without a connection |

The proposal is the first way, and the second as an addition where a phone has it, after a trial. It fits [the counter contract](CHAMBER-FORMAT.md#counter-contract) as it is: making the new key is the one moment in which a save becomes the newest.

If a phone loses its keys, nothing is lost. Vault then shows the copies and asks, as it does today [when the counter is lost](LOST-COUNTER.md).

### On Linux

Keyring's counter service keeps the counter in the security chip (TPM) and out of the person's reach. Vault can use it, which was [tested with a simulated chip](../qualification/keyring-counter/README.md). It is not installed anywhere. The trial of the installed service on one computer is a draft in Keyring. It needs the owner's yes and a chip that he names.

A computer without such a chip gets the same service with a file that only the system can write. That stops other programs of the person, but not somebody who takes out the disk. Vault has to say so on the screen.

## 2. A key that the device protects

- **On the phone** this is [opening with a fingerprint](FINGERPRINT.md). It is built and was never tried on a real phone.
- **On Linux** the passphrase is enough for the beginning. A shorter way to open comes later, through Keyring.
- **While Vault is open,** its key and passwords are in memory. On Linux, Vault has to keep them out of the swap file and out of crash reports, and forbid other programs of the same person to look. From Linux 6.5 on there is usually memory that not even the system reads by accident, and Vault should use it where it exists.
- On Android a password passes through a part of the app whose memory nobody can clear for certain. So one goes there only when a person sees, copies or types it, and is dropped right after that.

## 3. Who is asking

One rule for all: **being asked is never enough.** The vault has to be open, a person has to be there, and the one who asks gets the use of one thing, not the vault.

| Who | How Vault knows | What it gets |
| --- | --- | --- |
| The person, in the app | The vault was opened, and locks by itself | Everything. For cards, documents and private keys Vault asks again |
| Vault Passkey, Vault Auth and filling in, on Android | Android names the app, and Vault compares its signature | Only what fits the website or app in front, after one touch |
| Any other app on Android | The same | Nothing |
| Programs of the same person on Linux | **Not for certain.** Linux names the user, not the program | Nothing without a person who agrees in Vault's own window or terminal |
| AI assistants | A connection of their own, as today | Names, making new things and allowed actions. Seeing a secret needs the owner's yes each time |
| Programs that start by themselves | An identity that a person made for them | One purpose, until a date. Later |

For Linux there are three ways to keep other programs away:

| Way | Good | Bad |
| --- | --- | --- |
| Vault runs as the person, as today | Simple, needs no administrator | Everything the person starts can try to reach it |
| **The part that holds the open vault runs as a user of its own (proposed)** | Its files, its memory and the program itself are out of reach. The same package can install Keyring's service | Needs an administrator once. A false window can still ask a person for the passphrase |
| A sandbox around Vault | Limits what Vault can do | Does not limit the others, which is what matters here |

## What else has to be true

1. **The format stays readable.** From the first real password on, every later version opens every earlier file. Files of today are kept as tests forever, and an update is tried on them before it is released.
2. **Coming back was really tried.** A lost phone, a forgotten passphrase and a damaged file, each played through on a second real device from the backup alone. Vault reminds a person until a backup is somewhere else.
3. **A real app.** Its own signature, kept away from GitHub, no door for tests, and a name apart from the preview. An update was tried with a full vault.
4. **A field for a password of one's own.** Today the apps make every login's password themselves, on purpose.
5. **Known weaknesses are looked for** in everything that Vault is built from, before each release and every week after it.

## The gate

Real passwords may go in when each line has its evidence and the owner said yes. Nobody else opens this gate, and passing it on the phone does not open it on Linux.

| Line | Phone | Linux |
| --- | --- | --- |
| An old vault that was put back whole is noticed | A trial on a real phone | With the real chip that the owner named |
| Every confirmed save survives a sudden stop | 100 of them on a real phone | The same with the real service |
| Another app or program gets nothing | Tried with an app made for it | Tried with a program of the same person |
| Memory does not reach the disk | Not in a crash report | Not in swap or a crash report |
| Coming back works | On a second phone | On a second computer |
| An update keeps everything | From each earlier version | The same |
| The parts that refuse, refuse | Mistakes made on purpose, and all noticed | The same |
| Nothing known is open | No serious weakness in any part | The same |

## Steps

| Step | What | Needs from the owner |
| --- | --- | --- |
| 1 | The phone's key storage as the counter, protecting memory on Linux, and test files for the format. On emulated phones with made-up data. One test puts back Vault's whole folder, which goes unnoticed today | A yes to this plan |
| 2 | The same on a real phone, still with made-up data. Fingerprint, sudden stops, a lost phone | A phone for the trial |
| 3 | A signed app apart from the preview, with a field for one's own password | A yes to its name and to where the signing key is kept |
| 4 | Ten passwords that do not matter, for two weeks. The present password manager keeps them too | A yes |
| 5 | Everything, while the present password manager stays as it is for at least a month more | A yes |
| 6 | Linux: Keyring's service with the real chip, and a user of its own for the open vault | A yes, and the name of the computer |

[Filling in, one-time codes and passkeys](SCOPE.md#order) can be built meanwhile with made-up data. They get real ones only through this gate.

## What stays

- Whoever controls the device while Vault is open can see what is opened.
- A person can be talked into typing the passphrase into something that only looks like Vault.
- If the passphrase and the recovery key are both lost, so is the vault. That is on purpose.
- This plan was checked by its author only.

Sources, read on December 25, 2026: Android about [the rules of keys](https://developer.android.com/reference/android/security/keystore/KeyGenParameterSpec.Builder), among them keys with a limited number of uses, which some chips enforce and others leave to software, and [what a deleted key means](https://source.android.com/docs/security/features/keystore/implementer-ref); [which app a key belongs to](https://source.android.com/docs/security/features/keystore); Linux about [one program looking into another](https://docs.kernel.org/admin-guide/LSM/Yama.html) and [memory for secrets](https://man7.org/linux/man-pages/man2/memfd_secret.2.html); [Keyring's service](https://github.com/GoreeCloud/keyring/blob/main/qualification/tpm-service/README.md).
