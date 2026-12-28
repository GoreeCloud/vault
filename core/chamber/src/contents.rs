// SPDX-License-Identifier: GPL-3.0-only
//! What one chamber holds, and how two copies of it are combined.
//!
//! Every save has a random label, and a chamber lists the labels of all saves
//! it includes. That list tells a change that a device has not heard of from
//! one that it has already replaced, so any two copies can be combined, in any
//! order, and an old copy adds nothing. No device numbers its own saves, so a
//! device that was put back to an earlier state cannot reuse a number. The
//! rules are explained in `docs/SHARED-CHAMBERS.md`.
//!
//! Nothing here authorizes a caller or proves where a copy came from.

use goreecloud_vault_catalog::RecordKind;
use goreecloud_vault_catalog::reference_review::CredentialReference;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use zeroize::Zeroizing;

pub const MAX_RECORDS: usize = 1 << 16;
/// For each of the lists of saves, links and names.
pub const MAX_ITEMS: usize = 1 << 20;
pub const MAX_PAYLOAD: usize = 1 << 16;

/// Random, never reused, and only readable inside a sealed chamber. It is not
/// the label on the outside of a sealed value.
#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub struct SaveLabel(pub(crate) [u8; 16]);

impl SaveLabel {
    pub(crate) fn random() -> Result<Self, NoRandomness> {
        let mut label = [0; 16];
        getrandom::fill(&mut label).map_err(|_| NoRandomness)?;
        Ok(Self(label))
    }
}

impl fmt::Debug for SaveLabel {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("SaveLabel(hidden)")
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NoRandomness;

/// Named after the save that added it, so two devices never pick the same one.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct ItemId {
    pub(crate) save: SaveLabel,
    pub(crate) index: u32,
}

impl ItemId {
    /// To name an item from outside of its chamber. As secret as a save label.
    pub fn to_bytes(self) -> [u8; 24] {
        let mut bytes = [0; 24];
        bytes[..16].copy_from_slice(&self.save.0);
        bytes[16..].copy_from_slice(&u64::from(self.index).to_be_bytes());
        bytes
    }

    /// Whether there is such an item is another question.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let (save, index) = bytes.split_first_chunk::<16>()?;
        let index = u64::from_be_bytes(index.try_into().ok()?);
        Some(Self {
            save: SaveLabel(*save),
            index: index.try_into().ok()?,
        })
    }
}

/// One value of an item. No `Debug`: the payload would be printed.
#[derive(Clone, Eq, PartialEq)]
pub struct Value {
    pub kind: RecordKind,
    pub payload: Zeroizing<Vec<u8>>,
    /// A lost device may have it. The real password should be changed.
    pub exposed: bool,
}

impl Value {
    fn same_content(&self, other: &Self) -> bool {
        self.kind == other.kind && self.payload == other.payload
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EditError {
    UnknownItem,
    PayloadTooLarge,
    /// Not a canonical `vault://chamber/record` text.
    MalformedReference,
    /// Every name in a chamber starts with the same chamber name.
    OtherChamberName,
    /// A name is never given twice, not even after it was retired.
    NameUsed,
    UnknownName,
    AlreadyRetired,
    SelfLink,
    AlreadyLinked,
    NotLinked,
    NoRandomness,
    /// Not on the list of devices, or this very device.
    UnknownDevice,
}

/// Two copies disagree about what one save wrote. Labels are unique, so one of
/// them is wrong. Neither is accepted.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Contradiction;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Named {
    Item(ItemId),
    Unknown,
    /// Retired, or its item was removed.
    Retired,
    /// Two devices gave the name to different items. It is never guessed which.
    Disputed,
}

pub(crate) type Values = BTreeMap<SaveLabel, Value>;
pub(crate) type Link = (ItemId, ItemId);

#[derive(Clone, Default, Eq, PartialEq)]
pub struct Contents {
    pub(crate) saves: BTreeSet<SaveLabel>,
    /// Never an empty list. More than one value is a conflict.
    pub(crate) items: BTreeMap<ItemId, Values>,
    /// The saves that made each link. Its items may be missing: another device
    /// can remove an item while this one links it.
    pub(crate) links: BTreeMap<Link, BTreeSet<SaveLabel>>,
    /// Every item a name was ever given to, and whether it was retired there.
    pub(crate) names: BTreeMap<String, BTreeMap<ItemId, bool>>,
}

fn pair(a: ItemId, b: ItemId) -> Link {
    (a.min(b), a.max(b))
}

/// Everything up to and including the last slash.
fn chamber_part(name: &str) -> &str {
    &name[..=name.rfind('/').unwrap_or(0)]
}

/// Labels for values that are brought in from elsewhere. One label can stand
/// for one value of each item, so few are needed.
#[derive(Default)]
struct Fresh(Vec<SaveLabel>);

impl Fresh {
    /// The first of them that `values` does not use yet.
    fn unused(&mut self, values: &Values) -> Result<SaveLabel, NoRandomness> {
        match self.0.iter().find(|label| !values.contains_key(label)) {
            Some(&label) => Ok(label),
            None => {
                let label = SaveLabel::random()?;
                self.0.push(label);
                Ok(label)
            }
        }
    }
}

impl Contents {
    /// Start a save. `None` if the label was used before.
    pub(crate) fn begin(&self, save: SaveLabel) -> Option<Draft> {
        let mut next = self.clone();
        next.saves.insert(save).then_some(Draft {
            next,
            save,
            added: 0,
        })
    }

