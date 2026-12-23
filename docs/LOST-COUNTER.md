# When the counter is lost

| Document control | Value |
| --- | --- |
| Internal revision | rev.1 |
| Last edited | 2026-12-23T07:12:45-06:00 |
| External edition | Not assigned |

Status: December 23, 2026. The code is in `core/chamber`, and the [trial program](../qualification/trial/README.md) plays it through with made-up data and a counter in an ordinary file. No app uses it, and it was not tried with a real TPM. The same way out was tested with [Keyring's counter service](../qualification/keyring-counter/README.md) and a simulated TPM that had been cleared.

## The problem

The counter says which save of a chamber is the newest. It can be gone: the TPM was cleared, the main board was replaced, or it is a new computer. Then no chamber opens by itself. The passwords are not lost, because every copy still opens with its passphrase or recovery key. But nothing can prove which copy is the newest, so a person has to decide.

Making a new counter is Keyring's part and is described [there](https://github.com/GoreeCloud/keyring/blob/main/qualification/tpm-service/install/RECOVERY.md). This page is about opening the chamber again.

## What the person sees

1. Vault says that the counter does not know this chamber, and that somebody who did not expect this should first find out what happened.
2. The person types a passphrase or a recovery key. Vault opens every copy that it can: the chamber's own file, which is a copy like any other now, and the backups. Another passphrase can be typed for the rest.
3. Each copy is listed with its number of items, the time of its last save, and how it stands to the others.
4. The person looks into as many copies as they like, picks one and confirms. Vault makes a new file from it. No copy is changed.

## How copies are compared

| Way | Good | Bad |
| --- | --- | --- |
| **By the changes that each one includes (used here)** | Every chamber keeps the random labels of all its saves, sealed. A copy that has all labels of another is not the older one, whatever any clock says. It also shows when each has something that the other lacks. | Works only for copies that open. |
| By the number of the save | Readable without the passphrase. | Each device counts for itself, and so does a restored chamber. Equal numbers can mean different things. |
| By the time inside the copy | Easy to understand. | A claim of a device whose clock can be wrong. It is shown, but nothing is decided by it. |
| By the date of the file | Needs nothing. | Copying a file changes it, and anybody can set it. Not shown. |

| The copy is marked | Meaning |
| --- | --- |
| NEWEST | The counter does know it, and names exactly this save |
| OLD | The counter knows later saves of the same file |
| OLDER than another | The other one has all of its changes and more |
| DIFFERENT from another | Each has changes that the other lacks |
| BEFORE THE NEW PASSPHRASE | Only the earlier passphrase opens it |
| BEFORE THE LOSS | It was made before a lost device was reported. That device has its key, so it can open a chamber restored from it |

The last mark matters most. Restoring such a copy quietly undoes the report. The person is told to report the loss again.

## Afterwards

- **Another device helps more than any choice here.** If a phone shares the chamber, exchanging copies with it brings back everything that the chosen copy lacks and the phone has, removals included. This also works if the oldest copy was chosen.
- The restored chamber counts as a new device. It takes the place of the old one on the list of devices, also where another device knows later saves of the old one. If the old one is used after all, because its counter came back, it returns to the list after its next exchange and save.
- The passphrase and recovery key are those of the chosen copy.

## What the tests show

With real files, full-cost passphrase checks and separate counters:

- Copies were compared correctly although the clock had been put back between two saves.
- A new passphrase counts as a change, also when nothing else changed. Copies from before a loss were recognized, also after a further change of the passphrase.
- After the loss of a counter, the oldest copy was chosen on purpose. One exchange with the phone brought everything back, and a removed item stayed removed. Both devices then listed one laptop, not two.
- An old file put in the chamber's place was marked as older than the backup, with and without the counter.
- No copy changed by a single byte. A copy that cannot be written to can be used too.
- Stopping at any question restored nothing. A damaged or missing file left the others usable.
- 48 parts were broken one at a time. The tests first missed six; after more tests all are caught.

## Limits

- **A comparison is no proof.** It finds the newest of the copies at hand. If somebody removed all newer ones, nothing shows it. Only the person can notice that a recent change is missing.
- A file that does not open cannot be compared. Vault says so, but it cannot tell another passphrase from damage.
- Copies on other devices or on a server are not listed. The trial program knows only its own folder.
- If saving was interrupted during a change of the passphrase, one file holds two saves under different passphrases. Only what the typed one opens is shown, without a hint that there is more.
- After a passphrase change on another device, its copy and an older one here can each be marked as DIFFERENT, because changes that move to a new key get new labels.
- The trial program uses a counter in an ordinary file. It cannot be switched to Keyring's service.
- Not tried with a screen reader. Checked by the author only.
