# Vault's counter in Keyring's service

| Document control | Value |
| --- | --- |
| Internal revision | rev.2 |
| Last edited | 2026-12-23T13:36:17-06:00 |
| External edition | Not assigned |

Connects a Vault chamber to [Keyring's counter service](https://github.com/GoreeCloud/keyring/blob/main/qualification/tpm-service/README.md), which keeps the counter in a TPM and out of reach of the person's own programs. **Test only, for made-up data.** No app uses it, it is not installed anywhere, and it has only been used with a simulated TPM.

## What it does

`KeyringCounter` is small on purpose. It passes Vault's questions on and says in Vault's words what came back. The rules stay with Vault and Keyring, and both run the same list of cases.

| The service says | Vault says | Was it saved? |
| --- | --- | --- |
| Done | Saved | Yes |
| Too many changes, or not possible just now | Not saved, try later. The chamber stays open | No |
| The write limit is reached | Not saved. The chamber still opens | No |
| No room for another chamber | No chamber was made. The others are not affected | No |
| The counter gives no certain answer, or no answer arrives | Unclear. Open the chamber again to see | Yes or no, but never half |

An answer that does not fit the question counts as no certain answer.

If there is no answer, `trouble` tells an app what to say: the service is not running, it is silent, it cannot use its counter, or **somebody else is listening in its place**. In the last case nothing was asked. The Linux kernel says who is listening, so a program of another user cannot pretend to be the service.

## What the tests show

With Keyring's real service and client, over a real socket:

- All 33 shared cases give the expected answer.
- 13 things went wrong while saving, inside the counter or on the way: lost requests, lost, cut, garbled, late and wrong answers, and refusals. Each time, what was called saved was there after opening again, what was refused was not, and an unclear save was complete or absent. The same holds for 7 ways in which making a chamber can fail.
- A change that Vault gave up on did not happen after a later question was answered.
- Vault never says that a counter does not wear out only because it is silent.

With the service as a program of its own and a simulated TPM:

- The service and the TPM lost power at 25 moments while Vault was saving. Every confirmed save survived.
- **Somebody put back the chamber and all of the counter's files together.** The service refused to start, and the chamber did not open. A counter in an ordinary file cannot notice this.
- After the TPM was cleared, the chamber was restored from its own file, and the new counter protected it from then on.
- After a restore, [the vault from before was ended](../../docs/ENDING-OLD-VAULTS.md). Its very last file did not open again, also after the power was cut.
- At the write limit the chamber still opened. After a person raised the limit, saving worked again.

28 parts were broken one at a time. The tests first missed one; after another test all are caught.

## Limits

- Keyring's limits apply too. Its service knows the user, not the program: another program of the same user can also change the counter. It could make Vault refuse its newest save, but not accept an old one.
- Where the service's socket is and which user it runs as must come from the set-up of the computer. Nothing provides that yet.
- Whoever saves waits for the answer, by default for up to ten seconds. An app must not freeze meanwhile.
- After an unclear answer the chamber has to be opened again, also when only the service was restarted.
- Every restored chamber takes one of 64 places, and the old one keeps its own, also after it was ended. Nothing removes a single one yet.
- Linux only. Checked by the author only.

## Test

```sh
cargo +1.99.1 test --locked
```

With a simulated TPM. This needs `swtpm`, the TSS 2 development files and `pkg-config`, best in a throwaway container:

```sh
cargo +1.99.1 test --locked --features tpm --test tpm
```

The program for these tests can only use a simulated TPM. Keyring's code refuses any other.
