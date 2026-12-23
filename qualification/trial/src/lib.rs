// SPDX-License-Identifier: GPL-3.0-only
//! Try a Vault chamber in a terminal, with made-up data only.
//!
//! The tool writes its own sample items. It has no way to type one in, so that
//! nobody keeps anything real here by accident. Its counter is an ordinary
//! file, which protects nothing from someone who can change the folder.

#![forbid(unsafe_code)]

mod add;
pub mod counter;
pub mod folder;
mod items;
mod lost;
mod seen;
mod two;

use counter::{FileCounter, LIMIT};
use folder::{Folder, copy_new};
use goreecloud_vault_catalog::ChamberId;
use goreecloud_vault_chamber::anchor::Wear;
use goreecloud_vault_chamber::live::{LiveChamber, LiveError, Refusal};
use goreecloud_vault_chamber::store::{StoreError, restore_backup, review_backup};
use goreecloud_vault_chamber::unlock::{
    ChamberKey, MIN_PASSPHRASE_CHARS, Passphrase, PassphraseError, Proposal, RecoveryKey, Unlock,
};
use items::Device;
use seen::Time;
use std::path::Path;
use zeroize::Zeroizing;

/// Where questions and answers go. Tests supply their own.
pub trait Console {
    fn say(&mut self, text: &str);
    /// `None` at the end of input.
    fn ask(&mut self, prompt: &str) -> Option<Zeroizing<String>>;
    /// As `ask`, without showing what is typed.
    fn ask_hidden(&mut self, prompt: &str) -> Option<Zeroizing<String>>;
}

pub enum End {
    /// The person is done, or the input ended.
    Quit,
    Failed(String),
}

impl From<String> for End {
    fn from(message: String) -> Self {
        Self::Failed(message)
    }
}

type Live = LiveChamber<FileCounter>;

const WELCOME: &str = "\
VAULT TRIAL - TEST ONLY
Use a made-up passphrase, not one you use anywhere else.
The items are samples written by this tool. Nothing here is a password manager.
";

const LOCKED: &str = "
The chamber is locked.
  1  Unlock with the passphrase
  2  Unlock with the recovery key
  3  Restore a backup into a new folder
  4  Quit";

const UNLOCKED: &str = "
The chamber is unlocked.
  1  Show the items
  2  Add a sample item
  3  Remove an item
  4  Change the passphrase
  5  Make a backup
  6  Try to use an old copy (should be refused)
  7  Lock
  8  Let the counter make more changes
  9  Choose between two values
  10  Try two devices
  11  Go through the passwords to change
  12  See when each device last saved
  13  Add a phone step by step";

fn chamber() -> ChamberId {
    ChamberId::new(1).expect("not zero")
}

/// Run until the person quits.
pub fn run(console: &mut dyn Console, path: &Path) -> Result<(), String> {
    console.say(WELCOME);
    match locked(console, path) {
        Ok(()) | Err(End::Quit) => {
            console.say("Goodbye.");
            Ok(())
        }
        Err(End::Failed(message)) => Err(message),
    }
}

fn locked(console: &mut dyn Console, path: &Path) -> Result<(), End> {
    let folder = match path.symlink_metadata() {
        Ok(_) => Folder::open(path)?,
        Err(_) => create(console, path)?,
    };
    let time = Time::default();
    loop {
        let opened = match choose(console, LOCKED)? {
            1 => {
                let Some(typed) = ask_passphrase(console, "Passphrase: ")? else {
                    continue;
                };
                open(&folder, &Unlock::Passphrase(&typed), &time)
            }
            2 => {
                let Some(typed) = ask_recovery(console, "Recovery key: ")? else {
                    continue;
                };
                open(&folder, &Unlock::Recovery(&typed), &time)
            }
            3 => {
                restore(console, &folder)?;
                continue;
            }
            4 => return Ok(()),
            _ => continue,
        };
        match opened {
            Ok(live) => unlocked(console, &folder, live, &time)?,
            Err(error) => console.say(explain(error)),
        }
    }
}

