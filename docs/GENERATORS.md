# Vault Generators — product requirements

| Document control | Value |
| --- | --- |
| Internal revision | rev.5 |
| Last edited | 2026-12-26T16:33:19-06:00 |
| External edition | Not assigned |

Status: making passwords is part of Vault in [`core/passwords`](PASSWORD-ENTRY.md#making-a-password), for made-up data. It also makes passphrases, PINs, user names and Wi-Fi passwords from [a list of 2,048 words](../licenses/words/README.md), and the previews for Android and Linux have a page for all of them. The command line and both apps also make tokens and Ed25519 SSH keys. Four families are implemented in a standalone synthetic qualification component; production runtime, native integration, key provisioning and secret storage remain unimplemented.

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

## Local reference component

Path: qualification/generation/local_generator.py. Python 3.12.3 local qualification; no third-party Python packages or production wordlist. The component is original reference code using Python standard-library cryptographic randomness, not an admission of the separate imported generator candidate.

| Workflow | Qualification scope |
| --- | --- |
| Password | 12–256 characters; class selection, exclusions, class coverage; 128-attempt refusal bound |
| PIN | 4–12 digits, leading zeros retained; default 6 |
| Random secret | 16–64 random bytes; hexadecimal or unpadded base64url; default 32 bytes |
| Passphrase | 4–12 independently sampled words; 2,048–8,192 unique lowercase ASCII words; exact caller-pinned SHA-256; no bundled list |

Password selection uses uniform samples from the allowed alphabet conditioned on class coverage; bounded rejection can refuse valid but restrictive policies. PINs are not standalone high-entropy credentials. A matching list digest is not a rights, provenance or strength assertion. Test wordlists are synthetic and not suitable for real credentials. No secret output is logged by the component. Its redacted wrapper is not secure memory, and the explicit test reveal does not enforce authorization.

Qualification: python3 -I -B -m unittest discover -s qualification/generation -p test_local_generator.py (14 local tests passed). Native implementation, independent review, production entropy and memory lifecycle qualification, real wordlist admission and remaining generator families are pending.
