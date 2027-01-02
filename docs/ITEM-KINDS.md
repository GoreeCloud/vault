# Kinds of items

| Document control | Value |
| --- | --- |
| Internal revision | rev.8 |
| Last edited | 2027-01-02T12:28:34-06:00 |
| External edition | Not assigned |

Status: December 24, 2026. The list of kinds is in [`core/records`](../core/records/src/kinds.rs). [The command line](../apps/cli/README.md) and [the preview for Android](../apps/android/README.md) use it. The owner asked for "identity and Wi-Fi item types, cards, banks, ssh key generation, and much more". This says which kinds Vault gets and what each one holds. [Filling them in](AUTOFILL.md) is described apart from this.

## Today

[The command line](../apps/cli/README.md#kinds-of-items) and the previews for [Android](../apps/android/README.md) and [Linux](../apps/linux/README.md) make all kinds below except passkeys. All of it is for made-up data.

## The kinds

"Secret" means hidden until somebody wants to see it, and never told to a screen reader or shown in a list.

### Everyday

| Kind | Fields | Secret |
| --- | --- | --- |
| Password | User name, password, websites, note. New: several websites, a one-time code beside it, earlier passwords | Password, earlier passwords |
| Passkey | [As in the passkey library](PASSKEYS.md) | Private key, never shown |
| Card | Name on it, number, valid until, security code, PIN, bank, phone number for blocking it | Number except the last four digits, security code, PIN |
| Bank account | Bank, owner, kind of account, account number, routing number, IBAN, BIC, PIN, phone number | Account number and IBAN except the last four digits, PIN |
| Personal details | Name, birthday, email addresses, phone numbers, addresses, employer | None. Not shown in a list |
| Wi-Fi | Name of the network (SSID), password, protection, hidden or not, address and password of the router | Both passwords |
| Secure note | Text | Text |

### Papers

| Kind | Fields | Secret |
| --- | --- | --- |
| Document | Which one, name on it, number, country or state, issued, valid until, and for a driver's license its classes. One kind for passport, driver's license, identity card, residence permit, social security number and birth certificate | Number except the last four characters |
| Insurance | Company, kind, policy number, group number, insured people, phone number, valid until | Policy number |
| Membership | Organization, number, name on it, valid until, barcode as text | None |
| Medical card | Blood type, allergies, medicine, doctor, emergency contact | All of it |
| Software license | Product, version, license key, licensed to, bought, valid until | License key |

### Technical

| Kind | Fields | Secret |
| --- | --- | --- |
| SSH key | Private and public key, fingerprint, passphrase, where it is used | Private key, passphrase |
| Token or API key | Token, service, valid until, what it may do | Token |
| Server | Address, port, user name, password, console address, linked SSH key | Password |
| Database | Type, address, port, name, user name, password | Password |
| Email account | Address, password, servers for receiving and sending | Password |
| VPN | Service, address, user name, password, configuration | Password, configuration |
| Certificate | Certificate, private key, valid until, names it is for | Private key |
| Recovery codes | Service, codes, and which ones are used up | Codes |
| Crypto wallet | Recovery words, address, PIN | Recovery words, PIN |
| Record of your own | Any fields, up to 32 | Whichever a person chooses |
| Login | The five of [a password entry](PASSWORD-ENTRY.md), and up to 30 that a person adds and names | The password, and whichever a person covers |

A record can hold fields of a person's own and a note beside those of its kind. Only the command line adds them so far. In a login, both apps add, name, cover, move and remove them, and the command line can set and remove them.

## What they do

- **Making.** Passwords, passphrases of random words, PINs, Wi-Fi passwords that are easy to type on a television, tokens, and SSH keys. SSH keys are Ed25519. RSA with 4,096 bits is only for old servers that accept nothing else, and Vault says so.
- **SSH keys in the apps.** Make one, copy or share the public half, and see its fingerprint. The private half leaves Vault only after the passphrase, and there is no field to type one in by mistake.
- **Wi-Fi.** The apps for Android and Linux show a code that another phone can scan to join, and beside it the name (SSID) and the password. Both can be copied, and on Android sent with another app. The code is made on the device and never stored. The page counts as a secret for [screenshots](../apps/android/README.md#screenshots), and closes after 2 minutes, or earlier if Vault locks. **Whoever joined knows the password from then on.** Only a new one on the router takes that back. A network that anybody can join gives no password.
- **Checking for typing mistakes.** Card numbers and IBANs have a check digit. If it does not fit, Vault says so and stores it all the same.
- **Dates.** What runs out soon is shown inside of Vault. Notifications come later and never name the item.
- **Assistants** learn that there is a card, a bank account, personal details, a document, an insurance, a membership, a medical card or a wallet, and which fields it has. They do not learn what is in any field, not even the open ones, without asking.
- **Finding.** Search looks at names and at fields that are not secret. The list can be narrowed to one kind.
- **Asking again.** For any item a person can choose that Vault wants a finger or the passphrase again before it shows or fills in a secret. It starts turned on for cards, bank accounts, documents and recovery words. Not built yet: today each secret field is covered, and one tap shows it.

The security code of a card is optional. The page says that leaving it out makes a stolen vault less useful.

## Bytes

- [`core/records`](RECORDS.md) stays as it is. It holds a name and up to 32 labeled fields, and that is enough for every kind above except passwords and passkeys, which have formats of their own.
- What is new is a list in the source: for each kind its labels, which are secret, how each is typed, and what may be filled in with it. A field that this version does not know is shown under its label and kept.
- [The chamber format](CHAMBER-FORMAT.md#body) does not change. A card is stored as its "payment record", and a document as its "identity document". A kind without a number there is stored as a record of your own, with its word in the field `vault-kind`. A version of Vault that does not know the kind therefore still shows everything in it, as a record of your own, and keeps the word. A new number would have made older versions refuse the whole vault.
- Pictures and files are not part of this. An item has at most 65,536 bytes, and a photo of a passport needs a place of its own.

## Accepted when

- Every kind can be made, read, changed, searched and removed in the apps and on the command line, with made-up data, by keyboard and with a screen reader.
- An older version keeps a kind and a field that it does not know, and shows that they are there.
- No secret field appears in a list, a search result, a log, a report or a picture that is blocked.
- An SSH key that was made in an app signs in to a test server.
- Another phone joins a test network with the code.

## Order

1. The list of kinds and their fields, in the shared part and on the command line.
2. Drawings of the screens, for the owner to approve: choosing a kind, the pages of a card, a bank account, personal details, Wi-Fi and an SSH key, and the list with several kinds.
3. The screens in the apps for Android and Linux.
4. Links between items, such as a server and its SSH key, with what the catalog already does.
