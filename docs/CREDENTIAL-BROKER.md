# Credential references and broker — approved product direction

| Document control | Value |
| --- | --- |
| Internal revision | rev.2 |
| Last edited | 2026-12-24T06:50:44-06:00 |
| External edition | Not assigned |

Status: requirements approved; offline reference parser and policy-review model implemented. [A preview of a command line](../apps/cli/README.md) resolves references for one user on one computer: `gc-vault run` is a first Vault Inject, its SSH keys a first Vault Agent, and its actions a first Vault Broker, all for made-up data. No workload identity, leases or services.

## Product capabilities

| Capability | Required behavior |
| --- | --- |
| Vault References | Stable, non-authorizing aliases instead of plaintext configuration; resolve only at an authenticated, authorized boundary |
| Vault Broker | Approved, narrowly scoped credential-backed operations without returning secret values to the requester |
| Vault Inject | Separately consented, bounded delivery to a compatible legacy process only when necessary; disclose the plaintext exposure limitation |
| Vault Agent | Approved local authentication and cryptographic provider interoperability without exporting private keys where supported |
| Vault Leases | Time-bound, revocable operation permissions; revalidate at use and reject stale or revoked authority |
| Vault Workload | Explicit workload enrollment and identity, narrow purpose and destination scope; no implicit authority from device or account enrollment |

These belong to the existing Vault product. Keyring owns provider-backed cryptographic operations. A reference is neither a capability nor proof of identity; knowledge of an alias gives no access. Do not place secret values in references, source, logs, command arguments, AI context or telemetry.

## Initial offline component

Example synthetic reference: `vault://example-chamber/sample-record`. The parser accepts exactly two lowercase ASCII aliases, each 1–48 characters, beginning with a letter, ending with a letter or digit, with digits and single hyphens allowed internally. It rejects extra components, encodings, queries, fragments, authority syntax and normalization. No network interpretation or resolution. This is candidate syntax, not a durable schema.

The review model compares a synthetic request and at most 256 synthetic rows. The actions Use, Reveal, Copy, Export, Modify and Delegate are independent. Exact scope includes reference, principal, workload and destination; the review time must be inside the start-inclusive/end-exclusive window, and the rule cannot be revoked. Missing, invalid or ambiguous matches cannot produce a review match. A positive finding is explicitly review-only and grants nothing. No authenticated identity, trusted clock, resource resolution, approval receipt, cryptographic token, usage counter or real secret is present. Nine synthetic tests cover parsing, scope, action separation, expiry, revocation and ambiguity.

## Admission and acceptance

Deny by default; qualify authoritative identity and operation-level permissions, explicit user consent, verified application/destination identity, independent unlock, encrypted storage and recovery, non-disclosing operations, revocation, concurrency, and failure handling. Treat a legacy receiving process as able to inspect any plaintext delivered to it; no blanket non-disclosure claim. Prefer established provider-native and operating-system mechanisms. Prohibit unbounded AI or automation authority, secret-bearing outputs and arbitrary forwarding. Require independent review and synthetic negative tests before any live integration.

All six product MIPS apply: UI for selection and consent; Mesh for scoped interfaces; Identity for authenticated identity; Open Sync for encrypted state; Wardveil for security enforcement; GoreeShield for privacy protection. None is qualified by this offline component. UCLI owns shared terminal workflows and Keyring owns provider-backed key handles. No migration from the current credential authority, deployment or real credential enrollment.

## Reference identity lifetime review

The offline binding fixture retains up to 256 ever-admitted references, including retired entries. A full reference cannot be reassigned; chamber aliases and synthetic chamber IDs remain paired, and a record ID cannot move to another chamber. Different record aliases may describe the same synthetic record within its chamber. Retirement never frees the lifetime alias budget; refusals do not consume capacity. Comparison checks an expected synthetic target and returns a review finding, not a target, credential, lease or grant.

Seven new tests cover exact matching, duplicate refusal, retirement, chamber and record conflicts, capacity and rejected operations. The registry is a separate in-memory fixture, not linked to the live catalog or the policy evaluator; its history does not survive process restart. Production design must independently verify immutable resource identity, atomic lifecycle updates, stale-reference rejection, authenticated durable history and explicit authorization. Rotation of credential contents is distinct from replacing the underlying resource.

## Typed reconstruction qualification

An opaque in-memory BindingCheckpoint captures the current synthetic binding and retirement history. Reconstruction consumes the checkpoint, checks caller-selected bounds before rebuilding the registry, and reuses binding and retirement validation. Duplicate or conflicting entries are refused without returning a partial registry. Six new synthetic tests exercise exact restoration, bounds, conflicts, duplicate entries, detached snapshots and 32 consecutive reconstruction cycles.

A detached checkpoint can contain stale state; this is deliberately demonstrated by a test. A typed checkpoint is neither authenticated nor a complete-history or rollback proof. No binary format, disk I/O, persistent storage, cryptography, real credential access or authoritative grant is introduced. Before persistence, independently qualify atomic commits, authenticated freshness, recovery and revision continuity, including stale restore rejection.

## Relative history consistency

The offline registry compares a proposed synthetic history with an independently supplied baseline. It rejects missing earlier aliases, changed target identities and reopening a retirement. New identities and retirement of active aliases are consistent for review. This comparison cannot establish which baseline is current or authenticated, cannot detect loss shared by both snapshots, and grants nothing. Four new tests passed. See [storage qualification](STORAGE-QUALIFICATION.md) for the separate transactional evidence.

## Catalog consistency review

A detached synthetic binding registry now compares its metadata against the catalog. The catalog retains the original chamber of each issued record, so retired aliases of removed records are compared with that history instead of being reported as unverified. Coordinated retirement removes a record and retires its aliases in one in-memory step. The review never supplies a target, permission, proof of complete history or freshness. Before durable integration, require authenticated history and a single transaction covering both changes.
