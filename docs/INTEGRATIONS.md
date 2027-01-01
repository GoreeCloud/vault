# Integrations

| Document control | Value |
| --- | --- |
| Internal revision | rev.11 |
| Last edited | 2027-01-01T17:21:16-06:00 |
| External edition | Not assigned |

The browser reads the version 1 Android export table locally. Its loopback server has no upload or account endpoints. It uses the Linux app icon. Identity, Open Sync, Mesh, Wardveil and GoreeShield have no live connection to the preview.

No integration is live. No secrets, addresses or accounts belong in this file.

## Backup format access test

The test alone supplies a handler for GET /api/v1/backup-capabilities. Its answer describes the portable format, with upload and sync disabled. It cannot accept a backup. The normal preview has no such handler.

Use the [Identity consumer fixture](https://github.com/GoreeCloud/identity/tree/2a18348ce9d98f26ce0ed6fcc044d072fdb2900d/integrations/oidc/consumer-fixture) from that exact checkout in a separate disposable directory. Run `npm ci --ignore-scripts` there. From Vault's apps/web with its dependencies installed, set `VAULT_IDENTITY_FIXTURE` to the absolute fixture directory and run `node --test identity.test.mjs`. The test checks the verifier and dependency lock hashes before import. Identity's reference is Apache-2.0 and stays in its own checkout. Its jose and oauth4webapi dependencies are MIT.

The test uses ephemeral signatures, a synthetic issuer and simulated introspection. It requires an active person token for vault-api, a listed client, the exact vault.backup.inspect scope and local permission for the subject. It checks revocation on every read and fails closed on an outage. These client names and permissions are test proposals. No registered clients, real credentials, browser tokens, live Identity requests or persistent keys. Real service use requires reviewed HTTPS, Identity enrollment, consent and security controls.

## GoreeCloud platforms

| Platform | Planned boundary | State |
| --- | --- | --- |
| GoreeCloud UI | Shared components and accessibility for every screen | The Linux preview uses its corner sizes and status colors. GoreeCloud UI has no shared parts for Slint yet, except one for unavailable actions, so the preview has its own. The window controls of GoreeCloud UI are not used |
| GoreeCloud Mesh | Narrow access for other services; never secrets in events | Not started. [The server for assistants](../apps/cli/README.md#for-assistants) works on one computer only, and is what Mesh could offer later |
| GoreeCloud Identity | Who a person and a device are. Signing in never opens a vault | A local test verifies access to backup format information. No live accounts or sign-in. |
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

Exact versions and checksums are in each `Cargo.lock`. The Linux preview brings in several hundred packages, nearly all through Slint. On December 23, 2026 osv.dev listed no vulnerability in any of them. It listed as no longer maintained: `bincode`, `chrono`, `pin-utils`, `ttf-parser`, `zbus_names`, `zvariant` and `zvariant_derive`. All of these come with other packages. `zbus_names` and `zvariant` became parts of `zbus` 6 and have no known fault. Since December 27 the app for Linux calls `zbus` 5 itself, in the version that Slint brings, and moves to 6 together with it.

| Library | Used for | Used by |
| --- | --- | --- |
| TOTP-rs 6.0.0 | One-time codes | `engines/mfa`, imported source, by `core/codes`. See [the import register](../IMPORTS.md) |
| `rqrr` 0.11.0 | [Finding a square code](ONE-TIME-CODES.md#adding-a-code) in a picture or in what the camera sees. No unsafe code, MIT, Apache-2.0 or ISC | `core/codes` |
| `chacha20poly1305` 0.11.0 | Encryption | `core/chamber` |
| `argon2` 0.6.0, `blake2` 0.11.0 | Making keys from a passphrase; finding typing mistakes and device codes | `core/chamber` |
| `rusqlite` 0.44.0 with SQLite | Writing the chamber file safely | `core/chamber` |
| `getrandom` 0.4.4, `zeroize` 1.9.2, `unicode-normalization` 0.1.26 | Random numbers, clearing memory, equal passphrases on every keyboard | `core/chamber` |
| `rpassword` 7.5.5 | Typing a passphrase without showing it | `apps/cli` and the trial program |
| Slint 1.19.0, used under GPL-3.0-only | The window, and describing it to screen readers | `apps/linux` |
| `fontique` 0.12.0 | Finding the fixed-width typeface of the computer. Slint uses it too | `apps/linux` |
| `qrcodegen-no-heap` 1.8.1 | Drawing the code for a Wi-Fi. No memory of its own, no unsafe code, MIT | `apps/shared` |
| `zbus` 5.19.0 | Asking the desktop for a file. Slint uses it too | `apps/linux` |
| `percent-encoding` 2.3.2 | Reading the address of that file. Slint uses it too | `apps/linux` |
| `arboard` 3.6.1 | The clipboard, also for the picture of a square code | `apps/linux` |
| `image` 0.25.10 | Reading such a picture, PNG and JPEG only. Slint uses the same one. MIT or Apache-2.0 | `apps/linux` |
| `jiff` 1.1.1 | Dates in the time zone of the device | `apps/shared` |
| Jetpack Compose 1.13.1 and AndroidX Activity 1.13.1, under Apache-2.0 | The screens on Android, and describing them to screen readers | `apps/android` |
| `p256` 0.14.0, `sha2` 0.11.3, `base64ct` 1.8.3 | [Passkeys](PASSKEYS.md#libraries) | `core/passkeys` |
| py_webauthn 3.1.0 from Duo Labs, python-fido2 2.3.0 from Yubico | Judging the passkeys as a website does | One hosted test only |
| `ssh-key` 0.7.0 | Making SSH keys and signing with them | `apps/cli` |
| `rustix` 1.1.7 | Who is at the other end of a socket, and protecting the memory of the keeper | `apps/cli` |
| `androidx.credentials` 1.6.0 | How Android passes on [what a website asks](ANDROID-PASSKEYS.md), without Google Play | `apps/android` |
| `jni` 0.22.5, `serde` 1.0.230, `serde_json` 1.0.157 | Messages between Kotlin and Rust, between the programs of the command line, and from websites | `apps/android/bridge`, `apps/cli`, `core/passkeys` |
| `swtpm` and the TSS 2 libraries | A simulated TPM | One hosted test only |

## Interfaces

[A command line and a server for the Model Context Protocol](../apps/cli/README.md) exist as a preview. Planned: a local interface with narrow permissions, the system's own passkey and fill-in interfaces, encrypted export and import. Access for automation or AI needs its own qualification. An AI may use a secret through an action that a person allowed. It sees one only after a person agreed to exactly that with the passphrase.

## Your own installation

Anyone who builds or runs Vault uses their own machines, accounts and keys. The source contains no GoreeCloud server address, and access to it grants no access to GoreeCloud's services.
