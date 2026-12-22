# One chamber on several devices

Status: labelled saves were accepted by the owner on December 22, 2026. Shutting out a lost device is proposed. Both are tested as [a model with made-up data](../qualification/sharing). Neither is part of the chamber format, and nothing sends copies between devices yet.

## The problem

Each device keeps its own chamber file, and its counter only knows the saves made there. A phone cannot tell whether a different file from the laptop is newer, older or made separately. Two devices that are offline would also give the same number to different new items.

The server between them is not trusted. It can lose copies, delay them or hand out old ones. It never opens a chamber.

## Choices compared

| Design | Good | Bad |
| --- | --- | --- |
| **One shared counter.** The Home Server decides which save is current. | Simple. Never a conflict. | Nobody can save while the Home Server is off or out of reach. |
| **Numbered saves.** Each device numbers its own saves. | Copies stay small. | A phone restored from a backup reuses numbers, and a change is silently lost. A test shows this. Phones have no counter that would prevent it. |
| **Labelled saves (chosen).** Every save has a random label, and each copy lists the labels of all saves it includes. | Works offline. An old copy cannot undo anything. A restored phone cannot reuse a label. | The list grows by 16 bytes for every save. |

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

## A lost or stolen device

Assume the worst: whoever has the phone can open its copy, knows the passphrase and can reach the server.

**What the owner does**

1. On another device, choose "I lost a device" and a new passphrase. The chamber gets a new key and a new recovery key. If something is already missing or changed, use a backup from before the loss in this same step.
2. Type the new passphrase once on every other device.
3. Change the passwords on the list that the chamber shows. The thief may have those, and no new key can take them back.

| Way to give the other devices the new key | Good | Bad |
| --- | --- | --- |
| **Type the new passphrase on each device (recommended)** | Needs nothing new. Works without a server and on any device. | One step for each device. |
| Give every device its own key pair and send the new key to each | Nothing to type. | More cryptography to get right, and a list of trusted devices that a thief would try to change. It can be added later. |
| Only block the phone at the server | Easy. | The phone still has the key. Any copy that it gets can be read. |

**The rules, and what each one stops**

| Rule | Without it |
| --- | --- |
| The new key is never sent under the old one | The thief would read it |
| A device that sees an unknown key asks, and sends nothing until that is settled | It would go on sending new passwords that the thief can read |
| A device with the new key ignores every copy under an ended key | The thief could go on making changes |
| Changes that a device brings along from the old key can add values, but never replace, remove or name anything | The thief could spoil good passwords through a device that has not moved yet |
| Only saves that brought such a value are listed as known | A false list would make a new password look like a removed one |
| Everything a key says about itself is fixed when it is made | The thief could rewrite the old key so that it "ends" the new one |
| If the loss was reported on two devices that did not know of each other, everything that either one still had is kept, and no other device may remove it again | The thief's removals, accepted by one device before its report, would be carried out on the other |
| An old passphrase never opens a new key, and can never be chosen again | The thief could set a trap for someone who types the old one out of habit |

Until a device has the new passphrase, it still accepts what the thief sends. Afterwards, such changes show up as second values to choose from. A device's own waiting changes are treated the same way, because it cannot tell them apart. So a removal made there must be repeated, and so must a new `vault://` name.

If the passphrase was changed on two devices at once, the first one to notice asks for a third passphrase, which ends both. Two people reporting the same lost phone is the likely case. Something that one of them replaced or removed in between can then show up again, and a person has to repeat it.

**Before the report, nothing protects the chamber.** Every device accepts what the thief sends, removals included. A backup brings back what it holds, but only as part of the report. Later, the other devices would take the returned items for removed ones. Without a backup, a removal from before the report stands. So the "I lost a device" step must offer a backup, and each device should keep one.

An ordinary passphrase change uses the same steps, but waiting changes count in full and no list is shown.

## What the tests show

- 1,000 random histories with four devices, a server that hands out old copies, and devices put back to earlier states: about 24,000 saves and 6,000 restores. After every step, the items were compared with a separate record of what should be there. Nothing was lost or brought back.
- The devices often change the same items and give out the same names: about 2,100 conflicts and 600 disputed names. The first version of this test had 73 conflicts counted this way, and no names. A retired name never came back, and no name moved to another item.
- Combining in any order and grouping gave the same result.
- In about 11,700 cases a device received a copy with nothing new, and nothing changed.
- 500 random histories with three devices and a thief who edits, removes, claims false saves and uses the server freely under the old key: the thief made 5,125 saves. Devices that had not moved yet combined 2,869 copies from the server, the thief's among them. Devices that had moved refused 2,939 copies under the old key. Everything that was in the chamber when the loss was reported stayed, unless a device with the new key changed it. All devices ended up the same.
- 2,000 random histories in which two people report the loss at different times, after the thief reached their devices in different ways: everything that either one still had when reporting, or added afterwards, was on every device in the end. That includes about 10,000 values that only one of them still had. The first version of the rules failed this.
- A backup used with the report brought back what the thief had removed, on every device.
- After every step of the thief's histories, and at the end of the others, the result was stored and read back unchanged.
- 39 parts of the rules and the test encoding were broken one at a time, and the tests caught all of them.

Six more tests carry the model inside real sealed chamber files. Each device has its own file and its own counter:

- A save on one device was accepted on the other. An older file, or the other device's file, in a device's own place was refused by its counter.
- An old copy from the server changed nothing and made no counter change.
- A changed copy, and a copy from another chamber with the same passphrase, were refused.
- A phone restored together with its counter got its lost work back from the laptop and kept its new work.
- After a passphrase change, copies under the old key were refused. The other device was given the new passphrase once, took the new key, and kept a change that was still waiting.
- A thief with the phone's file, its key and the old passphrase could not open what was saved after the loss was reported, and could not replace a password through a tablet that had not moved yet.

A save that existed only on the device that was put back is gone. Nothing can bring that back.

## Limits and open work

- The model trusts every copy. Each one must first be opened with the chamber's key, as the file tests do, which proves that it came from someone who holds that key.
- **Labels must be secret.** Today a save's label is readable on the outside of the file. The labels used here must be separate and sealed inside. A test shows that a thief who learns one can block combining, though nothing is lost.
- **A server that works with the thief** can hide the new key from a device. That device then keeps sending under the old key. So the owner must open every device after a loss, and an app should show which ones still have the old key.
- The thief can also upload junk that makes devices ask about a passphrase change that never happened. The account must be blocked at the server as well.
- Most rules for a lost device are tested with imitated encryption. The central ones are also tested with real files.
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
| Changing the key on all devices | The rules above hold with real encryption, and the list of passwords to change is shown |
| Choosing between two values | A person can see both and pick one without a keyboard shortcut or a mouse |
| Open Sync | The exchange is tested through its real interface, with the server restarted and rolled back |
