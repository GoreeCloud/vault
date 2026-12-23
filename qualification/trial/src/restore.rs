// SPDX-License-Identifier: GPL-3.0-only
//! Restoring a chamber from a copy, also when the counter was lost and nothing
//! else can say which copy is the newest.
//!
//! The person sees every copy that opens, how old it is and how it stands to
//! the others, looks into as many as they like, and picks one.

use crate::counter::FileCounter;
use crate::folder::Folder;
use crate::seen::{self, Time};
use crate::{Console, End, Secret, ask_secret, chamber, explain, items, open};
use goreecloud_vault_chamber::anchor::Anchor;
use goreecloud_vault_chamber::live::LiveError;
use goreecloud_vault_chamber::review::{Compared, Replaced, Reviewed};
use goreecloud_vault_chamber::store::{StoreError, check, restore_backup, review_backup};
use goreecloud_vault_chamber::unlock::Unlock;
use std::path::PathBuf;

const LOST: &str = "
The counter does not know this chamber, so nothing can say for you which copy is
the newest. Your items are not lost: look at the copies and choose one.
If another of your devices shares this chamber, exchange copies with it
afterwards. That brings back everything the other device still has.";

const LOOK: &str = "
Look for something that you changed recently. If it is missing here, look at the
other copies first. If somebody else may have been at this computer, be wary of
a copy that lacks a recent change.";

const ANOTHER: &str = "Number of a copy to look at (t for another passphrase, empty to stop): ";

const LOSE: &str = "
This makes the program forget which save is the newest, as if the security chip
of this computer was cleared. The chamber file and the backups stay as they are.";

/// One of the files to restore from.
struct Source {
    name: String,
    path: PathBuf,
}

/// One save in one of them. A file can hold two.
struct Copy {
    source: usize,
    save: Reviewed,
}

/// Put an empty counter in the place of the present one.
pub fn lose_counter(console: &mut dyn Console, folder: &Folder) -> Result<(), End> {
    console.say(LOSE);
    let sure = console
        .ask("Type yes to lose the counter: ")
        .ok_or(End::Quit)?;
    if sure.trim() != "yes" {
        console.say("Stopped. Nothing was changed.");
        return Ok(());
    }
    match FileCounter::at(&folder.counter()).lose() {
        Ok(()) => console.say(
            "The counter is lost, and a new empty one is in its place. Now try to unlock\n\
             the chamber.",
        ),
        Err(error) => console.say(&format!("The counter could not be replaced: {error}")),
    }
    Ok(())
}

pub fn run(console: &mut dyn Console, folder: &Folder, time: &Time) -> Result<(), End> {
    let counter = FileCounter::at(&folder.counter());
    let state = check(&folder.chamber(), &counter, chamber());
    let sources = sources(folder, state.is_ok());
    if sources.is_empty() {
        console.say("There are no copies to restore from yet.");
        return Ok(());
    }
    if state == Err(StoreError::Unanchored) {
        console.say(LOST);
    }
    console.say("\nUse the passphrase or recovery key from when the copy was made.");
    let Some(secret) = ask_secret(console)? else {
        return Ok(());
    };
    let mut copies = Vec::new();
    look_through(console, &sources, &secret, &mut copies);
    list(console, &sources, &copies, &counter, time);
    loop {
        let typed = console.ask(ANOTHER).ok_or(End::Quit)?;
        match typed.trim() {
            "" => {
                console.say("Stopped. Nothing was changed.");
                return Ok(());
            }
            "t" => {
                if let Some(secret) = ask_secret(console)? {
                    look_through(console, &sources, &secret, &mut copies);
                    list(console, &sources, &copies, &counter, time);
                }
            }
            number => {
                let number = number.parse::<usize>().ok();
                let index = number.and_then(|number| number.checked_sub(1));
                let Some(index) = index.filter(|&index| index < copies.len()) else {
                    console.say("There is no such copy.");
                    continue;
                };
                show(console, &sources, &copies, index, &counter, time);
                if agreed(console, folder)? {
                    let copy = &copies[index];
                    let path = &sources[copy.source].path;
                    return restore(console, folder, path, &copy.save, time);
                }
            }
        }
    }
}

