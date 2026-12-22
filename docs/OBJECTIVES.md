# Objectives

- Local-first operation: supported credential workflows function offline; test with network unavailable.
- Independent control: retain pinned, replaceable backend engines and original UI and data model; document provenance and maintenance.
- Credential safety: isolate passwords and MFA seeds under independent protection boundaries; require negative authorization and recovery tests.
- Minimal dependencies: disable unneeded upstream features; inventory and screen the exact selected graph.
- Portability and usability: qualify migration, native integration, accessibility and recovery before claiming support.
- Privacy: no implicit telemetry, no private infrastructure defaults, no secret exposure in diagnostics or AI.

- Separate permission to use credentials from permission to reveal them. Prefer non-disclosing operations and non-authorizing references over plaintext configuration; qualify explicit legacy delivery separately.
