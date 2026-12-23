// SPDX-License-Identifier: GPL-3.0-only
//! Which devices share a chamber, and when each of them last saved.
//!
//! A server can hold back new copies, and no copy can show that. A person can
//! notice it if the chamber says when each device last saved. So every device
//! writes its own entry, inside the sealed value, when it saves something of
//! its own. Taking in a copy is not such a save: two devices would otherwise
//! give each other news without end.
//!
//! An entry is a claim. Whoever has the key can write any, and a clock can be
//! wrong. Nothing is ever decided by it, it is only shown.

use crate::anchor::StoreId;
use crate::unlock::KeyLabel;
use std::collections::BTreeMap;

pub const MAX_DEVICE_NAME: usize = 64;
/// More than any device saves. See [`Roster::replace`].
const LEAP: u64 = 1 << 32;

/// A name that a person gave to a device. It has no characters that could
/// change how the rest of a screen or a line looks.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct DeviceName(String);

impl DeviceName {
    pub fn new(name: &str) -> Option<Self> {
        let hidden = |c: char| {
            c.is_control()
                || matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{feff}')
                || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}')
                || matches!(c, '\u{2060}'..='\u{206f}')
        };
        let fits = (1..=MAX_DEVICE_NAME).contains(&name.len()) && name.trim() == name;
        (fits && !name.contains(hidden)).then(|| Self(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The greater of two entries for one device is the later one. The order of the
/// fields matters.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct Entry {
    /// Counted by the device itself, so a wrong clock cannot make an old entry
    /// win. Zero for what was only said before a loss was reported.
    pub count: u64,
    /// A person took it off the list. It returns if the device saves again.
    pub gone: bool,
    /// Seconds since 1970, by that device's clock.
    pub at: u64,
    /// The key it was saved under.
    pub key: KeyLabel,
    pub name: DeviceName,
}

/// One device, for showing.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Seen {
    pub store: StoreId,
    pub name: DeviceName,
    /// When it last saved something of its own: seconds since 1970, by its own
    /// clock, which can be wrong.
    pub at: u64,
    /// The device that is asking.
    pub this: bool,
    /// Whether it saved under the present key. Otherwise it still has to be
    /// given the new passphrase, or it is the one that was lost.
    pub has_key: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct Roster(pub BTreeMap<StoreId, Entry>);

impl Roster {
    /// The list for a person. `this` is the device that it is about, and `key`
    /// the present key.
    pub fn seen(&self, this: &StoreId, key: &KeyLabel) -> Vec<Seen> {
        let listed = self.0.iter().filter(|(_, entry)| !entry.gone);
        let seen = listed.map(|(store, entry)| Seen {
            store: *store,
            name: entry.name.clone(),
            at: entry.at,
            this: store == this,
            has_key: entry.key == *key,
        });
        seen.collect()
    }

    /// The later entry of each device. The order of combining never matters.
    pub fn combine(&self, other: &Self) -> Self {
        let mut next = self.clone();
        for (store, theirs) in &other.0 {
            match next.0.get_mut(store) {
                Some(mine) if *mine >= *theirs => {}
                Some(mine) => *mine = theirs.clone(),
                None => {
                    next.0.insert(*store, theirs.clone());
                }
            }
        }
        next
    }

    /// Take over only which devices there are, from someone who may be a thief.
    /// What a known device said is never replaced.
    pub fn add_only(&self, old: &Self) -> Self {
        let mut next = self.clone();
        for (store, entry) in &old.0 {
            let doubtful = || Entry {
                count: 0,
                ..entry.clone()
            };
            next.0.entry(*store).or_insert_with(doubtful);
        }
        next
    }

    /// A thief may have written any of these. They stay to be shown, and the
    /// first thing that a device says under the new key counts more.
    pub fn doubt_all(&mut self) {
        self.0.values_mut().for_each(|entry| entry.count = 0);
    }

    pub fn sign(&mut self, store: StoreId, name: DeviceName, at: u64, key: KeyLabel) {
        let count = self.0.get(&store).map_or(0, |entry| entry.count);
        let entry = Entry {
            count: count.saturating_add(1),
            gone: false,
            at,
            key,
            name,
        };
        self.0.insert(store, entry);
    }

    /// False if there is no such device on the list.
    pub fn forget(&mut self, store: &StoreId) -> bool {
        match self.0.get_mut(store) {
            Some(entry) if !entry.gone => {
                entry.gone = true;
                true
            }
            _ => false,
        }
    }

    /// Take off a store whose chamber was restored under a new label. Other
    /// devices may know later saves of it than the restored copy does, and those
    /// must not bring it back. If it is in use after all, it returns once it has
    /// seen this and saves again.
    pub fn replace(&mut self, store: StoreId, name: DeviceName, key: KeyLabel) {
        let unheard = Entry {
            count: 0,
            gone: true,
            at: 0,
            key,
            name,
        };
        let entry = self.0.entry(store).or_insert(unheard);
        entry.gone = true;
        entry.count = entry.count.saturating_add(LEAP);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(text: &str) -> DeviceName {
        DeviceName::new(text).unwrap()
    }

    #[test]
    fn a_name_is_short_and_shows_all_that_is_in_it() {
        for good in [
            "phone",
            "Mia\u{2019}s laptop",
            "K\u{fc}che 2",
            "\u{53a8}\u{623f}",
            "x",
        ] {
            assert_eq!(name(good).as_str(), good);
        }
        assert!(DeviceName::new(&"x".repeat(64)).is_some());
        for bad in [
            "",
            " ",
            " phone",
            "phone ",
            "a\nb",
            "a\tb",
            "\u{1b}[2J",
            "a\u{7f}",
            "a\u{9b}b",
            "a\u{ad}b",
            "a\u{200b}b",
            "a\u{200f}b",
            "a\u{2028}b",
            "a\u{202e}b",
            "a\u{2060}b",
            "a\u{2066}b",
            "a\u{feff}b",
            "a\u{61c}b",
            "a\u{180e}b",
        ] {
            assert_eq!(DeviceName::new(bad), None, "{bad:?}");
        }
        assert_eq!(DeviceName::new(&"x".repeat(65)), None);
        assert_eq!(DeviceName::new(&"\u{e9}".repeat(33)), None, "bytes count");
    }

    #[test]
    fn the_later_entry_wins_in_any_order_whatever_the_clocks_say() {
        let (phone, key) = ([1; 16], [9; 16]);
        let mut early = Roster::default();
        early.sign(phone, name("phone"), 5_000, key);
        let mut late = early.clone();
        late.sign(phone, name("my phone"), 10, key); // its clock was put right
        for both in [early.combine(&late), late.combine(&early)] {
            assert_eq!(both, late);
        }
        let mut other = Roster::default();
        other.sign([2; 16], name("tablet"), 1, key);
        assert_eq!(late.combine(&other), other.combine(&late));
        assert_eq!(late.combine(&other).0.len(), 2);
        assert_eq!(late.combine(&late), late);
    }

    #[test]
    fn a_device_that_was_taken_off_returns_when_it_saves_again() {
        let (phone, key) = ([1; 16], [9; 16]);
        let mut there = Roster::default();
        there.sign(phone, name("phone"), 10, key);
        let mut here = there.clone();
        assert!(here.forget(&phone) && !here.forget(&phone) && !here.forget(&[2; 16]));
        for both in [here.combine(&there), there.combine(&here)] {
            assert_eq!(both, here, "an old copy does not bring it back");
        }
        there.sign(phone, name("phone"), 11, key);
        for both in [here.combine(&there), there.combine(&here)] {
            assert_eq!(both, there);
        }
    }

    #[test]
    fn a_replaced_device_stays_away_until_it_learns_of_it_and_saves() {
        let (old, key) = ([1; 16], [9; 16]);
        let mut there = Roster::default();
        there.sign(old, name("laptop"), 10, key);
        let copy = there.clone();
        for _ in 0..1_000 {
            there.sign(old, name("laptop"), 20, key); // unknown to the copy
        }
        for start in [copy, Roster::default()] {
            let mut here = start;
            here.replace(old, name("laptop"), key);
            assert!(here.seen(&old, &key).is_empty());
            for both in [here.combine(&there), there.combine(&here)] {
                assert_eq!(both, here);
            }
            // Its counter came back, and somebody uses it.
            let mut back = there.combine(&here);
            back.sign(old, name("laptop"), 30, key);
            for both in [here.combine(&back), back.combine(&here)] {
                assert_eq!(both.seen(&old, &key)[0].at, 30);
            }
        }
    }

    #[test]
    fn a_count_at_its_end_does_not_start_again() {
        let mut roster = Roster::default();
        roster.sign([1; 16], name("phone"), 1, [9; 16]);
        roster.0.get_mut(&[1; 16]).unwrap().count = u64::MAX;
        roster.sign([1; 16], name("phone"), 2, [9; 16]);
        assert_eq!(roster.0[&[1; 16]].count, u64::MAX);
    }
}
