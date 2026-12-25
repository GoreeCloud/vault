# Icons of websites

| Document control | Value |
| --- | --- |
| Internal revision | rev.1 |
| Last edited | 2026-12-24T18:29:00-06:00 |
| External edition | Not assigned |

Status: December 24, 2026. The owner decided that logins can show the icon of their website. It is off by default, for privacy, and a person can turn it on in the settings. How Vault gets the icons is a proposal, and nothing of it is built. The [drawings](https://claude.ai/artifact/7HVSNP7DjDyerqJNyxSDqb) are private to the owner.

## What a person sees

- At first, each login shows the first letter of its name, and Vault asks no website for anything.
- Settings, Website icons, turns the icons on, and says first who can notice.
- Then each login shows the icon of its website: in lists, on the dashboard, in search, with one-time codes and on its own page.
- A website without an icon, or one that does not answer, keeps the letter.
- Turned off again, Vault asks no website any more and deletes the icons that it kept.

## Where an icon comes from

Straight from the website. Other password managers ask a server of the company that makes them, and that server is told the name of each website. Vault has no such server and uses no icon service of somebody else.

This is not invisible, and the settings say so:

| Who | Can notice |
| --- | --- |
| The website | Somebody at this internet address asked for its icon |
| The internet provider, and whoever answers name lookups | The names of the websites. If many are asked in a row, that is a list of logins |
| Nobody | User names, passwords, or which icon belongs to which entry |

Against the list: Vault asks for a few at a time, in random order and with pauses, and waits after an import. A person who wants nobody to notice leaves the icons off.

## Rules

1. **Only the name of the website is used.** Never the path, the user name or anything else of the entry. No cookies, no sign-in, no word about where the question comes from.
2. **Encrypted connections only,** with a certificate that the device trusts. This includes services at home that have one.
3. **A public website cannot send Vault into the home.** If a public name leads to a private address, directly or after being sent on, Vault stops.
4. **Nothing for hidden items,** and nothing while the vault is locked.
5. **An icon is a stranger's file.** At most 256 KB is read. PNG, ICO, JPEG and WebP are allowed, SVG is not, because it can hold programs. It is opened in a part of the app that reaches neither the vault nor the network, and only a fresh picture of 64 by 64 points comes back. The same part looks up in a page where its icon is.
6. **An icon proves nothing.** A false website can show the icon of a bank. Vault decides by the address alone where something [is filled in](AUTOFILL.md), and shows the address next to the icon when it saves.
7. **Kept sealed, beside the vault.** The icons tell which websites somebody uses. They get a sealed file of their own, made with the same library as the vault. It is not in backups and not sent to other devices, because each device can ask again.
8. **Asked again** about once a month, and not on each opening.
9. **Tests use a small web server of our own** with made-up websites, never real ones.

## The internet permission

The Android preview has no permission to use the internet, and a test makes sure of it. Icons need one. Android gives it to a whole app when it is installed, so Vault would have it even where the icons stay off.

| Way | For | Against |
| --- | --- | --- |
| **Wait. Recommended** | Vault keeps the promise that it cannot reach the internet. Use on several devices and Send will need the permission anyway, and icons can come with the first of them | No icons until then |
| Vault gets the permission only for icons | Icons sooner | Everybody loses that promise for something that is off by default |
| An app of its own fetches the icons | Vault stays without the permission | One more app, which learns the names of the websites |

Once Vault has the permission, one small part of it opens connections, and nothing else may. The test then changes from "cannot use the network" to "asks nobody while the icons are off, and only the made-up websites that it should while they are on". The owner decides about the permission before it is added.

## Order

1. The switch and the rules above in the shared part, with difficult addresses and broken pictures as tests.
2. Asking websites, in the Android preview, once Vault has the permission. As a draft with made-up websites. Then Linux.

Source, read on December 24, 2026: [how Bitwarden fetches icons](https://bitwarden.com/help/website-icons/).