fn unlocked(
    console: &mut dyn Console,
    folder: &Folder,
    mut live: Live,
    time: &Time,
) -> Result<(), End> {
    let mut told = None;
    loop {
        warn(console, &live, &mut told);
        let outcome = match choose(console, UNLOCKED)? {
            1 => {
                items::show(console, live.contents());
                Ok(())
            }
            2 => items::add(&mut live, Device::Laptop).map(|label| {
                console.say(&format!("Added item {label}."));
            }),
            3 => items::remove(console, &mut live)?,
            // Asked first: nobody should write down a recovery key in vain.
            4 if live.wear().is_some_and(|wear| wear.left == 0) => {
                console.say(
                    "The counter has reached its limit, so the passphrase cannot be changed.\n\
                     Keep using the passphrase and recovery key you have.",
                );
                Ok(())
            }
            4 => {
                console
                    .say("Choose a new made-up passphrase. You will also get a new recovery key.");
                match new_secrets(console, &|typed| live.propose(typed, false))? {
                    Some(key) => live.change_key(key).map(|()| {
                        console.say(
                            "Changed. The old passphrase and recovery key no longer open this\n\
                             chamber. Backups made earlier still open with them.",
                        );
                    }),
                    None => Ok(()),
                }
            }
            5 => {
                let key = live.key().clone();
                drop(live); // a chamber must be closed while its file is copied
                backup(console, folder, &key);
                match open(folder, &Unlock::Key(&key), time) {
                    Ok(again) => live = again,
                    Err(error) => {
                        console.say(explain(error));
                        return Ok(());
                    }
                }
                Ok(())
            }
            6 => {
                let answer = try_old_copy(folder, live.key());
                console.say(&answer);
                Ok(())
            }
            7 => return Ok(()),
            8 => raise(console, folder),
            9 => items::settle(console, &mut live)?.map(drop),
            10 => two::run(console, folder, &mut live, time)?,
            11 => items::exposed(console, &mut live)?,
            12 => seen::look(console, &mut live, time)?,
            13 => add::run(console, folder, &mut live, time)?,
            _ => Ok(()),
        };
        if let Err(error) = outcome {
            console.say(explain(error));
            if is_unclear(error) {
                return Ok(());
            }
        }
    }
}

/// After this the chamber must be opened again to see what was saved.
fn is_unclear(error: LiveError) -> bool {
    [StoreError::Interrupted, StoreError::Moved]
        .map(LiveError::Store)
        .contains(&error)
}

/// Say it once for each number of changes left.
fn warn(console: &mut dyn Console, live: &Live, told: &mut Option<u64>) {
    if let Some(wear) = live.wear().filter(|wear| wear.warn)
        && *told != Some(wear.left)
    {
        console.say(&warning(wear));
        *told = Some(wear.left);
    }
}

fn raise(console: &mut dyn Console, folder: &Folder) -> Result<(), LiveError> {
    let raised = FileCounter::at(&folder.counter()).raise();
    raised.map_err(|_| LiveError::Store(StoreError::AnchorUnavailable))?;
    console.say(&format!("The counter can make {LIMIT} more changes."));
    Ok(())
}

/// What a person needs to know before the counter stops, and once it has.
fn warning(wear: Wear) -> String {
    match wear.left {
        0 => "\nTHE COUNTER HAS REACHED ITS LIMIT. Nothing more can be saved here.\n\
             You can still see your items and make a backup. To go on, let the counter\n\
             make more changes, or restore a backup into a new folder."
            .into(),
        1 => "\nWARNING: the counter can save only 1 more change.".into(),
        left => format!("\nWARNING: the counter can save only {left} more changes."),
    }
}

fn choose(console: &mut dyn Console, menu: &str) -> Result<u32, End> {
    console.say(menu);
    let answer = console.ask("Number: ").ok_or(End::Quit)?;
    let number = answer.trim().parse().unwrap_or(0);
    if number == 0 || !menu.contains(&format!("\n  {number}  ")) {
        console.say("Please type one of the numbers shown.");
        return Ok(0);
    }
    Ok(number)
}

fn open(folder: &Folder, unlock: &Unlock, time: &Time) -> Result<Live, LiveError> {
    let counter = FileCounter::at(&folder.counter());
    let mut live = LiveChamber::open(&folder.chamber(), unlock, counter, chamber())?;
    time.identify(&mut live, Device::Laptop.name());
    Ok(live)
}

fn create(console: &mut dyn Console, path: &Path) -> Result<Folder, End> {
    console.say(&format!(
        "There is no chamber yet. This makes one in {}.",
        path.display()
    ));
    let first = |typed: &Passphrase| {
        Proposal::new(typed).map_err(|_| LiveError::Store(StoreError::NoMemory))
    };
    let Some(key) = new_secrets(console, &first)? else {
        return Err(End::Quit);
    };
    let folder = Folder::create(path)?;
    let counter = FileCounter::at(&folder.counter());
    LiveChamber::create(&folder.chamber(), key, counter, chamber())
        .map_err(|error| explain(error).to_string())?;
    console.say("The chamber is ready.");
    Ok(folder)
}

