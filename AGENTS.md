# Repository engineering instructions

| Document control | Value |
| --- | --- |
| Internal revision | rev.5 |
| Last edited | 2026-12-24T12:36:00-06:00 |
| External edition | Not assigned |

Scope: this repository, unless a narrower tracked instruction applies. GoreeCloud owns the original code; imported components retain their upstream licenses and provenance. Follow CONTRIBUTING.md, SECURITY.md, ARCHITECTURE.md, IMPORTS.md and the six project documents under docs/: changelogs, implemented and planned features, roadmap, competitive objectives and integrations.

## Development boundaries

- This is a development candidate, not a credential service. Use disposable synthetic fixtures only. Never import real passwords, passkeys, MFA seeds, recovery data, private operational records, or secret-bearing diagnostics.
- The metadata catalog is a consistency model, not an authentication, authorization, persistence or encryption boundary. Do not infer access from an identifier or relationship.
- Do not invent cryptographic primitives or protocols. Review rights, provenance, dependency versions, security and maintenance before introducing upstream source. Preserve existing notices and record adaptations.
- Preserve protected branches and existing work. Use reviewable changes, exact-revision checks and a documented self-review with evidence. Never call a self-review independent. Do not weaken tests or protections.
- Assess applicable UI, Mesh, Identity, Open Sync, Wardveil and GoreeShield integrations. Document actual evidence or remaining gaps, not inferred implementation.

## Qualification commands

From the repository root with reviewed Rust 1.99.1 and a prepared dependency cache:

```sh
cargo +1.99.1 fmt --manifest-path core/catalog/Cargo.toml -- --check
cargo +1.99.1 test --manifest-path core/catalog/Cargo.toml --locked --offline -j 2
cargo +1.99.1 clippy --manifest-path core/catalog/Cargo.toml --locked --offline --all-targets -- -D warnings
cargo +1.99.1 test --manifest-path core/passwords/Cargo.toml --locked -j 2
cargo +1.99.1 test --manifest-path core/records/Cargo.toml --locked -j 2
cargo +1.99.1 test --manifest-path core/passkeys/Cargo.toml --locked -j 2
cargo +1.99.1 test --manifest-path apps/shared/Cargo.toml --locked -j 2
cargo +1.99.1 test --manifest-path apps/cli/Cargo.toml --locked -j 2
cargo +1.99.1 test --manifest-path apps/android/bridge/Cargo.toml --locked -j 2
python3 -I -B -m unittest discover -s qualification/generation -p test_local_generator.py
python3 -I -B -m unittest discover -s qualification/storage -p test_transaction_recovery.py
(cd licenses/totp-dependencies && sha256sum -c SHA256SUMS)
(cd engines/mfa/totp-rs && cargo +1.99.1 test --locked --offline --lib --no-default-features --features std,zeroize -j 2)
```

Use isolated builds, scoped storage and synthetic positive/negative tests. The hosted workflow is the repository's CI authority; offline MFA tests require already verified dependencies. Do not alter a system toolchain or install host packages merely to pass checks.

## Completion

Describe the exact revision, changed scope, tests, limitations, migration/recovery implications and remaining reviews. Keep repository documentation and change records aligned with actual implementation, in the same pull request. A document that changes gets the next internal revision and the time of the edit; `python3 -I -B qualification/docs/check_docs.py origin/main` checks this, the links and the six documents. A passing component test does not establish a usable application, release, deployment or independent security approval. Do not publish private governance or personal data.
