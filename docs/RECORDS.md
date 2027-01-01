# What a record holds

| Document control | Value |
| --- | --- |
| Internal revision | rev.5 |
| Last edited | 2026-12-27T20:08:47-06:00 |
| External edition | Not assigned |

A chamber stores bytes for each item and does not look into them. This is what the bytes mean for a secure note, an SSH key, a token and a record of your own. [Passwords have a format of their own](PASSWORD-ENTRY.md). The code is in [`core/records`](../core/records/src/lib.rs). Made-up data only: like the [chamber format](CHAMBER-FORMAT.md), this can still change without a way to carry old data over.

## Bytes

| Bytes | Content |
| --- | --- |
| 4 | `GCVR` |
| 1 | The version, 1 |
| 8 | When the record was last changed: seconds since 1970, lowest byte first |
| 2 and the text | Name |
| 1 | How many fields follow, at most 32 |

Each field is one byte that is 1 for a secret and 0 for anything that may be shown, then its label and its text, both with their length in front. A length has 2 bytes, lowest first, and counts bytes of UTF-8. Nothing follows the last field.

Example, a record named `A` with the secret field `pin` that holds `42`:

`474356520102010000000000000100410101030070696e02003432`

## Rules

- A name has 1 to 200 bytes. A record has at most 60,000 bytes in all.
- A label has 1 to 48 small letters, digits and single dashes. It begins with a letter and ends with a letter or digit. No label comes twice.
- A text may have new lines and tabs, but no other character that nobody can see. Such a character could make one thing look like another.
- Nothing is trimmed, shortened or repaired. Whatever breaks a rule is refused.

## Kinds

| Kind | Fields that the command line makes |
| --- | --- |
| Secure note | `text`, secret |
| SSH key | `private`, secret, in the form of OpenSSH, and `public` |
| Access token | `token`, secret, and if wanted `site` |
| Record of your own | Whatever you add |
| All others | [The list in the source](../core/records/src/kinds.rs), explained in [kinds of items](ITEM-KINDS.md) |

A field that is secret in that list is always stored as a secret, whoever adds it.

Labels that begin with `vault-` belong to Vault itself. The field `vault-kind` holds the word of a kind that has no number in [the chamber format](CHAMBER-FORMAT.md#body), such as `wifi`. The field `vault-place` makes a record [a place](#places). The field `vault-passkey` makes it [the card of a passkey](MANY-PASSKEYS.md#what-a-card-holds). The field `vault-action` holds [an action that an assistant may use](../apps/cli/README.md#for-assistants).

## Places

A folder, the favorites and the hidden items are records too. The field `vault-place` says which: `folder`, `favorites` or `hidden`. A fourth one, `codes`, holds the logins that have [a one-time code](ONE-TIME-CODES.md), and nothing else about it. What is in a place is linked to it with [the links that a chamber has already](CHAMBER-FORMAT.md#body).

- An item can be in several folders. It is not changed when it is sorted, so its date stays.
- Several devices can sort at the same time, because a chamber combines links by itself. If two make "favorites" while apart, both count.
- Removing a folder removes its links and nothing else.
- A version of Vault that does not know places shows them as records of your own, and still opens everything.
- Hidden items are on no list, in no search and in no count, and assistants get the same answer as for something that does not exist. This is about people who look over a shoulder or hold an open phone. The items are not encrypted apart from the others: whoever has the passphrase has them too.
