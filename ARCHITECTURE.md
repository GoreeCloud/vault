# Architecture

| Document control | Value |
| --- | --- |
| Internal revision | rev.2 |
| Last edited | 2026-12-14T07:38:31+00:00 |
| External edition | Not assigned |

The imported MFA engine and original in-memory metadata catalog are the implemented development components. Product architecture is planned: original clients and a unified authorized core, with isolated password, passkey, MFA, migration and cryptography adapters. Encrypted local storage and optional authorized synchronization are separate boundaries. No server receives plaintext secrets by design; implementation and tests are required before any such security claim.

All six ecosystem integration contracts require independent validation: UI, Mesh, Identity, Open Sync, Wardveil and GoreeShield. Account authentication is not vault decryption authorization. The upstream MFA engine is not exposed directly to UI, telemetry or external APIs.

## Original metadata catalog

A dependency-free Rust catalog in core/catalog models distinct nonzero chamber and record IDs, typed records, bounded cardinality, and chamber-qualified lookups/removals. The catalog contains no credential contents or user labels, and has no persistence or network interface. It is an in-memory consistency model, not a security boundary: caller authentication and authorization, durable identity lifecycle, encrypted storage and cross-chamber Nexus links remain unimplemented. Do not expose catalog errors or IDs to untrusted callers without a qualified authorization layer. Deleted IDs can be reused in this transient model; durable identities and tombstones require a separate design. Chamber IDs and record kinds are potentially sensitive metadata even when not credential secrets.
