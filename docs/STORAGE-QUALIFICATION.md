# Storage and continuity qualification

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
