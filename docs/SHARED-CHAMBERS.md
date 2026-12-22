# One chamber on several devices

Status: proposed design. The rule for combining copies is tested as [a model with made-up data](../qualification/sharing). It is not part of the chamber format, and nothing sends copies between devices yet.

## The problem

Each device keeps its own chamber file, and its counter only knows the saves made there. A phone cannot tell whether a different file from the laptop is newer, older or made separately. Two devices that are offline would also give the same number to different new items.

The server between them is not trusted. It can lose copies, delay them or hand out old ones. It never opens a chamber.

## Choices compared

| Design | Good | Bad |
| --- | --- | --- |
| **One shared counter.** The Home Server decides which save is current. | Simple. Never a conflict. | Nobody can save while the Home Server is off or out of reach. |
| **Numbered saves.** Each device numbers its own saves. | Copies stay small. | A phone restored from a backup reuses numbers, and a change is silently lost. A test shows this. Phones have no counter that would prevent it. |
| **Labelled saves (recommended).** Every save has a random label, and each copy lists the labels of all saves it includes. | Works offline. An old copy cannot undo anything. A restored phone cannot reuse a label. | The list grows by 16 bytes for every save. |

## How labelled saves work

1. A save gets a random label. New items are named after it, so two devices never pick the same name.
2. Every copy lists the saves it includes. If a copy lists a save but no longer has what that save wrote, it was replaced or removed on purpose. If it does not list the save, it has not heard of it yet.
3. Any two copies can therefore be combined. The order does not matter, and all devices end up with the same result.
4. An old copy lists only saves that are already known, so combining with it changes nothing.

| What happened on two devices | Result |
| --- | --- |
| Different new items | Both are kept |
| The same item was changed on both | Both values are kept until a person chooses one |
| Changed on one, removed on the other | The changed item stays, because losing a new password is worse than seeing an old item again. Its `vault://` names stay retired. |
| One `vault://` name was given to two items | The name stops working for good. It is never guessed which item was meant. |
| Two copies disagree about what one save wrote | Refused. That should be impossible. |

## Phones and other devices without a TPM

A phone put back to an earlier state shows old items until it next receives a copy, and then catches up. Changes it makes in between are combined like any others. It does not need a trusted counter for this.

Offline, such a phone cannot know that it was put back. A device with a TPM can, because its own counter still guards its own file. Combining copies is an ordinary save there and makes one counter change.

## The server

Each device stores one sealed copy under its own name, and only ever replaces that one. The server then never has to settle a conflict. This fits Open Sync, which keeps records it cannot read and leaves conflicts to the app.

The server can see how many devices there are, and when and how much each one stores. It can also hold back new copies. No design can detect that from the copies alone, so an app should show when each other device last saved.

## What the tests show

- 1,000 random histories with four devices, a server that hands out any copy it ever had, and devices put back to earlier states: 29,975 saves and 6,088 restores. After every step, the items were compared with a separate record of what should be there. Nothing was lost or brought back.
- Combining in any order and grouping gave the same result.
- In 7,925 cases a device received a copy with nothing new, and nothing changed.
- 10 parts of the rule were broken one at a time, and the tests caught all of them.

A save that existed only on the device that was put back is gone. Nothing can bring that back.

## Limits and open work

- The model trusts every copy. In real use, each one must first be opened with the chamber's key, which proves that it came from someone who holds that key.
- **Lost or stolen device.** The passphrase must be changed, which gives the chamber a new key. How the other devices move to that key, and what happens to changes still waiting under the old one, is not designed in detail or tested.
- **Adding a device** needs a way to confirm that it is the right one.
- Links between items are not modelled yet.
- The list of saves costs about 0.6 MB a year for five devices with 20 saves a day each. Shortening it safely is open.
- Every copy is the whole chamber. That is simple, but large chambers would send a lot for a small change.
- Different people sharing one chamber, with different permissions, is a separate question. Everyone who holds the key can change everything.

## Before this is used

| Step | Done when |
| --- | --- |
| Chamber format version 3 | Random item names, several values for one item and the list of saves are specified, stored and tested, including damage |
| Exchange of sealed copies | A wrong key, a changed copy and another chamber's copy are refused |
| Changing the key on all devices | A removed device can no longer read new saves, and no waiting change is lost |
| Choosing between two values | A person can see both and pick one without a keyboard shortcut or a mouse |
| Open Sync | The exchange is tested through its real interface, with the server restarted and rolled back |
