# Changelog

| Document control | Value |
| --- | --- |
| Internal revision | rev.22 |
| Last edited | 2026-12-22T08:32:59+00:00 |
| External edition | Not assigned |

## Unreleased

- Stage pinned TOTP-rs 6.0.0 source and original MIT license.
- Remove manifest declarations for five excluded examples.
- Preserve exact selected dependency notices and upstream provenance.
- Record isolated library test results: 56 passed, 0 failed.

No release or deployment.

## Original catalog candidate

- Prevent reuse of retired chamber and record identifiers within a catalog instance; explicit lifetime budgets bound retained IDs. Six additional lifecycle tests passed. Persistent identity continuity remains pending.

- Introduce dependency-free typed credential metadata catalog with bounded cardinality, chamber-consistent operations and regression tests.
- Extend the existing MFA qualification workflow with formatting and offline catalog unit tests. No release or deployment.

- Add bounded same-chamber metadata relationships for Credential Nexus; remove incident links on record deletion. Five additional regression tests passed, including capacity-rejection identity consistency.
- Document the initial trust boundaries and pre-secret acceptance gates.

- Add structural catalog consistency validation and five regression tests. All 28 catalog tests, formatting and Clippy passed in isolated Linux qualification. No durable storage or security guarantee is introduced.

- Add a 32-cycle synthetic catalog lifecycle regression, align README with the candidate, and introduce scoped repository engineering instructions.

- Add bounded chamber-local record pagination and restrict Nexus lookup traversal to the selected chamber. Four additional catalog tests passed; no dependencies added.

- Add bounded typed in-memory metadata checkpoint and reconstruction, preserving issued identity history and rebuilding indexes. Six additional synthetic regression tests passed (39 total); no new dependencies.

- Add chamber-local point-in-time record-kind counts and total, with fixed additional memory. Four new synthetic regression tests passed (43 total). No dependency or storage changes.

- Expand the metadata catalog from six to 24 distinct credential kinds, including SSH and API keys; extend summary coverage and checkpoint/lifecycle regressions (46 tests passed). Document planned generator families and their trust boundaries. No new dependencies or secret payload handling.

- Add a synthetic-only standard-library local generator reference covering passwords, PINs, encoded random values and digest-pinned passphrases. Fourteen tests passed; no dependency packages, bundled wordlist, CLI, native core integration or credential storage.

- Add canonical reference parsing and a synthetic-only permission review model with nine additional tests (55 Rust tests passed). Document approved credential broker architecture. No runtime resolution, authorization or credential delivery.

- Add bounded synthetic alias binding and retirement review; seven additional Rust tests pass (62 total). No dependency, runtime credential resolution or authorization changes.

- Add typed synthetic reference checkpoints and validated reconstruction (six new Rust tests, 68 total). No serialization, cryptography, storage or runtime credential access.

- Add relative synthetic reference-history consistency review (four tests, 72 Rust total) and six disposable transaction/recovery tests. No production storage, encryption, new dependency or credential operations.

- Expand synthetic storage transaction qualification with four WAL reader/snapshot tests (ten storage tests total). Document preliminary encrypted storage candidate review and admission gaps; no new dependency, runtime storage or credential access.

- Add eight local authenticated-encryption qualification tests against an already installed provider, including negative authentication and disposable ciphertext persistence. No production dependency or storage backend selection.

- Extend local authenticated-encryption qualification with four synthetic chamber-separation, replacement-key and in-memory transaction/snapshot tests (twelve provider tests total). No production key or storage functionality.

- Add detached catalog/reference structural comparison with six Rust tests (78 total); identify unverified historical chamber ownership rather than infer it. Document proposed Keyring integration acceptance boundaries. No runtime integration or new dependency.

- Retain the original chamber of every issued record through removal, chamber retirement and typed reconstruction; validate it structurally. Replace the unverified historical-pair finding with an actual comparison. Add coordinated in-memory record removal and alias retirement that changes nothing on refusal. Ten additional synthetic tests (98 Rust total). Run hosted checks for drafts stacked on the admin inventory branch. No new dependency, persistence, credential access or runtime integration.

- Add an isolated synthetic comparison of three encrypted storage designs, with 29 tests and its own workflow. Recommend sealing each chamber state as one authenticated value; record that SQLCipher accepted older pages mixed into a newer file, and that no design detects a complete older file by itself. No engine admitted, no catalog dependency and no credential storage.

- Add a sealed chamber store for synthetic data: versioned format, one authenticated value per chamber, and a two-step contract with a trusted counter outside the file. Older, mixed and rival saves are refused; interrupted saves are finished or abandoned on reopening; restoring a backup is deliberate and separate. Add read access to the numbers inside chamber and record IDs. Run the new tests in the required check. No real counter, key custody, unlock or credential storage.

- Connect the live catalog, references and payloads of one chamber to the sealed store, saved as one unit. Expose one chamber's issued numbers and links, and canonical reference text, for sealed storage. The format now requires one chamber name across a chamber's references. Synthetic data only.

- Change the counter once per save instead of twice. The chamber file now has two slots, and a single counter change makes the new save current; the pending state is gone. An open chamber is held by one program, and a file replaced while open is noticed before the counter changes. File version 1, which held only synthetic data, is no longer readable. Counter contract version 2 replaces version 1. Synthetic data only.