/// The chamber's own file is a copy like any other once it cannot be used. It
/// comes first, then the newest backup.
fn sources(folder: &Folder, usable: bool) -> Vec<Source> {
    let own = folder.chamber();
    let own = (!usable && own.exists()).then(|| Source {
        name: "This chamber's own file".into(),
        path: own,
    });
    let backups = folder.backups().into_iter().rev().map(|number| Source {
        name: format!("Backup {number}"),
        path: folder.backup(number),
    });
    own.into_iter().chain(backups).collect()
}

/// Open what this secret opens, and add it to the copies known so far.
fn look_through(
    console: &mut dyn Console,
    sources: &[Source],
    secret: &Secret,
    copies: &mut Vec<Copy>,
) {
    console.say("Opening the copies. That can take a moment.");
    let mut opened: Vec<Copy> = Vec::new();
    for (source, Source { name, path }) in sources.iter().enumerate() {
        // Checking a passphrase is slow on purpose, so use what it gave before.
        let known = opened.iter().find_map(|copy| {
            let unlock = Unlock::Key(copy.save.key());
            review_backup(path, &unlock, chamber()).ok()
        });
        let found = match known {
            Some(found) => Ok(found),
            None => review_backup(path, &secret.unlock(), chamber()),
        };
        match found {
            Ok(found) => opened.extend(found.into_iter().map(|save| Copy { source, save })),
            Err(_) if copies.iter().any(|copy| copy.source == source) => {}
            Err(StoreError::Unreadable) => console.say(&format!(
                "{name} did not open with that. It was made with another passphrase, or it\n\
                 is damaged."
            )),
            Err(error) => {
                let why = explain(LiveError::Store(error));
                console.say(&format!("{name} was left out. {why}"));
            }
        }
    }
    let new = |copy: &Copy| {
        let same =
            |known: &Copy| (known.source, known.save.mark()) == (copy.source, copy.save.mark());
        !copies.iter().any(same)
    };
    let new: Vec<_> = opened.into_iter().filter(new).collect();
    copies.extend(new);
    // Stable: the two saves of one file stay in their order.
    copies.sort_by_key(|copy| copy.source);
}

fn list(
    console: &mut dyn Console,
    sources: &[Source],
    copies: &[Copy],
    counter: &FileCounter,
    time: &Time,
) {
    if copies.is_empty() {
        return;
    }
    let dates = copies.iter().filter_map(|copy| copy.save.last_saved());
    time.not_before(dates.map(|seen| seen.at).max().unwrap_or(0));
    console.say("\nThese copies open:");
    for (index, copy) in copies.iter().enumerate() {
        let (save, name) = (&copy.save, &sources[copy.source].name);
        let items = match save.contents().items().len() {
            1 => "1 item".into(),
            count => format!("{count} items"),
        };
        let when = match save.last_saved() {
            Some(seen) => seen::when(seen.at, time.now()),
            None => "at a time that it does not say".into(),
        };
        console.say(&format!(
            "\n  {}  {name}: {items}, last saved {when}",
            index + 1
        ));
        for note in notes(copies, index, counter) {
            console.say(&format!("     {note}"));
        }
    }
    let opened = |source| copies.iter().any(|copy| copy.source == source);
    if !(0..sources.len()).all(opened) {
        console.say(
            "\nNot every file opened, and one of the others may be newer. If you had another\n\
             passphrase since, type t to use it too.",
        );
    }
    console.say("");
}

