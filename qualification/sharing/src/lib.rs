// SPDX-License-Identifier: GPL-3.0-only
//! Model of one chamber used on several devices. Made-up data only.
//!
//! Every save has a random label, and every copy lists the labels of all saves
//! it includes. That list tells a change that a device has not heard of from
//! one that it has already replaced, so any two copies can be combined, in any
//! order, and an old copy adds nothing. No device numbers its own saves, so a
//! device that was put back to an earlier state cannot reuse a number.
//!
//! This is the rule for combining only. It does not encrypt, send or store
//! anything, and it trusts that a copy really came from someone holding the
//! chamber's key. See `docs/SHARED-CHAMBERS.md`.

#![forbid(unsafe_code)]

mod bytes;
pub mod device;

use std::collections::{BTreeMap, BTreeSet};

/// Random, never reused.
pub type Label = [u8; 16];

/// Named after the save that added it, so two devices never pick the same one.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct ItemId {
    pub save: Label,
    pub index: u32,
}

/// One value of an item, and the save that wrote it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Version {
    pub save: Label,
    pub payload: Vec<u8>,
    /// A lost device may have it. The real password should be changed.
    pub exposed: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Value {
    payload: Vec<u8>,
    exposed: bool,
}

impl Value {
    fn new(payload: &[u8]) -> Self {
        Self {
            payload: payload.into(),
            exposed: false,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Edit {
    Add {
        payload: Vec<u8>,
    },
    /// Replaces every value of the item that is known here. This is also how a
    /// person settles a conflict.
    Replace {
        item: ItemId,
        payload: Vec<u8>,
    },
    /// Also retires the item's names.
    Remove {
        item: ItemId,
    },
    Name {
        item: ItemId,
        name: String,
    },
    RetireName {
        name: String,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EditError {
    LabelUsed,
    UnknownItem,
    /// A name is never given twice, not even after it was retired.
    NameUsed,
    UnknownName,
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

/// The shared part of a chamber.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Shared {
    seen: BTreeSet<Label>,
    /// Never an empty list. More than one value is a conflict.
    items: BTreeMap<ItemId, BTreeMap<Label, Value>>,
    /// Every item a name was ever given to, and whether it was retired there.
    names: BTreeMap<String, BTreeMap<ItemId, bool>>,
}

impl Shared {
    /// The next state after one save. If any edit is refused, so is the save.
    pub fn save(&self, label: Label, edits: &[Edit]) -> Result<Self, EditError> {
        let mut next = self.clone();
        if !next.seen.insert(label) {
            return Err(EditError::LabelUsed);
        }
        for (index, edit) in (0..).zip(edits) {
            next.apply(label, index, edit)?;
        }
        Ok(next)
    }

    fn apply(&mut self, save: Label, index: u32, edit: &Edit) -> Result<(), EditError> {
        match edit {
            Edit::Add { payload } => {
                let value = BTreeMap::from([(save, Value::new(payload))]);
                self.items.insert(ItemId { save, index }, value);
            }
            Edit::Replace { item, payload } => {
                let values = self.items.get_mut(item).ok_or(EditError::UnknownItem)?;
                *values = BTreeMap::from([(save, Value::new(payload))]);
            }
            Edit::Remove { item } => {
                self.items.remove(item).ok_or(EditError::UnknownItem)?;
                for retired in self.names.values_mut().filter_map(|n| n.get_mut(item)) {
                    *retired = true;
                }
            }
            Edit::Name { item, name } => {
                if !self.items.contains_key(item) {
                    return Err(EditError::UnknownItem);
                }
                if self.names.contains_key(name) {
                    return Err(EditError::NameUsed);
                }
                let given = BTreeMap::from([(*item, false)]);
                self.names.insert(name.clone(), given);
            }
            Edit::RetireName { name } => {
                let given = self.names.get_mut(name).ok_or(EditError::UnknownName)?;
                given.values_mut().for_each(|retired| *retired = true);
            }
        }
        Ok(())
    }

    /// Everything both copies know. The order of combining never matters.
    pub fn combine(&self, other: &Self) -> Result<Self, Contradiction> {
        let mut items = BTreeMap::new();
        for id in self.items.keys().chain(other.items.keys()) {
            let none = BTreeMap::new();
            let mine = self.items.get(id).unwrap_or(&none);
            let theirs = other.items.get(id).unwrap_or(&none);
            let mut values = BTreeMap::new();
            for (save, value) in mine {
                match theirs.get(save) {
                    Some(same) if same.payload != value.payload => return Err(Contradiction),
                    // The other copy knows this save but not this value: it was
                    // replaced or removed there, by someone who had seen it.
                    None if other.seen.contains(save) => {}
                    same => {
                        let mut value = value.clone();
                        value.exposed |= same.is_some_and(|same| same.exposed);
                        values.insert(*save, value);
                    }
                }
            }
            for (save, value) in theirs {
                if !self.seen.contains(save) {
                    values.insert(*save, value.clone());
                }
            }
            if !values.is_empty() {
                items.insert(*id, values);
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
            seen: self.seen.union(&other.seen).copied().collect(),
            items,
            names,
        })
    }

    /// Add what `old` has and this copy has not heard of, and nothing else.
    ///
    /// For changes made under a key that a lost device also had. Whoever found
    /// it could have made some of them, so they may add values, which a person
    /// will see as conflicts, but never replace, remove or name anything. Only
    /// the saves that wrote those values are listed as known: a false list
    /// could otherwise make values disappear later.
    pub fn add_only(&self, old: &Self) -> Self {
        let mut next = self.clone();
        for (id, values) in &old.items {
            for (save, value) in values {
                if !self.seen.contains(save) {
                    let value = Value {
                        exposed: true,
                        ..value.clone()
                    };
                    next.items.entry(*id).or_default().insert(*save, value);
                    next.seen.insert(*save);
                }
            }
        }
        next
    }

    /// Every value that either copy has, whatever the other says about it.
    ///
    /// For two copies that a thief may both have changed before the loss was
    /// reported. Neither is trusted when it says that something was replaced,
    /// removed or retired. A person may see a value again that was replaced on
    /// purpose, which is better than losing one.
    pub fn keep_both(&self, other: &Self) -> Result<Self, Contradiction> {
        let mut next = self.clone();
        for (id, values) in &other.items {
            let known = next.items.entry(*id).or_default();
            for (save, value) in values {
                next.seen.insert(*save);
                let mine = known.entry(*save).or_insert_with(|| value.clone());
                if mine.payload != value.payload {
                    return Err(Contradiction);
                }
                mine.exposed |= value.exposed;
            }
        }
        for (name, given) in &other.names {
            let known = next.names.entry(name.clone()).or_default();
            for (item, retired) in given {
                let mine = known.entry(*item).or_insert(*retired);
                *mine &= retired;
            }
        }
        Ok(next)
    }

    /// Mark every present value as known to a lost device.
    pub fn mark_exposed(&mut self) {
        let values = self.items.values_mut().flat_map(BTreeMap::values_mut);
        values.for_each(|value| value.exposed = true);
    }

    /// Items whose password should be changed where it is used.
    pub fn to_change(&self) -> impl Iterator<Item = ItemId> + '_ {
        let exposed = |values: &BTreeMap<_, Value>| values.values().any(|v| v.exposed);
        let items = self.items.iter().filter(move |(_, v)| exposed(v));
        items.map(|(&id, _)| id)
    }

    /// Whether this copy already includes everything in `other`.
    pub fn includes(&self, other: &Self) -> bool {
        self.seen.is_superset(&other.seen)
    }

    pub fn seen(&self) -> &BTreeSet<Label> {
        &self.seen
    }

    pub fn items(&self) -> impl Iterator<Item = ItemId> + '_ {
        self.items.keys().copied()
    }

    /// Every current value. More than one means that a person must choose.
    pub fn values(&self, item: ItemId) -> Vec<Version> {
        let values = self.items.get(&item).into_iter().flatten();
        values
            .map(|(&save, value)| Version {
                save,
                payload: value.payload.clone(),
                exposed: value.exposed,
            })
            .collect()
    }

    pub fn conflicts(&self) -> impl Iterator<Item = ItemId> + '_ {
        let several = self.items.iter().filter(|(_, values)| values.len() > 1);
        several.map(|(&id, _)| id)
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
}
