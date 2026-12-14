# Architecture

The only implemented import candidate in this baseline is the MFA engine. Product architecture is planned: original clients and a unified authorized core, with isolated password, passkey, MFA, migration and cryptography adapters. Encrypted local storage and optional authorized synchronization are separate boundaries. No server receives plaintext secrets by design; implementation and tests are required before any such security claim.

All six ecosystem integration contracts require independent validation: UI, Mesh, Identity, Open Sync, Wardveil and GoreeShield. Account authentication is not vault decryption authorization. The upstream MFA engine is not exposed directly to UI, telemetry or external APIs.
