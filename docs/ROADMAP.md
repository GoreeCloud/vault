# Roadmap

| Document control | Value |
| --- | --- |
| Internal revision | rev.28 |
| Last edited | 2027-01-01T14:14:23-06:00 |
| External edition | Not assigned |

Next cross-device check — compare a synthetic export from the Android app with the browser result and restore it on a separate test device. Preserve both chambers and require a separate unlock for codes.

No dates are promised. [The whole of Vault](SCOPE.md#order) has the order beyond the next steps. A stage is done only when its gate is met with evidence.

| Stage | Work | Gate | State |
| --- | --- | --- | --- |
| 1 | One-time code engine | Exact source, notices and lockfile reviewed; protected checks pass | Imported and tested, part of the preview for Android; not admitted for distribution |
| 2 | Passkey library | A small, maintained selection; protocol and refusal tests pass | [Drafted here](PASSKEYS.md), and tested with two foreign programs that websites use. [On Android](ANDROID-PASSKEYS.md) a made-up browser uses it, and no real one yet |
| 3 | Threat model, encrypted local storage, separate chambers, recovery | Recovery, refusals, a counter for real use and protected keys are tested | Encryption, passphrase, recovery key, sharing and restore are tested with made-up data. A counter works in a simulated TPM. Protected keys and authorization are missing |
| 4 | Records of each kind, [generators](GENERATORS.md), [credential broker](CREDENTIAL-BROKER.md), local interface, apps and browser | Made-up data first; local generation kept apart from what a provider issues; identity, storage and use-only operations reviewed before anything is delivered | Password entries, their generator and preview apps [for Android](../apps/android/README.md) and [for Linux](../apps/linux/README.md) and [a command line](../apps/cli/README.md) with notes, tokens and SSH keys, are tested with made-up data. The other kinds are models only |
| 5 | The six GoreeCloud platforms, privacy, your own installation | Every contract verified | Proposals for Open Sync and Keyring are tested. See [integrations](INTEGRATIONS.md) |
| 6 | Accessibility, security, recovery, repeatable builds, supported platforms | All verified before any release or deployment | Not started |

## Next

1. Trying the previews by hand, on a real phone and a real desktop, and with a screen reader.
2. [Making Vault safe for real passwords](REAL-PASSWORDS.md), by the plan that the owner agreed to. The phone first: [the counter in its protected key storage](PHONE-COUNTER.md) is built, and a trial on a real one is next.
3. The same for Linux: where an app finds Keyring's counter service, and a user of its own for the open vault. This has to come from the set-up of the computer.
4. A counter for computers without a security chip.
5. A chamber of its own for [passkeys](PASSKEYS.md), and then [Vault Passkey](PLANNED%20FEATURES.md#the-apps), the app for saving and using them quickly. [The proposal](PASSKEY-APP.md) says how it reaches the passkeys in Vault.
6. [More kinds of items](ITEM-KINDS.md): asking again before a card or a document is shown.
7. [One-time codes](ONE-TIME-CODES.md), sealed apart from the passwords. Built in the preview for Android. A code can be changed and removed there. Linux comes next, and its drawings come first.
8. [Icons of websites](WEBSITE-ICONS.md), off by default, once Vault has the internet permission for use on several devices or for Send.
9. [Filling in](AUTOFILL.md): the rule for addresses, then Android, then the browser extension.
10. [Moving in](MOVING-IN.md) from other password managers: one real export of a test account at each product, then KeePass databases and exports with a password.
11. Real blocking of screenshots, on each desktop that starts to offer it to apps.
