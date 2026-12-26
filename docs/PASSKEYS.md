# Passkeys

| Document control | Value |
| --- | --- |
| Internal revision | rev.3 |
| Last edited | 2026-12-25T18:51:49-06:00 |
| External edition | Not assigned |

A passkey signs a person in without a password. The website keeps a public key, and Vault keeps the private one and signs with it. This is what a passkey holds in Vault, how Vault makes one, and what it answers a website. The code is in [`core/passkeys`](../core/passkeys/src/lib.rs). [The preview for Android](ANDROID-PASSKEYS.md) uses it, for made-up websites only. Made-up data only: like the [chamber format](CHAMBER-FORMAT.md), this can still change without a way to carry old data over.

An account can have [any number of passkeys](MANY-PASSKEYS.md). [How Vault Passkey reaches them](PASSKEY-APP.md) is described apart from this. This library does not know which page is open and does not ask anybody. Whoever calls it makes sure of both first.

## Bytes

| Bytes | Content |
| --- | --- |
| 4 | `GCVK` |
| 1 | The version, 1 |
| 1 | The kind of key. 1 is ES256: ECDSA with the curve P-256 and SHA-256 |
| 8 | When it was made: seconds since 1970, lowest byte first |
| 2 and the content | Number of the passkey, 1 to 1,023 bytes. Vault makes 32 random ones |
| 2 and the text | Address of the website |
| 2 and the content | The user's number at the website, 1 to 64 bytes |
| 2 and the text | Account name, from the website |
| 2 and the text | Shown name, from the website. Often empty |
| 2 and the text | Name that the person gave. At first it is the address |
| 2 and the content | Private key, 32 bytes |

A length has 2 bytes, lowest first, and counts bytes. Texts are UTF-8. Nothing follows the private key.

Example, for the address `a.example` and the account `ada`, with a private key that is no secret:

`4743564b01010201000000000000020009080900612e6578616d706c650100070300616461030041646101004120000101010101010101010101010101010101010101010101010101010101010101`

- Each of the three names has at most 200 bytes and no character that nobody can see. The name that the person gave is never empty.
- An address is a domain in small letters. Letters outside of ASCII have to be in their `xn--` form. Numbers like `192.0.2.1` are not addresses of websites. `localhost` is allowed, for trying things out.
- Whatever breaks a rule is refused when it is read, never repaired. A later version is reported as such and left as it is.

## Making one

1. Vault reads what the website asks, in the JSON form that [WebAuthn](https://www.w3.org/TR/webauthn-3/) defines. It has at most 256 KiB.
2. The page has to be encrypted. It may name its own address or one above it: `login.example.org` may ask for `example.org`. Anything else is refused.
3. The website has to accept ES256. Nearly all do.
4. If the website lists a passkey that works on this device already, Vault makes no second one. One that was put aside does not count.
5. Vault makes a new private key and a new number from the random numbers of the system. Whoever calls this stores the passkey before the website gets the answer.

A name from a website is only shown. Characters that nobody can see are left out, and a name that is too long is cut.

A website that lists nothing gets a second passkey for the same account. WebAuthn would replace the older one. Vault keeps both, because the older one may be the only one that still works, and a person can remove it.

## A key that belongs to one device

A device can keep a private key in a protected place that signs and never gives the key away, such as the key storage of a phone or the TPM of a computer. The library then gets only the public half and asks the device to sign. It checks each signature before the website sees it.

Such a passkey has no bytes in this format, because there is no key to store. [Its card](MANY-PASSKEYS.md#what-a-card-holds) holds the rest. [An Android phone](ANDROID-PASSKEYS.md#where-the-keys-are) can be that device. Before a website hears of a new key, that key has to sign something, so that nobody relies on one that does not work.

## Signing in

Vault signs only if the address that the website asks for is exactly the one that the passkey was made for, and if the website asks for this passkey or for any. The signature covers the address, what Vault says about the person, and what the browser says about the open page.

## What the website is told

| About | What Vault says |
| --- | --- |
| The person | "Is there" always, because nothing may be asked of this library before a person agreed. "Was checked" only if a finger, a face or the passphrase was checked for this very use. A website that requires the check gets no answer without it |
| Copies | "Can be copied", because backups hold the passkeys, and "is copied" only if there is a copy. Neither for a key that belongs to one device |
| How often it was used | Zero, always. WebAuthn allows that. Otherwise every use would change the vault, and two devices would disagree |
| Which product this is | Nothing, and no proof about it |
| How to reach it | On this device, or with a phone through a QR code. This is only a hint, and the second one has not been tried yet |

If there is no answer, the website gets one of the names of errors that WebAuthn defines, and no reason in words.

## Limits

- A page can name an address only above its own. WebAuthn lets a website publish a list of other addresses that may use its passkeys. Browsers check that list; Vault does not know it yet and refuses.
- Only ES256. No extension of WebAuthn except the one that tells the website that the passkey is stored.
- Apps that are no browser are not covered.
- Moving passkeys to and from other products is not solved.
- No real browser and no real website has seen an answer of this library yet.

## Libraries

The signing is done by [`p256`](https://crates.io/crates/p256) of the RustCrypto project, under Apache 2.0 or MIT. Vault has other parts of that project already. Its authors warn that its arithmetic never had an independent audit. The random number inside of each signature comes from the message and the key (RFC 6979), so that weak random numbers cannot give the key away.

[Passkey-rs](https://github.com/1Password/passkey-rs) 0.5.0 was the first candidate. It was not taken: it brings 112 packages, among them an older line of the same cryptography, and it does not clear a private key from memory yet, as a note in its source says. This way it is 50, and 14 of them are new to Vault. On December 24, 2026 osv.dev listed no vulnerability in any of the 50. What Vault writes itself is the order of the bytes that WebAuthn defines, and no cryptography.

## Tests

- [The tests of the library](../core/passkeys/src/tests.rs) cover every rule on this page, each cut-off form of the bytes, and each single changed bit.
- [Two programs that websites use](../qualification/passkeys/test_websites.py), from Duo Labs and from Yubico, check the answers as websites do. They share no code with Vault or with each other. They also refuse the same answers after a change.
- [Mistakes made on purpose](../qualification/passkeys/break_on_purpose.py), one after the other. The tests have to notice each of them.
