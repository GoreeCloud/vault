# What a password entry holds

| Document control | Value |
| --- | --- |
| Internal revision | rev.4 |
| Last edited | 2027-01-02T07:27:22-06:00 |
| External edition | Not assigned |

A chamber stores bytes for each item and does not look into them. Other kinds of items have [a format of their own](RECORDS.md). This is what the bytes of an item of the kind `Password` mean, the same for every app. The code is in [`core/passwords`](../core/passwords/src/entry.rs). Made-up data only: like the [chamber format](CHAMBER-FORMAT.md), this can still change without a way to carry old data over.

## Bytes

| Bytes | Content |
| --- | --- |
| 4 | `GCVP` |
| 1 | The version: 1, or 2 if fields of a person's own follow |
| 8 | When the entry was last changed: seconds since 1970, lowest byte first |
| 2 and the text | Name |
| 2 and the text | User name |
| 2 and the text | Website |
| 2 and the text | Note |
| 2 and the text | Password |

The two bytes before each text are its length in bytes, lowest byte first. Texts are UTF-8. Nothing may follow. Only the exact form above is accepted, so an entry can be written in one way only.

For example, the name `A`, the user name `b`, no website, no note and the password `c1`, changed 258 seconds after the start of 1970:

```text
474356500102010000000000000100410100620000000002006331
```

### Fields of your own

A person can add fields to a login and name them. Then the version is 2, and this follows the password:

| Bytes | Content |
| --- | --- |
| 1 | How many fields, 1 to 30 |

Each field is one byte that is 1 if it is covered like a password and 0 if it may always be shown, then its name and its text, both with their length in front. An entry without such fields always has version 1, so it is the same as before. The entry above with the covered field `PIN` that holds `42`:

```text
4743565002020100000000000001004101006200000000020063310101030050494e02003432
```

## Rules

- Name and password are needed. The others can be empty. Only an account that a person signs in to [with a passkey](MANY-PASSKEYS.md) can do without a password. An app has to ask for that on purpose, so that nobody loses a password by mistake.
- The limits are 200 bytes for the name, 1,000 for the user name, the website and the password, and 10,000 for the note. Together they fit in one item of a chamber.
- Characters that nobody can see are refused, and so are those that change how the text around them looks. One entry could otherwise pose as another. Only a note can have several lines.
- A field of your own has a name of 1 to 100 bytes, without a space at either end. No name comes twice, and capital letters make no difference. Its text has at most 2,000 bytes and can have several lines. An entry has at most 60,000 bytes in all.
- Nothing is shortened, trimmed or put in another form of Unicode. A password that Vault changed on its own would no longer open anything.
- An entry of a later version is shown as such and left as it is.
- The time is a claim of the device that made the change. It is only shown.

## Making a password

[`generate`](../core/passwords/src/generate.rs) uses only the randomness of the operating system. It takes 12 to 64 characters from letters without l, I and O, digits without 0 and 1, and nine symbols that websites rarely refuse. Every password that fits the choice is equally likely: a random byte that would favor some characters is thrown away, and so is a whole password that lacks one of the chosen kinds.