/// A new passphrase, and a recovery key that was written down and typed back.
/// `None` if the person gave up, in which case nothing has changed.
fn new_secrets(
    console: &mut dyn Console,
    propose: &dyn Fn(&Passphrase) -> Result<Proposal, LiveError>,
) -> Result<Option<ChamberKey>, End> {
    let passphrase = loop {
        let prompt =
            format!("New passphrase, {MIN_PASSPHRASE_CHARS} characters or more (empty to stop): ");
        let Some(first) = ask_passphrase(console, &prompt)? else {
            return Ok(None);
        };
        let Some(second) = ask_passphrase(console, "The same passphrase again: ")? else {
            return Ok(None);
        };
        if first == second {
            break first;
        }
        console.say("Those were different. Please start again.");
    };
    let proposal = match propose(&passphrase) {
        Ok(proposal) => proposal,
        Err(error) => {
            console.say(explain(error));
            return Ok(None);
        }
    };
    console.say(
        "\nYour recovery key opens the chamber if you forget the passphrase.\nWrite it down:\n",
    );
    console.say(&proposal.recovery_text());
    console.say("");
    loop {
        let Some(typed) = ask_recovery(console, "Type it back (empty to stop): ")? else {
            return Ok(None);
        };
        if let Some(key) = proposal.confirm(&typed.to_text()) {
            return Ok(Some(key));
        }
        console.say("That is a different recovery key. Please type the one shown above.");
    }
}

/// Repeats until it is acceptable. `None` if nothing was typed.
fn ask_passphrase(console: &mut dyn Console, prompt: &str) -> Result<Option<Passphrase>, End> {
    loop {
        let typed = console.ask_hidden(prompt).ok_or(End::Quit)?;
        if typed.is_empty() {
            console.say("Stopped. Nothing was changed.");
            return Ok(None);
        }
        match Passphrase::new(&typed) {
            Ok(passphrase) => return Ok(Some(passphrase)),
            Err(PassphraseError::TooShort) => {
                console.say(&format!(
                    "A passphrase has at least {MIN_PASSPHRASE_CHARS} characters."
                ));
            }
            Err(PassphraseError::TooLong) => console.say("That is too long."),
            Err(PassphraseError::UnsupportedCharacter) => {
                console.say("That has a character which is not supported.");
            }
        }
    }
}

fn ask_recovery(console: &mut dyn Console, prompt: &str) -> Result<Option<RecoveryKey>, End> {
    loop {
        let typed = console.ask(prompt).ok_or(End::Quit)?;
        if typed.trim().is_empty() {
            console.say("Stopped. Nothing was changed.");
            return Ok(None);
        }
        if let Some(key) = RecoveryKey::parse(&typed) {
            return Ok(Some(key));
        }
        console.say("There is a typing mistake in that. It has eight groups of four.");
    }
}

fn backup(console: &mut dyn Console, folder: &Folder, key: &ChamberKey) {
    let number = folder.backups().len() as u32 + 1;
    let path = folder.backup(number);
    if let Err(error) = copy_new(&folder.chamber(), &path) {
        console.say(&format!("The backup could not be written: {error}"));
        return;
    }
    // A backup that was never opened is only a hope.
    match review_backup(&path, &Unlock::Key(key), chamber()) {
        Ok(_) => console.say(&format!("Backup {number} was made, and it opens.")),
        Err(_) => console.say(&format!(
            "Backup {number} does not open. Do not rely on it."
        )),
    }
}

/// Put the newest backup in the chamber's place, in a scratch copy.
fn try_old_copy(folder: &Folder, key: &ChamberKey) -> String {
    let Some(number) = folder.backups().pop() else {
        return "Make a backup first. It serves as the old copy.".into();
    };
    let scratch = folder.path().join("old-copy-test");
    let _ = std::fs::remove_dir_all(&scratch); // left by an interrupted try
    let (file, counter) = (scratch.join("chamber.db"), scratch.join("counter.txt"));
    let prepared = std::fs::create_dir(&scratch)
        .and_then(|()| copy_new(&folder.backup(number), &file))
        .and_then(|()| copy_new(&folder.counter(), &counter));
    let answer = match prepared {
        Err(error) => format!("The test could not be prepared: {error}"),
        Ok(()) => {
            let counter = FileCounter::at(&counter);
            match LiveChamber::open(&file, &Unlock::Key(key), counter, chamber()) {
                Err(LiveError::Store(StoreError::Stale)) => format!(
                    "Backup {number} was put in the chamber's place in a scratch copy.\n\
                     Refused, as it should be: the counter knows that a newer save exists.\n\
                     Your chamber was not touched."
                ),
                Ok(_) => format!(
                    "Backup {number} is still the newest save, so it was accepted.\n\
                     Add an item and try again."
                ),
                Err(error) => format!("Unexpected answer: {}", explain(error)),
            }
        }
    };
    let _ = std::fs::remove_dir_all(&scratch);
    answer
}

