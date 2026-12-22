// SPDX-License-Identifier: GPL-3.0-only
//! Bytes for carrying a [`Shared`] inside a sealed test chamber.
//!
//! For this model only. It is not a proposal for the chamber format.

use super::{ItemId, Label, Shared, Value};
use std::collections::BTreeMap;

fn put(out: &mut Vec<u8>, bytes: &[u8]) {
    count(out, bytes.len());
    out.extend(bytes);
}

fn count(out: &mut Vec<u8>, count: usize) {
    out.extend((count as u64).to_be_bytes());
}

fn put_id(out: &mut Vec<u8>, id: &ItemId) {
    out.extend(id.save);
    out.extend(id.index.to_be_bytes());
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(len)?;
        self.0 = rest;
        Some(head)
    }

    fn count(&mut self) -> Option<usize> {
        let count = u64::from_be_bytes(self.take(8)?.try_into().ok()?);
        usize::try_from(count).ok()
    }

    fn bytes(&mut self) -> Option<&'a [u8]> {
        let len = self.count()?;
        self.take(len)
    }

    fn label(&mut self) -> Option<Label> {
        self.take(16)?.try_into().ok()
    }

    fn id(&mut self) -> Option<ItemId> {
        let save = self.label()?;
        let index = u32::from_be_bytes(self.take(4)?.try_into().ok()?);
        Some(ItemId { save, index })
    }
}

impl Shared {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        count(&mut out, self.seen.len());
        out.extend(self.seen.iter().flatten());
        count(&mut out, self.items.len());
        for (id, values) in &self.items {
            put_id(&mut out, id);
            count(&mut out, values.len());
            for (save, value) in values {
                out.extend(save);
                put(&mut out, &value.payload);
                out.push(u8::from(value.exposed));
            }
        }
        count(&mut out, self.names.len());
        for (name, given) in &self.names {
            put(&mut out, name.as_bytes());
            count(&mut out, given.len());
            for (id, retired) in given {
                put_id(&mut out, id);
                out.push(u8::from(*retired));
            }
        }
        out
    }

    /// `None` unless these are exactly the bytes of a possible state.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let mut reader = Reader(bytes);
        let mut state = Self::default();
        for _ in 0..reader.count()? {
            state.seen.insert(reader.label()?);
        }
        for _ in 0..reader.count()? {
            let id = reader.id()?;
            let mut values = BTreeMap::new();
            for _ in 0..reader.count()? {
                let save = reader.label()?;
                let mut value = Value::new(reader.bytes()?);
                value.exposed = reader.take(1)? == [1];
                values.insert(save, value);
            }
            state.items.insert(id, values);
        }
        for _ in 0..reader.count()? {
            let name = String::from_utf8(reader.bytes()?.to_vec()).ok()?;
            let mut given = BTreeMap::new();
            for _ in 0..reader.count()? {
                given.insert(reader.id()?, reader.take(1)? == [1]);
            }
            state.names.insert(name, given);
        }
        let known = |id: &ItemId| state.seen.contains(&id.save);
        let items = state.items.iter().all(|(id, values)| {
            known(id) && !values.is_empty() && values.keys().all(|save| state.seen.contains(save))
        });
        let names = state.names.values();
        let names = { names }.all(|given| !given.is_empty() && given.keys().all(known));
        // Writing it again finds repeats, wrong order and anything left over.
        (items && names && state.to_bytes() == bytes).then_some(state)
    }
}
