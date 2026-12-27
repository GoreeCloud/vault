# Security

| Document control | Value |
| --- | --- |
| Internal revision | rev.26 |
| Last edited | 2026-12-27T01:01:50-06:00 |
| External edition | Not assigned |

Development import candidate. Never store real credentials in fixtures or use this tree as a password manager. No production security assurance or operational qualification is claimed.

Do not publish secrets, MFA seeds, private keys, recovery codes, personal data or internal deployment configuration. Never log secret-containing values or expose them through diagnostic formatting. All credential operations require a separately reviewed authorization and data protection boundary.

Before release: exact dependency and source review, threat model, isolation, negative authorization, cryptographic and recovery verification, reproducible builds, and independent vulnerability assessment. Security problems go to [the private form](#report-a-security-problem) of GoreeCloud Support.

## Report a security problem

Use the [private form of GoreeCloud Support](https://github.com/GoreeCloud/support/security/advisories/new) on GitHub. It needs a GitHub account. Say that it is about Vault, and which app and version. Never put a real password, key or recovery phrase into a report. A report stays private and does not become public by itself.

## Threat model and pre-secret admission gates (design, not implemented)

Assets: credential contents, MFA seeds, private passkey material, recovery keys, record metadata and relationship edges, session state, backups and audit events. Assume a lost or compromised client, malicious imports, compromised synchronization storage, untrusted callers, supply-chain changes and accidental data loss. A fully compromised unlocked client may access material already available to that client; do not promise protection beyond the reviewed boundary.

| Boundary | Required design and evidence before use |
| --- | --- |
| Local unlock and key handling | Select maintained reviewed libraries and platform key storage. Establish independent unlock and recovery semantics, memory handling, lock and restart tests. No custom cryptographic primitives. |
| Record and chamber authorization | Deny by default; verify authenticated principal, session, operation and chamber scope at the authoritative core. Test allowed, denied, expired, revoked and wrong-chamber operations before exposing metadata or secrets. |
| Credential Nexus | Treat both endpoints and link existence as sensitive. Require both endpoint permissions before disclosure or mutation; do not infer permission from a relationship. Test deletion, revocation and non-disclosure. |
| Persistence and sync | Select a reviewed encrypted storage design with authenticated integrity, atomic updates, durable identity continuity and explicit enrollment. Test interrupted writes, corrupt inputs, replay, conflicts, restore and unauthorized access. |
| Browser and native credential providers | Use supported platform contracts and verified relying-party/origin binding; explicit user consent and synthetic positive/negative interoperability tests. |
| Imports and recovery | Bound input size and parsing, validate provenance, avoid plaintext temporary copies, preserve existing data on failure; verify restore using disposable fixtures. |
| Telemetry, AI and support | No secret-bearing diagnostic formatting or payloads. Minimize metadata, disable external telemetry by default, and require explicit opt-in for any allowed sharing. |
| Dependencies and release | Pin selected graph, inspect licenses and advisories, verify exact revision tests and artifact provenance, and obtain required security review before distribution. |

The current catalog is metadata-only and is not an authorization boundary. UI, Mesh, Identity, Open Sync, Wardveil and GoreeShield contracts remain unverified. No real credentials may enter this development component.

## Storage handoff requirements (design)

Structural consistency validation is available in the catalog candidate. It must not be used as evidence of origin, authorization, freshness or completeness of retired identity history. A future persistence boundary must authenticate records and metadata using reviewed libraries, limit decoding before allocation, commit state and identity history atomically, preserve the previous valid state on failure, and test restart, interrupted writes, restoration, malformed input and rollback handling. A recovered snapshot must not grant an unlocked session or silently overwrite a newer state. The [sealed chamber](#sealed-chamber-boundary) was built later. It is not admitted for real credentials.

## In-memory checkpoint boundary

The typed checkpoint and reconstruction candidate checks metadata structure and caller-selected capacity bounds only. No credential contents, byte parser, persistence, cryptography, session or authorization data is included. Checkpoints contain sensitive metadata and may duplicate the source in memory. Never treat them as proof of freshness, complete historical identity issuance or authority to restore. An authenticated persistent format, anti-rollback policy, bounded decoding, atomic writes and explicit restoration authorization remain required before real use.

## Summary disclosure

Counts and record-kind distributions can reveal sensitive information even without identifiers or secret values. Chamber summaries must remain internal until the caller is independently authorized for the relevant disclosure. A summary is point-in-time metadata and does not establish authorization, freshness, or a consistent cross-chamber snapshot.

## Extended credential and generation requirements (not implemented)

Private keys, access tokens, OAuth refresh tokens and MFA material are secret-bearing payloads; even their metadata may be sensitive. Before accepting them, qualify encrypted storage, explicit unlock, chamber scope, redacted output, narrowly scoped use, recovery and rotation. Never infer provider validity from local generation. External issuance, registration, rotation and revocation require explicit authorization and independent provider readback. Nonexportable keys must remain provider-backed. Generators must fail closed on unavailable entropy, unsupported policy or cryptographic provider failure; no predictable fallback or secret telemetry.

## Generator qualification limitations

The standalone reference component refuses invalid policies, insufficient alphabets, invalid wordlist structure or digest, unsupported encodings, entropy errors and exhausted sampling budgets. A redacted display wrapper rejects implicit pickle serialization; explicit reveal exists for synthetic qualification only. Python strings and byte buffers are not guaranteed to be wiped, and the wrapper is not an access-control or secure-memory boundary. A wordlist digest checks byte identity, not provenance, rights or suitability. Short PINs require independent attempt limits. No generated value may be enrolled or stored until the production secret lifecycle is qualified.

## Credential reference and use-versus-reveal boundary

Reference aliases are sensitive metadata, not proof of authority. The offline review model is not an authenticator or authorization engine; its caller-supplied fixture identifiers and times are not verified identity or trusted clock readings. A match grants nothing and cannot be used to execute a request. Future live operation requires independently reviewed identity, authorization, consent, destination binding, revocation, recovery, redacted auditing and protection against confused deputies. Legacy environment injection exposes values to the receiving process and is not equivalent to non-disclosure. AI and support contexts must not receive secrets.

## Alias lifecycle requirements

Never silently reassign a retired reference to another resource. The offline review fixture verifies bounded identity pairing and retirement in one instance. Its synthetic labels and comparisons grant nothing; it is not linked to the catalog, policy evaluator or authoritative identity. Durable identity and revocation, transactional state, stale restore detection and authorization require separate qualification.

## Binding reconstruction limits

Reconstruction validates bounded synthetic identity consistency only. An earlier checkpoint can reconstruct an earlier state, including a binding that has since retired. Never use this fixture to infer freshness, current authorization or a complete retirement history. Production persistence requires independent authenticated freshness, atomicity and recovery controls.

## Storage qualification boundary

Do not treat relative continuity or database transaction success as authenticated freshness. An attacker or failure affecting both compared histories may defeat the relative check. The disposable SQLite fixture is unencrypted and must never receive private data; actual encrypted storage, key custody, platform security and recovery require separate qualification.

## WAL snapshot qualification limits

The synthetic in-memory snapshot tests check transaction visibility, not secret protection. A consistent detached snapshot can be stale; it must not be treated as current authorization or restored into a live credential service. Production recovery requires independently qualified freshness, encryption, key custody and atomic state handoff.

## Installed-provider fixture boundary

The local authenticated encryption tests use fixed synthetic messages and disposable randomly generated keys, not real credentials. They do not establish protected memory, durable freshness, database-wide encryption, real key custody or an authorization boundary. No application dependency or new cryptographic protocol is admitted.

## Independent chamber key fixture limits

Cross-key rejection and transactional consistency are tested on fixed synthetic data, with ephemeral test keys and in-memory snapshots. Old keys and ciphertext can still be used together. This does not enforce retirement, authorization, authenticated freshness, key custody or actual recovery. Keep Keyring as the provider authority.

## Cross-component review limitations

Structural agreement is not identity authentication, authorization, freshness or complete historical proof. Neither the catalog nor binding registry may expose review findings as a public credential lookup. The catalog now retains the original chamber of removed records, so a binding is never its own evidence for that association. The retained history is itself unauthenticated: reattributing a removed record to another issued chamber is structurally valid and undetected. Persistence must authenticate this history and establish its freshness independently.

## Coordinated retirement boundary

Coordinated retirement is all-or-nothing within one process only. It does not revoke a credential, end a lease, prove authorization or survive interruption between separately persisted stores. A durable implementation must commit record removal, retained chamber history and alias retirement in one transaction.

## Storage replay boundary

Encryption and authentication do not prove that stored state is current. In synthetic tests every candidate accepted a complete older file, and page-level encryption also accepted individual older pages, which could reactivate a retired alias. Real storage requires a generation held in a separate trusted place and checked at unlock. If that check is unavailable, say so and refuse to treat the state as current.

## Sealed chamber boundary

The chamber store protects secrecy, integrity and, with a trustworthy counter, freshness of a file at rest. It does not decide who may open a chamber. Keys are cleared from memory when dropped but are not otherwise protected while in use. Anyone holding the key can write any valid state. The store label, chamber ID, generation, key label and approximate size are readable without the key. Never pair it with a counter that can be rolled back together with the file.

## Copies from other devices

A copy proves only that whoever made it had the key. Until a loss is reported, a thief with a device is believed like any other, removals included. Afterwards only additions are taken over from the earlier keys. The app must therefore offer a backup when a loss is reported, and the owner must open every device afterwards, because a server can hide the new key from one. Labels of saves are secret and must never be logged. A chamber keeps the passphrase locks of its earlier keys, so whoever opens it can also try to guess earlier passphrases.

## Live chamber boundary

While a chamber is open, its payloads are in ordinary process memory. Buffers are cleared when dropped, but copies made by the operating system are not controlled. Every operation assumes that the caller was authorized before the chamber was opened. Retiring a record removes it from the current save; it does not revoke the credential at its service, and older backups still contain it.

## Passphrase and recovery key boundary

Either secret alone opens a chamber, so the recovery key must be guarded like the passphrase. Someone who copies a chamber file can guess passphrases without limit; Argon2id only makes each guess slow and memory-hungry. Changing the passphrase protects later saves, not copies already taken: they still open with the secrets they were made with. The recovery key is written down by a person, and Vault keeps no copy. Losing both secrets loses the chamber. Common or leaked passphrases are not detected yet, and secrets in use are not protected from swap or from other programs of the same user.

## Preview boundary

The previews for Linux and Android accept no real password: they make each one themselves, and there is no field to type one. On Linux the counter is an ordinary file, so an old vault file is noticed but not an old folder. On Android [the counter is in the phone's place for keys](docs/PHONE-COUNTER.md), so an old folder is noticed too, but not a phone whose whole storage was put back. The window for Linux and the program that keeps vaults open for the command line do not let other programs of the same person read their memory. The swap file is not protected.

What it cannot protect from, also later with a real counter: a program that may read its memory, watch the screen or keyboard, or read the clipboard. The window toolkit and the clipboard keep copies of what they show, and nobody can clear those. A hidden password always shows twelve stars, so the screen does not give away its length. A typed passphrase is not given to screen readers.

A copied password is taken off the clipboard after a while, and when the program ends, if it is still there. Clipboard histories are asked not to keep it, and some may ignore that.

Nothing on Linux lets an app block screenshots on every desktop. The preview covers itself while another window is in front, which helps against pictures taken in the background or by accident. It does not help against a program that waits until Vault is in front, or that reads the window in another way. See [the setting](apps/linux/README.md#screenshots).

On Android, other apps cannot read the files or the memory of Vault, and the system blocks pictures of its screen, unless the person allows them. That trusts Android itself: whoever controls the phone, a service for accessibility that may read the screen, and the keyboard can see what is shown or typed. Vault has no permission for the network. Android makes no copies of its files, because one that it puts back would be an old file. Clearing the clipboard also works while Vault is not in front, and then takes away whatever is there. See [what Android is told](apps/android/README.md#what-android-is-told).

A backup that somebody brings to a new phone is a file from outside. Vault copies it, opens the copy with the passphrase, and restores it into a new vault only after that. The vault that it is from keeps working on the old phone.

## Command line boundary

`gc-vault` accepts what a person types, so only its documents and messages say that it is for made-up data. What it protects from, and what not:

| Danger | What Vault does |
| --- | --- |
| Another user of the computer | The socket and the files of programs are private, and the system says who connects |
| Another program of the same user, such as an assistant with a terminal of its own | It is not in the terminal in which the vault was opened, so it gets nothing. It cannot read the memory of the keeper. It can lock the vault, and can act as an assistant |
| A program in the same terminal | It can use secrets as the person can. Only seeing one with `get` needs the passphrase |
| Somebody who changes your programs or your shell | Nothing helps against that |
| A project from somebody else | It can name secrets, so the person sees which ones and agrees first. It cannot set variables that decide which programs run, and a secret with odd characters cannot change what a file means |
| An assistant that was misled | It can list names, make new things and start allowed actions. It cannot choose the program or its words. Seeing, changing and removing need the passphrase of a person, who sees the reason as plain text |
| An action that prints a secret | Usual forms of it are hidden. A program that changes it in its own way can still give it away |

A secret is never a word of a command and never in an error message or in the history that `gc-vault history` shows. A program that was given a secret has it in its environment, where other programs of the same user can read it as long as it runs. Prefer `--ssh`, which gives away no key.

Restoring a copy ends every vault that the copies are from: the counter moves on to a save that nobody made, so not even the very last file from before opens again. Vault cannot end a vault of which it sees no copy. See [ending the old vault](docs/ENDING-OLD-VAULTS.md).
