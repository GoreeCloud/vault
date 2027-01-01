# The whole of Vault

| Document control | Value |
| --- | --- |
| Internal revision | rev.11 |
| Last edited | 2026-12-31T20:09:23-06:00 |
| External edition | Not assigned |

Status: December 25, 2026. The owner wrote down everything that Vault is meant to become, in 32 areas. This page compares that with what exists. It is a goal, not a description of a product: Vault is a preview, and nothing in it may hold a real password. What can be tried is in [implemented features](IMPLEMENTED%20FEATURES.md).

"Preview" means that a person can use it in one of the preview apps, with made-up data. "Part" means that tested code exists and no app uses it. "Planned" was planned before. "New" came with the list.

## The areas

| Area | Today | Largest things missing |
| --- | --- | --- |
| 1 Passwords | Preview: logins, favorites, searching | Planned: earlier passwords, several websites for one login, saving a new login by itself. New: archive, trash, changing many at once, references between items |
| 2 What can be kept | Preview: 20 kinds of items, and records of your own | New: files and pictures, security questions, templates of your own |
| 3 Generator | Preview: passwords, passphrases, PINs, user names, Wi-Fi, SSH keys, tokens | Look-alike letters are always left out. New: choosing that, own separators, at least so many digits, made-up people, a list of what was made |
| 4 Filling in | Planned: [the rules](AUTOFILL.md) | All of it. New: typing into desktop programs |
| 5 Passkeys | Part: [the library](PASSKEYS.md), [several in one login](MANY-PASSKEYS.md), and [saving and signing in on Android](ANDROID-PASSKEYS.md) with made-up websites | Real browsers, the app of its own, other systems |
| 6 One-time codes | Part: [on Android](ONE-TIME-CODES.md), by camera, picture, link or typing | Qualify the Android change/removal candidate; the screens for Linux. New: codes for Steam |
| 7 Email aliases | New | All of it, together with GoreeCloud Mail |
| 8 Identities | Preview: personal details | New: several identities, linked with their logins, aliases and codes |
| 9 Order | Preview: folders, types, favorites, hidden items | New: folders in folders, tags, archive, trash, several vaults open at once |
| 10 Encryption | Preview: everything is sealed on the device, names too | A protected key, a counter for real use, a key file or security key as a second lock |
| 11 Opening | Preview: passphrase, recovery key, fingerprint on Android, locking by itself | Planned: security keys, approving a new device |
| 12 Health | Preview: weak, used twice, running out | New: known leaks, missing second factor, insecure addresses |
| 13 Sharing and Send | Planned | All of it. Send needs a design of its own |
| 14 Emergency access | New | All of it. A trusted person gets in after a waiting time |
| 15 Families and teams | Part: users on the command line | Sharing between people, groups, roles |
| 16 Company access | New | See [below](#where-the-list-meets-an-earlier-decision) |
| 17 Rules for a group | New | All of it |
| 18 What happened | Part: a review of permissions | A record that no server can read |
| 19 Developer secrets | Preview: `gc-vault run` | Services that start by themselves, containers, build servers |
| 20 SSH keys | Preview: making, using and copying the public half | New: an SSH agent, signing Git commits, finding unprotected keys |
| 21 Command line | Preview: [`gc-vault`](../apps/cli/README.md) | Codes, backups, output for scripts, libraries for programs |
| 22 AI agents | Preview: may use a secret, and asks each time before seeing one | An identity and a vault for each agent, permissions that end |
| 23 Other products | New | Each one is a decision of its own |
| 24 Several devices | Part: [sharing a chamber](SHARED-CHAMBERS.md) | Carrying copies over a network |
| 25 Vault as a file | Preview: works without a network or account | New: opening KeePass files |
| 26 Moving in and out | Preview: [moving in](MOVING-IN.md), on Android, Linux and the command line | KeePass and protected exports, moving out |
| 27 Backups | Preview: made by hand, stored elsewhere, brought back | New: by themselves |
| 28 Your own server | Planned | All of it |
| 29 Running a server | Part: a model with made-up services | All of it |
| 30 Platforms | Preview: Android and Linux | Browsers, web, iPhone, Windows, macOS |
| 31 Ease of use | Preview: light, dark, large text, keyboard | Other languages, a real screen reader, tray icon, own icons |
| 32 Openness | The source, plans and format are public, no ads, no tracking | Reviews by somebody else |

## Protected apart

The list settles a question that was open: **one-time codes are sealed apart from the passwords, with a key of their own.** They can still be shown beside their login. [That is built for Android](ONE-TIME-CODES.md). Opening the passwords alone does not give away the codes. The same will hold for the secrets of people, groups, machines and AI agents.

## Where the list meets an earlier decision

Nothing here is dropped. Until the owner decides otherwise, the earlier decision counts.

| In the list | Earlier decision | What that means for now |
| --- | --- | --- |
| A cloud service run by GoreeCloud, invoices, subscriptions, seats | GoreeCloud is no business. Only the owner makes accounts on his servers, and everybody else runs their own | Groups and roles, but nothing to buy. A server is something to install |
| Anybody may register, as a setting of a server | As above | Off, and by invitation only. Whoever runs a server of their own may change it |
| Duo, Okta, Microsoft Entra ID, Splunk, Datadog, CrowdStrike and others that are closed | Closed products only where nothing else works | Open standards first: OpenID Connect, SAML, SCIM, LDAP, and exporting the record of what happened |
| Signing in with one account, provisioning, directories | GoreeCloud Identity is responsible | Vault uses Identity. Signing in never opens a vault by itself |
| Access to servers, short-lived access | GoreeCloud Passwordless is responsible | Vault stores the keys, Passwordless hands out the access |
| Receiving, forwarding and sending mail | GoreeCloud Mail is responsible | Vault makes and remembers an alias, Mail carries it. The two stay apart, so that a flaw in handling mail does not reach a vault |
| Showing cards and passes in daily life | GoreeCloud Wallet is responsible | Vault keeps the secret, Wallet shows the card |
| MySQL, MariaDB and PostgreSQL | Open Sync carries sealed copies | Vault has no server database of its own unless one is needed |
| Finding programs that people use without permission, watching the state of their devices | Vault Admin sees no other person's vault, and collecting is kept to a minimum | Only for devices that were enrolled for it, and always visible to the person |
| An administrator restores somebody's account | Nobody else can open your vault | Only if that person agreed to it before, and they are told each time |
| Checking for known leaks | Vault does not use the internet yet | Off until turned on. Only the first characters of a checksum leave the device |
| Reviews by others, a program that pays for flaws | Spending needs a yes | Later, with a price |

AES, Twofish and PBKDF2 are for opening files of other products. Vault's own vaults keep [their one format](CHAMBER-FORMAT.md): several ways to encrypt the same thing are several ways to be wrong.

## Order

Each step is useful by itself. The second one decides whether Vault may ever hold a real password, so nothing jumps ahead of it for real use.

1. **What is being built:** the new layout, moving in, and sharing a Wi-Fi with somebody who is there. Both apps have them. Small things from the list fit here: tags, archive and trash, folders in folders, earlier passwords, several websites for one login.
2. **Safe for real passwords:** a counter, a protected key and a check of who is asking, tested on real devices. [The plan](REAL-PASSWORDS.md) begins with the phone.
3. **Every day:** filling in on Android and in the browser, one-time codes, passkeys.
4. **Several devices and the family:** Open Sync, sharing, emergency access, backups by themselves.
5. **Send, files and pictures, KeePass files, an SSH agent, known leaks.**
6. **Machines and AI agents:** identities, permissions that end, containers and build servers.
7. **Aliases and identities,** together with GoreeCloud Mail.
8. **Groups, rules and the record of what happened,** then the remaining platforms.
