# Competitive objectives

| Document control | Value |
| --- | --- |
| Internal revision | rev.2 |
| Last edited | 2026-12-23T12:29:01-06:00 |
| External edition | Not assigned |

These are targets, not achievements. Every product named here is finished software that people use today, and Vault is not. Nothing below says that one of them has a flaw. Such a claim would need a test on a named version.

## Alternatives

| Alternative | Area to learn from | How Vault will be measured |
| --- | --- | --- |
| Bitwarden | Running your own server, everyday password use | A family can install and use Vault without help from GoreeCloud |
| 1Password | Ease of use, order in many records | How many people finish common tasks, how long they take and how often they go wrong |
| Proton Pass | Privacy | No data leaves the device without consent, checked by watching the network |
| KeePassXC | Working offline, owning your file | Everything essential works without a network, and the documented file can be read by a separate program |
| Aegis | One-time codes kept apart | Opening the passwords does not open the codes |
| Apple Passwords, Google Password Manager | Being part of the system | The system's own passkey and fill-in tests pass, by keyboard and with a screen reader |

## Objectives

- Local-first operation: supported credential workflows function offline; test with network unavailable.
- Independent control: retain pinned, replaceable backend engines and original UI and data model; document provenance and maintenance.
- Credential safety: isolate passwords and MFA seeds under independent protection boundaries; require negative authorization and recovery tests.
- Minimal dependencies: disable unneeded upstream features; inventory and screen the exact selected graph.
- Portability and usability: qualify migration, native integration, accessibility and recovery before claiming support.
- Privacy: no implicit telemetry, no private infrastructure defaults, no secret exposure in diagnostics or AI.
- Separate permission to use credentials from permission to reveal them. Prefer non-disclosing operations and non-authorizing references over plaintext configuration; qualify explicit legacy delivery separately.

## Where Vault tries something of its own

Each is tested as a component with made-up data. None is part of a usable product.

| Idea | Evidence |
| --- | --- |
| An older vault file is refused, also when its counter's files are put back with it | [Keyring's counter service](../qualification/keyring-counter/README.md), with a simulated TPM |
| Two devices that changed one record keep both values until a person chooses | [Shared chambers](SHARED-CHAMBERS.md) |
| A lost device is shut out, and what it may know is listed | [Shared chambers](SHARED-CHAMBERS.md#a-lost-or-stolen-device) |
| A person can notice a server that holds back copies | [Shared chambers](SHARED-CHAMBERS.md#seeing-when-each-device-last-saved) |

## Verified gaps

Vault has only a preview app for Linux, no way to store a real password, no browser support, no passkeys, no import or export and no synchronization over a network. No comparison with another product has been made yet. Before a first Candidate, known problems of the alternatives have to be collected from public sources and checked.
