# Vault trial

| Document control | Value |
| --- | --- |
| Internal revision | rev.1 |
| Last edited | 2026-12-23T07:12:45-06:00 |
| External edition | Not assigned |

A small terminal program for trying a Vault chamber by hand. **Test only.** It is not a password manager.

- Use a made-up passphrase, not one you use elsewhere.
- The program writes its own sample items. There is no way to type one in.
- It only uses folders that it made itself.

## Run

Needs Rust 1.99.1.

```sh
cd qualification/trial
cargo +1.99.1 run --release --locked -- "$HOME/vault-trial"
```

The first run makes the folder, asks for a passphrase and shows a recovery key to write down and type back. After that it asks you to unlock the chamber.

## Things to try

1. Add two items, make a backup, then remove an item. Choose "Try to use an old copy". It is refused.
2. Lock the chamber and unlock it with the recovery key, as if you had forgotten the passphrase. Then change the passphrase.
3. Try the old passphrase and the old recovery key. Neither opens the chamber. Choosing an old passphrase again is refused too.
4. Choose "Restore the chamber from a copy" with the old passphrase, and pick the backup. It goes into a new folder and still opens with the old passphrase.
5. Keep adding items. A warning appears when the counter has 4 changes left. At the limit nothing more can be saved, but you can still see the items and make a backup. Then let the counter make more changes, or restore the backup.
6. Choose "Try two devices". Change item 1 on the laptop, switch to the phone and change item 1 there too. Exchange copies. Both values are kept. Look at them, choose one, and exchange copies again: both devices have it.
7. Remove an item on one device and change it on the other. After the exchange it is still there, without its number.
8. Make a backup, then choose "Try two devices". On the phone, remove an item and change another. Exchange copies, go back to the laptop and choose "Report the phone as lost". Use the backup: everything in it comes back. Then go on as the thief on the phone and exchange copies again. Neither device takes in the other's.
9. Choose "Go through the passwords to change". An item leaves that list only when you say that you changed its password.

10. Choose "Try two devices", exchange copies once, then let the server hold back the phone's copies. Let 10 days pass and exchange again. Nothing looks wrong on the laptop, until you choose "See when each device last saved". Look at the same list on the phone and compare.
11. Stop using two devices, then choose "See when each device last saved" and take the phone off the list.
12. Choose "Add a phone step by step" and let everything go as it should. Then try the other ways: somebody puts their own phone in place of yours, or hands your phone another chamber.
13. Make a backup, then add an item and lock the chamber. Choose "Lose the counter" and try to unlock. Then restore the chamber: compare the copies, look into both, and pick one.

A chamber made with an earlier version of this program does not open: the file format changed. Delete its folder and start a new one.

To remove everything, delete the folder and any `-restored-` folders beside it.

## Limits

- **The counter is an ordinary file.** Putting back an old chamber file alone is refused, but putting back the whole folder is not noticed. A real counter, such as a TPM, is needed for that.
- **The counter wears out early on purpose**, after 12 changes. Making the chamber is the first. A TPM lasts for thousands.
- **Losing the counter is only pretended.** The program empties its own file. It never touches a TPM.
- **The phone is only pretended.** It is a second file in the same folder, it starts as a copy each time, and it is deleted when you stop. Nothing is sent anywhere. Typing the new passphrase on a third device is not part of it.
- **Days only pass in this program.** They are added to the real time, and are not taken back later.
- The menus are plain text and need only the keyboard. They have not been tried with a screen reader yet.
- The recovery key stays visible in the terminal's history.
- Common or leaked passphrases are not detected.
- There is no graphical interface, and no GoreeCloud platform integration.

## Test

```sh
cargo +1.99.1 test --locked
cargo +1.99.1 build --locked && python3 -I test_terminal.py target/debug/vault-trial
```
