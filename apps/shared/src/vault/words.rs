// SPDX-License-Identifier: GPL-3.0-only
//! What Vault says.

use super::{Note, Tone};
use goreecloud_vault_chamber::live::LiveError;
use goreecloud_vault_chamber::store::StoreError;
use goreecloud_vault_passwords::{Field, OwnProblem, Problem};
use goreecloud_vault_records::Problem as RecordProblem;

fn note(tone: Tone, text: impl Into<String>) -> Note {
    Note {
        tone,
        text: text.into(),
    }
}

pub(super) fn plain(text: impl Into<String>) -> Note {
    note(Tone::Plain, text)
}

pub(super) fn good(text: impl Into<String>) -> Note {
    note(Tone::Good, text)
}

pub(super) fn bad(text: impl Into<String>) -> Note {
    note(Tone::Bad, text)
}

pub(super) fn count(items: usize) -> String {
    match items {
        1 => "1 item".into(),
        n => format!("{n} items"),
    }
}

/// What is wrong with a record. `name` is what a person reads for a label.
pub(super) fn record_problem(problem: &RecordProblem, name: impl Fn(&str) -> String) -> String {
    match problem {
        RecordProblem::NoName => "Give it a name first.".into(),
        RecordProblem::BadName => {
            "The name is too long, or has a character that nobody can see.".into()
        }
        RecordProblem::Hidden(label) => {
            let name = name(label);
            format!("\u{201c}{name}\u{201d} has a character that nobody can see. Remove it.")
        }
        RecordProblem::BadLabel | RecordProblem::Twice(_) => "Vault cannot store that.".into(),
        RecordProblem::TooMuch => "That is more than one item can hold.".into(),
    }
}

/// Why something did not work, and what a person can do.
pub fn explain(error: LiveError) -> &'static str {
    use StoreError::*;
    let error = match error {
        LiveError::Store(error) => error,
        LiveError::Edit(_) => return "The change was not possible. Nothing was changed.",
        LiveError::Refused(_) => {
            return "Vault did not accept that passphrase. Choose one that you did not use here before.";
        }
    };
    match error {
        Unreadable => "The vault's file is damaged, or it is not a vault.",
        WrongChamber => "This file belongs to another vault.",
        Stale => "This file is not your latest save.",
        Unanchored => "The counter here does not know this vault.",
        AnchorUnavailable => {
            "The counter does not answer, so nobody can say whether this file is your latest save. Nothing was changed."
        }
        Busy => "Another program has the vault's file open.",
        Moved => {
            "The vault's file was moved or replaced while it was open. The change was not saved."
        }
        Interrupted => "It is not certain that the change was saved. Open the vault again to see.",
        LimitReached => {
            "The counter has reached its limit. Nothing more can be saved here, but you can still open the vault."
        }
        TryLater => "Too many changes in a short time. Try again in a minute.",
        NoRoom => "The counter has no room for another vault.",
        InvalidContents => "The vault cannot hold that much. Nothing was changed.",
        AlreadyExists => "There is a vault already.",
        BackupMismatch => "That copy changed since you looked at it. Nothing was changed.",
        NoMemory => {
            "There is too little free memory to check the passphrase. Close something else and try again."
        }
        Refused => "The change could not be saved. Nothing was changed.",
    }
}

/// After these, only opening the vault again shows what is stored.
pub(crate) fn uncertain(error: LiveError) -> bool {
    use StoreError::*;
    let LiveError::Store(error) = error else {
        return false;
    };
    matches!(
        error,
        Interrupted | Moved | Stale | Unanchored | Unreadable | AnchorUnavailable
    )
}

/// `names` are those of all the fields, in their order.
pub(super) fn own_problem(problem: OwnProblem, names: &[String]) -> String {
    let name = |at: usize| format!("\u{201c}{}\u{201d}", names.get(at).map_or("", |name| name));
    match problem {
        OwnProblem::NoName(_) => "Give each of your own fields a name first.".into(),
        // The rejected name can itself contain a bidi override or other hidden text.
        // Identify the field by position instead of putting that name on the screen.
        OwnProblem::BadName(at) => format!(
            "The name of field {} is too long, or has a character that nobody can see.",
            at + 1
        ),
        OwnProblem::Twice(at) => {
            format!(
                "Two of your own fields are called {}. Rename one.",
                name(at)
            )
        }
        OwnProblem::TooLong(at) => format!("The text in {} is too long.", name(at)),
        OwnProblem::Hidden(at) => format!(
            "The text in {} has a character that nobody can see. Remove it.",
            name(at)
        ),
        OwnProblem::TooMuch => "This is more than one login can hold.".into(),
    }
}

pub(super) fn problem(problem: Problem) -> String {
    let name = |field| match field {
        Field::Name => "name",
        Field::User => "user name",
        Field::Site => "website",
        Field::Note => "note",
        Field::Password => "password",
    };
    match problem {
        Problem::Missing(field) => format!("Give it a {} first.", name(field)),
        Problem::TooLong(field) => format!("The {} is too long.", name(field)),
        Problem::Hidden(field) => {
            let name = name(field);
            format!("The {name} has a character that nobody can see. Remove it.")
        }
    }
}
