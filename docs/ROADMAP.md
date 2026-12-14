# Roadmap

1. Review and admit the minimized MFA engine, license notices, source and lockfile; verify the exact reviewed tree and protected checks.
2. Select a maintained, minimal passkey graph; qualify protocol and negative tests.
3. Select reviewed stable cryptographic libraries, implement a threat model, encrypted local storage and independent chambers with recovery tests.
4. Implement typed encrypted credential payloads (including SSH/API credentials), the [generator suite](GENERATORS.md), scoped credential API and native/browser workflows using synthetic data. Use the standalone four-family qualification component to test the interface; admit existing qualified generator components only after rights, security and exact dependency review. Distinguish local generation from provider issuance. Qualify the [credential broker architecture](CREDENTIAL-BROKER.md), beginning with reference syntax and offline policy review, then independently reviewed identity, encrypted storage, and narrowly scoped use-only operations before any credential delivery.
5. Verify all six applicable ecosystem platform contracts, privacy and independent self-hosting.
6. Qualify accessibility, security, recovery, reproducible release artifacts and supported platforms before release or deployment.

No delivery dates, release status or live integrations are asserted.
