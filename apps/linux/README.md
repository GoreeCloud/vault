# Vault for Linux

| Document control | Value |
| --- | --- |
| Internal revision | rev.8 |
| Last edited | 2026-12-26T03:06:09-06:00 |
| External edition | Not assigned |

A preview of Vault's first app. **Made-up data only. It is not a password manager yet.**

- It makes every password itself. There is no field for one that you really use.
- Its counter is an ordinary file, so somebody who can change the folder can put back all of it without being noticed.
- Use a made-up passphrase that you use nowhere else.

## Run

Needs Rust 1.99.1, `pkg-config` and the development files of fontconfig.

```sh
cd apps/linux
cargo +1.99.1 run --release --locked
```

It keeps its files in `~/.local/share/goreecloud-vault-preview`, or in the folder that you name after `--`. It uses only a folder that it made itself. To remove everything, delete that folder.

## What it does

| Screen | What works |
| --- | --- |
| Setting up | [A welcome](../../docs/SETUP-AND-TIPS.md#on-linux), a passphrase, a recovery key to write down, and a check that it was written down correctly. Then three choices that can be skipped: when it locks, who may look at it, and what goes in first |
| Tips | Three, each once and at the real button. Support shows them again |
| Locked | Opening with the passphrase, or with the recovery key and then a new passphrase |
| Passwords | Search, add, change, remove, show with numbered characters, copy |
| New password | 12 to 40 characters from letters, digits and symbols |
| Backups | A sealed copy in the same folder |
| An old file | Noticed when somebody puts back an old vault file. The copies are compared, and a person picks one |
| Settings | Locking after 1, 5 or 15 minutes, clearing the clipboard after 15, 30 or 60 seconds, light or dark, a new passphrase, and a page for support |

It locks itself when nobody uses it, and the time that the computer sleeps counts.

## Screenshots

Linux has no way for an app to block screenshots, recordings and screen sharing that works on every desktop. The preview does what works everywhere: it covers itself while another window is in front, so that a picture of the screen shows only the cover. **While Vault is in front, everything that it shows can be captured.** The setting says so too.

| Choice | What it does |
| --- | --- |
| Block as far as possible (at first) | Vault is covered whenever another window is in front |
| Allow until Vault locks | No cover until the vault locks or the app closes. This is never stored |
| Always allow | No cover |

Passphrases, keys and passwords have the same three choices for themselves. That one can only be stricter: if everything else is allowed, Vault is still covered while one of them can be on the screen. A choice works at once.

The click that brings the window back does not press anything, because nobody could see what was under it. A screen reader is not affected by the cover.

What desktops offer, as of December 23, 2026:

| Desktop | State |
| --- | --- |
| X11 | Every program can read the whole screen |
| GNOME on Wayland | Nothing that an app can use. A change that lets a window be left out was proposed and not finished |
| KDE Plasma 6.6 and later | [A person can leave a window out of recordings](https://kde.org/announcements/plasma/6/6.6.0/) in the menu of its title bar. Vault does not do this by itself |

## How it is built

- [`apps/shared`](../shared) decides everything, without a window, for this app and [the one for Android](../android/README.md). It uses [`core/chamber`](../../core/chamber) and [`core/passwords`](../../docs/PASSWORD-ENTRY.md).
- `ui/` describes the window in [Slint](https://slint.dev), one of the three approved frameworks for Linux. The colors come from Vault's icon, and the corner sizes and status colors from GoreeCloud UI.
- `src/window.rs` carries clicks one way and the view the other. `src/guide.rs` remembers how far somebody is with the setup and the tips. The vault works on a thread of its own, so the window does not freeze while a passphrase is checked.
- `ui/art/app-icon.svg` is the approved icon, unchanged, from [brand-assets](https://github.com/GoreeCloud/brand-assets/tree/main/products/vault).

## Tests

```sh
cargo +1.99.1 test --locked --manifest-path ../shared/Cargo.toml
cargo +1.99.1 build --locked && python3 -I -B tests/window.py target/debug/goreecloud-vault
```

The first uses what both apps share, without a window. The second starts the real window on a screen that nobody sees and uses it with the keyboard and with what a screen reader is told. It needs `Xvfb`, `dbus-run-session`, `at-spi2-core` and the Python bindings for Atspi and GTK 3. With `VAULT_PICTURES=<folder>` it stores pictures of the window.

```sh
python3 -I -B tests/gnome.py target/debug/goreecloud-vault
```

This opens the window in a GNOME session on Wayland, without a monitor, types something, uses another window, and looks at the pictures that GNOME takes of the whole screen and of its overview. Use it only on a throwaway computer: the session runs in an unsafe mode. It needs `gnome-shell` 46, `dbus-run-session`, and Python with Pillow and GTK 3.

## Limits

- **Passwords stay in memory.** Vault's own parts clear what they no longer need, but the window toolkit and the clipboard keep copies that nobody can clear. Other programs of yours cannot read the memory of Vault, and a crash leaves no copy of it. Whoever is the administrator can, and Linux may write it to the swap file.
- **The clipboard is open to every program.** Vault asks clipboard histories not to keep a password. They decide.
- On Wayland the cover needs a keyboard. Without one, as on a tablet, the window toolkit does not learn that another window is in use, and Vault is not covered.
- The window has the frame of the desktop, not GoreeCloud's own window controls.
- No person has used it on a real computer yet, or with a real screen reader. The checks ran on X11 without a window manager, and in a GNOME 46 session on Wayland without a monitor. No other desktop and no second screen was tried.
- Notes have one line. Backups stay in the folder of the vault. Entries that came from another device in two versions are not handled, because this preview has only one device.
- Restoring a copy also ends the vault from before, so that its last file does not open again. Vault cannot do that for a vault of which it sees no copy. See [ending the old vault](../../docs/ENDING-OLD-VAULTS.md).
- Notes, tokens, SSH keys and records from [the command line](../cli/README.md) are shown by title only. Vault cannot be open in both at the same time.
- There is no package, and nothing is installed or released.
