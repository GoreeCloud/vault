# Vault for Android

| Document control | Value |
| --- | --- |
| Internal revision | rev.19 |
| Last edited | 2027-01-02T11:54:02-06:00 |
| External edition | Not assigned |

A preview of Vault's app for phones. **Made-up data only. It is not a password manager yet.**

- It makes every password of a login itself. Other kinds, such as cards, have fields to type in. Use made-up data there too.
- Its counter is in Android's place for keys, and not among the files of the app. [Putting back all of the files is noticed](../../docs/PHONE-COUNTER.md). Whoever controls the whole phone can put back that place too.
- Use a made-up passphrase that you use nowhere else.

It needs Android 11 or later. Android shows it as "Vault preview", and it is an app of its own: a later real Vault will not find its files.

## What it does

| Screen | What works |
| --- | --- |
| Setting up | [A welcome](../../docs/SETUP-AND-TIPS.md), a passphrase, a recovery key to write down, and a check that it was written down correctly. Or bringing back a backup. Then three choices that can be skipped: a fingerprint, passkeys for websites, and what goes in first |
| Tips | Three, each once and at the real button. Support shows them again |
| At the icon | A long press offers to search, to add a login and to make a password. The locked door comes first |
| Locked | Opening with a fingerprint if that is turned on, with the passphrase, or with the recovery key and then a new passphrase |
| Dashboard | Search, the profile, what needs a look, what was changed lately, and favorites. Vault notices passwords that are used twice or easy to guess, things that run out within four months, and changes that no backup has |
| Search | By name, user name and website, and narrowed down by kind, folder, what is wrong and when it was changed. `kind:card`, `folder:home`, `is:weak` and `is:favorite` can be typed too. Never in secrets |
| Logins, Types, Folders, Favorites | Lists. The button at the end of a line copies without opening it |
| One item | Add, change, remove, show and copy, for [every kind](../../docs/ITEM-KINDS.md). A login gets fields of your own: give each a name, and cover it if it is a secret. Only the command line adds them to other kinds. Secret fields are covered until you tap Show |
| Passkeys of a login | How many there are, what works on this phone, and a page for each: rename, move, put aside, remove. Two logins of one account can be joined. "Add" writes down a security key |
| Over a website | From Android 14 on: [saving a passkey and signing in](../../docs/ANDROID-PASSKEYS.md), after a person chose Vault for this in Android's settings. **Made-up websites only: no real browser is on Vault's list** |
| Hidden Items | On no list and in no search. Vault shows them after the passphrase or a finger, and covers them again when you go somewhere else |
| Generator | Passwords, passphrases, PINs, user names, Wi-Fi passwords, SSH keys and tokens |
| Sharing a Wi-Fi | [A code that another phone scans](../../docs/ITEM-KINDS.md#what-they-do), the name and the password to read out, and sending both with another app. The page closes by itself |
| TOTP | [One-time codes](../../docs/ONE-TIME-CODES.md) behind a lock of their own: a finger or the passphrase once more. A login shows its own code too. A code comes in with the camera, from a picture, from a link or by typing its key. [A page for one code](../../docs/ONE-TIME-CODE-DETAIL.md) changes its names and login, or removes it after asking |
| Send, Collections, website icons, AI | Say that they come later. Nothing behind them is built |
| Backups | A sealed copy on the phone, or in a place that you choose |
| Move in | Under Settings. Looks into the [export of another password manager](../../docs/MOVING-IN.md), shows what is in it, stores it once you agree, and offers to delete the file. One-time codes in it [get a lock of their own](../../docs/ONE-TIME-CODES.md#moving-in), and so do those that came along before. Use made-up files only |
| An old file | Noticed when an old vault file was put back, or all files of the app. The copies are compared, and a person picks one |
| Settings | Locking after 1, 5 or 15 minutes, [opening with a fingerprint](../../docs/FINGERPRINT.md), whether Android asks Vault for passkeys, clearing the clipboard after 15, 30 or 60 seconds, light or dark, screenshots, a new passphrase, GoreeCloud Labs, support |
| GoreeCloud Labs | Says that there is nothing to try yet, and whether the settings may show a dot once there is. Vault has no experiment |

## Screenshots

Android can block screenshots, recordings and screen sharing for one app, and Vault uses that. The system then gives other apps an empty picture.

| Choice | What it does |
| --- | --- |
| Block (at first) | Nothing can take a picture of Vault |
| Allow until Vault locks | Pictures are possible until the vault locks or the app ends. This is never stored |
| Always allow | Pictures are possible |

Passphrases, keys and passwords have the same three choices for themselves. That one can only be stricter: if everything else is allowed, pictures are still blocked while one of them can be on the screen. The picture among the recent apps is hidden unless you turn that off too.

This does not stop a second camera, a phone that was tampered with, or a service for accessibility that you allowed to read the screen.

## What Android is told

| Matter | What Vault does |
| --- | --- |
| Network | Vault does not have the permission, so it cannot send anything |
| Camera | Android asks for it when you tap "Scan", and never before. Everything else works without it. Vault looks for a square code on the phone, and keeps no picture |
| Links | A link that begins with `otpauth://` opens Vault, from any app. Nothing in it is stored until you agree. If the vault is locked, it waits, and is forgotten when you leave |
| Copies by Android | None, neither to the cloud nor directly to a new phone. A copy that Android puts back would be an old file. Use a backup of Vault |
| Clipboard | A copied password is marked as sensitive, so Android does not show it. It is cleared after the time that you chose, also while Vault is not in front. Something else that you copied meanwhile is then cleared with it, because Android does not tell Vault what is there |
| Keyboard | It is asked not to learn from any field, and gets passphrases as passwords. It decides itself. Whoever made your keyboard can see what you type |
| Other apps on top | Not possible from Android 12 on while Vault is in front. Earlier, a tap that went through another window is ignored |
| Saved screens | What you type is never given to Android to restore a screen |

Vault asks Android to wake it when it is time to lock, because Android stops apps that nobody sees. When you come back, nothing is shown until Vault has looked at the time.

## Report a problem

Under Settings, Support. The whole report is on the screen and can be changed, and it holds the version of Vault, the version of Android and the model of the phone, and what you write. You choose the app that sends it. A security problem goes to the private form of [GoreeCloud Support](https://github.com/GoreeCloud/support/security/advisories/new), which needs a GitHub account.

## How it is built

- [`apps/shared`](../shared) decides everything, for this app and [the one for Linux](../linux/README.md). It uses [`core/chamber`](../../core/chamber) and [`core/passwords`](../../docs/PASSWORD-ENTRY.md).
- `bridge/` lets Android use it: one message goes in, everything to show comes back. `bridge/src/message.rs` lists the messages.
- `app/` draws what comes back, in Kotlin with Jetpack Compose, and has no opinion of its own about the vault. Only `Finger.kt`, `Marks.kt` and `Keys.kt` keep keys, in the storage of the phone: one for the finger that opens the vault and one for the codes, one whose name says which save is the newest, and one for each passkey that belongs to the phone. Vault works on a thread of its own, so the screen does not freeze while a passphrase is checked.
- `Scan.kt` uses the camera through Android itself, without another library. `core/codes` finds the code.
- `Websites.kt` answers Android, `WebsiteActivity.kt` and `Sheet.kt` are what opens over a website. `browser/` is a made-up browser for the tests, and only a copy of Vault that is built for tests believes it.
- The icon in `app/src/main/res` is the approved one, unchanged, from [brand-assets](https://github.com/GoreeCloud/brand-assets/tree/main/products/vault).

Building needs Rust 1.99.1 with the targets `aarch64-linux-android` and `x86_64-linux-android`, NDK 28.2, the SDK for Android 37.1, Java 21 and Gradle 9.4.1.

```sh
cd apps/android
ANDROID_NDK_HOME="$ANDROID_HOME/ndk/28.2.13676358" ./native.sh
gradle :app:assembleDebug
```

GitHub also builds the version for real phones, `:app:assembleRelease -PvaultBuild=<run number>`. The build checks both 64-bit architectures and keeps only the ARM64 unsigned APK for the owner. Other programs cannot read its files over a cable, and it is only for phones with a 64-bit ARM chip. [`tests/package.py`](tests/package.py) checks its name, its number and what it asks Android for. It is not signed there: no key is on GitHub. The package gate refuses both JAR signature material and Android APK signing blocks, with synthetic regression tests.

## Tests

```sh
cargo +1.99.1 test --locked --manifest-path ../shared/Cargo.toml
cargo +1.99.1 test --locked --manifest-path bridge/Cargo.toml
python3 -I -B tests/phone.py 36
python3 -B tests/websites.py 36
python3 -B tests/guide.py 36
python3 -B tests/codes.py 36
```

The first uses a vault without any window, and the second with the messages that the app sends. The third starts a phone that does not exist, installs the app and uses it from setting up to restoring, by tapping and typing and with what a screen reader is told. It takes pictures too. In CI it runs with Android 11 and Android 16. The fourth saves passkeys for a made-up website and signs in with them, on Android 14 and 16, and needs [what judges the answers](../../qualification/passkeys/requirements.txt). The fifth goes through the setup, the tips and the shortcuts, on Android 11 and 16. The sixth scans, types, opens, edits and removes one-time codes on the same two, with a camera that sees a picture in `tests/pictures-for-the-camera`. It also lets codes of another password manager move in, and needs `cargo +1.99.1 build --locked --manifest-path ../shared/Cargo.toml --example covered_codes` first. Use them only on a throwaway computer.

## Limits

- **Passwords stay in memory.** Vault's own parts clear what they no longer need, but Android, the screen and the keyboard keep copies that nobody can clear.
- Hidden items are not encrypted apart from the others. Vault keeps them off the screen, no more.
- Cards and documents do not ask again who is there before a secret is shown. That is planned.
- [Opening with a fingerprint](../../docs/FINGERPRINT.md) was tried only on phones that do not exist. The page that asks for the passphrase before turning it on is not on the approved screens yet.
- It was installed on one real phone with Android 17, on January 2, 2027, and one person tried it there. Nobody has used it with a real screen reader.
- On Android 11, choosing files and pictures outside of Vault is not part of the test. No real camera has scanned a code yet.
- Nothing is signed for release, and there is no release.
- Entries that came from another device in two versions are not handled, because this preview has only one device.
- Vault cannot end a vault of which it sees no copy. A vault on your old phone keeps working after you brought its backup to a new one. See [ending the old vault](../../docs/ENDING-OLD-VAULTS.md).
- What the libraries download while building is pinned by version, but not by checksum.
