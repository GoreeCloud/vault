# Integrations

| Document control | Value |
| --- | --- |
| Internal revision | rev.1 |
| Last edited | 2026-12-23T07:12:45-06:00 |
| External edition | Not assigned |

No integration is live. No secrets, addresses or accounts belong in this file.

## GoreeCloud platforms

| Platform | Planned boundary | State |
| --- | --- | --- |
| GoreeCloud UI | Shared components and accessibility for every screen | Not started; there is only a text program for trials |
| GoreeCloud Mesh | Narrow access for other services; never secrets in events | Not started |
| GoreeCloud Identity | Who a person and a device are. Signing in never opens a vault | Not started |
| Open Sync | Carries sealed copies between devices and cannot read them | [Proposal](OPEN-SYNC-EXCHANGE.md), tested against a private instance |
| Wardveil | Security events without secrets | Not started |
| GoreeShield | Consent, and keeping data to a minimum | Not started |

All six must be verified, with evidence, before Stable or Anchor.

## GoreeCloud Keyring

Vault owns passwords, passkeys and personal records. Keyring owns system keys, hardware operations and the trusted counter.

| Contract | State |
| --- | --- |
| [Counter](CHAMBER-FORMAT.md#counter-contract), version 2 | Both repositories run the same list of cases. [Vault can use Keyring's service](../qualification/keyring-counter/README.md), tested with a simulated TPM. Nothing is installed |

## First-party code used for tests

It is not copied. Both are Apache-2.0 and pinned to one revision in [the import register](../IMPORTS.md).

| Repository | Used by |
| --- | --- |
| [GoreeCloud Open Sync](https://github.com/GoreeCloud/open-sync) | `qualification/open-sync` only |
| [GoreeCloud Keyring](https://github.com/GoreeCloud/keyring) | `qualification/keyring-counter` only |

## Third-party libraries

Exact versions and checksums are in each `Cargo.lock`.

| Library | Used for | Used by |
| --- | --- | --- |
| TOTP-rs 6.0.0 | One-time codes | `engines/mfa`, imported source. See [the import register](../IMPORTS.md) |
| `chacha20poly1305` 0.11.0 | Encryption | `core/chamber` |
| `argon2` 0.6.0, `blake2` 0.11.0 | Making keys from a passphrase; finding typing mistakes and device codes | `core/chamber` |
| `rusqlite` 0.44.0 with SQLite | Writing the chamber file safely | `core/chamber` |
| `getrandom` 0.4.4, `zeroize` 1.9.2, `unicode-normalization` 0.1.26 | Random numbers, clearing memory, equal passphrases on every keyboard | `core/chamber` |
| `rpassword` 7.5.5 | Typing a passphrase without showing it | The trial program only |
| `swtpm` and the TSS 2 libraries | A simulated TPM | One hosted test only |

## Interfaces

Planned: a local interface with narrow permissions, a command line, the system's own passkey and fill-in interfaces, encrypted export and import. Access for automation or AI would need its own qualification, and AI never receives secrets.

## Your own installation

Anyone who builds or runs Vault uses their own machines, accounts and keys. The source contains no GoreeCloud server address, and access to it grants no access to GoreeCloud's services.
