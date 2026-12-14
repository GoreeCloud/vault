# Vault Admin — synthetic metadata qualification

| Document control | Value |
| --- | --- |
| Internal revision | rev.4 |
| External edition | 1.0.0 |
| Prepared | 2026-12-14 |
| Last edited | 2026-12-14 CST (date precision) |
| Status | Development qualification only |

## Scope

I direct the development of a dedicated Vault administrative experience while preserving personal vault isolation and existing service authority. This isolated qualification implements a bounded, typed, offline inventory summary for synthetic records. It rejects duplicate or malformed identifiers, unsupported types, oversized input and asserted health for unverified services. Aggregate projections contain only counts. All readiness and health categories reconcile with the total, including reviewed fixtures. A plain-text presentation prototype uses fixed labels and counts only; it explicitly identifies synthetic data and disabled live operations. There is deliberately no live-ready disposition.

This fixture does not implement credential storage, authentication, authorization, enrollment, credential generation, account or password changes, revocation, network transport, scheduling, audit persistence, actual service health or native UI. No secrets, endpoints, tokens, actual service identifiers or permission grants are accepted. It is not a security enforcement boundary and must not be connected to production.

## Qualification

Run with Python 3.10 or later in an isolated synthetic workspace:

```sh
python3 -I -B qualification/admin/test_admin_inventory.py
```

Twelve tests cover the original eight cases plus complete health/readiness partitions, an empty preview, deterministic aggregate-only rendering, and rejection of invalid preview input. The baseline eight and revised twelve passed in the isolated local environment. The prior omission of the reviewed count is corrected; no existing test was removed. This preview is not a native UI or accessibility certification. No dependency added. Existing catalog PR #1 remains the parent candidate; this increment is separate and unmerged.

All six MIPS are applicable to the future administrative product, but none is qualified by this fixture. Identity owns account administration; service owners retain their own authorization boundaries. The proposed interoperability profile must reuse independently qualified existing interfaces and established security protocols. No actual credential operation may be enabled on the basis of this fixture. Before promotion, complete secure-storage and recovery qualification, independent review, native UI, applicable platform integrations, vulnerability assessment and exact-revision CI.

## Native Rust catalog increment

The catalog now exposes `admin_inventory`, a dependency-free typed synthetic model. The constructor bounds fixture identifiers to 1–256 and rejects health assertions on unverified readiness. A bounded slice summary rejects duplicates, accounts for service class, readiness and health, and returns counts only. Seven standalone Rust tests cover empty input, ID validation, unknown health, duplicates, capacity, all three partitions and order independence, and identifier-independent output. Pinned Rust 1.99.1 standalone tests and rustfmt passed locally. The existing Python preview remains a separate synthetic qualification; neither model is an authorization or service-discovery boundary. No actual credentials, endpoints, live service data, native UI or mutation interfaces are introduced. Full catalog regression and hosted qualification must be checked on the final revision.

## Runnable native preview

The Rust core now renders a fixed-label text report from validated synthetic inventory. Invalid input returns an error before any report. The offline example accepts no arguments and uses three hardcoded synthetic rows only. Run `cargo +1.99.1 run --manifest-path core/catalog/Cargo.toml --locked --offline --example admin_preview` from the repository root. No credential or service data may be supplied. Three new tests cover empty output, identifier-independent and order-independent aggregate presentation, and invalid input rejection. All 88 catalog tests, formatting and Clippy passed locally. Example execution produced three fixtures and rejected an unexpected argument without report output. No graphical UI, real CLI integration, service status, credential operations or security boundary is implied.
