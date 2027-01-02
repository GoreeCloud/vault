# GoreeCloud Vault

| Document control | Value |
| --- | --- |
| Internal revision | rev.9 |
| Last edited | 2027-01-02T06:21:05-06:00 |
| External edition | Not assigned |

**Your credentials. Your devices. Your control.**

GoreeCloud Vault is a local-first credential management product for passwords, passkeys, multifactor authentication, SSH keys, API credentials, other digital secrets and protected personal records. Its source combines selected upstream backend components and original product design.

**In development. Do not store real passwords in it.** There is no release or deployment. What exists are previews of an app [for Android](apps/android/README.md) and [for Linux](apps/linux/README.md) and of [a command line that also serves AI assistants](apps/cli/README.md), and tested components, all for made-up data:

- a vault file that opens with a passphrase or a recovery key, refuses older copies of itself and can be shared by several devices;
- proposals for carrying it between devices and for a counter kept by a TPM, tested in simulation;
- a catalog of 24 kinds of credentials, an imported library for one-time codes and a reference for generating passwords.

The apps make every password themselves, so there is no place in them for a real one. The command line lets you type one. Type only made-up ones. [A small terminal program](qualification/trial/README.md) lets you try the less common situations by hand. It writes its own sample items.

## How it looks

Taken from the running previews, with made-up data only. Nothing is drawn or retouched.

**Android:** the preview on an emulated phone with Android 16, January 2, 2027.

<img src="docs/pictures/android-dashboard.png" width="200" alt="The dashboard on a phone: one thing needs a look, and what was changed lately">
<img src="docs/pictures/android-codes-move-in.png" width="200" alt="A page that offers to move three one-time codes behind a lock of their own">
<img src="docs/pictures/android-generator-dark.png" width="200" alt="The password generator in dark, with length, letters, digits and symbols">
<img src="docs/pictures/android-dashboard-dark.png" width="200" alt="The dashboard in dark: a card runs out soon, and there is no backup yet">

**Linux:** the preview in a window of 1280 by 800, January 1, 2027.

<img src="docs/pictures/linux-dashboard.png" width="410" alt="The dashboard on a computer, with the list of places at the side">
<img src="docs/pictures/linux-login.png" width="410" alt="A login with its covered password and its one-time code">
<img src="docs/pictures/linux-codes.png" width="410" alt="Three one-time codes, each with the ring that shows how long it lasts">

## Check a sample Android backup

In `apps/web`, use Node 24.19.0 and run `npm ci --ignore-scripts`, then `npm start`. Open the printed loopback address in a dedicated browser profile. Stop with Ctrl+C. Remove the site's data to clear its offline files. With Playwright Chromium available, run `npm test`. The tests need Rust 1.99.1 through rustup and a browser that supports sandboxing. They use the same backup writer as Android.

To check a complete round trip on Linux, prepare the web dependencies as above and the locked bridge dependencies. From the repository root, run the following with synthetic data only.

```sh
VAULT_WEB_CHECK=1 cargo +1.99.1 test --manifest-path apps/android/bridge/Cargo.toml --locked --offline --test messages one_time_codes_have_their_own_lock
```

The bridge sends three sample exports to sandboxed Chromium over local standard input. The offline check covers a vault by itself, a new vault with an empty codes chamber and a vault with a linked code. It also refuses truncated copies of all three. The header cannot tell how many codes are inside. The bridge then rejects three incomplete files and restores the unchanged original, including the separately locked codes. This exercises the message layer without a physical phone. GitHub runs these checks for every change.

The React preview reads only the [portable header](docs/ONE-TIME-CODES.md) and file size. It never opens a chamber or sends the file. Matching lengths cannot establish authenticity or recoverability. The server serves only the app files on this computer. No accounts, sync, live credentials or remote access. Keep the port dedicated to this preview while its worker is installed.

React, React DOM and Scheduler use MIT licenses. The local development server bundles the interface in memory using esbuild (MIT). Browser tests use Playwright (Apache-2.0). Keep their notices and review dependencies before distribution.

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
