# Architecture

| Document control | Value |
| --- | --- |
| Internal revision | rev.24 |
| Last edited | 2026-12-24T13:40:00-06:00 |
| External edition | Not assigned |

The imported MFA engine, the original in-memory metadata catalog and the [sealed chamber store](#sealed-chamber-store) are implemented development components; a separate local-generation qualification component exercises four generator families. The rest of the product architecture is planned: original clients and a unified authorized core, with isolated password, passkey, MFA, migration and cryptography adapters. Encrypted local storage and optional authorized synchronization are separate boundaries. The first exists as a tested component for made-up data, the second as [a proposal](docs/OPEN-SYNC-EXCHANGE.md). No server receives plaintext secrets by design; implementation and tests are required before any such security claim.

All six ecosystem integration contracts require independent validation: UI, Mesh, Identity, Open Sync, Wardveil and GoreeShield. Account authentication is not vault decryption authorization. The upstream MFA engine is not exposed directly to UI, telemetry or external APIs.

## Original metadata catalog

A dependency-free Rust catalog in core/catalog models distinct nonzero chamber and record IDs, typed records, bounded cardinality, and chamber-qualified lookups/removals. The catalog contains no credential contents or user labels, and has no persistence or network interface. It is an in-memory consistency model, not a security boundary: caller authentication and authorization, durable identity lifecycle, encrypted storage and cross-chamber Nexus links remain unimplemented. Do not expose catalog errors or IDs to untrusted callers without a qualified authorization layer. Issued chamber and record IDs are retained until the catalog is dropped; explicit lifetime identity budgets bound their memory growth. Removal releases active capacity but does not allow identity reuse. Caller-supplied IDs must be unique within the catalog lifetime. Exhaustion rejects creation, not removal. Cross-instance, durable identity and synchronization semantics remain unimplemented. Chamber IDs and record kinds are potentially sensitive metadata even when not credential secrets.

## Credential Nexus — same-chamber metadata candidate

The catalog stores a bounded set of undirected links between two existing record IDs in the same chamber. Duplicate, self, missing-record and cross-chamber links are rejected. Removing a record removes its incident links and releases link capacity. The explicit link budget bounds storage; traversal and deletion currently scan the bounded link set. Neither a link nor knowledge of an ID conveys authority. Links and record identifiers are private metadata; future access policy must authorize both endpoints before revealing a relationship. Cross-chamber relationships, persistence, synchronization, and access control remain unimplemented.

## Catalog consistency validation

The dependency-free catalog exposes an explicit structural validator for future persistence handoffs. It checks active and lifetime capacity bounds, agreement between chamber and record indexes, active membership in issued-identity sets, agreement between each active record and its retained original chamber, issued-chamber membership for all retained record history, record uniqueness and canonical same-chamber relationship endpoints. It uses a temporary set bounded by active record capacity for valid catalogs. Five new synthetic regression cases cover valid lifecycle transitions and malformed internal state. This is not a serialized format, storage implementation, proof of a complete retired-ID history, authenticity check, rollback detector or authorization boundary. Durable persistence must independently protect metadata and identity history, enforce bounded parsing, verify integrity and freshness, and use atomic commit/recovery semantics.

## Bounded metadata traversal

The catalog supports ascending record-ID pages (1–256 entries) using an exclusive cursor. Retired or absent cursors represent positions, not record lookups. Pages borrow in-memory state and are not consistent snapshots across intervening mutations. Nexus lookup uses the ordered link index to restrict traversal to one chamber; record deletion still scans the bounded link set. This is an internal data-model efficiency improvement, not a network API, access control, or privacy guarantee.

## Typed in-memory reconstruction

The opaque checkpoint holds only typed metadata, issued identity sets and canonical links. Capture validates the source and copies bounded collections. Reconstruction consumes the checkpoint, checks caller-supplied limits before rebuilding, refuses duplicate or orphan records and links, and validates the resulting indexes. The source catalog is unchanged; failed reconstruction yields no partial catalog. Checkpoints are sensitive metadata, not a file format, authenticated backup or stable state across concurrent mutation. They have no Debug or Clone implementation. Stale checkpoints and missing retired history cannot be authenticated or detected by structural checks alone. Durable state and authorization remain separate future boundaries.

## Chamber summary

The catalog computes a point-in-time count for each of the 24 supported record kinds in one selected chamber, using one scan and a fixed-size counter array. Unknown and retired chambers are rejected. The summary is a detached value, not a live view, and does not include IDs or contents. Authorization and disclosure policy remain outside the catalog; summaries are sensitive metadata. No persistent index, dependency, or network API is introduced.

## Credential families and generator boundaries

The metadata catalog labels 24 record kinds without storing values. Its internal count indices are not a persistent schema or wire format. A future typed payload layer must validate each family independently, and must distinguish import, locally generated secrets, provider-issued credentials and nonexportable key handles. Local generation should use reviewed randomness and cryptographic providers; no custom cryptography. Keyring retains responsibility for provider-backed key operations and system trust. See [generator requirements](docs/GENERATORS.md).

## Local generator qualification boundary

The standalone Python reference component under qualification/generation uses standard-library secrets for local sampling, bounded rejection for password character-class coverage, fixed numeric PIN limits, random byte encoding, and independently sampled words from a caller-supplied digest-pinned list. It is not part of the Rust core or an exposed service. It has no file, network, provider, clipboard or persistence interface. It does not replace the pending reviewed imported generator. Native backend selection, dependency admission, protected memory and authorization remain future work.

## Credential use without disclosure (approved direction)

Vault References, Broker, Inject, Agent, Leases and Workload are coordinated capabilities of Vault. The current offline reference-review module is isolated from payload access, uses synthetic labels and returns review findings only. A reference is not a bearer token or destination URL. The future architecture must enforce distinct use and reveal permissions at an authoritative boundary, prefer brokered operations and nonexportable key handles, and explicitly qualify any plaintext delivery to a legacy process. See [credential broker requirements](docs/CREDENTIAL-BROKER.md).

## Reference binding review

A separate synthetic bounded registry retains immutable alias-to-target pairings and retired alias history, and compares expected targets without returning them. No authoritative binding, persisted mapping, secret resolver or policy enforcement is introduced. Catalog lifecycle integration and crash-consistent retirement remain future requirements.

## Binding checkpoint handoff

The isolated review registry can capture opaque typed state and reconstruct under independent bounds. This is an in-memory handoff, not durable persistence, authenticated metadata or rollback detection. Keep retirement history and actual storage admission separate.

## State continuity and storage qualification

The synthetic history comparison and disposable transaction harness are independent qualification components. The first detects inconsistent history relative to a supplied baseline; the second tests transaction behavior with synthetic integers. Neither admits a persistence backend. See [storage qualification](docs/STORAGE-QUALIFICATION.md).

## Cross-component metadata comparison

The read-only catalog comparison checks the detached binding registry against catalog structure and issued identities. An active or retired alias referencing a live record must agree on chamber. The catalog permanently associates each issued record ID with the chamber that first held it, so a removed record with a retired alias is checked against that retained history. `retire_record` removes one record and retires every alias bound to it in a single in-memory step: all checks run first, and a refusal changes neither side. In the catalog this is in-memory only. Durable, all-or-nothing storage of the same change is provided by the live chamber described below.

## Sealed chamber store

`core/chamber` depends on the catalog for chamber numbers, record kinds and the form of `vault://` names; the catalog does not depend on it. It converts one chamber snapshot to a sealed value and back, stores a new save beside the current one through SQLite, and asks an `Anchor` which of them is current. One change in the anchor switches between them. Keyring is the intended owner of the anchor. Each save also carries two locks holding the chamber's key, one for the passphrase and one for the recovery key; `unlock` makes and opens them. See [the format and contract](docs/CHAMBER-FORMAT.md).

### Live chamber

`LiveChamber` joins the contents of one chamber to the sealed store. A change edits a draft made from the last saved contents. The draft becomes the live state only after the store has saved all of it, so memory never runs ahead of the file. Each change rebuilds and reseals the whole chamber.

Four parts work together: `contents` holds the items, links, names and list of saves, and combines two copies. `device` decides what to do with a copy from another device and how a key is replaced. `body` turns all of it into bytes. `live` saves each result. The rules in `contents` and `device` have no access to files.

Since format version 3, items have random names instead of numbers, so that two devices can add some while apart. The numbered catalog and its reference registry therefore no longer hold a chamber's records. They remain for the administrative inventory and its tests.

## The apps

`apps/shared` decides everything: a window sends it what a person did and shows the one view that comes back, so each screen can be tested without a window. [`apps/linux`](apps/linux/README.md) draws that view with Slint. [`apps/android`](apps/android/README.md) draws it with Jetpack Compose, and a small bridge carries the messages and views between Kotlin and Rust as JSON. Both run the shared part on a thread of its own, because checking a passphrase takes about a second.

An open chamber lives only in the shared part. Locking drops it together with the whole view, so nothing has to be remembered one by one. It never makes a decision from a time, except when to lock: if the clock went backwards, it locks. On a phone it also decides whether [a fingerprint is enough](docs/FINGERPRINT.md). For that it counts the time since the phone was started, not the clock.

### Command line and assistants

[`apps/cli`](apps/cli/README.md) uses the chamber without the shared part of the apps, because it has no screen. One program, the keeper, holds the open vaults in its memory. All other commands, and the server for assistants, ask it over a socket that only this user can reach. The keeper decides who asks from what the system says about the connection: a person in the terminal in which they opened the vault, or anybody else. An assistant says that it is one, and has fewer rights from then on. The server for the Model Context Protocol only translates.

A program that needs secrets takes the place of the command that asked for them, and keeps its end of the connection. The keeper sees when that ends, and then removes the program's files and keys, however it ended.

[`core/passwords`](docs/PASSWORD-ENTRY.md) defines what the bytes of a password item mean, and [`core/records`](docs/RECORDS.md) those of notes, SSH keys, tokens and records of your own. The chamber still does not look into them.

[`core/passkeys`](docs/PASSKEYS.md) defines the bytes of a passkey, makes one, and signs in with it. It has no way to the chamber, the network, the clock or a person, and no app uses it yet. Whoever calls it says which page is open and whether the person was checked.
