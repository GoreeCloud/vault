// SPDX-License-Identifier: GPL-3.0-only
//! One save from a copy of a chamber, opened but not known to be current.
//!
//! Without the counter nothing can say which copy is the newest. Two copies can
//! still be compared, because each knows every save that it includes: if one
//! has all of the other's, it is not the older one. Times never decide that.
//! They are claims of devices whose clocks can be wrong, and are only shown.

use crate::anchor::{Mark, StoreId};
use crate::body::Body;
use crate::contents::Contents;
use crate::envelope::Header;
use crate::roster::Seen;
use crate::unlock::ChamberKey;

/// How one copy stands to another.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Compared {
    /// Both have the same changes. When a device was last seen can differ.
    Same,
    /// It has every change of the other one, and more.
    Newer,
    /// The other one has every change of it, and more.
    Older,
    /// Each has a change that the other one lacks.
    Each,
}

/// Why a copy opens only with an earlier passphrase.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Replaced {
    Changed,
    /// A device that was reported as lost has the key of this copy. A chamber
    /// restored from it lets that device in again.
    LostDevice,
}

pub struct Reviewed {
    pub(crate) header: Header,
    pub(crate) key: ChamberKey,
    pub(crate) body: Body,
}

impl Reviewed {
    /// What a person agrees to when choosing this save.
    pub fn mark(&self) -> Mark {
        self.header.mark
    }

    /// The device that made the copy. Restoring gives it a new label.
    pub fn store(&self) -> StoreId {
        self.header.store
    }

    /// Opens other copies under the same key without asking again.
    pub fn key(&self) -> &ChamberKey {
        &self.key
    }

    pub fn contents(&self) -> &Contents {
        &self.body.contents
    }

    /// The devices that shared the chamber then. `this` is the one that made
    /// the copy.
    pub fn devices(&self) -> Vec<Seen> {
        self.body.devices.seen(&self.header.store, &self.key.label)
    }

    /// The latest save that a device claims to have made. Only claims under the
    /// copy's own key count: a lost device could have written the others.
    /// `None` if no device said who it is.
    pub fn last_saved(&self) -> Option<Seen> {
        let under_this_key = self.devices().into_iter().filter(|seen| seen.has_key);
        under_this_key.max_by_key(|seen| seen.at)
    }

    /// Whether the passphrase of this copy was replaced before `other` was made.
    pub fn replaced_in(&self, other: &Self) -> Option<Replaced> {
        let ended = other.key.ended.get(&self.key.label)?;
        Some(match ended.lost {
            true => Replaced::LostDevice,
            false => Replaced::Changed,
        })
    }

    /// A change of the passphrase counts as a change too.
    pub fn compared_with(&self, other: &Self) -> Compared {
        let has_all = |a: &Self, b: &Self| {
            let same_key = a.key.label == b.key.label;
            a.contents().includes(b.contents()) && (same_key || b.replaced_in(a).is_some())
        };
        match (has_all(self, other), has_all(other, self)) {
            (true, true) => Compared::Same,
            (true, false) => Compared::Newer,
            (false, true) => Compared::Older,
            (false, false) => Compared::Each,
        }
    }
}
