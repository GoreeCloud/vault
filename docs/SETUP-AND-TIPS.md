# Setting up, tips and shortcuts

| Document control | Value |
| --- | --- |
| Internal revision | rev.3 |
| Last edited | 2026-12-26T12:13:46-06:00 |
| External edition | Not assigned |

What somebody meets who opens Vault for the first time, and what helps later. It is part of the previews for [Android](../apps/android/README.md) and [Linux](../apps/linux/README.md), for made-up data only. The owner approved the drawings on December 25 and 26, 2026. This page tells of Android first. [What is different on Linux](#on-linux) is at the end.

## A new vault

1. **Welcome.** What Vault is for, and what to have ready. "Bring back a backup instead" is here too.
2. **Three bolts.** A passphrase, a recovery key on paper, and a check of the paper. They cannot be skipped, because without them there is no vault.
3. **Three choices**, each of which can be skipped: opening with a finger, answering websites, and what goes in first. A phone without a sensor or with an Android before 14 has fewer.
4. **The end** says what is on, and what is for later.

- Whoever is interrupted goes on at the same choice. Before the third bolt nothing is stored, so the bolts start again.
- The back gesture goes one step back.
- Nobody is asked twice. Support has "Go through the setup again", which changes neither the vault nor the passphrase, and leaves out what goes in first if something is in already.
- Whoever brings back a backup has set up a vault before, and gets no choices. The tips come all the same.

### Why the finger needs no passphrase here

[Turning on the fingerprint](FINGERPRINT.md) asks for the passphrase, so that nobody who picks up an open vault can add a finger of their own. In a vault that was made a moment ago that would be the third time within a minute. So Vault does without it, but only if all of this is true:

- the vault was made by this running app, less than five minutes ago;
- the time since the phone was started says so, which nobody can set;
- the vault did not lock since it was opened for the first time.

`apps/shared` decides this, not the screen. Otherwise the page asks for the passphrase. A new passphrase for an old vault does not count as a new vault. What is left: somebody who takes the phone out of your hand in these minutes can add a finger, if their finger is known to the phone.

## Tips

Three things are explained once, at the real button: the search, the sidebar, and copying from a list. The page behind goes out of focus. The button stays sharp and works, and using it counts as having read the tip. "No more tips" ends all of them, and Support brings them back.

- A tip waits until its button is on the screen, and until what Vault just said was read.
- A screen reader hears the tip and its buttons, and nothing of what is behind.
- If a phone reduces movement, the ring stands still. Before Android 12 there is no blur, only a darker shade.

## At the icon

A long press on Vault's icon offers to search, to add a login, and to make a password. Any app can start these, so they do nothing but open a page, and only after the vault is open. The locked door says what comes next. If somebody leaves instead, it is forgotten. What is being written in a form is never thrown away for it.

They say nothing about what is in the vault, and there are none before there is a vault.

## What the phone stores

Which choice comes next, which tip comes next, and that the welcome was read. This is outside of the vault, because it is needed before the vault is open. It says nothing about what is in it.

## On Linux

The welcome, the three bolts, the end, going back and starting again are the same. These parts are different:

- **The three choices** are when it locks, whether it is covered while another window is used, and what goes in first. A choice counts only with "Go on". There is no fingerprint, no passkey for websites, no moving in and no backup to bring back, because the app for Linux has none of them yet.
- **"Who may look at it?"** is the first of two choices in the settings. The second one is about passwords alone and stays as strict as it was, and the page says so.
- **The tips** are at the search on the dashboard, at a button that copies a password, there or beside a list, and at "Lock now". The Escape key means "Got it" there, and a step back while setting up. The Tab key stays within the tip.
- **The page behind a tip** is a picture of the window that Vault takes of itself, out of focus and with a hole for the button. The large name of the chosen password can still be guessed through it. It never leaves the memory, and is gone with the tip. There is no tip while a password is shown, and a tip is covered like everything else when another window comes to the front.
- **Movement:** the ring always stands still, because the window toolkit cannot say whether somebody wants less movement.
- **A screen reader** hears the tip first, but can still go to the page behind it. The toolkit has no way to leave a part out.
- **What the computer stores** is in `guide.txt` in the folder of the vault.

There are no shortcuts at the icon on Linux yet.

## Tests

- `apps/shared`: the finger without the passphrase works once, for a new vault, for less than five minutes, and not after locking, ending the app or changing the passphrase. How many passkeys work here is counted correctly.
- [The whole way](../apps/android/tests/guide.py), on phones that do not exist, with Android 11 and 16: skipping everything, taking everything, interruptions at three places, going back, going through it again, each tip, large text, dark colors, and each shortcut with a locked and an open vault.

- [The real window for Linux](../apps/linux/tests/window.py): each choice taken and skipped, two interruptions, going back, going through it again, each tip by mouse and keyboard, both sizes, light and dark. `apps/linux` tests that nothing can be read through the picture behind a tip.

## Limits

- No real phone, no real finger and no real screen reader were tried.
- The page that leads to Android's settings for passkeys was tried only with the settings of the emulator.
- The tips are for a screen that is higher than wide. On a wide one the sidebar is always there and has no tip.
