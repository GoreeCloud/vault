# Adding a device

| Document control | Value |
| --- | --- |
| Internal revision | rev.1 |
| Last edited | 2026-12-23T07:12:45-06:00 |
| External edition | Not assigned |

Status: proposal, December 23, 2026. The code for it is in `core/chamber`, and the [trial program](../qualification/trial/README.md) plays it through with a pretend phone and made-up data. No app uses it, and nothing is sent over a network yet.

## The problem

A new phone should get the chamber, and nobody else's phone should. The server between the devices is not trusted: it can swap what one device sends to the other. The person can also be fooled, for example by a call that asks for a code.

Two questions have to be answered, one on each device:

1. **On the old device:** is the device that asks really the one in my hand?
2. **On the new device:** is this really my chamber, and not one that somebody else can read too?

## Choices compared

| Way | Good | Bad |
| --- | --- | --- |
| **Type the new device's code on the old one, then the passphrase on the new one (recommended)** | Answers both questions. Uses only what Vault already has. A person who is fooled into one step has still given nothing away. | 32 symbols to type. An app can show them as a picture to scan. |
| Only the passphrase | Nothing new. | The server has to hand the sealed copy to anyone who asks. Whoever gets it can guess passphrases for as long as they like. |
| Compare a short number on both screens | Little to do. | People tend to say yes without looking. A short number is safe only with a further exchange of keys, and Vault has none that is qualified. |
| A short code that both devices prove to each other | Little to type. | Needs a method that Vault does not have (a password-authenticated key exchange), with a library that would first have to be qualified. |
| The old device shows a code that holds the chamber's key | No passphrase to type. | Whoever sees the screen or a photo of it has the chamber. |

A short code with such an exchange would be the natural next step if typing or scanning turns out to be too much.

## How it works

1. On the old device, the person chooses to add a device. Without this step no request is shown.
2. The new device makes a random secret of its own. The server will know the device by the digest of that secret. Open Sync already works [this way](https://github.com/GoreeCloud/open-sync/blob/main/docs/RECOVERY-GATEWAY.md#approved-devices).
3. It sends its name and the digest, and shows a code that belongs to exactly these.
4. The person types the code on the old device, which looks for the request that it belongs to. It then shows the name and asks once more.
5. Only now is the device approved, and only then may it fetch a sealed copy.
6. The person types the passphrase on the new device. If the copy opens, it is their chamber, and the new device shows which other devices share it.

The code is the first 128 bits of BLAKE2b-512 over `GCVDEVIC`, the 32-byte digest and the name. It is written like a recovery key, in eight groups of four with a check for typing mistakes. A recovery key is recognized and never accepted in its place. The code is no secret. It counts for ten minutes and lets in one device.

## What somebody could try

| Attempt | What happens |
| --- | --- |
| Put another device's request in place of the new one | It has another code. Refused, and nothing is sent. |
| Change the name in the request | The same. The name is part of the code. |
| Make devices until one has the same code | It takes about 2^128 tries. |
| Send a request that nobody asked for | It is not shown. |
| Hand the new device another chamber | It does not open with the person's passphrase, and nothing of it is kept. |
| Hand the new device an old copy of the right chamber | It opens and shows an old state until the next exchange brings the rest. If the passphrase was changed since, it does not open. |
| Call the person and have them type a code | The caller's device is approved and gets a sealed copy, but it cannot open it without the passphrase. The person can remove it. The program says that nobody ever needs the code by phone, mail or message. |
| Get the passphrase as well | Then nothing here helps. |

The last two follow the advice in [RFC 10027](https://www.rfc-editor.org/rfc/rfc10027.html), the current best practice for steps that span two devices: start on the trusted device, let codes expire and count once, show who asks and what a yes means, and make refusing easy. It also warns that explaining things is not enough by itself, which is why approval alone never opens anything here.

## What the tests show

- The code was compared with one worked out separately in Python. Changing any single bit of the digest, or the name, gives another code.
- In the trial program, a phone put in between was refused before anything was sent. A stranger's chamber with the same number did not open and left nothing behind. An expired code, a code from an earlier try, a recovery key and anything but a clear yes were refused.
- Nothing of the pretend phone stays behind, also when the input ends in the middle.
- 21 parts were broken one at a time, and all were caught.

## Limits

- The old device believes the server about nothing, but the server still has to be told: an app must pass the approval on to Open Sync. That is not built, and Open Sync has no screen for it.
- That a device shows the right code depends on that device. A new device with harmful software on it can show anything, and gets the passphrase in the last step.
- Scanning a picture instead of typing is not built.
- Not tried with a screen reader. Checked by the author only.
