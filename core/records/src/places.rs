// SPDX-License-Identifier: GPL-3.0-only
//! What sorts the items of a vault: folders, the favorites and the hidden ones.
//!
//! Each is a record of its own, and links lead from it to the items in it. A
//! chamber combines links from several devices by itself, and a version of Vault
//! that knows nothing of this shows a record with a name and loses nothing.

use crate::{Field, Problem, Record};
use goreecloud_vault_catalog::RecordKind;

/// Holds the word of a place, in a record that is one.
pub const PLACE: &str = "vault-place";

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Place {
    Folder,
    Favorites,
    /// Its items are on no list and in no search.
    Hidden,
    /// Its logins have a one-time code, which is in another chamber.
    Codes,
}

impl Place {
    const ALL: [Self; 4] = [Self::Folder, Self::Favorites, Self::Hidden, Self::Codes];

    fn word(self) -> &'static str {
        match self {
            Self::Folder => "folder",
            Self::Favorites => "favorites",
            Self::Hidden => "hidden",
            Self::Codes => "codes",
        }
    }

    /// What the record is called where a person gives it no name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Folder => "Folder",
            Self::Favorites => "Favorites",
            Self::Hidden => "Hidden items",
            Self::Codes => "With a one-time code",
        }
    }

    /// Whether something in a chamber is a place, and which.
    pub fn of(stored: RecordKind, record: &Record) -> Option<Self> {
        let mut fields = record.fields().iter();
        let mark = fields.find(|field| field.label == PLACE)?;
        let mut all = Self::ALL.into_iter();
        all.find(|place| stored == RecordKind::CustomRecord && place.word() == &**mark.text)
    }

    /// The record of a new one. It is stored as a `CustomRecord`.
    pub fn record(self, name: &str, now: u64) -> Result<Record, Problem> {
        let mark = Field {
            label: PLACE.into(),
            text: String::from(self.word()).into(),
            secret: false,
        };
        Record::new(name, vec![mark], now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_found_again_and_nothing_else_is_one() {
        for place in Place::ALL {
            let record = place.record(place.name(), 7).ok().unwrap();
            let record = Record::from_bytes(&record.to_bytes()).ok().unwrap();
            assert_eq!(Place::of(RecordKind::CustomRecord, &record), Some(place));
            assert_eq!(Place::of(RecordKind::SecureNote, &record), None);
        }
        let mark = |label: &str, text: &str| Field {
            label: label.into(),
            text: String::from(text).into(),
            secret: false,
        };
        for field in [mark(PLACE, "shelf"), mark("place", "folder")] {
            let record = Record::new("Made up", vec![field], 0).ok().unwrap();
            assert_eq!(Place::of(RecordKind::CustomRecord, &record), None);
        }
    }
}
