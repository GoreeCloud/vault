# Storage and continuity qualification

| Document control | Value |
| --- | --- |
| Internal revision | rev.1 |
| Last edited | 2026-12-23T07:12:45-06:00 |
| External edition | Not assigned |

Status: synthetic transaction and relative-history qualification only. No admitted persistence implementation or cryptographic provider.

## Local evidence

Python standard-library sqlite3 with synthetic integer fixtures in a disposable temporary directory; six passing tests:
- commit and reopen;
- constraint failure rolling back both changes;
- close without commit;
- abrupt disposable child exit before commit;
- competing writer refusal without partial commit;
- abrupt disposable child exit after commit.

Each readback verifies SQLite integrity and both synthetic state fields. Tests clean up their own temporary fixtures. This is process-exit and transaction evidence, not power-loss, filesystem, backup recovery, cross-device or cryptographic evidence. Python 3.12.3 and SQLite 3.45.1 were observed locally; distribution security backports and exact dependency admission must be reviewed separately. No new package dependency, host package upgrade or storage backend selection.

## Production admission criteria

Compare maintained, reviewed storage and cryptographic components rather than inventing a security protocol. Require exact pinned provenance, licensing, advisories, supported platform contracts, independent unlock, protected key custody and recovery. Qualify authenticated encrypted record and metadata storage, atomic changes and retirement history, stale restore rejection against a separately trusted freshness authority, crash and power-loss behavior, corruption and recovery, concurrency and sync conflicts. Do not rely on unencrypted SQLite for credentials. No credential-bearing files, plaintext temporary copies, logs or diagnostics. All six applicable platform integrations remain unverified. Vaultwarden remains the existing credential authority.

The relative Rust history review cannot authenticate a baseline or establish freshness; the SQLite harness is not a secret store or integration. Neither is suitable for production credential use.

## WAL and detached snapshot extension

