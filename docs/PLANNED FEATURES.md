# Planned features

| Document control | Value |
| --- | --- |
| Internal revision | rev.21 |
| Last edited | 2026-12-30T20:30:53-06:00 |
| External edition | Not assigned |

For the browser preview, verify installation, offline launch, updates and rollback on a phone and desktop. Keep account pages and user data out of the shell cache. Remote use requires reviewed HTTPS, authentication, authorization and recovery.

None of this can be used yet. What exists is in [implemented features](IMPLEMENTED%20FEATURES.md), and the order and gates are in [the roadmap](ROADMAP.md). Everything that Vault is meant to become is compared with what exists in [the whole of Vault](SCOPE.md). A model or a trial program for something does not make it a feature.

## The apps

The owner decided on December 24, 2026 that Vault has four apps. They share code, but each is installed by itself and reaches only what it is for. Only the first is needed.

| App | For | State |
| --- | --- | --- |
| Vault | Everything a person keeps | Previews [for Android](../apps/android/README.md) and [for Linux](../apps/linux/README.md) |
| Vault Passkey | Quickly saving a passkey, and signing in with one | The app is not started. [Vault itself](ANDROID-PASSKEYS.md) answers made-up websites meanwhile. Its [icon](https://github.com/GoreeCloud/brand-assets/tree/main/products/vault-passkey) is approved, and its screens for Android are drawn. [How it reaches the passkeys](PASSKEY-APP.md) is a proposal |
| Vault Auth | One-time codes, protected apart from the passwords that they belong to | The app is not started. [The codes](ONE-TIME-CODES.md) are part of the preview for Android |
| Vault Admin | [Administration](#administration), without seeing a secret | A model with made-up services |

Vault Passkey is accepted when all of this is tested, on Android and on Linux:

- A person saves a passkey, or signs in with one, in one step after proving who they are.
- The site's address is checked, and every use needs a person.
- When a passkey is saved or used, the answer reaches the browser or app that asked, and it works. GoreeCloud Identity's set-up page is one of the tests.
- It reaches passkeys only, and nothing else in a vault. A person can find, rename and remove them there, and sees the same ones in Vault.
- It says so if the vault is locked, a site has no passkey, or one exists already.

## Essential

| Capability | Depends on | Accepted when |
| --- | --- | --- |
| Password records with history | A counter for real use, protected keys, authorization | Wrong callers, a locked vault, interrupted saves, export and recovery are tested |
| A first app, for Android and Linux. Previews exist [for Android](../apps/android/README.md) and [for Linux](../apps/linux/README.md), for made-up data | A counter for real use, protected keys, authorization, the shared parts of GoreeCloud UI | A person can create, unlock, back up and restore a chamber by keyboard and with a screen reader |
| [Opening with a fingerprint](FINGERPRINT.md) on Android, off until somebody turns it on. It exists in the preview | A real phone to try it on | The passphrase is asked for after a restart and at least every three days, and a newly added fingerprint opens nothing |
| [Filling in](AUTOFILL.md) passwords, codes, cards and personal details, on Android, in browsers and on the iPhone | The apps. For the iPhone also a decision about Apple | A wrong or look-alike address is refused, and nothing is filled in or saved without consent |
| Passkeys through the system's own interfaces | [The passkey library](PASSKEYS.md), protected keys | The site's address is checked, a person approves each use, and it works with other products |
| [One-time codes](ONE-TIME-CODES.md): changing and removing one, the pages for Linux, moving in, then HOTP | Password records | Known examples match, codes work offline, and a code is protected apart from the password it belongs to |
| The new layout: a sidebar with TOTP, Favorites, Types, Folders, Collections, Hidden Items and Settings, four buttons for Dashboard, Logins, Send and Generator, and search at the top of the dashboard. The previews for Android and Linux have it, without codes, Send and Collections | One-time codes. Send and Collections need a design of their own | Every place can be reached by keyboard and with a screen reader, and hidden items appear in no list and no search |
| [Icons of websites](WEBSITE-ICONS.md) for logins, off until somebody turns them on | The internet permission on Android, together with use on several devices or Send | No service in between learns the websites, nothing is asked for hidden items or with the icons turned off, and a broken picture harms nothing |
| [More kinds of items](ITEM-KINDS.md): cards, bank accounts, personal details, Wi-Fi, documents, SSH keys made in the app, and more. The command line and the previews for Android and Linux have them | Asking again before a card is shown | Each kind has its own rules and tests |
| The first experiment in GoreeCloud Labs. The settings of both previews have the place for it, and nothing in it | Something worth trying that weakens no protection, and approved drawings | It is off until somebody turns it on, says what may go wrong and what it sends, can be turned off with everything as before, and an update turns nothing on. The settings show a dot for a new one, unless somebody does not want that |
| [Moving in](MOVING-IN.md) from 1Password, Bitwarden, Vaultwarden, Proton Pass, browsers and others is part of the previews for Android, Linux and the command line. Still missing: KeePass databases, exports with a password, and moving out | Test accounts with made-up data | Nothing is lost silently: what does not fit is listed. An export of each product was tried |
| Use on several devices | [Sharing a chamber](SHARED-CHAMBERS.md), [adding a device](ADDING-DEVICES.md), [Open Sync](OPEN-SYNC-EXCHANGE.md) over a network | Two real devices exchange copies, a third is added, and a lost one is shut out |
| A family that shares some records | Use on several devices, Identity | Nobody sees more than was shared, and sharing can end |

## Using a credential without seeing it

| Capability | Accepted when |
| --- | --- |
| References, a broker, short-lived permissions and enrolled programs, as described in [credential broker](CREDENTIAL-BROKER.md) | Use and reveal are separate permissions, the destination is checked, permission can be withdrawn, and refusals are tested |

## On the command line and for assistants

The owner asked for this on December 23, 2026, and decided a day later that an AI may use a secret, and needs a yes each time to see one. [A preview](../apps/cli/README.md) exists for made-up data. What is missing:

| Capability | Accepted when |
| --- | --- |
| Use with real secrets | The counter, protected keys and authorization of a real vault are in place |
| Turning the ENV files of a project into a vault and a `vault.env` | No secret is left in the project, and the person sees what was moved |
| Secrets for services that start without a person | A service proves which one it is, gets only its own secrets, and they can be taken back |
| Changing passphrases, backups and passphrases of random words by command | They work as in the apps |
| Answering an assistant in the app, and on the phone | A person sees the question where they are, and a yes is as well protected as in the terminal |
| Assistants on another computer, through GoreeCloud Mesh | Mesh carries the questions and answers without being able to read a secret |
| Notes, tokens and SSH keys in the apps | They can be read, made and changed there |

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