/// What a person typed to open a backup.
enum Secret {
    Passphrase(Passphrase),
    Recovery(RecoveryKey),
}

impl Secret {
    fn unlock(&self) -> Unlock<'_> {
        match self {
            Self::Passphrase(passphrase) => Unlock::Passphrase(passphrase),
            Self::Recovery(recovery) => Unlock::Recovery(recovery),
        }
    }
}

fn ask_secret(console: &mut dyn Console) -> Result<Option<Secret>, End> {
    let kind = console
        .ask("Passphrase (p) or recovery key (r): ")
        .ok_or(End::Quit)?;
    match kind.trim() {
        "p" => Ok(ask_passphrase(console, "Passphrase: ")?.map(Secret::Passphrase)),
        "r" => Ok(ask_recovery(console, "Recovery key: ")?.map(Secret::Recovery)),
        _ => {
            console.say("Please type p or r.");
            Ok(None)
        }
    }
}

fn restore(console: &mut dyn Console, folder: &Folder) -> Result<(), End> {
    let backups = folder.backups();
    let Some(last) = backups.last() else {
        console.say("There are no backups yet.");
        return Ok(());
    };
    let typed = console
        .ask(&format!("Which backup, 1 to {last}: "))
        .ok_or(End::Quit)?;
    let Some(number) = typed.trim().parse().ok().filter(|n| backups.contains(n)) else {
        console.say("There is no such backup.");
        return Ok(());
    };
    console.say("Use the passphrase or recovery key from when the backup was made.");
    let Some(secret) = ask_secret(console)? else {
        return Ok(());
    };
    let unlock = secret.unlock();
    let path = folder.backup(number);
    let accepted = match review_backup(&path, &unlock, chamber()) {
        Ok(found) => {
            let (mark, contents) = &found[0];
            console.say(&format!("Backup {number} holds save {}:", mark.generation));
            items::show(console, contents);
            *mark
        }
        Err(error) => {
            console.say(explain(LiveError::Store(error)));
            return Ok(());
        }
    };
    let beside = folder.beside();
    console.say(&format!(
        "It will go into a new folder, {}.",
        beside.display()
    ));
    let sure = console.ask("Type yes to restore it: ").ok_or(End::Quit)?;
    if sure.trim() != "yes" {
        console.say("Stopped. Nothing was changed.");
        return Ok(());
    }
    let new = Folder::create(&beside)?;
    let counter = FileCounter::at(&new.counter());
    match restore_backup(&path, &new.chamber(), &unlock, counter, chamber(), accepted) {
        Ok(_) => console.say(&format!(
            "Restored. To use it: vault-trial \"{}\"\nThis chamber was not changed.",
            beside.display()
        )),
        Err(error) => console.say(explain(LiveError::Store(error))),
    }
    Ok(())
}

/// What an answer means, in plain words.
fn explain(error: LiveError) -> &'static str {
    match error {
        LiveError::Store(error) => match error {
            StoreError::Unreadable => {
                "That did not open it. The passphrase or key is wrong, or the file is damaged."
            }
            StoreError::Stale => "Refused: this is an old copy. The counter knows a newer save.",
            StoreError::Unanchored => "Refused: the counter does not know this chamber.",
            StoreError::AnchorUnavailable => "The counter file is missing or damaged.",
            StoreError::Busy => "The chamber is open in another program.",
            StoreError::Moved => {
                "The chamber file was replaced while it was open. The change was not saved."
            }
            StoreError::Interrupted => {
                "It is unclear whether the change was saved. Unlock again to find out."
            }
            StoreError::LimitReached => {
                "Not saved: the counter has reached its limit. Nothing was changed."
            }
            StoreError::TryLater => {
                "Not saved: too many changes in a short time. Nothing was changed. Wait a little."
            }
            StoreError::Refused => "That could not be saved. Nothing was changed.",
            StoreError::NoMemory => "There is not enough free memory. This step needs 256 MiB.",
            StoreError::WrongChamber
            | StoreError::InvalidContents
            | StoreError::AlreadyExists
            | StoreError::BackupMismatch => "That was refused. Nothing was changed.",
        },
        LiveError::Refused(Refusal::OldPassphrase) => {
            "That passphrase was already used for this chamber. Nothing was changed."
        }
        LiveError::Refused(_) | LiveError::Edit(_) => "That was refused. Nothing was changed.",
    }
}
