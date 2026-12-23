// SPDX-License-Identifier: GPL-3.0-only
//! Shared by the tests inside this crate. Made-up data only.

use crate::body::Body;
use crate::contents::{Contents, EditError, ItemId, Named, SaveLabel};
use crate::unlock::{ChamberKey, Passphrase, Proposal};
use goreecloud_vault_catalog::RecordKind;

/// Small repeatable random numbers, so that a failure can be run again.
pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, end: usize) -> usize {
        (self.next() % end as u64) as usize
    }

    pub fn label(&mut self) -> SaveLabel {
        let mut label = [0; 16];
        label[..8].copy_from_slice(&self.next().to_be_bytes());
        label[8..].copy_from_slice(&self.next().to_be_bytes());
        SaveLabel(label)
    }
}

pub fn label(n: u8) -> SaveLabel {
    SaveLabel([n; 16])
}

pub fn id(save: u8) -> ItemId {
    item(save, 0)
}

pub fn item(save: u8, index: u32) -> ItemId {
    ItemId {
        save: label(save),
        index,
    }
}

#[derive(Clone, Debug)]
pub enum Edit {
    Add(String),
    Replace(ItemId, String),
    Renew(ItemId, String),
    Remove(ItemId),
    Name(ItemId, String),
    RetireName(String),
    Link(ItemId, ItemId),
    Unlink(ItemId, ItemId),
}

pub fn add(text: &str) -> Edit {
    Edit::Add(text.into())
}

pub fn replace(item: ItemId, text: &str) -> Edit {
    Edit::Replace(item, text.into())
}

pub fn renew(item: ItemId, text: &str) -> Edit {
    Edit::Renew(item, text.into())
}

pub fn remove(item: ItemId) -> Edit {
    Edit::Remove(item)
}

pub fn name(item: ItemId, name: &str) -> Edit {
    Edit::Name(item, full(name))
}

pub fn retire(name: &str) -> Edit {
    Edit::RetireName(full(name))
}

pub fn full(name: &str) -> String {
    format!("vault://home/{name}")
}

pub fn named(state: &Contents, name: &str) -> Named {
    state.named(&full(name))
}

pub fn save(state: &Contents, save: SaveLabel, edits: &[Edit]) -> Result<Contents, EditError> {
    let mut draft = state.begin(save).expect("an unused label");
    for edit in edits {
        match edit {
            Edit::Add(text) => draft
                .add_record(RecordKind::Password, text.clone().into_bytes().into())
                .map(drop),
            Edit::Replace(item, text) => {
                draft.replace_payload(*item, text.clone().into_bytes().into())
            }
            Edit::Renew(item, text) => draft.renew(*item, text.clone().into_bytes().into()),
            Edit::Remove(item) => draft.retire_record(*item),
            Edit::Name(item, name) => draft.add_reference(name, *item),
            Edit::RetireName(name) => draft.retire_reference(name),
            Edit::Link(a, b) => draft.link(*a, *b),
            Edit::Unlink(a, b) => draft.unlink(*a, *b),
        }?;
    }
    Ok(draft.finish())
}

/// The item's values in alphabetical order.
pub fn texts(state: &Contents, item: ItemId) -> Vec<String> {
    let text = |payload: &[u8]| String::from_utf8(payload.to_vec()).unwrap();
    let mut texts: Vec<_> = state.values(item).map(|v| text(&v.payload)).collect();
    texts.sort();
    texts
}

pub fn passphrase(text: &str) -> Passphrase {
    Passphrase::new(text).unwrap()
}

pub fn confirmed(proposal: &Proposal) -> ChamberKey {
    proposal.confirm(&proposal.recovery_text()).unwrap()
}

/// Whatever the rules can produce must also survive being stored.
pub fn assert_storable(body: &Body, key: &ChamberKey) {
    let bytes = body.encode(&key.label, &key.ended).ok().unwrap();
    let (ended, found) = Body::decode(&bytes, &key.label).unwrap();
    assert!(found == *body && ended == key.ended);
}
