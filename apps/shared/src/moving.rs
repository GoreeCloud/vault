// SPDX-License-Identifier: GPL-3.0-only
//! What another password manager exported, between looking at it and storing it.

use crate::covered;
use crate::places::Places;
use crate::vault::uncertain;
use goreecloud_vault_catalog::RecordKind;
use goreecloud_vault_chamber::anchor::Anchor;
use goreecloud_vault_chamber::contents::{Contents, Draft, EditError, ItemId};
use goreecloud_vault_chamber::live::{LiveChamber, LiveError};
use goreecloud_vault_codes::{Code, Problem as Odd};
pub use goreecloud_vault_moving::Problem;
use goreecloud_vault_moving::{Brought, Item, Note, Why, listed, load, read};
use goreecloud_vault_passwords::{Entry, Field};
use goreecloud_vault_records::Record;
use goreecloud_vault_records::kinds::{KIND, Kind};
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
    /// One-time codes that get a lock of their own.
    pub codes: usize,
    /// Those of them that are not at their place already, as far as Vault can tell.
    pub new_codes: usize,
    pub notes: Vec<Note>,
    /// The names of the folders that new things would go into.
    pub folders: Vec<String>,
}

/// Read, and not stored yet. It holds everything that the file had.
pub struct Moving {
    brought: Brought,
    /// What becomes of each of them.
    parts: Vec<Part>,
    /// Folders with a name that Vault cannot keep.
    odd: BTreeSet<String>,
    /// The codes at their place. Empty while nobody can look.
    known: Vec<Code>,
}

#[derive(Default)]
struct Part {
    /// What is stored. `None` if it held nothing but codes.
    bytes: Option<Bytes>,
    /// The same one in the vault.
    here: Option<ItemId>,
    /// Taken out of it, for their own place.
    codes: Vec<Code>,
    /// What Vault cannot make stays in it.
    odd: Vec<Odd>,
    /// The name of its login.
    name: String,
    /// The login that it belongs to, in the same list.
    login: Option<usize>,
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

struct Here(Vec<(Bytes, RecordKind, ItemId)>);

impl Here {
    fn read(contents: &Contents) -> Self {
        let values = contents
            .items()
            .flat_map(|item| contents.values(item).map(move |value| (item, value)));
        let all = values.filter_map(|(item, value)| {
            let bytes = without_date(value.kind, &value.payload)?;
            Some((bytes, value.kind, item))
        });
        let mut all: Vec<_> = all.collect();
        all.sort_by(|a, b| a.0.cmp(&b.0));
        Self(all)
    }

