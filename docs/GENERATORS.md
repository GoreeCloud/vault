# Vault Generators — product requirements

Status: planned. No runtime generator, key provisioning or secret storage is delivered by this metadata change.

## Generator families

| Family | Required capability |
| --- | --- |
| Password | Configurable length, character policy, exclusion rules, rejection of impossible constraints |
| Passphrase | Reviewed licensed wordlists, independently sampled words, configurable length and separators |
| PIN | Numeric policy, clear limits and protection appropriate to short secrets |
| Username and alias | User-configurable names and local aliases; no claim of external account availability |
| Random secret | Configurable random bytes and supported encodings for operator-controlled application secrets, webhook shared secrets and self-hosted API tokens |
| MFA and recovery | Protocol-compatible MFA seed generation, recovery code sets and recovery keys under independently qualified formats |
| SSH key pair | Reviewed key provider, modern supported algorithms, public fingerprint, protected private-key handling and explicit export/registration |
| Signing and encryption keys | Approved provider-backed operations, purpose restrictions, nonexportable handles when available, qualified formats and lifecycle |
| Certificate | Certificate signing request workflows through reviewed providers; distinguish locally created requests from CA-issued certificates |
| Provider-issued credentials | Import or authorized issuance/rotation via the actual issuing service, never fabricate a token claimed to work with an external service |

## Admission and behavior

- Default to offline local generation where appropriate; use reviewed operating-system cryptographic randomness and qualified libraries. Fail closed on entropy or provider failure; never invent cryptography.
- Reuse the existing private password-generator review candidate where its exact rights, dependencies and security admission are complete. Qualify wordlist provenance, policy enforcement, unbiased sampling and failure paths.
- Do not print generated secrets by default, send them to AI or telemetry, or write plaintext temporary files. Require explicit reveal/copy/export, protected clipboard behavior where supported and explicit save into a selected unlocked chamber.
- Keyring owns provider-backed key operations, nonexportable handles and system trust. Vault owns credential records and authorized user workflows. No claim of working integration.
- No background provider registration, remote authorization changes or automatic credential rotation. Require separately authorized provider interactions, confirmation, exact readback and recovery.
- Test policy boundaries, impossible requests, entropy/provider failure, interoperability, cancellation, redacted diagnostics, storage and recovery using disposable synthetic data. Independently verify dependencies and licenses.
- All applicable UI, Mesh, Identity, Open Sync, Wardveil and GoreeShield integrations require qualification. No Anchor eligibility is established.