    /// The next state after one save with these edits, and what they returned.
    /// If one edit is refused, all are.
    pub fn edit<T>(
        &self,
        edit: impl FnOnce(&mut Draft) -> Result<T, EditError>,
    ) -> Result<(Self, T), EditError> {
        let label = SaveLabel::random().map_err(|_| EditError::NoRandomness)?;
        // A label can only be in use already if the random numbers are broken.
        let mut draft = self.begin(label).ok_or(EditError::NoRandomness)?;
        let outcome = edit(&mut draft)?;
        Ok((draft.next, outcome))
    }

    /// Everything both copies know. The order of combining never matters.
    pub fn combine(&self, other: &Self) -> Result<Self, Contradiction> {
        // A copy that knows a save but no longer has what it wrote has replaced
        // or removed it, and knew what it was doing.
        let news = |save: &SaveLabel, from: &Self| !from.saves.contains(save);
        let mut items = BTreeMap::new();
        for id in self.items.keys().chain(other.items.keys()) {
            let none = Values::new();
            let mine = self.items.get(id).unwrap_or(&none);
            let theirs = other.items.get(id).unwrap_or(&none);
            let mut values = Values::new();
            for (save, value) in mine {
                match theirs.get(save) {
                    Some(same) if !same.same_content(value) => return Err(Contradiction),
                    None if !news(save, other) => {}
                    same => {
                        let mut value = value.clone();
                        value.exposed |= same.is_some_and(|same| same.exposed);
                        values.insert(*save, value);
                    }
                }
            }
            for (save, value) in theirs.iter().filter(|(save, _)| news(save, self)) {
                values.insert(*save, value.clone());
            }
            if !values.is_empty() {
                items.insert(*id, values);
            }
        }
        let mut links = BTreeMap::new();
        for link in self.links.keys().chain(other.links.keys()) {
            let none = BTreeSet::new();
            let mine = self.links.get(link).unwrap_or(&none);
            let theirs = other.links.get(link).unwrap_or(&none);
            let kept = mine
                .iter()
                .filter(|save| theirs.contains(save) || news(save, other));
            let added = theirs.iter().filter(|save| news(save, self));
            let saves: BTreeSet<_> = kept.chain(added).copied().collect();
            if !saves.is_empty() {
                links.insert(*link, saves);
            }
        }
        let mut names = self.names.clone();
        for (name, given) in &other.names {
            let known = names.entry(name.clone()).or_default();
            for (item, retired) in given {
                *known.entry(*item).or_default() |= retired;
            }
        }
        Ok(Self {
            saves: self.saves.union(&other.saves).copied().collect(),
            items,
            links,
            names,
        })
    }

    /// Add the values that `old` has and this copy has not heard of, and
    /// nothing else.
    ///
    /// For changes made under a key that a lost device also had. Whoever found
    /// it could have made some of them, so they may add values, which a person
    /// will see as conflicts, but never replace, remove, link or name anything.
    /// Its list of saves is not believed, and its labels are not taken over:
    /// two devices may have been told different things about the same save.
    pub fn add_only(&self, old: &Self) -> Result<Self, NoRandomness> {
        let mut next = self.clone();
        let mut fresh = Fresh::default();
        for (id, values) in &old.items {
            let known = next.items.entry(*id).or_default();
            for (save, value) in values {
                if let Some(same) = known.values_mut().find(|v| v.same_content(value)) {
                    same.exposed = true;
                } else if known.contains_key(save) || !self.saves.contains(save) {
                    let exposed = Value {
                        exposed: true,
                        ..value.clone()
                    };
                    known.insert(fresh.unused(known)?, exposed);
                }
            }
        }
        next.items.retain(|_, values| !values.is_empty());
        next.saves.extend(fresh.0);
        Ok(next)
    }

