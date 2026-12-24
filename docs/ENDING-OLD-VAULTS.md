# Ending the old vault after a restore

| Document control | Value |
| --- | --- |
| Internal revision | rev.2 |
| Last edited | 2026-12-24T00:30:17-06:00 |
| External edition | Not assigned |

Status: proposal, built and tested in `core/chamber` and the previews for [Linux](../apps/linux/README.md) and [Android](../apps/android/README.md) with made-up data. Keyring needs no change.

## The problem

A person restores a copy. The restored vault gets a new label and its own entry in the counter. But the counter still has the entry of the vault from before, and that names its very last file as the newest. Whoever kept that file could put it back, and it would open without a warning.

## The way out

After making the restored vault, and before putting it in its place, Vault moves the old entry on by one, to a save that nobody made. Its label is random and is not kept. No file can match it, and the counter never goes back, so nothing from the old vault opens again. Its files stay as they are, and a person can still restore from them.

`retire` in `core/chamber` does this. It is an ordinary `advance` under the [counter contract](CHAMBER-FORMAT.md#counter-contract), so the contract stays at version 2.

## Ways compared

| Way | Good | Bad |
| --- | --- | --- |
| **Move the old entry on to a save that nobody made (used here)** | Works with Keyring's counter as it is. Nobody can start the old entry again, because it still exists. | One more write to the security chip for each restore. The old entry keeps one of a person's 64 places. |
| Let the counter forget the old entry | Frees the place. | A forgotten label could be registered again, together with the first save of that vault. A restored vault's first save already holds everything. Preventing this needs new rules in Keyring, such as labels that the counter chooses. |
| Exchange the old entry for the new one in one step | Frees the place, one write, never half done. | The same danger and the same new rules. |
| Delete the old files | Simple. | Does nothing about a copy that somebody else has. |

Freeing places only matters to somebody who restores dozens of times. If it is ever needed, the second or third way can be added later, and entries that were ended this way can be freed then.

## If something goes wrong

| Moment | What happens |
| --- | --- |
| Before the old entry was moved on | Nothing changed for the person. Vault asks again which copy to restore. |
| After that, before the restored vault is in its place | The same. No copy was lost, and the choice can be made again. |
| The counter gives no answer, allows no more changes, or asks to wait | The restore does not happen, and Vault says why. An unused entry can stay in the counter. |
| The answer was lost | Vault asks what the counter names now. It calls the old vault ended only if that is certain. |

A program that still has the old vault open cannot save any more.

## What the tests show

- Without this step the last file did open again. That was tried first, with the code as it was.
- Afterwards, neither the last file, nor older ones, nor the backups of the old vault opened. The restored vault was not affected, and the old files could still be restored from.
- With Keyring's real service and a simulated TPM the same holds, also after the power was cut. A restore took two writes.
- Eight ways in which the counter can fail or answer wrongly: the old vault was never called ended while it was not.
- 13 parts were broken one at a time. The tests first missed one; after another test all are caught.

## Limits

- **Vault ends only the vaults that it sees among the copies.** If someone restored before, made no backup since, and now an old file is in the way again, no copy tells Vault about the vault in between. Its last file would still open.
- The trial program restores into a new folder with its own counter, beside the present one. It ends nothing, on purpose.
- If a counter was lost and comes back, because the old security chip is used again, its entries come back too.
- Not tried with a real TPM. Checked by the author only.
