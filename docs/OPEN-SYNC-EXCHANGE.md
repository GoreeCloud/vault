# Vault copies through Open Sync

Status: proposal, December 22, 2026. Built and tested as [a separate crate](../qualification/open-sync) with made-up data, against Open Sync at `3aefadb`. No app uses it, and Open Sync has no network connection yet. The rules for combining copies are in [one chamber on several devices](SHARED-CHAMBERS.md).

## How it works

Every device stores its own sealed copy on the server and takes in everybody else's. One exchange does this:

1. Read all copies.
2. Combine them with the chamber on this device, in one save.
3. Store this device's copy, if it is not there already.

There is no queue. The chamber file is what waits to be sent, so a device that was offline for a month needs nothing special.

| Question | Answer |
| --- | --- |
| What does the server see? | Sealed bytes, how many devices there are, when each one stores something, and roughly how much. Not the items, their names, or the device names inside record names. |
| Where is a copy kept? | Collection `vault` / `chamber-<number>` / `copies`. Records are named after the store label, which is random and already readable on the outside of a copy. |
| What if a copy is larger than a record? | It is cut into pieces of 64 KiB. A piece says which save it belongs to and how many there are. The chamber authenticates the whole. |
| What if an upload breaks off? | Each device has two places and writes to the one that does not hold its latest complete copy, as the chamber file does. The earlier copy stays until the new one is complete, and the upload continues where it stopped. |
| What if an answer is lost? | The device looks again. A repeated request has the same name, so it is never stored twice. |
| What if the server loses data or goes back in time? | The next exchange fills it again. Old copies add nothing. |
| What does it cost the TPM? | At most one counter change for each exchange, however many copies arrive, and none without news. |

## After a loss

Reporting a loss has two halves, and the app must do both: the new passphrase in Vault, and removing the device in Open Sync. Until it is removed there, a thief can still store junk, spoil what others stored, or use up the space.

A copy under an unknown key makes a device ask whether the passphrase was changed. If the person says no, the copy is removed from the server too. Otherwise the same question would come back every time, and the device would never send again. If the person was wrong, the device that did change it stores its copy again.

## What Open Sync must offer first

| Need | Why | Today |
| --- | --- | --- |
| **Forgetting replaced versions** | Vault needs only the latest state of each record. | Every version is kept, and a collection stops for good at 2,048 changes. If five devices save 20 times a day each and every save reaches all of them at once, that takes about 4 days, because each device stores its own copy again. A thief can fill it on purpose. |
| **Positions that outlive the program** | Reading only what is new | A device starts from the beginning after every start. At the limit that is up to 128 MiB. |
| **A rule for sealed credentials** | Its README says that credentials do not belong in ordinary collections. | Vault is the credential authority that it refers to, and stores only sealed copies. That should be written down as an allowed use, or be refused. |
| Network connection, sign-in with Identity, approval of devices | To be used at all | Planned or experimental |

Vault can reduce the changes too: a device could leave out its own copy when another device has just stored exactly the same contents. That is not done, because the only copy would then belong to a device that might be lost.

## What the tests show

Against Open Sync's own gateway and storage model, with real chamber files and real encryption:

- Changes made apart reached every device, and nothing readable was stored.
- The server was put back to every earlier state in turn, also to an empty one, with and without saying so. Nothing was lost.
- Requests and answers were lost, and an upload of more than 2 MiB broke off after each of its steps.
- A lying server changed, swapped, renamed and withheld records. It could hide news, but not change a device or wear out its counter.
- A lost phone got nothing new, and after its removal it was refused. Records that it had spoiled were written again.
- 300 random histories with three devices: about 6,700 edits, 7,100 exchanges, 1,800 lost messages and 1,900 servers put back to an earlier state. Everything that was added and not removed was on every device in the end, and nothing removed came back.
- At 2,048 changes the exchange said that the server is full, and every device kept everything.

Against Open Sync's PostgreSQL storage, in a disposable database on the Home Server: the database was restarted, silently restored from an old backup, and restored with an announced recovery, which shut out the old gateway. Nothing was lost, and nothing readable was found in the stored bytes. This run is not part of the hosted checks.

29 parts were broken one at a time. The tests first missed three; tests for those were added, and now all are caught.

## Limits

- **A server can hold back new copies.** A device cannot notice that. The app should show when each other device last stored something.
- Sign-in is only imitated here. Open Sync's Identity adapter was not used.
- Places of devices that no longer exist stay on the server.
- All copies are read into memory at once.
- Tested on Linux only. Checked by the author only.

## Decisions needed

1. Whether sealed Vault copies may use Open Sync collections.
2. Whether Open Sync should forget replaced versions of a record. Without it, this proposal cannot be used.