/// What sets a copy apart, with the important word first.
fn notes(copies: &[Copy], index: usize, counter: &FileCounter) -> Vec<String> {
    let mut notes = Vec::new();
    let save = &copies[index].save;
    let mark = save.mark();
    match counter.read(&save.store()) {
        Ok(Some(now)) if now == mark => {
            notes.push("NEWEST: the counter names exactly this save.".into());
        }
        Ok(Some(now)) => match now.generation.saturating_sub(mark.generation) {
            0 => {}
            1 => notes.push("OLD: the counter knows 1 later save.".into()),
            later => notes.push(format!("OLD: the counter knows {later} later saves.")),
        },
        _ => {}
    }
    let replaced = |by| {
        let mut others = copies.iter();
        others.any(|other| save.replaced_in(&other.save) == Some(by))
    };
    if replaced(Replaced::LostDevice) {
        notes.push(
            "BEFORE THE LOSS: made before you reported a lost device. That device can\n     \
             open a chamber restored from it. Report the loss again if you use it."
                .into(),
        );
    } else if replaced(Replaced::Changed) {
        notes.push("BEFORE THE NEW PASSPHRASE: only the earlier one opens it.".into());
    }
    let against = |other: usize| save.compared_with(&copies[other].save);
    let all = || (0..copies.len()).filter(|&other| other != index);
    // Of several newer ones, name one that nothing here is newer than.
    let is_last = |&other: &usize| {
        let other = &copies[other].save;
        let mut rest = copies.iter();
        !rest.any(|copy| copy.save.compared_with(other) == Compared::Newer)
    };
    let mut newer = all().filter(|&other| against(other) == Compared::Older);
    if let Some(other) = newer.find(is_last) {
        notes.push(format!(
            "OLDER than number {}, which has all of its changes and more.",
            other + 1
        ));
    } else {
        for other in all().filter(is_last) {
            if against(other) == Compared::Each {
                notes.push(format!(
                    "DIFFERENT from number {}: each has changes that the other lacks.",
                    other + 1
                ));
            }
        }
    }
    if let Some(other) = (0..index).find(|&other| against(other) == Compared::Same) {
        notes.push(format!("The same changes as number {}.", other + 1));
    }
    if notes.is_empty() && copies.len() > 1 {
        notes.push("No copy here has changes that this one lacks.".into());
    }
    notes
}

fn show(
    console: &mut dyn Console,
    sources: &[Source],
    copies: &[Copy],
    index: usize,
    counter: &FileCounter,
    time: &Time,
) {
    let save = &copies[index].save;
    let name = &sources[copies[index].source].name;
    console.say(&format!("\n{name} holds save {}:", save.mark().generation));
    items::show(console, save.contents());
    let devices = save.devices();
    if !devices.is_empty() {
        console.say("When it was made, these devices shared the chamber:");
    }
    for seen in devices {
        let (name, when) = (seen.name.as_str(), seen::when(seen.at, time.now()));
        console.say(&format!("  {name}, last saved {when}"));
    }
    for note in notes(copies, index, counter) {
        console.say(&note);
    }
    if counter.read(&save.store()) == Ok(None) {
        console.say(LOOK);
    }
}

fn agreed(console: &mut dyn Console, folder: &Folder) -> Result<bool, End> {
    console.say(&format!(
        "\nIt will go into a new folder, {}.\n\
         The copy stays as it is.",
        folder.beside().display()
    ));
    let sure = console
        .ask("Type yes to restore it (empty to go back): ")
        .ok_or(End::Quit)?;
    let agreed = sure.trim() == "yes";
    if !agreed {
        console.say("Not restored. You can look at another copy.");
    }
    Ok(agreed)
}

fn restore(
    console: &mut dyn Console,
    folder: &Folder,
    path: &std::path::Path,
    save: &Reviewed,
    time: &Time,
) -> Result<(), End> {
    let unlock = Unlock::Key(save.key());
    let beside = folder.beside();
    let new = Folder::create(&beside)?;
    let counter = FileCounter::at(&new.counter());
    let restored = restore_backup(
        path,
        &new.chamber(),
        &unlock,
        counter,
        chamber(),
        save.mark(),
    );
    if let Err(error) = restored.map(drop) {
        console.say(explain(LiveError::Store(error)));
        return Ok(());
    }
    // A store that no counter knows can never save again. Without this the list
    // of devices would show this computer twice.
    if FileCounter::at(&folder.counter()).read(&save.store()) == Ok(None) {
        let taken_off =
            open(&new, &unlock, time).and_then(|mut live| live.take_place_of(save.store()));
        if let Err(error) = taken_off {
            console.say(explain(error));
        }
    }
    console.say(&format!(
        "Restored. To use it: vault-trial \"{}\"\n\
         It opens with the passphrase from when the copy was made. Nothing in this\n\
         folder was changed.",
        beside.display()
    ));
    Ok(())
}
