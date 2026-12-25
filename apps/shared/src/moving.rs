// SPDX-License-Identifier: GPL-3.0-only
//! What another password manager exported, between looking at it and storing it.

use crate::places::Places;
use goreecloud_vault_catalog::RecordKind;
use goreecloud_vault_chamber::anchor::Anchor;
use goreecloud_vault_chamber::contents::{Contents, Draft, EditError, ItemId};
use goreecloud_vault_chamber::live::{LiveChamber, LiveError};
pub use goreecloud_vault_moving::Problem;
use goreecloud_vault_moving::{Brought, Note, listed, load, read};
use goreecloud_vault_passwords::Entry;
use goreecloud_vault_records::Record;
use goreecloud_vault_records::kinds::Kind;
use goreecloud_vault_records::places::Place;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use zeroize::Zeroizing;

type Bytes = Zeroizing<Vec<u8>>;

/// What a person sees before they agree. Never a secret.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Found {
    /// Who made the file.
    pub from: String,
    pub all: usize,
    /// Without those that are here already.
    pub new: usize,
    pub kinds: Vec<(Kind, usize)>,
    pub notes: Vec<Note>,
    /// The names of the folders that new things would go into.
    pub folders: Vec<String>,
}

/// Read, and not stored yet. It holds everything that the file had.
pub struct Moving {
    brought: Brought,
    /// Whether each of them is here already.
    here: Vec<bool>,
    /// Folders with a name that Vault cannot keep.
    odd: BTreeSet<String>,
}

/// The same item with another date is still the same item.
fn without_date(kind: RecordKind, bytes: &[u8]) -> Option<Bytes> {
    if kind == RecordKind::Password {
        let mut entry = Entry::from_bytes(bytes).ok()?;
        entry.changed = 0;
        return Some(entry.to_bytes());
    }
    let mut record = Record::from_bytes(bytes).ok()?;
    record.changed = 0;
    Some(record.to_bytes())
}

fn everything(contents: &Contents) -> Vec<(RecordKind, Bytes)> {
    let values = contents.items().flat_map(|item| contents.values(item));
    let bytes = values.filter_map(|value| {
        let bytes = without_date(value.kind, &value.payload)?;
        Some((value.kind, bytes))
    });
    let mut all: Vec<_> = bytes.collect();
    all.sort_by(|a, b| a.1.cmp(&b.1));
    all
}

impl Moving {
    /// Read a file, and compare it with what is here. Nothing is stored.
    pub fn look(file: impl Read, contents: &Contents, now: u64) -> Result<Self, Problem> {
        let brought = read(&load(file)?, now)?;
        let all = everything(contents);
        let is_here = |kind: Kind, bytes: &[u8]| {
            let Some(bytes) = without_date(kind.stored(), bytes) else {
                return false;
            };
            let first = all.partition_point(|(_, other)| **other < *bytes);
            let mut same = all[first..].iter().take_while(|(_, other)| *other == bytes);
            same.any(|(other, _)| *other == kind.stored())
        };
        let items = brought.items.iter();
        let here = items.map(|item| is_here(item.kind, &item.bytes)).collect();
        let folders = brought.items.iter().filter_map(|item| item.folder.as_ref());
        let odd = folders.filter(|name| Place::Folder.record(name, now).is_err());
        let odd = odd.cloned().collect();
        Ok(Self { brought, here, odd })
    }

    fn fresh(&self) -> impl Iterator<Item = &goreecloud_vault_moving::Item> {
        let items = self.brought.items.iter().zip(&self.here);
        items.filter(|(_, here)| !**here).map(|(item, _)| item)
    }

    pub fn found(&self) -> Found {
        let all = self.brought.items.len();
        let new = self.fresh().count();
        let count = |kind| {
            let items = self.brought.items.iter();
            items.filter(|item| item.kind == kind).count()
        };
        let kinds = Kind::ALL.iter().map(|&kind| (kind, count(kind)));
        let mut notes = Vec::new();
        if new < all {
            notes.push(Note {
                title: match all - new {
                    1 => "1 is here already".into(),
                    same => format!("{same} are here already"),
                },
                text: match all - new {
                    1 => "It is the same in every field, so it is not added again.".into(),
                    _ => "They are the same in every field, so they are not added again.".into(),
                },
            });
        }
        notes.extend(self.brought.notes());
        if !self.odd.is_empty() {
            let names: Vec<_> = self.odd.iter().map(|name| &**name).collect();
            notes.push(Note {
                title: match names.len() {
                    1 => "1 folder has a name that Vault cannot keep".into(),
                    many => format!("{many} folders have names that Vault cannot keep"),
                },
                text: format!("{}. What is in there comes along.", listed(&names)),
            });
        }
        let folders = self.fresh().filter_map(|item| item.folder.clone());
        let folders: BTreeSet<_> = folders.filter(|name| !self.odd.contains(name)).collect();
        Found {
            from: self.brought.from.into(),
            all,
            new,
            kinds: kinds.filter(|(_, count)| *count > 0).collect(),
            notes,
            folders: folders.into_iter().collect(),
        }
    }

    /// Store everything that is new in one step, or nothing at all. Says how
    /// many there are.
    pub fn store<A: Anchor>(
        &self,
        live: &mut LiveChamber<A>,
        folders: bool,
        now: u64,
    ) -> Result<usize, LiveError> {
        let places = Places::read(live.contents());
        let there = places.all(Place::Folder).into_iter();
        let mut known: BTreeMap<String, ItemId> = BTreeMap::new();
        for (id, name) in there {
            known.entry(name.to_lowercase()).or_insert(id);
        }
        let mut favorites = places.all(Place::Favorites).first().map(|(id, _)| *id);
        live.change(|draft| {
            for item in self.fresh() {
                let id = draft.add_record(item.kind.stored(), item.bytes.clone())?;
                let folder = item.folder.as_ref().filter(|_| folders);
                if let Some(name) = folder.filter(|name| !self.odd.contains(*name)) {
                    let place = match known.get(&name.to_lowercase()) {
                        Some(&place) => place,
                        None => make(draft, Place::Folder, name, now)?,
                    };
                    known.insert(name.to_lowercase(), place);
                    draft.link(place, id)?;
                }
                if item.favorite {
                    let place = match favorites {
                        Some(place) => place,
                        None => make(draft, Place::Favorites, Place::Favorites.name(), now)?,
                    };
                    favorites = Some(place);
                    draft.link(place, id)?;
                }
            }
            Ok(self.fresh().count())
        })
    }
}

fn make(draft: &mut Draft, place: Place, name: &str, now: u64) -> Result<ItemId, EditError> {
    // Names that cannot be kept were taken out before.
    let record = place.record(name, now);
    let record = record.map_err(|_| EditError::PayloadTooLarge)?;
    draft.add_record(RecordKind::CustomRecord, record.to_bytes())
}