    fn find(&self, kind: Kind, bytes: &[u8]) -> Option<ItemId> {
        let kind = kind.stored();
        let bytes = without_date(kind, bytes)?;
        let first = self.0.partition_point(|(other, ..)| **other < *bytes);
        let mut same = self.0[first..]
            .iter()
            .take_while(|(other, ..)| *other == bytes);
        let found = same.find(|(_, other, _)| *other == kind);
        found.map(|(.., item)| *item)
    }
}

/// An item of the file, with its codes taken out.
fn part(items: &[Item], at: usize, here: &Here) -> Part {
    let item = &items[at];
    let whole = Part {
        bytes: Some(item.bytes.clone()),
        here: here.find(item.kind, &item.bytes),
        ..Part::default()
    };
    // If all of it is here, its codes lie covered here, and Vault offers to move
    // those.
    if whole.here.is_some() || item.kind == Kind::Password {
        return whole;
    }
    let Ok(record) = Record::from_bytes(&item.bytes) else {
        return whole;
    };
    let before = at.checked_sub(1).map(|at| &items[at]);
    let login = before.filter(|login| {
        login.kind == Kind::Password && covered::beside(&item.name) == Some(&*login.name)
    });
    let entry = login.and_then(|login| Entry::from_bytes(&login.bytes).ok());
    let (name, user) = match &entry {
        Some(entry) => (entry.get(Field::Name), entry.get(Field::User)),
        None => (&*item.name, covered::user(&record)),
    };
    let Some(taken) = covered::take(&record, name, user) else {
        return whole;
    };
    let bytes = taken.rest.map(|rest| rest.to_bytes());
    Part {
        here: bytes.as_ref().and_then(|bytes| here.find(item.kind, bytes)),
        bytes,
        codes: taken.codes,
        odd: taken.odd,
        name: name.to_owned(),
        login: entry.and(at.checked_sub(1)),
    }
}

/// What is said about codes that get their own place, and about those that do not.
fn about_codes(parts: &[Part], known: usize) -> Vec<Note> {
    let mut notes = Vec::new();
    let mut note = |title: String, text: String| notes.push(Note { title, text });
    let codes: usize = parts.iter().map(|part| part.codes.len()).sum();
    let alone = parts
        .iter()
        .any(|part| part.login.is_none() && !part.codes.is_empty());
    match codes - known {
        0 => {}
        1 => note(
            "1 code gets a lock of its own".into(),
            match alone {
                true => "It goes to TOTP.".into(),
                false => "It goes to TOTP, with its login.".into(),
            },
        ),
        n => note(
            format!("{n} codes get a lock of their own"),
            match alone {
                true => "They go to TOTP.".into(),
                false => "They go to TOTP, each with its login.".into(),
            },
        ),
    }
    let odd = || parts.iter().filter(|part| !part.odd.is_empty());
    let names: Vec<_> = odd().map(|part| &*part.name).collect();
    let kind = odd().flat_map(|part| &part.odd).all(covered::is_a_kind);
    let why = match kind {
        true => "Vault cannot make this kind.",
        false => "Vault cannot read it.",
    };
    match names.len() {
        0 => {}
        1 => note(
            "1 code stays covered beside its login".into(),
            format!("{}. {why}", names[0]),
        ),
        n => note(
            format!("{n} codes stay covered beside their logins"),
            format!("{}. Vault cannot make them.", listed(&names)),
        ),
    }
    match known {
        0 => {}
        1 => note(
            "1 code is at TOTP already".into(),
            "It is not added again.".into(),
        ),
        n => note(
            format!("{n} codes are at TOTP already"),
            "They are not added again.".into(),
        ),
    }
    notes
}

impl Moving {
    /// Read a file, and compare it with what is here. Nothing is stored.
    /// One-time codes stay covered beside their logins.
    pub fn look(file: impl Read, contents: &Contents, now: u64) -> Result<Self, Problem> {
        let here = Here::read(contents);
        Self::read(file, now, |items, at| Part {
            bytes: Some(items[at].bytes.clone()),
            here: here.find(items[at].kind, &items[at].bytes),
            ..Part::default()
        })
    }

    /// The same for an app that has a place of their own for them.
    pub(crate) fn look_for_codes(
        file: impl Read,
        contents: &Contents,
        now: u64,
    ) -> Result<Self, Problem> {
        let here = Here::read(contents);
        let mut moving = Self::read(file, now, |items, at| part(items, at, &here))?;
        // What is said about a login has to fit what is left beside it.
        for part in &moving.parts {
            if part.codes.is_empty() && part.odd.is_empty() {
                continue;
            }
            let mut told = moving.brought.told.iter_mut();
            let told = told.find(|told| told.why == Why::Beside && told.name == part.name);
            let Some(told) = told.filter(|_| part.login.is_some()) else {
                continue;
            };
            let left = part.bytes.as_ref();
            let left = left.and_then(|bytes| Record::from_bytes(bytes).ok());
            let fields = left.iter().flat_map(|record| record.fields());
            let fields = fields.filter(|field| field.label != KIND).count();
            match fields > part.odd.len() {
                true => told.why = Why::Extra,
                false => told.count = 0,
            }
        }
        moving.brought.told.retain(|told| told.count > 0);
        Ok(moving)
    }

    fn read(
        file: impl Read,
        now: u64,
        part: impl Fn(&[Item], usize) -> Part,
    ) -> Result<Self, Problem> {
        let brought = read(&load(file)?, now)?;
        let parts = (0..brought.items.len()).map(|at| part(&brought.items, at));
        let parts = parts.collect();
        let folders = brought.items.iter().filter_map(|item| item.folder.as_ref());
        let odd = folders.filter(|name| Place::Folder.record(name, now).is_err());
        let odd = odd.cloned().collect();
        Ok(Self {
            brought,
            parts,
            odd,
            known: Vec::new(),
        })
    }

