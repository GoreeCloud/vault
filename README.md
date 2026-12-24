# GoreeCloud Vault

| Document control | Value |
| --- | --- |
| Internal revision | rev.4 |
| Last edited | 2026-12-24T06:50:44-06:00 |
| External edition | Not assigned |

**Your credentials. Your devices. Your control.**

GoreeCloud Vault is a local-first credential management product for passwords, passkeys, multifactor authentication, SSH keys, API credentials, other digital secrets and protected personal records. Its source combines selected upstream backend components and original product design.

**In development. Do not store real passwords in it.** There is no release or deployment. What exists are previews of an app [for Android](apps/android/README.md) and [for Linux](apps/linux/README.md) and of [a command line that also serves AI assistants](apps/cli/README.md), and tested components, all for made-up data:

- a vault file that opens with a passphrase or a recovery key, refuses older copies of itself and can be shared by several devices;
- proposals for carrying it between devices and for a counter kept by a TPM, tested in simulation;
- a catalog of 24 kinds of credentials, an imported library for one-time codes and a reference for generating passwords.

The apps make every password themselves, so there is no place in them for a real one. The command line lets you type one. Type only made-up ones. [A small terminal program](qualification/trial/README.md) lets you try the less common situations by hand. It writes its own sample items.

## Documents

| Document | What it says |
| --- | --- |
| [Implemented features](docs/IMPLEMENTED%20FEATURES.md) | What works, how it was tested, and its limits |
| [Planned features](docs/PLANNED%20FEATURES.md) | What is missing, and when it counts as done |
| [Roadmap](docs/ROADMAP.md) | The stages, and what comes next |
| [Changelogs](docs/CHANGELOGS.md) | What changed, by day |
| [Integrations](docs/INTEGRATIONS.md) | Other GoreeCloud products and libraries |
| [Competitive objectives](docs/COMPETITIVE-OBJECTIVES.md) | What Vault wants to be measured against |
| [Architecture](ARCHITECTURE.md), [security](SECURITY.md), [imports](IMPORTS.md) | How it is built, what it protects from, and where imported code comes from |

## License

Original GoreeCloud material is designated GPL-3.0-only, subject to repository admission; retained TOTP-rs material remains MIT. Third-party notice files retain their original terms. No third-party material is relicensed.
