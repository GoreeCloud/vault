# How Vault Passkey reaches the passkeys

| Document control | Value |
| --- | --- |
| Internal revision | rev.5 |
| Last edited | 2026-12-25T18:51:49-06:00 |
| External edition | Not assigned |

Status: December 24, 2026, a proposal. Only [the passkey library](PASSKEYS.md) and [the rules for several passkeys in one login](MANY-PASSKEYS.md) exist, and [Vault itself answers websites](ANDROID-PASSKEYS.md) in the preview for Android. The app of its own, its chamber and the connection between the two apps are not built. It is about Android first; [Linux](#linux) is at the end.

## The problem

[Vault Passkey](PLANNED%20FEATURES.md#the-apps) is an app of its own, but a passkey should exist only once, in Vault. On Android each app is locked away from every other. So Vault has to open a small door for this one app, and that door must not become a way to the passwords.

It has to be quick as well: a tap and a touch, without opening Vault first.

## The answer in short

1. **Vault keeps the passkeys and does the signing.** Vault Passkey is the front desk where a person is served. No private key ever leaves Vault.
2. **The passkeys get a chamber of their own.** A finger opens that chamber and nothing else. Vault's main chamber holds the key to it, so whoever opens Vault with the passphrase sees the passkeys too, but not the other way round.
3. **One touch is worth one use.** What the finger opens works once. An app that kept it could do nothing with it.
4. **A person connects the two apps once, in Vault, with the passphrase, and can end it there at any time.**

## Where the passkeys could live

| Way | Good | Bad |
| --- | --- | --- |
| **In Vault, which signs when asked (proposed)** | One place, one backup, one app that ever holds a private key. A mistake in Vault Passkey gives away no passkey. | Vault has to be installed, and Android has to start it in the background. |
| In both apps, kept equal like two devices | Works without Vault running. | Every private key exists twice on the same phone, and both copies have to be protected, backed up and combined. |
| In Vault Passkey, and Vault asks there | Simple for signing. | A vault without the other app would have no passkeys, and a backup of Vault would lack them. |
| No second app: Vault itself answers websites | Least to build. | Not what the owner asked for. A finger would open the app that also holds the passwords. |

## Connecting

1. Vault Passkey asks Android for Vault, and checks that it really is Vault by the certificate that it was signed with. Only then does it ask.
2. Vault opens a screen of its own: which app asks, what it may do, and what it may not. The person agrees with the passphrase. A finger is not enough here.
3. Vault Passkey makes a key in the phone's protected storage that only works right after a strong fingerprint or face check, once for each check. It gives Vault the public half.
4. In Vault, under Settings, a line says since when Vault Passkey is connected and when it was last used. "Disconnect" there makes everything that the other app still has worthless, at once.

A new fingerprint on the phone makes that key useless. The person then connects again with the passphrase. Otherwise somebody who knows the PIN of the phone could add their own finger and sign in everywhere.

## One touch, one use

This uses what Android and reviewed libraries offer, and no cryptography of our own.

- Vault encrypts a random secret for the key of Vault Passkey, with RSA-OAEP. The key of the passkey chamber is stored wrapped, and unwrapping needs both this secret and a key that only Vault can use on this phone.
- For a use, Vault Passkey fetches the encrypted secret and shows Android's fingerprint box. Android decrypts it only after the touch. Vault Passkey hands the secret to Vault, together with the one thing that it is meant for.
- Vault opens the passkey chamber, does that one thing, and at once puts a new secret in the place of the old one. The new one is stored before the answer goes out. If the phone stops in between, the old one still works.

What follows from it:

| If | Then |
| --- | --- |
| Somebody copies the files of both apps | They still need the phone's protected storage and the finger |
| Vault Passkey has a mistake or was tampered with | It can misuse a touch once: show one website and ask for another. It gets no private key, no password, and nothing without a touch |
| Another app pretends to be Vault Passkey | Android refuses it, and Vault checks the certificate again at every call |
| Another app pretends to be Vault | Vault Passkey checks the certificate before it sends anything |
| Somebody has the unlocked phone, but not the finger | They see which account exists for a website that they visit, as Android shows it, and nothing more |

After a restart of the phone, and at least every three days, Vault wants the passphrase first. Vault itself keeps to that. It is a rule in the program, not something that the phone's protected storage enforces.

## What may pass through the door

| Request | Needs | Answer |
| --- | --- | --- |
| Which accounts exist for this address | An unlocked phone | Names of accounts, never a list of all addresses |
| Make a passkey | A touch | What the website needs, never the private key |
| Sign in | A touch | The signature |
| Show all, rename | A touch opens the list until the person leaves it, for five minutes at most. Renaming belongs to it | Names, addresses and dates |
| Remove | A touch of its own | Done, or why not |
| Anything else | | Refused, and there is no request for it: no passwords, notes, codes or backups |

- Every request has a version and a fixed largest size. Whatever does not fit exactly is refused. The requests are read in Rust, like those of [the command line](../apps/cli/README.md).
- Only one request that needs a touch can wait at a time, and it ends after one minute.
- The names of the accounts are needed before the touch, because Android asks for them to fill its own list. They are kept apart, encrypted, and only readable while the phone is unlocked. A setting can hide them. Then there is one tap more.
- "Last used" stays on this phone and is not part of the vault, so that signing in changes no vault file.

## Which website is asking

A passkey is only worth something if the address is right. Android tells Vault Passkey which app is asking.

- **A browser** says itself which website it has open. That is believed only of browsers on a list that is part of the app, with the certificate of each one. Every other app that claims a website is refused.
- **Any other app** has to be allowed by the website, in a file that the website publishes. Checking this needs the internet. The first version therefore refuses such apps and says why. Later, Vault Passkey may fetch that one file, and tells the person so. Vault itself stays without permission for the network.
- Vault uses a passkey only for exactly the address that it was made for.
- Vault tells the website that a person was checked only if that happened for this use. It also tells the truth about copies: these passkeys are in backups. A website that accepts only passkeys that cannot be copied will refuse them.

## What a passkey holds

The address of the website, the number of the passkey, the user's number at the website, the account name and the shown name, the private key and its kind, when it was made, and the name that the person gave it. The first kind of key is ES256, which websites accept most widely. [The passkey library](PASSKEYS.md) has the exact bytes, and says why Passkey-rs was not taken.

## What this means for the drawn screens

Android has its own part in this, and nobody can redraw it. Found while writing this:

- **Android's own sheet comes first.** It shows the account over the website. After a tap there, the drawn screen with the address and the fingerprint box appears. So it is one tap and one touch.
- **From Android 15 on, Android can ask for the finger in its own sheet.** That saves the tap, and the drawn screen for signing in would only appear afterwards. To be tried on a phone; it is quicker, but shows less.
- **"No passkey yet" and "A different website" may never appear by themselves.** Where Vault has no passkey for an address, Android has nothing to offer and may not open the app at all. The protection does not depend on it: a fake website gets nothing either way. Whether Android shows a line of ours in that case has to be tried first. If not, these two screens go.
- "The vault is locked" fits: Android has an entry of its own for that.
- Android 14 is the oldest version in which an app can offer passkeys. Vault itself runs from Android 11 on.

## Linux

There is no agreed way yet in which an app can offer passkeys to all browsers on Linux. Three ways exist, and each needs a trial before one is chosen:

| Way | Good | Bad |
| --- | --- | --- |
| [Credentials for Linux](https://github.com/linux-credentials/credentialsd) | Meant to become the common way for all desktops and browsers | The part for apps like this one is still being discussed |
| Appear to the browser as a security key | Works with today's browsers | Needs a right that ordinary programs do not have, and the browser asks for "your security key" |
| An extension in the browser | Known from other products | One for each kind of browser, and it can see the websites |

The passkey chamber, the one use per check and the list of requests stay the same.

## Accepted when

With made-up accounts, on Android 14, the newest Android and a real phone:

- Every line of the tables above was tried, also as an attack: a foreign app, an app with the right name and a wrong certificate, a secret used twice, a request that is too long, a new fingerprint, a restart, a disconnected app.
- A search through the memory and files of Vault Passkey finds no private key.
- Vault stores a new passkey before the website hears of it. Stopping the phone at any moment therefore never leaves a passkey that the website knows and Vault does not.
- Saving and signing in work in GoreeCloud Browser, Chrome and Firefox, on a page of our own and on GoreeCloud Identity's set-up page, and the answer reaches the page.
- Vault still has no permission for the network.
- Each check is broken on purpose once, and a test notices.

## Before this is built

1. [The passkey library](PASSKEYS.md) and the bytes of a passkey. A draft exists.
2. Protected keys on Android. A draft exists for [opening Vault with a finger](FINGERPRINT.md), which needs them too.
3. A chamber of its own for passkeys, with its counter, backups and several devices.

Not solved here: moving passkeys to and from other products, and passkeys that a family shares.

Sources: Android's guides for [apps that keep passkeys](https://developer.android.com/identity/sign-in/credential-provider), [asking for the finger in the sheet](https://developer.android.com/identity/sign-in/single-tap-biometric) and [rights between apps](https://developer.android.com/guide/topics/permissions/defining), read on December 24, 2026.
