# Filling in

| Document control | Value |
| --- | --- |
| Internal revision | rev.2 |
| Last edited | 2026-12-25T18:51:49-06:00 |
| External edition | Not assigned |

Status: December 24, 2026, a proposal. Only [passkeys on Android](ANDROID-PASSKEYS.md) are built, for made-up websites. The owner asked for "various autofill options for Android, ios, browser extension, and more". What can be filled in is in [kinds of items](ITEM-KINDS.md).

## Rules for every system

1. **Only where it belongs.** A password goes only to a website or app that the item names. For websites the address has to be the same one, and encrypted. A person can allow all addresses under a domain for one item. A look-alike gets nothing, and Vault says why.
2. **Only after a person chose.** Nothing is filled in when a page opens. One tap, key or click fills in one form.
3. **Never into a frame of somebody else.** If a part of a page comes from another website, only items of that other website count, and Vault names it.
4. **Cards, bank accounts and personal details** belong to no website. Vault shows the address of the page first and asks each time.
5. **Saving asks.** After signing in or up somewhere, Vault offers to save or change the item. "Never here" is possible.
6. **Making a password while signing up** is part of it, and it is saved before the page gets it.
7. **Locked means locked.** The system may show that Vault is there, but no names, until the vault is open.
8. **Vault never learns more than it needs.** What is on the screen is used for this one answer and not stored.

## Android

| Way | Fills in | Notes |
| --- | --- | --- |
| **Autofill service** of the system. The main way | Passwords, one-time codes, cards, personal details, in apps and browsers | Android 11 and later can show it inside of the keyboard. The person chooses Vault in Android's settings. In Chrome another setting is needed, "Autofill using another service". Vault leads there, and says so |
| **Credential Manager** | Passwords and passkeys in apps that ask for them | Android 14 and later. [Vault Passkey](PASSKEY-APP.md) answers for passkeys |
| **Tile in the quick settings** | Opens Vault's search over the app | For apps that do not tell the system about their fields |
| **Copying**, as today | Anything | Cleared after a time |
| **A keyboard of its own** | Anything, without the clipboard | GoreeCloud Keyboard could offer this instead of a second keyboard. To be looked at |

Vault does not ask for the accessibility service. It could read everything on the phone, and a mistake there would be far worse than typing a password.

An app is recognized by its name and the certificate that it was signed with. Which website an app belongs to needs a file on that website, and Vault has no permission for the network. So the person connects an app with an item once, and Vault remembers the certificate.

## iPhone and iPad

| Way | Fills in | Notes |
| --- | --- | --- |
| **Credential provider extension** of the system. The main way | Passwords, passkeys and one-time codes | The person turns it on in the settings |
| **Inserting text** from the menu of any field | Any one field, such as a card number or an address | iOS 18 and later. One field at a time |
| **Extension for Safari** | Whole forms with cards and personal details | Built from the browser extension below |

Before this can start:

- There is no app for the iPhone yet. The shared part is written in Rust and can be used, but the screens are new.
- Building needs a Mac or a hosted one, and installing on the family's phones needs a membership at Apple that costs money every year. **This is the owner's decision.**

## Browsers on a computer

One extension for Firefox, GoreeCloud Browser and browsers like Chrome.

- **It holds no vault.** It asks the Vault app on the same computer, over the way that browsers offer for this (native messaging). If the app is closed or locked, the extension has nothing. Connecting the two is confirmed once in the app.
- **Its choices are never drawn inside of the page.** In 2025 a researcher showed that websites can make the menus of password managers invisible and trick people into clicking them. All eleven that he tried were affected at first. So Vault shows its choices in the browser's own window for extensions, in the menu of the right mouse button, and by a key. A small mark in the field only opens that window.
- **It asks for as few rights as possible.** It sees a page only after somebody used it there, until the person allows more for offering to save.
- **It fills in** passwords, one-time codes, cards and personal details, makes passwords, and offers to save.
- **Passkeys** come later. [Three ways for Linux](PASSKEY-APP.md#linux) have to be tried.

On Android, Firefox can have extensions but cannot reach the Vault app this way. The system's own service does it there.

## Elsewhere

| Where | Way | State |
| --- | --- | --- |
| Terminal and programs | [`gc-vault run`](../apps/cli/README.md) gives a secret to one program without typing it | Preview |
| SSH | A key that signs and is never handed out. The desktop app could serve as the agent of the whole session, with a question for each use | Works for one program at a time |
| Apps on Linux | Vault types it, after a key was pressed. Desktops allow this only with a permission for controlling the keyboard, and Vault cannot always see which app is in front | Later, and off at first |
| Windows and Mac | The browser extension first. Mac has the same extension of the system as the iPhone | There is no app yet |
| Wi-Fi | A code to scan | [Proposed](ITEM-KINDS.md#what-they-do) |

## Accepted when

With made-up data, on real browsers and phones:

- A test page and a test app get the right item, by touch, by keyboard and with a screen reader.
- Each of these gets nothing: a look-alike address, a page without encryption, a frame of another website, a field that nobody can see, an app with the right name and a wrong certificate, a locked vault, and a page that clicks by itself.
- A page that covers or hides things cannot make a person choose an item without seeing it.
- Saving, changing and "never here" work, and a password that was made while signing up is in the vault even if the page fails.
- Nothing about pages or apps is stored, apart from the items.

## Order

1. Several websites for one item, and the rule for addresses, in the shared part, with a list of difficult addresses as tests.
2. The autofill service for Android: passwords first, then saving, then cards and personal details. As a draft with made-up data.
3. The extension for Firefox and GoreeCloud Browser with the Linux app, then for browsers like Chrome.
4. One-time codes, with Vault Auth.
5. Passkeys, with [Vault Passkey](PASSKEY-APP.md).
6. The iPhone, once the owner has decided about Apple.

Drawings come before screens, as always: the choice inside of the keyboard, asking before a card is filled in, saving, and the window of the extension.

Sources, read on December 24, 2026: [Chrome on Android and other password managers](https://android-developers.googleblog.com/2024/10/chrome-3p-autofill-services.html), [Apple's credential providers](https://developer.apple.com/documentation/updates/authenticationservices), [the research about hidden menus](https://thehackernews.com/2025/08/dom-based-extension-clickjacking.html).
