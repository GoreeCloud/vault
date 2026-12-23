// SPDX-License-Identifier: GPL-3.0-only
//! Reporting the pretend phone as lost, and what it can still do afterwards.

use crate::folder::Folder;
use crate::seen::{self, Time};
use crate::two::{copy, refused};
use crate::{Console, End, Live, ask_secret, chamber, items, new_secrets};
use goreecloud_vault_chamber::contents::Contents;
use goreecloud_vault_chamber::live::{LiveError, Received, Refusal};
use goreecloud_vault_chamber::store::{StoreError, review_backup};
use goreecloud_vault_chamber::unlock::Unlock;

const ABOUT: &str = "
You lost the phone. Assume the worst: whoever has it can open its copy and knows
the passphrase. A new passphrase shuts the phone out.";

const DONE: &str = "
Reported. The chamber has a new key, and the phone does not have it.
On every other device you would now type the new passphrase once. The list of
devices at the end shows where it is still missing.
The phone may have every item that was here. Change those passwords where you
use them. The list of passwords to change tells you which are left.";

/// The inner answer says whether the loss was reported.
pub fn report(
    console: &mut dyn Console,
    folder: &Folder,
    laptop: &mut Live,
    time: &Time,
) -> Result<Result<bool, LiveError>, End> {
    // Asked first: nobody should write down a recovery key in vain.
    if laptop.wear().is_some_and(|wear| wear.left == 0) {
        return Ok(Err(LiveError::Store(StoreError::LimitReached)));
    }
    console.say(ABOUT);
    let backup = match backup(console, folder, laptop)? {
        Ok(backup) => backup,
        Err(error) => return Ok(Err(error)),
    };
    console.say("\nChoose a new made-up passphrase. You will also get a new recovery key.");
    let Some(key) = new_secrets(console, &|typed| laptop.propose(typed, true))? else {
        console.say("The phone was not reported as lost.");
        return Ok(Ok(false));
    };
    let done = laptop.report_loss(key, backup.as_ref());
    Ok(done.map(|()| {
        console.say(DONE);
        console.say("");
        seen::show(console, laptop, time);
        true
    }))
}

/// What the thief may have removed or changed can only come back now, together
/// with the new key. So this is asked every time.
fn backup(
    console: &mut dyn Console,
    folder: &Folder,
    laptop: &Live,
) -> Result<Result<Option<Contents>, LiveError>, End> {
    let backups = folder.backups();
    let Some(last) = backups.last() else {
        console.say(
            "\nThere is no backup. If the phone already removed something here, it stays\n\
             removed, and it will not be on the list of passwords to change.",
        );
        return Ok(Ok(None));
    };
    console.say("\nThis is what the laptop has now:");
    items::show(console, laptop.contents());
    console.say(
        "If something is missing or wrong, use a backup from before the loss. Everything\n\
         in it comes back, beside what is here now. This is not possible later.",
    );
    loop {
        let typed = console
            .ask(&format!("Which backup, 1 to {last} (empty for none): "))
            .ok_or(End::Quit)?;
        if typed.trim().is_empty() {
            return Ok(Ok(None));
        }
        let Some(number) = typed.trim().parse().ok().filter(|n| backups.contains(n)) else {
            console.say("There is no such backup.");
            continue;
        };
        let path = folder.backup(number);
        let mut found = review_backup(&path, &Unlock::Key(laptop.key()), chamber());
        if found.as_ref().err() == Some(&StoreError::Unreadable) {
            console.say("That backup was made with an earlier passphrase.");
            let Some(secret) = ask_secret(console)? else {
                continue;
            };
            found = review_backup(&path, &secret.unlock(), chamber());
        }
        match found {
            Ok(found) => {
                let contents = found[0].contents().clone();
                console.say(&format!("Backup {number} holds:"));
                items::show(console, &contents);
                return Ok(Ok(Some(contents)));
            }
            Err(StoreError::Unreadable) => {
                console.say("That did not open the backup.");
            }
            Err(error) => return Ok(Err(error.into())),
        }
    }
}

/// Both copies are offered again. Neither device takes in the other's.
pub fn exchange(
    console: &mut dyn Console,
    laptop: &mut Live,
    phone: &mut Live,
) -> Result<(), LiveError> {
    match laptop.receive(&copy(phone)?) {
        Err(LiveError::Refused(Refusal::EndedKey)) => console
            .say("The laptop refused the phone's copy: it was made with the key that you ended."),
        Err(error) => return Err(error),
        Ok(_) => return Err(refused()),
    }
    match phone.receive(&copy(laptop)?)? {
        Received::AskForNewPassphrase => {
            console.say("The phone cannot open the laptop's copy: that needs the new passphrase.")
        }
        _ => return Err(refused()),
    }
    // The thief has no new passphrase to type, and goes on without it.
    phone.nobody_changed_it()
}
