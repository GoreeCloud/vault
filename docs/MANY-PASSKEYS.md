# Several passkeys in one login

| Document control | Value |
| --- | --- |
| Internal revision | rev.2 |
| Last edited | 2026-12-25T10:04:16-06:00 |
| External edition | Not assigned |

A login in Vault is an account. It can have a password, codes, notes and any number of passkeys. Some websites, such as GoreeCloud Identity, want a passkey of its own for each device. All of them belong into one login. This page says how that is stored and what Vault does with it. The code is in [`core/records`](../core/records/src/passkeys.rs) and [`apps/shared`](../apps/shared/src/vault/passkeys.rs).

Status: December 25, 2026. The rules are built and tested with made-up data, and [the preview for Android](../apps/android/README.md) shows them as the owner approved it. No app makes or uses a real passkey yet.

## Card and key

Every passkey is a thing of its own, with its own key, name, dates and end. Vault keeps two parts of it apart:

- **The card** says what a person has to know. It is in the vault, goes to every device, and is in every backup.
- **The key** is where its kind allows it, and never on the card.

| Kind | Where the key is | What Vault can do |
| --- | --- | --- |
| In the vault | [A chamber of its own](PASSKEY-APP.md) for passkeys, on all devices and in backups | Sign on every device |
| On one device | The protected place of that device. Nobody can read or copy it, not even Vault | Sign on that device only. All other devices show the card |
| In a security key | In the key that a person plugs in | Nothing. The card says that it exists |

A link leads from a card to its login, the same kind of link that [sorts items into folders](RECORDS.md#places). So two devices can add passkeys to one login while apart, and both are there afterwards. A login has no list that one device could overwrite.

## What a card holds

A card is [a record](RECORDS.md) of the kind "your own", with the name that a person gave. A version of Vault that knows no cards shows it as a record and loses nothing.

| Field | Content |
| --- | --- |
| `vault-passkey` | Who has the key: `vault`, `device` or `security-key` |
| `id` | Number of the passkey, in small hexadecimal digits |
| `website` | The address that it was made for |
| `account` | Account name, from the website |
| `user` | The user's number at the website, in small hexadecimal digits |
| `device` | The device that it belongs to, in a person's words |
| `made` | When it was made, in seconds since 1970 |
| `used` | When it last signed somebody in. Vault writes this at most once a day, because each change uses up a little of [the counter](CHAMBER-FORMAT.md#counter-contract) |
| `aside` | Since when it is put aside |

- Only a security key may lack `id` and `user`, because a person can write it down by hand.
- Fields that a later version adds stay as they are.
- A card that breaks a rule is shown as one that cannot be read. It is never offered, changed or removed by Vault.
- If two devices changed one card while apart, the later change counts. A use is never forgotten, and a passkey is aside only if both devices put it aside.

## A new passkey

| Choice | What happens |
| --- | --- |
| **Add to a login** (suggested) | The passkey joins those that are there. None of them changes |
| Instead of one of them | The new one takes its place. The old one is put aside and stays, because Vault cannot know whether the website already accepts the new one |
| A login of its own | Vault makes one with the website and the account name. It has no password |

Vault looks for the login in this order: one with a passkey of the same account, as the website numbers it; then the same website and user name; then the same website only. The last kind is on the list but never suggested, because it is probably somebody else's account.

A website can name the passkeys that it knows already, and ask for no second one on the same device. Vault keeps to that. A passkey that belongs to another device is no reason to refuse. One that is in the vault is, because it already works here.

## Signing in

1. Only passkeys for exactly this address count, and only those that the website named, if it named any.
2. Of these, Vault offers the ones whose key is really on this device. One that is aside is never offered.
3. First comes the one that belongs to this device, then one that carries the name of this device, then the one that was used last.
4. If there is only one, Vault suggests it. If there are more, a person picks. Nothing signs without a touch.
5. Security keys are offered below. If nothing works here, Vault says on which device it would.

## Nothing gets lost

- Removing a passkey takes three steps: put it aside, press Remove, and press it again. Vault says to remove it from the website first.
- Removing a login does not remove its passkeys. They are listed as passkeys without a login, and can be moved.
- A passkey that Vault has already is not added twice.
- Backups and restoring hold all cards. A key that belongs to one device cannot be in a backup, so a lost device means a new passkey there. That is why the website should also know one in the vault, or a security key.

## Two logins that are one account

Vault notices logins with the same website and user name. It changes nothing by itself. If a person joins them:

- The login that is open stays. All passkeys, folders and other things that belong to the other one move to it.
- What only the other one has fills an empty place.
- What is different, such as another password, becomes an item that belongs to the login. Nothing is thrown away.
- Vault refuses if one of them is hidden and the other is not, if two devices changed one of them, if a program uses the other one by its name, or if a lost device may know its password. Something could get lost or be forgotten there.

## Not solved yet

- **Two of the screens.** Saving a new passkey and signing in are drawn and approved. A website opens them, so they come with the connection to Android.
- **The keys.** The passkey chamber, the protected place of a phone and the TPM of a computer are not connected. [The library](PASSKEYS.md) can already sign with a key that it never sees.
- **Moving in.** Exports of Bitwarden contain passkeys. Vault still names them and leaves them out, because their keys need the passkey chamber first. There is a standard for moving passkeys between products, and Vault should learn it.
- **Browser extension, Linux and iPhone.** They use the same rules once they exist.
- **What a website demands of the device,** such as only certain makers, is refused by the website itself, not predicted by Vault.