    /// Everything that either copy has, whatever the other says about it.
    ///
    /// For two copies that a thief may both have changed before the loss was
    /// reported. Neither is trusted when it says that something was replaced,
    /// removed or retired. A person may see a value again that was replaced on
    /// purpose, which is better than losing one.
    pub fn keep_both(&self, other: &Self) -> Result<Self, NoRandomness> {
        let mut next = self.clone();
        let mut fresh = Fresh::default();
        for (id, values) in &other.items {
            let known = next.items.entry(*id).or_default();
            for (save, value) in values {
                match known.get_mut(save) {
                    Some(same) if same.same_content(value) => same.exposed |= value.exposed,
                    Some(_) => {
                        known.insert(fresh.unused(known)?, value.clone());
                    }
                    None => {
                        known.insert(*save, value.clone());
                        next.saves.insert(*save);
                    }
                }
            }
        }
        for (link, saves) in &other.links {
            next.links.entry(*link).or_default().extend(saves);
            next.saves.extend(saves);
        }
        for (name, given) in &other.names {
            let known = next.names.entry(name.clone()).or_default();
            for (item, retired) in given {
                *known.entry(*item).or_insert(*retired) &= retired;
            }
        }
        next.saves.extend(fresh.0);
        Ok(next)
    }

    /// Mark every present value as known to a lost device.
    pub fn mark_exposed(&mut self) {
        let values = self.items.values_mut().flat_map(BTreeMap::values_mut);
        values.for_each(|value| value.exposed = true);
    }

    /// Items whose password should be changed where it is used.
    pub fn to_change(&self) -> impl Iterator<Item = ItemId> + '_ {
        let exposed = |values: &Values| values.values().any(|v| v.exposed);
        let items = self.items.iter().filter(move |(_, v)| exposed(v));
        items.map(|(&id, _)| id)
    }

    /// Whether this copy already includes everything in `other`.
    pub fn includes(&self, other: &Self) -> bool {
        self.saves.is_superset(&other.saves)
    }

    pub fn items(&self) -> impl ExactSizeIterator<Item = ItemId> + '_ {
        self.items.keys().copied()
    }

    /// Every current value. More than one means that a person must choose.
    pub fn values(&self, item: ItemId) -> impl Iterator<Item = &Value> + '_ {
        self.items.get(&item).into_iter().flat_map(Values::values)
    }

    pub fn conflicts(&self) -> impl Iterator<Item = ItemId> + '_ {
        let several = self.items.iter().filter(|(_, values)| values.len() > 1);
        several.map(|(&id, _)| id)
    }

    /// Linked items, the lower one first. A link counts while both are present.
    pub fn links(&self) -> impl Iterator<Item = (ItemId, ItemId)> + '_ {
        let present = |(a, b): &Link| self.items.contains_key(a) && self.items.contains_key(b);
        self.links.keys().copied().filter(present)
    }

    /// Every name ever given, with what it stands for now.
    pub fn names(&self) -> impl ExactSizeIterator<Item = (&str, Named)> + '_ {
        self.names.keys().map(|name| (&**name, self.named(name)))
    }

    /// What a name stands for. Worked out when asked, because an item can be
    /// removed on one device while another device names or changes it.
    pub fn named(&self, name: &str) -> Named {
        let Some(given) = self.names.get(name) else {
            return Named::Unknown;
        };
        let mut given = given.iter();
        match (given.next(), given.next()) {
            (Some((item, false)), None) if self.items.contains_key(item) => Named::Item(*item),
            (Some(_), None) => Named::Retired,
            _ => Named::Disputed,
        }
    }

    /// Whether this is a state that a chamber can have.
    pub(crate) fn is_sound(&self) -> bool {
        let known = |save: &SaveLabel| self.saves.contains(save);
        self.items.len() <= MAX_RECORDS
            && [self.saves.len(), self.links.len(), self.names.len()]
                .iter()
                .all(|&len| len <= MAX_ITEMS)
            && self.items.values().all(|values| {
                !values.is_empty()
                    && values.keys().all(known)
                    && values.values().all(|v| v.payload.len() <= MAX_PAYLOAD)
            })
            && self
                .links
                .iter()
                .all(|((a, b), saves)| a < b && !saves.is_empty() && saves.iter().all(known))
            && self
                .names
                .iter()
                .all(|(name, given)| CredentialReference::parse(name).is_ok() && !given.is_empty())
    }
}

/// The next state while it is being edited. Dropping it changes nothing.
pub struct Draft {
    next: Contents,
    save: SaveLabel,
    added: u32,
}

impl Draft {
    /// How the chamber would look with the edits made so far.
    pub fn contents(&self) -> &Contents {
        &self.next
    }

    #[cfg(test)]
    pub(crate) fn finish(self) -> Contents {
        self.next
    }

