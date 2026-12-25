// SPDX-License-Identifier: GPL-3.0-only
//! Which items of a vault are in which folder, which are favorites, and which
//! are hidden. Two devices can make the same place while apart. Both then count.

use goreecloud_vault_chamber::contents::{Contents, ItemId};
use goreecloud_vault_records::Record;
use goreecloud_vault_records::places::Place;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct Places {
    /// Every place, with its name.
    all: BTreeMap<ItemId, (Place, String)>,
    /// The places of an item.
    of: BTreeMap<ItemId, BTreeSet<ItemId>>,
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
        let all = contents.items();
        let all: BTreeMap<_, _> = all
            .filter_map(|item| Some((item, place(contents, item)?)))
            .collect();
        let mut of = BTreeMap::<_, BTreeSet<_>>::new();
        for (a, b) in contents.links() {
            // A link between two places, or between two usual items, is no place.
            match (all.contains_key(&a), all.contains_key(&b)) {
                (true, false) => of.entry(b).or_default().insert(a),
                (false, true) => of.entry(a).or_default().insert(b),
                _ => false,
            };
        }
        Self { all, of }
    }

    /// Whether this is a place and not something that a person keeps.
    pub fn is_place(&self, item: ItemId) -> bool {
        self.all.contains_key(&item)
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