    /// The codes are open now, so Vault can tell which ones are there.
    pub(crate) fn compare(&mut self, known: Vec<Code>) {
        self.known = known;
    }

    fn all(&self) -> impl Iterator<Item = (&Item, &Part)> {
        self.brought.items.iter().zip(&self.parts)
    }

    fn fresh(&self) -> impl Iterator<Item = &Item> {
        let fresh = self.all();
        let fresh = fresh.filter(|(_, part)| part.bytes.is_some() && part.here.is_none());
        fresh.map(|(item, _)| item)
    }

    pub(crate) fn has_unresolved_codes(&self, contents: &Contents) -> bool {
        covered::unresolved_match(contents, self.parts.iter().flat_map(|part| &part.codes))
    }

    pub fn found(&self) -> Found {
        let stored = || self.all().filter(|(_, part)| part.bytes.is_some());
        let all = stored().count();
        let new = self.fresh().count();
        let count = |kind| stored().filter(|(item, _)| item.kind == kind).count();
        let codes = || self.parts.iter().flat_map(|part| &part.codes);
        let known = codes().filter(|code| self.known.iter().any(|there| there.same_as(code)));
        let (codes, known) = (codes().count(), known.count());
        let kinds = Kind::ALL.iter().map(|&kind| (kind, count(kind)));
        let mut notes = about_codes(&self.parts, known);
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
            all: all + codes,
            new: new + codes - known,
            codes,
            new_codes: codes - known,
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
        self.store_with(live, folders, now, |_, _| Ok(()))
    }

    /// The same, with the codes in a chamber of their own. They are stored there
    /// first, so that they are never in the file of the passwords, and nothing is
    /// lost if it stops in between. Says how many things and codes there are.
    pub(crate) fn store_both<A: Anchor>(
        &self,
        live: &mut LiveChamber<A>,
        other: &mut LiveChamber<A>,
        folders: bool,
        now: u64,
    ) -> Result<(usize, usize), LiveError> {
        let (mut new, mut failed) = (Vec::new(), None);
        let done = self.store_with(live, folders, now, |contents, ids| {
            let codes = self.parts.iter().flat_map(|part| {
                let login = part.login.and_then(|at| ids[at]);
                part.codes.iter().map(move |code| (code.clone(), login))
            });
            let is_login = |item| contents.values(item).next().is_some();
            match covered::store(other, codes.collect(), is_login, now) {
                Ok(stored) => {
                    new = stored;
                    Ok(())
                }
                Err(why) => {
                    failed = Some(why);
                    Err(EditError::UnknownItem) // only to stop here
                }
            }
        });
        match (done, failed) {
            (Ok(count), _) => Ok((count, new.len())),
            (Err(_), Some(why)) => Err(why),
            (Err(why), None) => {
                // Nothing was stored, unless nobody knows. Then they have to stay.
                if !uncertain(why) && !new.is_empty() {
                    let mut new = new.into_iter();
                    other.change(|draft| new.try_for_each(|item| draft.retire_record(item)))?;
                }
                Err(why)
            }
        }
    }

    /// `last` gets what the vault will hold, and where each item of the file is.
    fn store_with<A: Anchor>(
        &self,
        live: &mut LiveChamber<A>,
        folders: bool,
        now: u64,
        last: impl FnOnce(&Contents, &[Option<ItemId>]) -> Result<(), EditError>,
    ) -> Result<usize, LiveError> {
        let places = Places::read(live.contents());
        let there = places.all(Place::Folder).into_iter();
        let mut known: BTreeMap<String, ItemId> = BTreeMap::new();
        for (id, name) in there {
            known.entry(name.to_lowercase()).or_insert(id);
        }
        let mut favorites = places.all(Place::Favorites).first().map(|(id, _)| *id);
        live.change(|draft| {
            let mut ids = Vec::new();
            for (item, part) in self.all() {
                let (Some(bytes), None) = (&part.bytes, part.here) else {
                    ids.push(part.here);
                    continue;
                };
                let id = draft.add_record(item.kind.stored(), bytes.clone())?;
                ids.push(Some(id));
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
            last(draft.contents(), &ids)?;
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