- Open a chamber with a passphrase or a recovery key. Argon2id at 256 MiB and three passes protects both. Changing the passphrase also replaces the recovery key and the chamber's own key, in one step that an interruption cannot split. Sealed value version 2; version 1 held only synthetic data and is no longer readable. Adds the pinned dependencies `argon2`, `blake2` and `unicode-normalization`. Synthetic data only.

- Tell a save refused at the counter's write limit apart from an interrupted one. Nothing changes, the chamber still opens, and an open chamber reports how many changes are left and when to warn. Counters must now implement `wear`, and may answer `Exhausted`. No change to the file or to the shared contract cases. Synthetic data only.

- Add a test-only terminal program for trying a chamber by hand: create, unlock, change the passphrase, back up, restore, watch an old copy being refused, and see the counter's warning and limit. It writes its own sample items and accepts none from the person. Its counter is an ordinary file, wears out early on purpose and protects nothing. Adds the pinned dependency `rpassword` 7.5.5 to that program only.

- Propose how one chamber can be used on several devices, and test the rule for combining copies as a separate model. No change to the chamber format or to any program. Made-up data only.

- Propose how a lost or stolen device is shut out of a shared chamber, and test it as a model against a thief who has the old key, the passphrase and the server. No change to the chamber format or to any program. Made-up data only.

- Test the shared chamber model through real sealed files, with a separate counter for each device, including a passphrase change that one device missed. The random histories now include names and far more conflicts. Tests and documentation only; synthetic data only.

- Fix the lost-device rules for two people who report the same loss on two devices: what the thief removed on one of them is no longer carried out on the other. A backup can be used as part of the report, to undo what the thief did before it. Model only; made-up data only.

- Give a counter's "too many changes, try later" its own answer. The save is reported as not made, the chamber stays open, and saving works again after a while. Counters may now answer `Later`. No change to the file or to the shared contract cases. Synthetic data only.

- Sealed value version 3. Items have random names, can hold several values until a person chooses, and carry a mark if a lost device may have them. The list of saves, the history of names and the earlier keys are stored inside, and a label for the key outside. Copies from other devices can be combined, a passphrase change can be followed, and a lost device can be shut out, with the rules that were a separate model until now. No earlier passphrase can be chosen again. The limit of 256 names is gone. Values taken over from an ended key get new labels: before, a thief could hide another device's waiting password or keep two devices apart for good. Versions 1 and 2 held only synthetic data and are no longer readable. The separate model is removed; its tests now run on the real code. Synthetic data only.

- Let a person try two devices in the trial program. A pretend phone starts as a copy of the chamber, both can be changed while apart, and copies are exchanged on request. An item that was changed on both keeps both values until the person has seen them and picked one, by typing its number. No change to the chamber or its format. Made-up data only; nothing is sent anywhere.

- Let a person report the pretend phone as lost in the trial program: choose a new passphrase, bring back from a backup what the phone removed, watch both devices refuse each other's copies, and go through the passwords to change. An item leaves that list only when the person says that its password was changed. No change to the chamber or its format. Made-up data only.

- Propose how sealed copies travel through Open Sync, with a tested crate of its own: two places for each device, copies in pieces, no queue, and repair after a server lost data or went back in time. Tested against Open Sync's gateway and, in a local run, its PostgreSQL storage. Open Sync must first forget replaced versions of a record and allow sealed credentials. An open chamber can now take in many copies with one save. Made-up data only; no app uses it.

- Move the Open Sync proposal to a version that keeps only the newest state of each record, so thousands of changes no longer fill the server. Fix a limit that would have ended every exchange for good once the server had counted 65,536 changes. A server that never comes to an end is still given up on, and one that sends too many records is given up on sooner. Made-up data only; no app uses it.

- Sealed value version 4: every device writes its name and the time of its own last save into the sealed chamber, and which key it had. A person can then notice that a server holds back copies, and after a loss see which devices still need the new passphrase. Taking in a copy is not a save, so exchanging copies without news still costs nothing; a device that only reads says once a day that it is in use. What was written before a loss was reported no longer counts afterwards. The trial program shows the list, lets made-up days pass and pretends that a server holds copies back. Version 3 held only synthetic data and is no longer readable. Made-up data only.

- Propose how a new device is added. It shows a code that belongs to its own secret and name, a person types that on a device that already shares the chamber, and only then may it fetch a sealed copy, which it opens with the passphrase. Another device put in between has another code, and another chamber does not open. The trial program plays this through, with what somebody in between could try. No new cryptography and no change to the format. Made-up data only.

- Restore a chamber after its counter was lost, as a draft that only the trial program shows. A person sees what each copy holds, when it was last saved and how it stands to the others, and picks one; no copy is changed. Copies are compared by the changes that they include and never by their times. A copy from before a reported loss comes with a warning, because restoring it lets the lost device in again. The computer then appears once on the list of devices. The chamber format is unchanged. Synthetic data only; no real TPM, release or deployment.

- Connect a chamber to Keyring's counter service, as a tested crate that no app uses. The counter interface now has an answer for a counter without room, and a silent counter is no longer taken for one that is worn out or never wears out. The trial program says when its counter does not answer. Tests lose, cut, garble and delay the messages, cut the power of a simulated TPM while saving, and put back the whole disk. Synthetic data only; no real TPM, release or deployment.
