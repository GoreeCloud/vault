// SPDX-License-Identifier: GPL-3.0-only
//! What belongs together in a vault: which items are in which folder, which are
//! favorites or hidden, and which passkeys and other items belong to a login.
//! Two devices can make the same place while apart. Both then count.

use crate::vault::key;
use goreecloud_vault_chamber::contents::{Contents, ItemId, Value};
use goreecloud_vault_records::Record;
use goreecloud_vault_records::passkeys::{Card, Found};
use goreecloud_vault_records::places::Place;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct Places {
    /// Every place, with its name.
    all: BTreeMap<ItemId, (Place, String)>,
    /// The places of an item.
    of: BTreeMap<ItemId, BTreeSet<ItemId>>,
    /// The card of every passkey.
    cards: BTreeMap<ItemId, Found>,
    /// The website and the number of every passkey whose key is in the vault.
    keys: BTreeMap<ItemId, (String, Vec<u8>)>,
    /// Usual items and cards that are linked with each other, both ways.
    with: BTreeMap<ItemId, BTreeSet<ItemId>>,
}

/// What every value of an item says together, if it is the card of a passkey.
fn card(contents: &Contents, item: ItemId) -> Option<Found> {
    let read = |value: &Value| Card::read(value.kind, &Record::from_bytes(&value.payload).ok()?);
    let all: Vec<_> = contents.values(item).map(read).collect();
    // One of several values that is no card makes the item unclear, not usual.
    let any = all.iter().any(Option::is_some);
    any.then(|| {
        let found = all.into_iter().map(|one| one.unwrap_or(Found::Unclear));
        Card::together(found.collect())
    })
}

fn place(contents: &Contents, item: ItemId) -> Option<(Place, String)> {
    let value = contents
        .values(item)
        .min_by(|a, b| a.payload.cmp(&b.payload))?;
    let record = Record::from_bytes(&value.payload).ok()?;
    Some((Place::of(value.kind, &record)?, record.name().to_owned()))
}

impl Places {
    pub fn read(contents: &Contents) -> Self {
        let items = contents.items();
        let cards: BTreeMap<_, _> = items
            .filter_map(|item| Some((item, card(contents, item)?)))
            .collect();
        let items = contents.items().filter(|item| !cards.contains_key(item));
        // No device ever changes a key, so there are never two values.
        let keys: BTreeMap<_, _> = items
            .filter_map(|item| {
                let mut values = contents.values(item);
                Some((item, values.find_map(|v| key(v.kind, &v.payload))?))
            })
            .collect();
        let items = contents.items().filter(|item| !cards.contains_key(item));
        let all: BTreeMap<_, _> = items
            .filter_map(|item| Some((item, place(contents, item)?)))
            .collect();
        let mut of = BTreeMap::<_, BTreeSet<_>>::new();
        let mut with = BTreeMap::<_, BTreeSet<_>>::new();
        for (a, b) in contents.links() {
            // A link between two places means nothing.
            match (all.contains_key(&a), all.contains_key(&b)) {
                (true, false) => {
                    of.entry(b).or_default().insert(a);
                }
                (false, true) => {
                    of.entry(a).or_default().insert(b);
                }
                (true, true) => {}
                (false, false) => {
                    with.entry(a).or_default().insert(b);
                    with.entry(b).or_default().insert(a);
                }
            }
        }
        Self {
            all,
            of,
            cards,
            keys,
            with,
        }
    }

    /// Whether this is a place or a part of a passkey, and not something that a
    /// person keeps by itself.
    pub fn is_place(&self, item: ItemId) -> bool {
        self.all.contains_key(&item)
            || self.cards.contains_key(&item)
            || self.keys.contains_key(&item)
    }

    pub fn keys(&self) -> impl Iterator<Item = (ItemId, &(String, Vec<u8>))> {
        self.keys.iter().map(|(&item, key)| (item, key))
    }

    pub fn cards(&self) -> impl Iterator<Item = (ItemId, &Found)> {
        self.cards.iter().map(|(&item, card)| (item, card))
    }

    pub fn card(&self, item: ItemId) -> Option<&Found> {
        self.cards.get(&item)
    }

    /// The usual items that something is linked with, or with `true` the cards.
    pub fn with(&self, item: ItemId, cards: bool) -> impl Iterator<Item = ItemId> + '_ {
        let with = self.with.get(&item).into_iter().flatten().copied();
        with.filter(move |item| self.cards.contains_key(item) == cards)
    }

    /// Those of this kind, by name.
    pub fn all(&self, kind: Place) -> Vec<(ItemId, &str)> {
        let all = self.all.iter().filter(|(_, (other, _))| *other == kind);
        let mut all: Vec<_> = all.map(|(&item, (_, name))| (item, &**name)).collect();
        all.sort_by_cached_key(|(item, name)| (name.to_lowercase(), *item));
        all
    }

    /// The places of this kind that an item is in.
    pub fn of(&self, item: ItemId, kind: Place) -> impl Iterator<Item = ItemId> + '_ {
        let places = self.of.get(&item).into_iter().flatten().copied();
        places.filter(move |place| self.all.get(place).is_some_and(|(k, _)| *k == kind))
    }

    pub fn is_in(&self, item: ItemId, kind: Place) -> bool {
        self.of(item, kind).next().is_some()
    }

    /// How many items a person sees: no places, and none that is hidden.
    pub fn seen(&self, contents: &Contents) -> usize {
        let items = contents.items();
        items
            .filter(|&item| !self.is_place(item) && !self.is_in(item, Place::Hidden))
            .count()
    }
}
