# One chamber on several devices

| Document control | Value |
| --- | --- |
| Internal revision | rev.1 |
| Last edited | 2026-12-23T07:12:45-06:00 |
| External edition | Not assigned |

Status: labelled saves were accepted by the owner on December 22, 2026. Shutting out a lost device is proposed. Both are built into `core/chamber` and tested with real encryption and made-up data. [The format](CHAMBER-FORMAT.md#body) is version 4. Nothing sends copies between devices yet.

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
| Linked on one device, and one of the items removed on the other | The link is hidden. It returns only if the item does. |
| One `vault://` name was given to two items | The name stops working for good. It is never guessed which item was meant. |
| Two copies disagree about what one save wrote | Refused. Only someone who has the key can cause it; see [below](#a-lost-or-stolen-device). |

## Phones and other devices without a TPM

A phone put back to an earlier state shows old items until it next receives a copy, and then catches up. Changes it makes in between are combined like any others. It does not need a trusted counter for this.

Offline, such a phone cannot know that it was put back. A device with a TPM can, because its own counter still guards its own file. Combining copies is an ordinary save there and makes one counter change.

## The server

Each device stores its own sealed copy under its own name, in two places in turn, so that an upload that breaks off never costs the earlier one. The server then never has to settle a conflict. [The proposal for Open Sync](OPEN-SYNC-EXCHANGE.md) is built and tested, and shows what Open Sync must offer first.

The server can see how many devices there are, and when and how much each one stores. It can also hold back new copies. No design can detect that from the copies alone, but a person can.

## Seeing when each device last saved

Every device writes its name and the time into the sealed chamber when it saves something of its own. The other devices show that. If the phone says that it saved today and the laptop shows ten days ago, its copies do not arrive.

| Question | Answer |
| --- | --- |
| Who can read the names and times? | Only devices that can open the chamber. |
| Does taking in a copy count as a save? | No. Two devices would otherwise give each other news without end and wear out their counters. |
| What about a device that is only used for reading? | It says once a day that it is still in use, before it sends its copy. That costs one counter change on every device. |
| What if a clock is wrong? | The time shown is wrong, but the order is not: every device counts its own entries. A time in the future is shown as a wrong clock. |
| Who still has the old passphrase? | An entry says which key it was saved under, so the list shows it. |
| What about a device that is no longer used? | A person takes it off the list. That does not shut it out: it returns when it saves again. |

**It is a claim, not a proof.** Whoever has the key can write any entry, so until a loss is reported a thief can make the list say anything. After the report nothing from before counts: such entries are still shown, as devices with the old passphrase, and the first word of a device under the new key replaces its old one. Nothing is ever decided by this list.

A quiet device is not proof either. Perhaps nobody used it. Only a look at the device itself tells the difference.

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
| Changes that a device brings along from the old key can add values, but never replace, remove, link or name anything | The thief could spoil good passwords through a device that has not moved yet |
| Such a value gets a new label, and the old key's list of saves is not believed | A false list would make a new password look like a removed one. A thief could also rewrite what another device had saved: the real password would vanish, or the devices could never combine again |
| Everything a key says about itself is fixed when it is made | The thief could rewrite the old key so that it "ends" the new one |
| If the loss was reported on two devices that did not know of each other, everything that either one still had is kept, even two versions of one save, and no other device may remove it again | The thief's removals, accepted by one device before its report, would be carried out on the other |
| An old passphrase never opens a new key, and can never be chosen again | The thief could set a trap for someone who types the old one out of habit |

Until a device has the new passphrase, it still accepts what the thief sends. Afterwards, such changes show up as second values to choose from. A device's own waiting changes are treated the same way, because it cannot tell them apart. So a removal made there must be repeated, and so must a new link or `vault://` name.

If the passphrase was changed on two devices at once, the first one to notice asks for a third passphrase, which ends both. Two people reporting the same lost phone is the likely case. Something that one of them replaced or removed in between can then show up again, and a person has to repeat it.

**Before the report, nothing protects the chamber.** Every device accepts what the thief sends, removals included. A backup brings back what it holds, but only as part of the report. Later, the other devices would take the returned items for removed ones. Without a backup, a removal from before the report stands. So the "I lost a device" step must offer a backup, and each device should keep one.

An item stays on the list of passwords to change until the person says that the password was changed where it is used. Correcting a title does not take it off.

An ordinary passphrase change uses the same steps, but waiting changes count in full and no list is shown.

## What the tests show

The rules, with real encryption but quick passphrase checks, because these tests change keys thousands of times:

- 1,000 random histories with four devices, a server that hands out old copies, and devices put back to earlier states: about 24,000 saves and 6,000 restores. After every step, items and links were compared with a separate record of what should be there. Nothing was lost or brought back.
- The devices often change the same items and give out the same names: about 1,650 conflicts and 440 disputed names. A retired name never came back, and no name moved to another item.
- Combining in any order and grouping gave the same result.
- In about 11,500 cases a device received a copy with nothing new, and nothing changed.
- 500 random histories with three devices and a thief who edits, removes, rewrites earlier saves, claims false ones and uses the server freely under the old key: about 5,100 thief saves and 1,200 rewritten ones. Everything that was in the chamber when the loss was reported stayed, unless a device with the new key changed it. So did about 2,600 values that devices brought along. All devices ended up the same.
- 2,000 random histories in which two people report the loss at different times, after the thief reached their devices in different ways and told them different things: everything that either one still had when reporting, or added afterwards, was on every device in the end. That includes about 14,000 values that only one of them still had.
- A backup used with the report brought back what the thief had removed, on every device.
- After every step, the result was stored and read back unchanged.
- 200,000 random changes to stored bytes either were refused or meant something else, and never crashed the reader. States that cannot exist were refused.

Through real files with full-cost passphrase checks, each device with its own file and its own counter:

- A save on one device was accepted on the other. An older file, or the other device's file, in a device's own place was refused by its counter.
- An old copy from the server changed nothing and made no counter change.
- A changed copy, and a copy of another chamber with the same passphrase, were refused.
- A phone restored together with its counter got its lost work back from the laptop and kept its new work.
- After a passphrase change, copies under the old key were refused. The other device was given the new passphrase once, took the new key, and kept a change that was still waiting.
- A device that had seen an unknown key sent nothing until that was settled, also after a restart, and also when its counter would not let it save the question. Two current keys are remembered the same way.
- A thief with the phone's file, its key and the old passphrase could not open what was saved after the loss was reported, and could not remove a password through a tablet that had not moved yet.
- A separate reader, written from the format document in another language, read a chamber with a conflict, a link, a retired name, an ended key, a second current key and two devices.
- Two devices exchanged copies again and again, and neither counter changed.

The list of devices, also in 300 random histories with wrong clocks, old copies and devices put back to earlier states: in the end every device showed the last word of each one. A thief's entries, with the highest possible count, did not outlast the report. When two people reported the loss apart, one list remained.

77 parts of the rules, the encoding and the live chamber were broken one at a time. The tests first missed four of them; tests for those were added, and now all are caught. With the list of devices and its display came 52 more. The tests first missed six; after more tests all are caught.

**A hole in the earlier rules.** The first model took over the labels of an ended key. A thief knows those, and could send one device something else under the label of another device's waiting save. Then the real password was dropped, or the two devices refused each other's copies for good. Two tests against that model showed both. Values from an ended key now get new labels.

A save that existed only on the device that was put back is gone. Nothing can bring that back.

## Limits and open work

- **Until the loss is reported, a thief can keep devices apart** by telling them different things about one save. Their copies are then refused. Reporting the loss settles it.
- **One narrow case can still drop a change.** The thief rewrites a save that one device had only sent to the server. A second device accepts that, reports the loss, and a person replaces or removes the forged value there. When the first device then moves, its own value looks like one that was replaced on purpose.
- **Junk counts.** A thief can fill a chamber up to its limit through a device that has not moved. It must be removed there first.
- **A server that works with the thief** can hide the new key from a device. That device then keeps sending under the old key. So the owner must open every device after a loss. The list of devices shows which ones still have the old key.
- The thief can also upload junk that makes devices ask about a passphrase change that never happened. Answering "nobody changed it" removes that junk from the server, but the device must be removed there as well, or it does the same again.
- **Adding a device** has a [proposal](ADDING-DEVICES.md), which the trial program plays through. No app uses it.
- **If a device's counter is lost**, a person picks a copy, and an exchange with another device brings back the rest. See [when the counter is lost](LOST-COUNTER.md).
- The list of saves costs about 0.6 MB a year for five devices with 20 saves a day each. Shortening it safely is open.
- Every copy is the whole chamber. That is simple, but large chambers would send a lot for a small change.
- Different people sharing one chamber, with different permissions, is a separate question. Everyone who holds the key can change everything.

## Before this is used

| Step | Done when |
| --- | --- |
| Exchange of sealed copies | An app calls for the daily sign of life before it sends, and shows the list. The chamber keeps the list, and the trial program shows it |
| Choosing between two values | A person can see both and pick one without a keyboard shortcut or a mouse. The [trial program](../qualification/trial/README.md) shows how, with a pretend phone. It is still to be tried with a screen reader and built into an app |
| Reporting a loss | A person is offered a backup in the same step, sees which passwords to change, and is reminded to open every other device. The trial program shows all of it, with one pretend phone |
| Open Sync | It can be reached over a network, and reading can go on from where it stopped. Forgetting replaced versions and keeping sealed copies are settled. The exchange itself is [tested](OPEN-SYNC-EXCHANGE.md#what-the-tests-show) |
