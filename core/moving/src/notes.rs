// SPDX-License-Identifier: GPL-3.0-only
//! What a person should know about a whole file, in as few lines as possible.

use crate::{Brought, Told, Why};

/// One thing that is good to know. Never a secret.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Note {
    pub title: String,
    pub text: String,
}

/// More names than this are not read by anybody.
const NAMES: usize = 50;

/// `Forum, Mail and Photo prints`.
pub fn listed(names: &[&str]) -> String {
    let more = names.len().saturating_sub(NAMES);
    let shown = &names[..names.len() - more];
    match (shown.split_last(), more) {
        (None, _) => String::new(),
        (Some((last, [])), 0) => (*last).to_owned(),
        (Some((last, others)), 0) => format!("{} and {last}", others.join(", ")),
        (Some(_), more) => format!("{} and {more} more", shown.join(", ")),
    }
}

/// The title and the text for `number` things with these names.
fn said(why: Why, number: usize, names: &str) -> (String, String) {
    let one = number == 1;
    let title = |single: &str, several: &str| match one {
        true => format!("1 {single}"),
        false => format!("{number} {several}"),
    };
    let text = |single: &str, several: &str| if one { single } else { several }.to_owned();
    match why {
        Why::Lost => (
            title("was not brought along", "were not brought along"),
            format!("{names}."),
        ),
        Why::Passkey => (
            title("passkey cannot come along", "passkeys cannot come along"),
            format!(
                "{names}. {}",
                text(
                    "Make a new one on its website.",
                    "Make new ones on their websites."
                )
            ),
        ),
        Why::File => (
            title(
                "thing has files that stay there",
                "things have files that stay there",
            ),
            format!("{names}. Save the files somewhere else before you delete the export."),
        ),
        Why::Archive => (
            title(
                "file is in the export and stays there",
                "files are in the export and stay there",
            ),
            text(
                "Vault cannot keep files yet. Save it somewhere else before you delete the export.",
                "Vault cannot keep files yet. Save them somewhere else before you delete the export.",
            ),
        ),
        Why::Pointer => (
            title(
                "thing pointed to another one",
                "things pointed to another one",
            ),
            format!("{names}. Vault cannot keep that yet."),
        ),
        Why::Unknown => (
            title(
                "is of a kind that Vault does not know",
                "are of a kind that Vault does not know",
            ),
            format!("{names}. Compare with the original."),
        ),
        Why::Line => (
            title(
                "line does not fit the first one",
                "lines do not fit the first one",
            ),
            format!("{names}. Compare with the original."),
        ),
        Why::Beside | Why::Extra => (
            title(
                "has more than a login of Vault holds",
                "have more than a login of Vault holds",
            ),
            match why {
                Why::Extra => text(
                    "Extra fields are kept beside it, covered.",
                    "Extra fields are kept beside them, covered.",
                ),
                _ => text(
                    "One-time codes, and what does not fit into it, are kept beside it, covered.",
                    "One-time codes, and what does not fit into them, are kept beside them, covered.",
                ),
            },
        ),
        Why::Cleaned => (
            title(
                "had signs that nobody can see",
                "had signs that nobody can see",
            ),
            format!("{names}. They were taken out of names and notes, never out of a password."),
        ),
        Why::Alias => (
            title(
                "address is forwarded by Proton",
                "addresses are forwarded by Proton",
            ),
            format!("{names}. That ends if you give up Proton."),
        ),
        Why::Trash => (
            title("in the trash stays there", "in the trash stay there"),
            text("You threw it away before.", "You threw them away before."),
        ),
        Why::Earlier => (
            title(
                "earlier password stays there",
                "earlier passwords stay there",
            ),
            text("It was replaced before.", "They were replaced before."),
        ),
    }
}

impl Brought {
    /// Whatever is lost comes first, each with its reason.
    pub fn notes(&self) -> Vec<Note> {
        let of = |why: Why| self.told.iter().filter(move |told| told.why == why);
        let lost = of(Why::Lost).map(|told| Note {
            title: format!("{} is not brought along", told.name),
            text: told.what.clone(),
        });
        let mut notes: Vec<_> = lost.take(NAMES).collect();
        let mut groups: Vec<Vec<_>> = vec![of(Why::Lost).skip(NAMES).collect()];
        for why in [
            Why::Passkey,
            Why::Archive,
            Why::File,
            Why::Pointer,
            Why::Unknown,
            Why::Line,
            Why::Beside,
            Why::Extra,
            Why::Cleaned,
            Why::Alias,
            Why::Trash,
            Why::Earlier,
        ] {
            groups.push(of(why).collect());
        }
        for group in groups.iter().filter(|group| !group.is_empty()) {
            let number = group.iter().map(|told: &&Told| told.count).sum();
            let names: Vec<_> = group.iter().map(|told| &*told.name).collect();
            let (title, text) = said(group[0].why, number, &listed(&names));
            notes.push(Note { title, text });
        }
        notes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_as_a_person_says_them() {
        assert_eq!(listed(&[]), "");
        assert_eq!(listed(&["Forum"]), "Forum");
        assert_eq!(listed(&["Forum", "Mail"]), "Forum and Mail");
        assert_eq!(listed(&["Forum", "Mail", "Bank"]), "Forum, Mail and Bank");
        assert!(listed(&["Forum"; 53]).ends_with(", Forum and 3 more"));
    }
}
