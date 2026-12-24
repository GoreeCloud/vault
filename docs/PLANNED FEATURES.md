# Planned features

| Document control | Value |
| --- | --- |
| Internal revision | rev.3 |
| Last edited | 2026-12-24T00:30:17-06:00 |
| External edition | Not assigned |

None of this can be used yet. What exists is in [implemented features](IMPLEMENTED%20FEATURES.md), and the order and gates are in [the roadmap](ROADMAP.md). A model or a trial program for something does not make it a feature.

## Essential

| Capability | Depends on | Accepted when |
| --- | --- | --- |
| Password records with history | A counter for real use, protected keys, authorization | Wrong callers, a locked vault, interrupted saves, export and recovery are tested |
| A first app, for Android and Linux. Previews exist [for Android](../apps/android/README.md) and [for Linux](../apps/linux/README.md), for made-up data | A counter for real use, protected keys, authorization, the shared parts of GoreeCloud UI | A person can create, unlock, back up and restore a chamber by keyboard and with a screen reader |
| Opening with a fingerprint on Android, off until somebody turns it on | Protected keys | The passphrase is asked for after a restart and at least every three days, and a newly added fingerprint opens nothing |
| Filling in passwords in a browser, Firefox first | The app | A wrong or look-alike address is refused, and nothing is filled in or saved without consent |
| Passkeys through the system's own interfaces | A reviewed passkey library | The site's address is checked, a person approves each use, and it works with other products |
| One-time codes: TOTP, then HOTP | Password records | Known examples match, codes work offline, and a code is protected apart from the password it belongs to |
| Notes, payment and identity records, SSH and API keys | Password records | Each kind has its own rules and tests |
| Moving in from and out to other products | Password records | Nothing is lost silently: fields that do not fit are listed |
| Use on several devices | [Sharing a chamber](SHARED-CHAMBERS.md), [adding a device](ADDING-DEVICES.md), [Open Sync](OPEN-SYNC-EXCHANGE.md) over a network | Two real devices exchange copies, a third is added, and a lost one is shut out |
| A family that shares some records | Use on several devices, Identity | Nobody sees more than was shared, and sharing can end |

## Using a credential without seeing it

| Capability | Accepted when |
| --- | --- |
| References, a broker, short-lived permissions and enrolled programs, as described in [credential broker](CREDENTIAL-BROKER.md) | Use and reveal are separate permissions, the destination is checked, permission can be withdrawn, and refusals are tested |

## On the command line and for assistants

The owner asked for this on December 23, 2026.

| Capability | Accepted when |
| --- | --- |
| A command line for everything in a vault: find, read, add, change and remove entries and secure notes, make passwords and SSH keys, add and remove users | Every command works by script, no secret is ever an argument of a command or lands in the history of the shell, and removing asks first |
| Using passwords, tokens and keys in a terminal without typing or pasting them | A file in a project names the secrets and holds none of them, so it can be shared. Vault gives the values only to the program that a person starts. A name that does not exist stops the program before it starts |
| The same through MCP, for AI assistants | Every action has its own permission and is written down without the secret. What an AI may see, and not only use, is decided by the owner first |

## Administration

| Capability | Accepted when |
| --- | --- |
| Vault Admin: which services have which credentials, their health, changes and due dates | No secret and no other person's vault can be seen, and each service is enrolled and tested on its own |
| Changing passwords and keys at a service | Done, failed and unclear are told apart, and an unclear change is never repeated by itself |
| [Guest Wi-Fi Pass](#guest-wi-fi-pass) | A router or access point really ends the access |

### Guest Wi-Fi Pass

A printable code for a guest network, made on the device from a guest password in Vault. It never uses the main household password. A printed code cannot expire by itself, so Vault may call it temporary only if the network ends the access.

## What should set Vault apart

- **Vault Chambers:** separate vaults with separate keys. The sealed chamber exists as a tested component.
- **Credential Nexus:** links related records without mixing their protection.
- **Vault Sentinel:** checks the state of your credentials on your own device.
- **Vault Continuity:** recovery that is tested before you need it.
- **Credential Timeline:** what happened to a credential, without secrets.
- **Secure Sessions:** access that is limited in time and scope.
- **Vault Intelligence:** optional help on the device that never sees a secret. Everything essential works without it.

## Generators

Passwords, passphrases, PINs, random secrets and more are listed in [generators](GENERATORS.md).
