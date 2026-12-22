// SPDX-License-Identifier: GPL-3.0-only
//! Shared by the tests.
#![allow(dead_code, reason = "each test file uses a different part")]

use goreecloud_vault_sharing::{Edit, ItemId, Label, Shared};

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

    pub fn label(&mut self) -> Label {
        let mut label = [0; 16];
        label[..8].copy_from_slice(&self.next().to_be_bytes());
        label[8..].copy_from_slice(&self.next().to_be_bytes());
        label
    }
}

pub fn label(n: u8) -> Label {
    [n; 16]
}

pub fn id(save: u8) -> ItemId {
    ItemId {
        save: label(save),
        index: 0,
    }
}

pub fn add(text: &str) -> Edit {
    Edit::Add {
        payload: text.into(),
    }
}

pub fn replace(item: ItemId, text: &str) -> Edit {
    Edit::Replace {
        item,
        payload: text.into(),
    }
}

pub fn name(item: ItemId, name: &str) -> Edit {
    Edit::Name {
        item,
        name: name.into(),
    }
}

pub fn texts(state: &Shared, item: ItemId) -> Vec<String> {
    let values = state.values(item).into_iter();
    let mut texts: Vec<_> = values
        .map(|v| String::from_utf8(v.payload).unwrap())
        .collect();
    texts.sort();
    texts
}
