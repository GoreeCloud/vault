# Import register

| Document control | Value |
| --- | --- |
| Internal revision | rev.1 |
| Last edited | 2026-12-23T07:12:45-06:00 |
| External edition | Not assigned |

## TOTP-rs

Source: https://github.com/constantoine/totp-rs

Release: v6.0.0; commit: 5a4851bd849b970d0731d59e95dd5c271c6529b8. Upstream license: MIT, retained verbatim. Selected source: src, Cargo.toml, LICENSE, README.md, CHANGELOG.md, MIGRATION.md. Excluded: upstream hosted workflows and examples. Sole manifest modification removes five example declarations; all other parsed manifest settings match. Cargo.lock is generated for the selected source. See provenance/ for the original source digest manifest and patch.

Qualification command (run from engine directory with reviewed dependency cache and isolated environment): `cargo +1.99.1 test --locked --offline --lib --no-default-features --features std,zeroize -j 2`. The independently saved test log reported 56 passed, 0 failed; log SHA-256 b34c9276aa1d868f21f154d93865dfc332a182b64755b1c7f2983922a7ff5ba0. Cargo.lock SHA-256 c574dab78f73b79f2236dbb1320a04db9b05b5078624b212ea1489752ee4bf12. Full lockfile includes optional/dev dependencies not admitted for production. Selected Linux normal/build graph: 20 distinct registry dependencies; 43 preserved notice files in licenses/totp-dependencies. Preserve Unicode-3.0 additional terms. Final distribution scope review remains required.

## GoreeCloud Open Sync (test dependency, not copied)

Source: https://github.com/GoreeCloud/open-sync at 30a4f3bfe79b080ca6829852a9afbbb075b8d989. License: Apache-2.0, first-party. Used unmodified by `qualification/open-sync` only: `open-sync-core`, which has no dependencies, and for one local test `open-sync-postgres`. No other part of Vault depends on it.

## GoreeCloud Keyring (test dependency, not copied)

Source: https://github.com/GoreeCloud/keyring at cae0be2456a37673d5be27686c02e660bdb7931a. License: Apache-2.0, first-party. Used unmodified by `qualification/keyring-counter` only: `gc-keyring` for its counter rules, `keyring-counter-service`, and for the tests with a simulated TPM `keyring-tpm-service` and `keyring-tpm-counter-qualification`. No other part of Vault depends on it. All locked third-party versions are ones that Vault or Keyring already used.

No Passkey-rs or Bitwarden source is included in this baseline.
