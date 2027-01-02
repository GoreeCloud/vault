# Implemented features

| Document control | Value |
| --- | --- |
| Internal revision | rev.52 |
| Last edited | 2027-01-02T11:54:02-06:00 |
| External edition | Not assigned |

The browser preview is a test, and not a feature that anybody should rely on. The [local web preview](../README.md#check-a-sample-android-backup) distinguishes one and two parts by reading at most 27 bytes. Chromium exercised offline reload with synthetic files. Android bridge tests cover refusal during setup. The browser checks three bridge-generated exports and refuses a truncated copy of each. A separate loopback test reads format support with synthetic Identity tokens. No physical device qualification or live sign-in.

Nothing here may hold a real password. "Implemented" means that the code is on `main` and its tests pass on GitHub's Linux runners. There are preview apps for Android and Linux and a preview of a command line, but no release or deployment. What is missing is in [planned features](PLANNED%20FEATURES.md).

| Capability | Where | State |
| --- | --- | --- |
| Sealed chamber: encryption, passphrase and recovery key, refusal of older files | [`core/chamber`](CHAMBER-FORMAT.md) | Tested component, made-up data |
| One chamber on several devices, shutting out a lost one, seeing when each last saved | [`core/chamber`](SHARED-CHAMBERS.md) | Tested component. Nothing carries copies between devices |
| Noticing on a phone that all files were put back | [`apps/shared`, `apps/android`](PHONE-COUNTER.md) | Part of the preview for Android. Tested on an emulator only |
| Restoring a copy after a lost counter | [`core/chamber`](LOST-COUNTER.md) | Tested component. The trial program and both previews have a screen for it |
| What a password entry holds, and making passwords | [`core/passwords`](PASSWORD-ENTRY.md) | Tested component, made-up data |
| A first app for Linux | [`apps/linux`](../apps/linux/README.md) | Preview, with a sidebar, a dashboard, every kind of item, folders and the generator. Made-up data only |
| What a note, an SSH key, a token and a record of your own hold | [`core/records`](RECORDS.md) | Tested component, made-up data |
| [Cards, bank accounts, personal details, Wi-Fi and 12 more kinds](ITEM-KINDS.md), with a check for typing mistakes | `core/records`, `apps/android`, `apps/linux`, `apps/cli` | Part of all three previews, made-up data |
| [Sharing a Wi-Fi](ITEM-KINDS.md#what-they-do) by a code that another phone scans | `apps/shared`, `apps/android`, `apps/linux` | Part of both previews. No real phone scanned it yet |
| [Moving in](MOVING-IN.md) from 1Password, Bitwarden, Vaultwarden, Proton Pass, browsers and others | `core/moving`, `apps/android`, `apps/linux`, `apps/cli` | Part of all three previews. Made-up exports only, never a real one |
| Making a passkey, and signing in with it | [`core/passkeys`](PASSKEYS.md) | Tested component, made-up data |
| Saving a passkey for a website, and signing in with it | [`apps/shared`, `apps/android`](ANDROID-PASSKEYS.md) | Part of the preview for Android, from Android 14 on. Made-up browser and websites only |
| Several passkeys in one login, choosing one, and joining two logins | [`core/records`, `apps/shared`, `apps/android`](MANY-PASSKEYS.md) | Part of the preview for Android, made-up data. No real passkey is made or used |
| Fields that a person adds to a login and names | [`core/passwords`](PASSWORD-ENTRY.md#fields-of-your-own), `apps/shared`, `apps/android`, `apps/linux` | Part of the previews for Android and Linux, made-up data. The command line keeps them and does not show them |
| A command line, secrets for programs, and a server for AI assistants | [`apps/cli`](../apps/cli/README.md) | Preview for Linux, made-up data |
| A first app for Android | [`apps/android`](../apps/android/README.md) | Preview, as for Linux. Can also store a backup elsewhere and bring it back |
| Opening with a fingerprint, on Android | [`core/chamber`, `apps/shared`, `apps/android`](FINGERPRINT.md) | Part of the preview. Tested on an emulator only |
| The place for GoreeCloud Labs in the settings, without anything to try | `apps/shared`, `apps/android`, `apps/linux` | Part of both previews |
| Setting up with choices, tips at the real buttons, and shortcuts at the icon, on Android | [`apps/shared`, `apps/android`](SETUP-AND-TIPS.md) | Part of the preview. Tested on an emulator only |
| Setting up with choices, and tips at the real buttons, on Linux | [`apps/linux`](SETUP-AND-TIPS.md#on-linux) | Part of the preview |
| Adding a device | [`core/chamber`](ADDING-DEVICES.md) | Tested proposal |
| Catalog of 24 kinds of credentials, references to them, review of permissions | `core/catalog` | In memory, without any secrets |
| [One-time codes](ONE-TIME-CODES.md) with a lock of their own, by camera, picture, link, typing or from another password manager | `core/codes`, `core/chamber`, `apps/shared`, `apps/android`, `apps/linux` | Part of the previews for Android and Linux, made-up data. Linux has no camera. No real phone, desktop or website was tried. [Its name and login can be changed, and it can be removed](ONE-TIME-CODE-DETAIL.md). Two versions from two devices cannot be settled yet |
| Trying a chamber by hand | [`qualification/trial`](../qualification/trial/README.md) | Test only. Accepts no real items |
| Carrying copies through Open Sync | [`qualification/open-sync`](OPEN-SYNC-EXCHANGE.md) | Tested proposal, private instance only |
| Using Keyring's counter service | [`qualification/keyring-counter`](../qualification/keyring-counter/README.md) | Tested with a simulated TPM only |
| Passwords, PINs, random secrets and passphrases | [`qualification/generation`](GENERATORS.md) | Reference in Python. Only passwords, tokens and SSH keys are part of Vault so far, in [`core/passwords`](PASSWORD-ENTRY.md) and [`apps/cli`](../apps/cli/README.md) |
| Overview for an administrator | [`qualification/admin`](../qualification/admin/README.md) | Preview with made-up services |

## Platforms

| Platform | State |
| --- | --- |
| Linux x86-64 | Built and tested |
| Android 11 and 16 | Built for phones, tested on an emulator only |
| Everything else | Not tested |

## Known limits

- There is no counter for real use and no check of who is asking. Only the preview for Android has a key in protected storage, for [opening with a fingerprint](FINGERPRINT.md), and no real phone was tried.
- No real TPM was used by Vault. A power cut was simulated, never tested on real hardware.
- Nobody has used Vault with a real screen reader yet. Tests only read what the previews would tell one.
- The work has been reviewed by its author only.

The sections below describe each part as it was when it was built.

## Imported one-time code engine

- TOTP-rs 6.0.0 retained source, pinned to commit 5a4851bd849b970d0731d59e95dd5c271c6529b8.
- Selected Linux x86-64 library feature configuration: std, zeroize; 56 unit tests passed in a network-isolated environment on Rust 1.99.1.

## Catalog of credentials

The original catalog supports in-memory chamber creation, typed record insertion, chamber-scoped lookup/listing/removal, capacity constraints and refusal to remove nonempty chambers. Retired identifiers cannot be reused within a catalog instance. Separate active and lifetime capacity bounds reject excessive identity creation without blocking removal. Isolated Linux x86-64 tests on Rust 1.99.1: 72 passed, 0 failed; formatting and Clippy with warnings denied passed. Tests use synthetic IDs only. No password, passkey or MFA secret is stored or generated by this crate. This candidate is not a functional user vault.

Credential Nexus candidate: same-chamber metadata associations, symmetric lookup and unlinking, bounded link capacity, rejection of invalid or cross-chamber links, and incident-link cleanup on record deletion. No credential material, cross-chamber access or durable storage is provided.

The catalog now includes structural consistency validation before future storage handoffs. It rejects inconsistent chamber/record indexes, missing active issued identities, invalid relationships and exceeded capacities. Five additional synthetic tests passed. No persistence, authenticated import, encryption or authorization is implemented.

Bounded record traversal supports an exclusive ID cursor, ascending order and 1–256 records per page within one explicitly selected chamber. Four synthetic cases cover ordering and scope, invalid limits, retired cursors and Nexus identifier boundaries. Pages are not stable snapshots across mutations, and no authorization is implied.

The original catalog can now capture an opaque, validated in-memory metadata checkpoint and reconstruct a new catalog with caller-selected limits. Active records, empty chambers, same-chamber associations and retained issued-ID history survive reconstruction. Six additional synthetic tests cover successful reconstruction, all capacity bounds, duplicates, missing history, malformed links and inconsistent source state. No file encoding, encrypted persistence, authentication or freshness protection is provided.

Chamber summaries provide point-in-time totals and per-kind record counts for an explicitly selected chamber, without including record identifiers or values. Four new synthetic regression tests passed (43 catalog tests total); formatting and Clippy passed. Counts are sensitive metadata and require separate authorization before disclosure.

## Expanded record catalog (implemented metadata only)

The catalog now distinguishes 24 types: password, passkey, TOTP, HOTP, recovery code, secure note, username, PIN, SSH key, API key, access token, OAuth credential, webhook secret, database credential, VPN credential, service account, signing key, encryption key, certificate, recovery key, identity document, payment record, software license and custom record. Each retains the same chamber-local lifecycle, lookup and summary rules. All 24 types survive typed checkpoint reconstruction. Three new tests and expanded coverage of the existing all-kinds summary passed (46 total). No record payloads, provider access, key operations or persistent format are implemented.

## Generator qualification and remaining requirements

See [generator requirements](GENERATORS.md) for local password, passphrase, PIN, username, random secret/token, MFA seed, recovery-code and cryptographic key workflows; service-issued credentials must be provisioned through the issuing authority. A standalone qualification component now exercises password, PIN, random secret and pinned-wordlist passphrase generation using Python standard-library cryptographic randomness. Fourteen synthetic tests passed on Python 3.12.3. No real credentials or production dictionary, CLI, encrypted store, native integration or remote issuance is provided.

## Credential references and permission review

A dependency-free Rust module parses bounded canonical credential references and reviews synthetic policy rows for exact principal, workload, destination, action, time window and revocation. Use is distinct from reveal, copy, export, modify and delegate. Ambiguous rules are refused. Nine new tests passed; all 55 Rust tests passed. A matching review is not a grant. No credential values, reference resolution, real identities, leases or authenticated operations are implemented. See [credential broker requirements](CREDENTIAL-BROKER.md).

## Offline alias lifetime review

A bounded synthetic registry retains alias-to-target identity pairings, including retired aliases, and refuses rebinding, chamber conflicts and cross-chamber record identity reuse. Seven additional tests passed. Comparisons return findings only, not targets or grants. No live catalog binding, persistence, credential resolution or authorization.

## Offline binding checkpoint

Opaque typed synthetic metadata checkpoint and bounded reconstruction preserve active and retired alias identity pairings, reject duplicate or conflicting histories, and preserve caller-selected lifetime limits. Six additional Rust tests passed, including 32 reconstruction cycles. A detached older checkpoint is not proof of freshness or complete history. No serialization, durable storage, encryption or authorization.

## Relative continuity and recovery qualification

Four new Rust tests compare independently reconstructed synthetic histories for missing aliases, changed target identities and reopened retirements. Six disposable SQLite tests exercise commit/reopen, constraint rollback, close without commit, abrupt child exit before and after commit, and competing writers. No live persistence, encryption, authenticated baseline or secret access.

## WAL snapshot recovery qualification

Four additional synthetic tests verify reader snapshot isolation, rollback invisibility, committed WAL state capture and exclusion of uncommitted data. Ten storage tests total passed locally. Snapshot destinations are in memory; no retained backup payload or real credential data. These tests do not qualify encrypted storage, actual restore, authenticated freshness or power-loss recovery.

## Authenticated encryption fixture qualification

Eight local synthetic provider tests demonstrate XChaCha20-Poly1305 round-trip, wrong-key/context and modification/truncation rejection, and ciphertext-only sample BLOB reopening. Authentication is not freshness. Existing installed PyNaCl/libsodium only; no real credential store, runtime dependency or production encryption claim. See [storage qualification](STORAGE-QUALIFICATION.md).

## Chamber separation fixture qualification

Four additional synthetic provider tests cover distinct chamber keys, replacement key rejection, generation/payload transaction rollback and separate ciphertext snapshot readback. Twelve local provider tests total passed. No real chamber key management, rotation, storage or restore implemented.

## Detached catalog and binding comparison

The synthetic registry can compare against a structurally validated catalog without returning a target. Six tests cover valid pairs, unissued identities, wrong chambers, removed active records, removed-record history and invalid catalog state. No runtime resolution or authorization.

## Retained record-to-chamber history and coordinated retirement

Every issued record ID keeps the chamber that first held it, including after the record, or the chamber itself, is removed and after typed reconstruction. The detached comparison now confirms or refuses a retired alias against that history; the earlier unverified finding is withdrawn. Coordinated retirement removes one synthetic record and retires all of its aliases together, or changes nothing. Ten additional synthetic tests (98 Rust total). In-memory only: no durable atomicity, authentication, freshness or authorization. A structurally plausible rewrite of a removed record's history is not detectable without authentication, and a test documents that limit.

## Encrypted storage comparison

A standalone synthetic crate compares SQLCipher, per-record sealing and whole-state sealing under the same faults (29 tests). It is a decision aid, not Vault storage. See [storage qualification](STORAGE-QUALIFICATION.md#encrypted-storage-comparison--december-22-2026).

## Sealed chamber store

`core/chamber` stores one chamber as one encrypted, authenticated value and refuses any save that a trusted outside counter does not call current. Synthetic data only: a real counter, protected key custody and authorization do not exist yet. See [the format](CHAMBER-FORMAT.md) and [test evidence](STORAGE-QUALIFICATION.md#sealed-chamber-store--december-22-2026).

## Live chamber

One chamber's items, links and names can be edited and saved as one unit. A change is either stored completely or not at all, in the file and in memory. Synthetic data only. See [test evidence](STORAGE-QUALIFICATION.md#live-chamber--december-22-2026).

## Passphrase and recovery key

A chamber opens with a passphrase or a recovery key. Changing the passphrase replaces the recovery key and the chamber's own key, so the earlier ones stop opening later saves. There is no user interface yet, and it is for synthetic data only. See [the format](CHAMBER-FORMAT.md#locks) and [test evidence](STORAGE-QUALIFICATION.md#passphrase-and-recovery-key--december-22-2026).

## Counter write limit

A hardware counter survives only so many changes. An open chamber reports how many are left and when to warn. At the limit a save is refused with its own answer, nothing is changed, and the chamber still opens. Only the [trial program](#chamber-trial-program) shows the warning so far. See [test evidence](STORAGE-QUALIFICATION.md#counter-write-limit--december-22-2026).

## Keyring's counter service

[A small connection](../qualification/keyring-counter/README.md) lets a chamber use Keyring's counter service. Whatever goes wrong while saving, what is called saved is there afterwards. With a simulated TPM, putting back the chamber and all of the counter's files together is noticed. No app uses it, and nothing is installed. Synthetic data only; never a real TPM.

## Restoring after a lost counter

If the counter is lost, a person can compare the copies of a chamber and restore one. Vault shows what each copy holds, when it was last saved, which one has more changes, and whether it is from before a new passphrase or a reported loss. Only the [trial program](#chamber-trial-program) has a screen for it, and it uses made-up data. See [when the counter is lost](LOST-COUNTER.md).

If the restored vault takes the place of an earlier one, [that one is ended](ENDING-OLD-VAULTS.md): nothing from it opens again. Only the Linux preview does this.

## Chamber trial program

[A small terminal program](../qualification/trial/README.md) lets a person try the chamber with made-up data. It is test-only and is not a password manager: its counter is an ordinary file, and it has no way to enter a real item. It can pretend to be a laptop and a phone that share the chamber, and lets the person choose when both changed the same item. The phone can be reported as lost, with a backup if it already did damage, and the person can go through the list of passwords to change. It can also let made-up days pass and hold back the phone's copies, to show how a person would notice. A phone can be added step by step, with somebody in between who tries to put in their own.

## One chamber on several devices

Copies of one chamber from several devices can be combined, and a lost device can be shut out. [The rules](SHARED-CHAMBERS.md) are built into `core/chamber` and tested with real encryption and made-up data. Each device's name and the time of its last save are kept inside the sealed chamber, so that a person can notice when copies do not arrive. [A proposal](OPEN-SYNC-EXCHANGE.md) for carrying copies through Open Sync is built and tested against a private instance. Open Sync no longer fills up through many changes, but it cannot be reached over a network yet. Nothing carries copies between devices, only the trial program lets a person choose between two values, and adding a device is [a proposal](ADDING-DEVICES.md) that only the trial program plays through. No device can share a chamber in practice.

## First app for Linux

[A preview](../apps/linux/README.md) of the screens that the owner approved. A person can set up a vault, write down and check the recovery key, open and lock it, add, find, change, copy and remove passwords, make a backup, and choose between copies when somebody put an old file back. A sidebar leads to a dashboard, every kind of item, favorites, folders, hidden items, a search that can be narrowed down, and the generator. It locks itself, it clears the clipboard, and it covers itself while another window is in front, unless the person [allows screenshots](../apps/linux/README.md#screenshots).

It is for made-up data only. It makes every password of a login itself, and its counter is an ordinary file. 27 tests use the part that both apps share, without a window. One more test starts the real window on a screen that nobody sees, and uses it from setting up to restoring, with the keyboard and with what a screen reader is told. It also checks that the clipboard is cleared and that a typed passphrase is not read aloud.

A third check opens it in a GNOME session on Wayland, without a monitor. Not tried: a person at a real computer, a real screen reader, other desktops, and a computer with a security chip.

## Command line and assistants

[`gc-vault`](../apps/cli/README.md) does by command what the apps do by hand, and more: tokens, SSH keys, secure notes, records of your own, and users with vaults of their own. `gc-vault run` starts a program with the secrets that a project names. `gc-vault mcp` serves AI assistants.

12 tests use the real program, as a person and as an assistant, each with a home of its own. They check what works, and what is refused: another terminal, a wrong passphrase, a missing name, a project that sets `PATH`, an assistant that says it is a person, and one that wants to see an action's secrets. `ssh-keygen` signs with a key that it never gets, and checks the signature. The official client for Python (`mcp` 2.3.0) connected in both ways of the protocol, listed the tools and made a token.

Not tried: a person at a real terminal, an AI product, and a real service.

## First app for Android

[A preview](../apps/android/README.md) of the screens for phones that the owner approved, for made-up data only. It has the new layout with a sidebar, every kind of item, folders, favorites, hidden items and a generator. On top of that it stores a backup where the person wants it and brings it back on a new phone. Android blocks pictures of it unless the person [allows them](../apps/android/README.md#screenshots), wakes it when it is time to lock or to clear the clipboard, and gives it no network.

12 tests use the shared code for these, and six the messages between the screens and Vault. One more test installs the real app on an emulator with Android 11 and one with Android 16, and uses it by tapping and typing. It checks that pictures are blocked and allowed when they should be, that it locks and clears the clipboard while it is not in front, that an old file is noticed, and that a new phone opens a backup from an old one. The part with files outside of the app runs on Android 16 only.

Not tried: a real phone, a real screen reader, and a person. [Opening with a fingerprint](FINGERPRINT.md) was added later.
