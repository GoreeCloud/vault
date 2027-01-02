# Vault for Linux

| Document control | Value |
| --- | --- |
| Internal revision | rev.14 |
| Last edited | 2027-01-02T11:54:02-06:00 |
| External edition | Not assigned |

A preview of Vault's first app. **Made-up data only. It is not a password manager yet.**

- It makes every password of a login itself. Other kinds, such as a card, have fields to type into: use made-up data there.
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
| Sidebar | Dashboard, Logins, Send and Generator, then TOTP, Favorites, Types, Folders, Collections, Hidden Items and Settings. Send and Collections only say that they come later |
| Fields of your own | In the form of a login, with a name that you choose. A covered one is shown only after "Show". Each can be renamed, moved and removed, and nothing changes before the login is saved |
| TOTP | [One-time codes](../../docs/ONE-TIME-CODES.md) behind a lock of their own: the passphrase once more. A login shows its own code too. A code comes from a picture, from what you copied, or by typing its key. There is no camera. Each code has a page to change its names and login, or to remove it after asking |
| Dashboard | What needs a look, favorites, what changed lately, a button that adds something, and the profile |
| Lists | A list, and beside it what is picked. Copy, show with numbered characters, change, hide, remove, and the star of a favorite |
| Search | From anywhere with Ctrl and F, and narrowed down by type, folder, state or age. Never in secrets, and never in what is hidden |
| Types | [Every kind of item](../../docs/ITEM-KINDS.md), with a form for each. Secrets are covered until somebody asks for one |
| Folders | Making, renaming and removing them. Something can be in several |
| Hidden Items | On no list and in no search. They want the passphrase again each time |
| Generator | Passwords, passphrases, PINs, user names, Wi-Fi passwords, SSH keys and tokens |
| Sharing a Wi-Fi | [A code that another phone scans](../../docs/ITEM-KINDS.md#what-they-do), and the name and the password to type in or to copy. The page closes by itself |
| Move in | Under Settings. Looks into the [export of another password manager](../../docs/MOVING-IN.md), shows what is in it, stores it once you agree, and offers to delete the file. One-time codes in it [get a lock of their own](../../docs/ONE-TIME-CODES.md#moving-in), and so do those that came along before. Use made-up files only |
| Backups | A sealed copy in the same folder. It is a page of the settings |
| An old file | Noticed when somebody puts back an old vault file. The copies are compared, and a person picks one |
| Settings | Five parts: security, your vault, AI, this app and GoreeCloud Labs, which has nothing to try yet. Locking after 1, 5 or 15 minutes, clearing the clipboard after 15, 30 or 60 seconds, light or dark, a new passphrase, and a page for support. Website icons and AI are off, and this app has no way to the internet |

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
- `src/window.rs` carries clicks one way and the view the other. `src/desk.rs` knows where somebody is, and `src/places.rs` what each place lists. `src/codes.rs` knows which page of the one-time codes is open, and `src/picture.rs` reads a square code. `src/guide.rs` remembers how far somebody is with the setup and the tips. The vault works on a thread of its own, so the window does not freeze while a passphrase is checked.
- `ui/art/app-icon.svg` is the approved icon, unchanged, from [brand-assets](https://github.com/GoreeCloud/brand-assets/tree/main/products/vault).

## Tests

```sh
cargo +1.99.1 test --locked --manifest-path ../shared/Cargo.toml
cargo +1.99.1 build --locked && python3 -I -B tests/window.py target/debug/goreecloud-vault
```

The first uses what both apps share, without a window. The second starts the real window on a screen that nobody sees and uses it with the keyboard and with what a screen reader is told. It needs `Xvfb`, `dbus-run-session`, `at-spi2-core` and the Python bindings for Atspi and GTK 3. With `VAULT_PICTURES=<folder>` it stores pictures of the window. `tests/moving.py` and `tests/codes.py` do the same for moving in, sharing a Wi-Fi and one-time codes. The last one needs `cargo +1.99.1 build --locked --manifest-path ../shared/Cargo.toml --example covered_codes` first.

```sh
python3 -I -B tests/gnome.py target/debug/goreecloud-vault
```

This opens the window in a GNOME session on Wayland, without a monitor, types something, uses another window, and looks at the pictures that GNOME takes of the whole screen and of its overview. Use it only on a throwaway computer: the session runs in an unsafe mode. It needs `gnome-shell` 46, `dbus-run-session`, and Python with Pillow and GTK 3.

## Limits

- **Passwords stay in memory.** Vault's own parts clear what they no longer need, but the window toolkit and the clipboard keep copies that nobody can clear. Other programs of yours cannot read the memory of Vault, and a crash leaves no copy of it. Whoever is the administrator can, and Linux may write it to the swap file.
- **The clipboard is open to every program.** Vault asks clipboard histories not to keep a password. They decide.
- **A picture of a square code is a secret, too.** Vault reads it and keeps nothing of it, but it does not delete the screenshot or what was copied.
- On GNOME, copying and pasting go through the part of the desktop for older programs. Where that is turned off, Vault says that it cannot see what was copied. Nobody tried pasting a picture there yet.
- On Wayland the cover needs a keyboard. Without one, as on a tablet, the window toolkit does not learn that another window is in use, and Vault is not covered.
- The window has the frame of the desktop, not GoreeCloud's own window controls.
- No person has used it on a real computer yet, or with a real screen reader. The checks ran on X11 without a window manager, and in a GNOME 46 session on Wayland without a monitor. No other desktop and no second screen was tried.
- The note of a login has one line. Backups stay in the folder of the vault. Entries that came from another device in two versions are not handled, because this preview has only one device.
- Restoring a copy also ends the vault from before, so that its last file does not open again. Vault cannot do that for a vault of which it sees no copy. See [ending the old vault](../../docs/ENDING-OLD-VAULTS.md).
- Passkeys of a login are only named.
- Choosing a file is up to the desktop, through its portal. Without one, Vault says so, and [the command line](../cli/README.md) reads the same files. Vault cannot be open in both at the same time.
- A desktop can remember which file was chosen, in its list of recent files.
- A screen reader can still go to the page behind an open menu, because the window toolkit has no way to leave a part out.
- There is no package, and nothing is installed or released.
