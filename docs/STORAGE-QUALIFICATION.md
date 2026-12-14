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