    pub fn add_record(
        &mut self,
        kind: RecordKind,
        payload: Zeroizing<Vec<u8>>,
    ) -> Result<ItemId, EditError> {
        if payload.len() > MAX_PAYLOAD {
            return Err(EditError::PayloadTooLarge);
        }
        let id = ItemId {
            save: self.save,
            index: self.added,
        };
        self.added += 1;
        let value = Value {
            kind,
            payload,
            exposed: false,
        };
        self.next
            .items
            .insert(id, BTreeMap::from([(self.save, value)]));
        Ok(id)
    }

    /// Replace every value of the item that is known here. With one of the
    /// present payloads, this is how a person settles a conflict.
    ///
    /// If a lost device may have the item, it stays marked, because nothing
    /// here says that the real password was changed. See [`Draft::renew`].
    pub fn replace_payload(
        &mut self,
        item: ItemId,
        payload: Zeroizing<Vec<u8>>,
    ) -> Result<(), EditError> {
        self.replace(item, payload, false)
    }

    /// As `replace_payload`, for a password that was changed where it is used.
    /// This is what takes an item off the list of passwords to change.
    pub fn renew(&mut self, item: ItemId, payload: Zeroizing<Vec<u8>>) -> Result<(), EditError> {
        self.replace(item, payload, true)
    }

    fn replace(
        &mut self,
        item: ItemId,
        payload: Zeroizing<Vec<u8>>,
        renewed: bool,
    ) -> Result<(), EditError> {
        let values = self
            .next
            .items
            .get_mut(&item)
            .ok_or(EditError::UnknownItem)?;
        if payload.len() > MAX_PAYLOAD {
            return Err(EditError::PayloadTooLarge);
        }
        let chosen = || values.values().filter(|v| v.payload == payload);
        let kind = chosen().chain(values.values()).next().map(|v| v.kind);
        let exposed = match chosen().next() {
            Some(_) => chosen().any(|v| v.exposed),
            None => values.values().any(|v| v.exposed),
        };
        let value = Value {
            kind: kind.ok_or(EditError::UnknownItem)?,
            payload,
            exposed: exposed && !renewed,
        };
        *values = BTreeMap::from([(self.save, value)]);
        Ok(())
    }

    /// Remove an item with its values and links, and retire its names.
    pub fn retire_record(&mut self, item: ItemId) -> Result<(), EditError> {
        let next = &mut self.next;
        next.items.remove(&item).ok_or(EditError::UnknownItem)?;
        next.links.retain(|(a, b), _| *a != item && *b != item);
        for retired in next.names.values_mut().filter_map(|n| n.get_mut(&item)) {
            *retired = true;
        }
        Ok(())
    }

    fn present(&self, item: ItemId) -> Result<(), EditError> {
        let found = self.next.items.contains_key(&item);
        found.then_some(()).ok_or(EditError::UnknownItem)
    }

    pub fn link(&mut self, a: ItemId, b: ItemId) -> Result<(), EditError> {
        self.present(a)?;
        self.present(b)?;
        if a == b {
            return Err(EditError::SelfLink);
        }
        let saves = self.next.links.entry(pair(a, b)).or_default();
        if !saves.is_empty() {
            return Err(EditError::AlreadyLinked);
        }
        saves.insert(self.save);
        Ok(())
    }

    pub fn unlink(&mut self, a: ItemId, b: ItemId) -> Result<(), EditError> {
        self.present(a)?;
        self.present(b)?;
        let link = self.next.links.remove(&pair(a, b));
        link.map(drop).ok_or(EditError::NotLinked)
    }

    /// Give an item a new `vault://chamber/record` name.
    pub fn add_reference(&mut self, name: &str, item: ItemId) -> Result<(), EditError> {
        CredentialReference::parse(name).map_err(|_| EditError::MalformedReference)?;
        self.present(item)?;
        let names = &mut self.next.names;
        if names.contains_key(name) {
            return Err(EditError::NameUsed);
        }
        // Two devices can still start with different ones while apart. Both then
        // keep working, and new names may follow either.
        let mut same = names.range(chamber_part(name).to_owned()..);
        let same = same.next().map(|(n, _)| chamber_part(n)) == Some(chamber_part(name));
        if !names.is_empty() && !same {
            return Err(EditError::OtherChamberName);
        }
        names.insert(name.to_owned(), BTreeMap::from([(item, false)]));
        Ok(())
    }

    pub fn retire_reference(&mut self, name: &str) -> Result<(), EditError> {
        let given = self
            .next
            .names
            .get_mut(name)
            .ok_or(EditError::UnknownName)?;
        if given.values().all(|&retired| retired) {
            return Err(EditError::AlreadyRetired);
        }
        given.values_mut().for_each(|retired| *retired = true);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
