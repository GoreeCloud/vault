# A page for one time code

| Document control | Value |
| --- | --- |
| Internal revision | rev.4 |
| Last edited | 2027-01-01T16:26:56-06:00 |
| External edition | Not assigned |

**Owner approved the drawing and implementation on December 31, 2026. Built in the preview for Android with made-up data, and tested on emulated phones with Android 11 and 16. No real phone was tried.** The next step after [the Android one-time codes preview](ONE-TIME-CODES.md#order) is changing the name, its login and removing a code. This follows the merged synthetic preview in [#54](https://github.com/GoreeCloud/vault/pull/54). The separate chamber, lock and backup contract stay the same.

## The drawing

![Proposed Android detail, edit and removal screens in light and dark](one-time-code-detail.svg)

These are layout drawings, with made-up data. The implementation uses the existing Vault typography, colors, spacing, controls and screen-reader behavior. It must also work at large text sizes without truncation or horizontal scrolling. In the list and on the login, tapping the code still copies it. An additional separately labeled "Manage code" button opens its page. A keyboard or screen-reader user reaches both distinct actions. A ring and the next code behave as they do today.

## What a person can do

- **Detail:** show the service, account, current code, countdown and linked login. Copy is explicit. "Edit code" leads to a page for metadata, not the seed. "Remove code" leads to a separate confirmation; do not delete on the first tap.
- **Edit:** service is required, account optional. Use the existing core text limits and refusal rules. Keep the existing key, algorithm, digits and period unchanged; replacing those is a new-code operation. Choose one visible login from the same eligible-login list as adding a code, or "No login". Never preselect a different account based on a similar name. Cancel or Back leaves everything unchanged.
- **Remove:** identify the selected service and account again. Explain that removing it from Vault does not turn off two-step sign-in at the website, and older backups can still hold it. Explicit confirmation removes only this code; the password and other codes remain. Cancel, Back, dismissal or locking do not remove anything. No undo that retains a decrypted seed outside the chamber.
- **Close:** if Vault closes, returns to the cover, or loses the code lock/session, destroy the edit/confirmation state and clear sensitive UI. Reopening the app must not resume a destructive action.

## What must be true beneath the page

The shared model owns the edit and remove commands. The Android bridge only passes an opaque code-selection handle and permitted metadata; there is no operation to return, replace or log the seed, and CLI, assistants, Linux and network access gain nothing. The handle must refer to the exact current item and open-session generation, never merely a row index from an earlier view. Refuse a locked, missing, malformed, removed, stale or conflicting item. A changed or hidden/deleted target login is refused; no implicit attachment or use of a merely similar label. Never list hidden logins.

Validate all edits before writing. A saved edit changes only metadata and the existing modified time; use the existing record encoding and protected chamber transaction, no new cryptography, format, key derivation or counter behavior. Keep the existing duplicate-code refusal. If there are competing versions of an item, do not silently overwrite the version chosen for display; refuse and require an explicit reconciliation path. Such a code can still be seen and copied as long as all its versions make the same codes, so that another name on another device keeps nobody out of a website. Versions with different keys, or one that cannot be read, are never guessed. The logins of all versions keep their marks. Choosing between versions has no page yet; it comes with use on several devices.

The codes file remains authoritative for links. After saving a code change or removal, derive the old and new password-side markers from all surviving code records: remove a marker only if no other code belongs to that login, add it only for a real linked login, and leave unrelated links alone. If interruption happens before marker updates finish, the next separately unlocked codes session repairs them idempotently. Do not clear a marker based on an unreadable/conflicting code that could still own it. If a write fails, no success message, no unrelated change, and no automatic replay of a stale confirmation. The real stored state, counters and backup status determine the result on reopening.

A removal uses the existing protected chamber deletion operation and counter. It removes the active record, not the website's second factor or all historical copies. Do not promise secure erasure of older backups, and do not delete backups automatically. A successful edit or removal updates backup freshness using the existing paired backup rules.

## Acceptance plan

Synthetic accounts and disposable storage only. No production qualification is implied.

| Check | Evidence required |
| --- | --- |
| Code metadata | Valid Unicode and existing byte limits; invalid/empty service or invisible characters refused; same test-vector codes before and after label/link edits; no seed in UI messages or diagnostics |
| Association | No login, move A to B, move to no login, two codes for A with one removed, hidden/deleted/non-login targets refused, stale session selection rejected |
| Remove | Dialog identifies one item; cancel/Back/lock do nothing; confirm removes just that record; passwords and other codes unchanged; old backup warning displayed |
| Independent lock | Direct edit/remove messages refused with passwords open but codes closed; new session refuses old handle; no exposed secrets on background, lock or relaunch |
| Transaction and recovery | Stop at each save/marker/counter boundary; reopen with the separate lock; repair only necessary markers; preserve unreadable/conflicting records; no rollback or unintended resurrection |
| Backup | Paired backup/restore follows existing rules; earlier backup can contain removed record; freshness is recomputed; no backup deletion |
| Android | APIs 30 and 36, light/dark, large text, focus order and semantic labels, keyboard/Back, old migration and camera suites still pass; compare screenshots with the approved drawing |
| Existing boundaries | CLI and Linux previews unchanged, no network permission, no new dependency; exact-head protected CI and independent review before promotion |

Implementation: shared selection and mutation commands, protected chamber transactions, bridge and Android pages, and synthetic positive/negative tests. The author compared the screenshots of the emulated phones with the approved drawing on January 1, 2027, in light and dark and with large text. One thing differs: the logins are a list on the same page, as when a code is added, and not a page of their own. Linux has the same page since January 1, 2027, from drawings of its own. Moving in remains separate. Physical phone, real screen reader, independent security and release gates remain outstanding.
