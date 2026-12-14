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
