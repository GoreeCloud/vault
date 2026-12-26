# Passkeys on Android

| Document control | Value |
| --- | --- |
| Internal revision | rev.2 |
| Last edited | 2026-12-25T23:38:06-06:00 |
| External edition | Not assigned |

A website in a browser can ask Vault for a passkey, and Vault can sign a person in with it. Android stands between the two: it asks Vault what it has and shows the list. This page says what Vault does there, and what it refuses. The code is in [`apps/shared`](../apps/shared/src/vault/websites.rs) and [`apps/android`](../apps/android/README.md).

Status: December 25, 2026, a draft. **No real browser and no real website can use it.** The list of browsers that Vault believes is empty, and a copy that is built for tests adds one made-up browser. Everything was tried on phones that do not exist.

## What a person sees

1. The website asks. Android opens its own list over the page. Nobody can redraw it.
2. A tap on Vault there opens Vault's own sheet. If the vault is locked, the door comes first.
3. **Saving:** the sheet suggests the login that fits, and shows what else is possible: [instead of an old one, or in a login of its own](MANY-PASSKEYS.md#a-new-passkey). A person chooses whether the passkey belongs to this phone or to all devices, and can change its name.
4. **Signing in:** the sheet shows the account and the address, with one passkey suggested. Each account has a line of its own in Android's list.
5. Android checks the finger, the face or the screen lock. Then Vault acts, and the website gets its answer.

Android 14 is the oldest version with this. On Android 11 to 13 Vault works as before, without websites. A person has to choose Vault once in Android's settings, under passwords and passkeys. [Setting up](SETUP-AND-TIPS.md) and Vault's own settings lead there and say whether it is on.

## Where the keys are

| Choice | Where | What follows |
| --- | --- | --- |
| Only this phone | Android's protected storage for keys. It signs and never gives the key away, not even to Vault. Each signature needs a check of its own, and the storage insists on that | Not in backups. If the phone is lost, or its screen lock is taken off, the passkey is gone. The website should know a second one |
| All my devices | In the vault, as an item of the kind "passkey" that is on no list | In backups and on every device. While the vault is open, the key is in its memory. The check of the person is a rule of Vault here, and not of the storage |

[The proposal for Vault Passkey](PASSKEY-APP.md) gives the second kind a chamber of its own, so that a finger can open the passkeys and nothing else. That is not built. Here the whole vault has to be open.

A new fingerprint on the phone does not end the passkeys of the phone. Otherwise adding a finger would lose them all. It does end [opening Vault with a finger](FINGERPRINT.md), and without an open vault nothing signs.

## Who is asking

| Who asks | What Vault does |
| --- | --- |
| A browser on Vault's list, with the right certificate | Believes it about the page that is open |
| An app with the name of such a browser and another certificate | Nothing is offered |
| A browser that is not on the list | Nothing is offered |
| An app that is no browser | Nothing is offered. A website can allow such an app in a file that it publishes, but Vault cannot use the network to read it |
| A page without encryption | Refused |

- Vault looks at the app twice: when Android asks for the list, and again when a person has chosen something.
- The browser says what it will tell the website about the page, as a hash. A browser that leaves this to Vault is refused.
- A page gets passkeys only for its own address or one above it, as [the library](PASSKEYS.md) defines it.
- Android tells Vault about every website that asks. Vault keeps none of it.

## What a website can find out

- **A locked vault says only that it is there.** Android's list then has the line "Open GoreeCloud Vault", for every website alike.
- What Vault offers is shown by Android to the person. The website learns nothing before the person agreed.
- A website that names its known passkeys when it wants a new one hears "exists already", but only after the person chose Vault.
- A page that asks again and again does not keep the vault open. Only a person does.
- Passkeys of [hidden](RECORDS.md#places) logins are not offered, unless the hidden items are being shown.
- A website gets only the names of errors that WebAuthn defines, never a reason in words.

## In which order

- The key comes first, then its card in the vault, and only then the website hears of it. A key of the phone has to sign something before that, so that no website ever learns of one that does not work.
- Card and key of the second kind are one change. There is never one without the other.
- If a person cancels, or something fails, a new key is removed again. If the phone stops in that moment, a key can stay behind that nobody will ever use.
- Removing a passkey in Vault removes its key too, after the same [three steps](MANY-PASSKEYS.md#nothing-gets-lost) as before.

## What differs from the approved drawings

- **"Use a security key" says "Android asks for it, not Vault".** Android does not let an app like Vault use a security key for a website. A tap on it leads back to Android's list, where the phone offers other devices if it can.
- The text under the title of a choice counts correctly for one passkey or none.

## Not solved

- **Real browsers.** Each one needs its certificate from whoever makes it, and the owner's yes. GoreeCloud Browser comes first.
- Chrome and Firefox do more than the made-up browser, which shows no real page. Some of it can only be tried with them.
- Asking for the finger in Android's own list, which newer versions can. It saves a tap and shows less.
- Suggesting a passkey while somebody types a user name was not tried.
- [Vault Passkey](PASSKEY-APP.md), the small app of its own.
- Filling in passwords. That is [a step of its own](AUTOFILL.md).
- No real phone, no real finger and no real protected storage.

## Tests

- [The rules](../apps/shared/tests/websites.rs), with a made-up website, a made-up browser and keys in memory.
- [The whole way](../apps/android/tests/websites.py), on emulated phones with Android 14 and 16: the browser asks as real ones do, Android shows its list, Vault opens, saves and signs, and [a foreign program that websites use](../qualification/passkeys/requirements.txt) judges the answer.
- The attacks from the table above, with apps that are signed differently or have another name.

Sources: Android's guides for [apps that keep passkeys](https://developer.android.com/identity/sign-in/credential-provider), read on December 25, 2026, and [WebAuthn](https://www.w3.org/TR/webauthn-3/).