Four additional tests use fixed synthetic integer fixtures: a reader retains a consistent pre-commit snapshot, another connection cannot observe rolled-back changes, the SQLite online backup API captures committed WAL data in a detached in-memory destination, and uncommitted WAL changes are excluded. Every snapshot is checked for integrity and exact expected records. No backup file is created; the test database is disposable. The upstream [SQLite backup API](https://sqlite.org/backup.html) is the basis for this API behavior. This does not establish durable recovery or permission to restore an older state.

## Preliminary storage dependency comparison — December 14, 2026

- SQLCipher Community Edition is a candidate for database-level encryption; its [BSD-style license and attribution obligations](https://www.zetetic.net/sqlcipher/license/) and [community distribution](https://www.zetetic.net/sqlcipher/community/) require exact source, transitive crypto provider, notices, platform and maintenance review. The [release listing](https://github.com/sqlcipher/sqlcipher/releases) distinguishes stable releases from the 5.0 release candidate. Prefer a separately reviewed stable release, not an unqualified RC or commercial-only feature. Verify encrypted journal/sidecar and recovery behavior on each supported platform before admission.
- The [libsodium authenticated stream API](https://doc.libsodium.org/secret-key_cryptography/secretstream) is a candidate for protected sequential data, not a replacement for database transactions, independent key custody, authorization or freshness. No file format or crypto protocol is selected. Review exact licensing, version and advisories before qualification.
- Plain SQLite remains a disposable test mechanism only. The observed Ubuntu package revisions libsqlite3-0 3.45.1-1ubuntu2.12 and python3.12 3.12.3-1ubuntu0.18 match the fix versions in [USN-9259-2](https://ubuntu.com/security/notices/USN-9259-2) and [USN-9293-1](https://ubuntu.com/security/notices/USN-9293-1), respectively. This is a limited vendor-notice comparison, not a comprehensive vulnerability scan or proof of all patches.

No dependency was installed, imported or selected. Do not infer qualified storage, encryption, non-disclosure, rollback resistance or production readiness from this document. Keyring and Identity contracts remain unqualified.

## Installed-provider authenticated encryption qualification

A separate local test suite uses PyNaCl 1.5.0's existing Aead API (XChaCha20-Poly1305 via libsodium). It exercises fixed public synthetic records with randomly generated test-only keys and provider-generated nonces. Eight passing tests verify round-trip, distinct nonces, wrong key and context rejection, changed nonce/ciphertext/tag rejection, truncation rejection, ciphertext-only disposable SQLite reopening, and the explicit limitation that authentic old state can remain valid. The database check searches for the fixed synthetic marker in the closed fixture only; it is not proof that every possible file, memory region, or storage layer is free of plaintext.

Observed Ubuntu Noble packages: python3-nacl 1.5.0-4build1 and libsodium23 1.0.18-1ubuntu0.24.04.1. Installed package verification reported no differences; native binding dynamically links distribution libsodium.so.23. PyNaCl is Apache-2.0 upstream; installed distribution copyright notices include other component terms. Existing installed packages are not redistributed. The libsodium package matches the Noble fix listed in [USN-7949-1](https://ubuntu.com/security/notices/USN-7949-1). See [PyNaCl 1.5.0](https://pypi.org/project/PyNaCl/1.5.0/) and [libsodium AEAD documentation](https://doc.libsodium.org/secret-key_cryptography/aead). This is limited installed-provider and advisory evidence, not a complete security or dependency admission review.

Run on a separately reviewed environment with the existing provider already available:
`python3 -I -B -W error::ResourceWarning -m unittest discover -s qualification/storage -p test_authenticated_encryption.py`

The provider test is deliberately separate from mandatory dependency-free hosted checks; missing provider is a local qualification failure, not a silent skip. No dependency installation, runtime package declaration, new cryptographic protocol, production file format, keyring contract, live credential data or actual encrypted database engine is provided. Python object memory is not protected or reliably erased. A plaintext-free sample BLOB does not encrypt SQLite metadata or sidecars. Authenticated encryption does not establish freshness, identity, authorization or complete history. Full source/dependency admission, protected key custody, recovery and platform-specific security remain required.

## Independent chamber and rotation qualification

Four additional local tests extend the existing PyNaCl fixture: independent random test keys reject other-chamber ciphertext; a replacement key and context reject the previous ciphertext and vice versa; a deliberately invalid generation update rolls back the accompanying ciphertext change in an in-memory SQLite transaction; and an in-memory snapshot preserves two separate synthetic chamber ciphertexts without changing their key/context associations. All twelve provider tests pass. These are direct fixture assertions, not an operational rotation, recovery, chamber key manager or credential store. The prior key can still decrypt its prior ciphertext; real retirement, protected memory, freshness, key custody and durable recovery remain unverified.

Keyring owns provider-backed key custody and lifecycle. Its public [main README](https://github.com/GoreeCloud/keyring/blob/main/README.md) describes a planning baseline; its [draft PR #1](https://github.com/GoreeCloud/keyring/pull/1) is separate development work, not an admitted production dependency. Before integration, agree a reviewed provider contract for key handles, chamber isolation, supported operations, failure and revocation behavior, and recovery; independently qualify supported platforms and negative tests. Do not implement a competing key authority. Identity and all six applicable MIPS remain unqualified. No new packages, cryptographic formats or runtime interfaces are introduced.

## Keyring integration acceptance — proposed, not admitted

Reviewed [Keyring draft PR #1](https://github.com/GoreeCloud/keyring/pull/1), exact head ecdfb30a2f0a56f4addde55be1fc7d4f63d7fe87, baseline CI run 48521626891 successful. Its exact README explicitly describes a synthetic development boundary. No production contract or supported hardware is established. Do not equate Vault's local encryption fixture with a Keyring implementation.

| Contract area | Required independent evidence |
| --- | --- |
| Ownership | Vault owns credential records and references; Keyring owns protected key custody and lifecycle. Identity owns authenticated principals and authorization. |
| Chamber association | Verify a stable record-to-chamber history, including retired records, before accepting restored metadata. A matching issued-ID pair alone is insufficient. |
| Provider compatibility | Review version, capabilities, supported platform, isolation and documented lifecycle semantics. Refuse unqualified or unavailable providers; no implicit downgrade. |
| Recovery | Verify consistent committed state, independently established freshness, explicit consent and recovery authority. Interrupted or inconsistent state must remain unaccepted. |
| Privacy and review | No raw keys or credentials in cross-component diagnostics, AI or support; independent security review and all applicable platform integration evidence required. |

The new detached catalog comparison is a Vault-only structural prerequisite. It is not a provider interface, key-management service or security admission. The catalog now retains each record's original chamber in memory, including for removed records, which closes the retention gap structurally. Authenticated and fresh durable history, one-transaction persistence of removal with alias retirement, and independent durable custody remain open.

## Encrypted storage comparison — December 22, 2026

Status: recommendation from synthetic tests. No storage engine is admitted, and no Vault component stores credentials.

**Recommendation:** seal the complete state of each chamber as one authenticated value (XChaCha20-Poly1305) and let plain SQLite provide only atomic, durable replacement. Reconsider SQLCipher after version 5 is stable. Do not encrypt records one by one beside readable metadata.

The [comparison crate](../qualification/storage-engines/README.md) applies the same faults to three designs:

| Test | SQLCipher pages | Record by record | Whole state |
| --- | --- | --- | --- |
| Wrong key refused | Yes | Yes | Yes |
| Alias names hidden on disk, including the write-ahead log | Yes | **No** | Yes |
| Sampled single-byte changes never alter the state unnoticed | Yes | **No** | Yes |
| Older pages mixed into a newer file are refused | **No** | Not tested | Yes |
| Full disk or stale writer leaves the previous state | Yes | Yes | Yes |
| Writer killed 12 times leaves one complete generation | Yes | Yes | Yes |
| Whole older file detected without outside help | **No** | **No** | **No** |

The deciding result: SQLCipher authenticates each page separately. With the newest generation required and its own integrity check passing, it still accepted 5 of 9 older pages placed in a newer file. One made a retired alias active again. Someone who can write to the file can do this without the key, provided they kept an earlier copy. Sealing the state as one value closes this gap because every part shares one authentication tag. It hides everything except a random store label, the generation number and the approximate size.

Other findings:

- SQLCipher 5 is at release candidate 1. It changes the default format to AES-256-GCM and is not compatible with version 4 by default, so adopting version 4 now would mean an early migration. This suite did not test version 5.
- `rusqlite` 0.44.0 pins SQLCipher 4.21.0. SQLCipher recommends upgrading to 4.22.0 for fixes in SQLite 3.55.0. `libsqlite3-sys` 0.39.0 and 0.39.1 with bundled SQLCipher are affected by RUSTSEC-2026-0502; do not use them.
- SQLCipher writes an ordinary unencrypted file if no key is given, and logs errors to standard error by default. The test wrapper checks the file header and turns logging off.
- The packaged SQLCipher source was regenerated from the official v4.21.0 tag (367f8d64f4252a7c1dd478a56ebe4b31c66b1867) and matched byte for byte.
- `chacha20poly1305` 0.11.0 has no known advisory in the OSV database as of December 22, 2026. Its published audit covers a 2020 version, not this one. libsodium 1.0.18, through PyNaCl, opened and reproduced the same published example, so either library can read the other's output.

Measured on the Home Server, release build, rewriting the complete state on each save. This favours the whole-state design: SQLCipher could update single rows, which was not measured.

| Records | SQLCipher save / open | Whole-state save / open |
| --- | --- | --- |
| 100 | 0.4 ms / 0.6 ms | 0.1 ms / 0.3 ms |
| 1,000 | 3.4 ms / 2.4 ms | 1.0 ms / 1.3 ms |
| 10,000 | 56 ms / 20 ms | 15 ms / 13 ms |

Whole-state costs: every change rewrites the chamber, all of it is in memory while unlocked, and damage to any byte loses the whole value rather than one record. Tested backups are therefore essential, and large attachments need separate storage.

Required before any real credential:

1. A trusted place for the current generation, outside the file. All three designs accept a complete older file without it. Keyring is the intended owner and has no such interface yet.
2. Key custody, unlock, memory protection and recovery. These tests keep keys in ordinary memory.
3. Power-loss testing. Killing a process does not simulate it.
4. A specified, versioned format with bounded decoding, fuzzing and migration tests. The format in the test crate is disposable.
5. Dependency admission of the exact plain-SQLite build and AEAD version, with notices.

## Sealed chamber store — December 22, 2026

The founder chose whole-chamber sealing. The two-step counter described here was replaced the same day; see [one counter change per save](#one-counter-change-per-save--december-22-2026). `core/chamber` implements it for synthetic data; [the format and counter contract](CHAMBER-FORMAT.md) specify it.

Tested behaviour:

- An older complete file, older pages mixed into a newer file, and a rival save with the same generation number are all refused.
- A save cut short at any point, including a lost reply from the counter, is finished or abandoned on reopening. The previous or the new save is always complete, never a mixture.
- A writer killed 40 times lost no acknowledged save.
- Without an answer from the counter, nothing opens. A store the counter does not know needs a deliberate restore, which makes a new store and never overwrites one.
- Every byte of a sealed value was changed in turn, and each change was refused. 200,000 randomly changed contents never caused a crash or gave one meaning two encodings.
- A separate Python reader, written from the format document and using libsodium, read a chamber written by the Rust code.

SQLite now runs with a rollback journal and `synchronous=EXTRA`, not the write-ahead log used in the comparison, so a closed chamber is a single file. It also overwrites replaced ciphertext, which storage hardware may not honour.

Still missing: a real counter, key custody, unlock, authorization, memory protection, and power-loss tests. The counter used in tests is an ordinary file, which can be rolled back together with the chamber; it exists only in the test code. Keyring has a matching in-memory model of the rules, checked against the same case file, but no durable counter.

## Live chamber — December 22, 2026

The live catalog, references and payloads of one chamber are now saved together through the sealed store.

- Retiring a record removes its payload and links, retires its references and keeps its number in the history in one save. The same retirement was interrupted at every step of saving; each time all of it or none of it was found on reopening.
- 700 random edits with random interruptions and reopenings matched a separate simple model after every step.
- One refused edit discards the whole change, and nothing is written.
- Record numbers and retired names are never given out again, including after reopening.
- Authentic contents beyond this version's limits are refused without being changed.

Limits: 256 references per chamber over its lifetime, counting retired ones, set by the current reference registry. Every change rewrites the chamber. A restored backup is a separate store and may give out numbers that the original also used later. Synthetic data only; the missing pieces listed above still apply.

## One counter change per save — December 22, 2026

Keyring's test against a simulated TPM showed that the TPM's write endurance is the limiting resource, and that each save cost two TPM writes. The file now has two slots, and one counter change makes a new save current. This halves the wear and removes the pending state.

What the tests show, with the test counter:

- 49 saves cause 49 counter changes, and opening causes none.
- A chamber file captured at the exact moment of switching opens as the old save if the counter had not switched, and as the new one if it had.
- A save the counter never switched to stays dead, even if its file is put back later.
- Damage to the slot that is not current changes nothing. Damage to the current one is refused, never answered with the other save.
- Saves from two stores in one file are refused, even under the same key.
- A chamber file replaced or removed while open is noticed before the counter is changed, so the file at that path still opens. The check is only made on Unix, and a replacement in the instant between the check and the change is not covered.
- An open chamber is held by one program. A second one is told that it is busy.
- A full disk refuses the save, changes nothing, and saving works again once there is room.

The cost is room for two copies of the chamber while saving. Holding the file also means that only one program can have a chamber open, for reading too.

File version 1 is not readable by this code. It only ever held synthetic data. The limits listed for the sealed store still apply.

## Passphrase and recovery key — December 22, 2026

A chamber now opens with a passphrase or a recovery key. [The format](CHAMBER-FORMAT.md#locks) specifies both.

| Choice | Reason |
| --- | --- |
| Argon2id, 256 MiB, 3 passes, 1 lane | RFC 9106 recommends Argon2id. The cost is libsodium's "moderate" setting, above the OWASP minimum, and libsodium can check it independently because it only supports one lane. |
| One fixed cost for each suite | Nothing in the file can lower the cost or demand unlimited memory. |
| The same cost for the recovery key | It has 128 random bits and does not need it, but one path is simpler to review. |
| A new recovery key with every passphrase change | The chamber key must change too, and the old recovery key cannot be fitted to the new one without being typed in. |
| The recovery key must be typed back | Nobody should depend on one that was never written down. |

What the tests show:

- Either secret opens the chamber. Wrong ones, a lock moved to the other's place, and locks taken from another save are refused.
- After a change, the earlier passphrase, recovery key and chamber key open neither that save nor a later one.
- If a change is interrupted, exactly one of the two passphrases works. Trying the wrong one first removes nothing.
- The same accented letter typed in two ways gives the same passphrase.
- Every single wrong symbol in a recovery key is reported as a typing mistake.
- With too little memory, the answer says so instead of calling the passphrase wrong.
- No passphrase, recovery key or payload appears in any file.
- The separate Python reader opened a chamber with both secrets, using libsodium's Argon2id.

Dependencies added: `argon2` 0.6.0, `blake2` 0.11.0 and `unicode-normalization` 0.1.26, all pinned. On this date the RustSec advisory database listed nothing for the first and the last, and for `blake2` only an issue fixed in 0.8.1.

Limits:

- An old copy or backup still opens with the secrets it was made with. A test records this. Changing the passphrase does not protect what was already copied.
- Losing both the passphrase and the recovery key loses the chamber.
- Passphrases are not checked against lists of common or leaked ones, which NIST also asks for.
- Secrets are cleared when dropped, including Argon2's memory, but are not kept out of swap or away from other programs of the same user.
- Nothing limits guesses against a copied file. A TPM could add that later.

## Counter write limit — December 22, 2026

Keyring's counter now stops at a write limit. Vault used to report a save refused there as interrupted, which suggests reopening and trying again. It now has its own answer.

What the tests show:

- The changes left and the warning are visible before the limit.
- At the limit a save is refused every time, the counter is not changed, and the chamber still opens as it was.
- The refused save is removed from the file, so a backup made afterwards does not show it as the newest.
- A passphrase change is refused too, and the old passphrase keeps working.
- No chamber can be created at the limit, and no file is left behind.
- If the counter claims the limit but had switched, or cannot be asked again, the save counts as interrupted and both saves are kept.
- When the limit is raised, saving works again.

In a local check outside this repository, a chamber used Keyring's counter in a simulated TPM and gave the same answers.

Limits: at the limit, Vault can only be read until someone raises the limit or restores into a new counter. Only the [trial program](../qualification/trial/README.md) shows the warning so far. No real counter exists.

## Counter asks to wait — December 22, 2026

Keyring's counter service stops a program that saves too often, so that it cannot wear out a TPM. Its answer means that nothing changed. Vault would have needed the person to reopen the chamber for no reason.

What the tests show:

- Such a save is reported as not made, each time. The chamber stays open, and the same save works later.
- The refused save is removed from the file, so a backup made meanwhile does not show it.
- A passphrase change behaves the same way. The old passphrase keeps working, and the same new one can be used later.
- No chamber is made while the counter asks to wait, and no file is left behind.
- If the counter asks to wait but had switched, or cannot be asked again, the save counts as interrupted and both saves are kept.

Vault is not joined with Keyring's service yet.

## Chamber format version 3 — December 22, 2026

One chamber can now hold what several devices need. The rules and their evidence are in [one chamber on several devices](SHARED-CHAMBERS.md#what-the-tests-show). The storage tests above were repeated with the new contents.

What changed in them:

- The tests that change keys thousands of times run inside the crate with quick passphrase checks. All tests with files use the full cost, and one test computes it separately from the numbers in the format document.
- The random editing test now identifies items by the order in which they were made, because numbers are no longer given out.
- The test for contents that were valid but beyond the live chamber's 256 names is gone with that limit. A chamber with 5,000 names is tested instead.

Limits: the counter is still a test counter. Memory use grows with the chamber, because each change copies all of it.

## Chamber format version 4 — December 23, 2026

The sealed contents now also list the devices that share the chamber: a name, the time of the last own save, and the key it was made under. The rules and their evidence are in [one chamber on several devices](SHARED-CHAMBERS.md#seeing-when-each-device-last-saved). Nothing else in the format changed. Version 3 held only synthetic data and is refused.
