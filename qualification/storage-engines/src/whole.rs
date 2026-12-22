// SPDX-License-Identifier: GPL-3.0-only
//! Candidate C: plain SQLite holding one sealed value with the whole state.
//!
//! SQLite supplies only atomic, durable replacement. The context binds the
//! value to one store and one generation, so parts of different generations
//! cannot be combined. Visible without the key: store label, generation, size.

use crate::{Alias, Record, SecretKey, State, Store, StoreError, durable, no_growth, seal};
use chacha20poly1305::XNonce;
use chacha20poly1305::aead::Generate;
use rusqlite::{Connection, OpenFlags, TransactionBehavior, params};
use std::path::Path;

const SCHEMA: &str = "
CREATE TABLE state (one INTEGER PRIMARY KEY CHECK (one = 1), store BLOB NOT NULL,
  generation INTEGER NOT NULL, sealed BLOB NOT NULL) STRICT;";
const MAX_ITEMS: u64 = 1 << 20;

pub struct WholeStore {
    db: Connection,
    key: SecretKey,
    store: Vec<u8>,
}

fn context(store: &[u8], generation: u64) -> Vec<u8> {
    let mut context = b"vault-qualification/whole/1".to_vec();
    context.extend((store.len() as u64).to_be_bytes());
    context.extend(store);
    context.extend(generation.to_be_bytes());
    context
}

fn put(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend((bytes.len() as u64).to_be_bytes());
    out.extend(bytes);
}

fn encode(state: &State) -> Vec<u8> {
    let mut out = Vec::new();
    let number = |out: &mut Vec<u8>, value: u64| out.extend(value.to_be_bytes());
    number(&mut out, state.records.len() as u64);
    for r in &state.records {
        number(&mut out, r.id);
        number(&mut out, r.chamber);
        put(&mut out, &r.payload);
    }
    number(&mut out, state.history.len() as u64);
    for &(record, chamber) in &state.history {
        number(&mut out, record);
        number(&mut out, chamber);
    }
    number(&mut out, state.aliases.len() as u64);
    for a in &state.aliases {
        put(&mut out, a.name.as_bytes());
        number(&mut out, a.record);
        number(&mut out, a.retired.into());
    }
    out
}

/// Runs only on authenticated bytes, and still trusts no length it reads.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn number(&mut self) -> Option<u64> {
        let (head, rest) = self.0.split_first_chunk::<8>()?;
        self.0 = rest;
        Some(u64::from_be_bytes(*head))
    }

    fn bytes(&mut self) -> Option<&'a [u8]> {
        let length = usize::try_from(self.number()?).ok()?;
        let (head, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        Some(head)
    }

    fn items<T>(&mut self, mut item: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let count = self.number().filter(|&count| count <= MAX_ITEMS)?;
        (0..count).map(|_| item(self)).collect()
    }
}

fn decode(generation: u64, bytes: &[u8]) -> Option<State> {
    let mut reader = Reader(bytes);
    let state = State {
        generation,
        records: reader.items(|r| {
            Some(Record {
                id: r.number()?,
                chamber: r.number()?,
                payload: r.bytes()?.to_vec(),
            })
        })?,
        history: reader.items(|r| Some((r.number()?, r.number()?)))?,
        aliases: reader.items(|r| {
            Some(Alias {
                name: String::from_utf8(r.bytes()?.to_vec()).ok()?,
                record: r.number()?,
                retired: match r.number()? {
                    0 => false,
                    1 => true,
                    _ => return None,
                },
            })
        })?,
    };
    reader.0.is_empty().then_some(state)
}

impl Store for WholeStore {
    const NAME: &'static str = "whole (AEAD per state)";

    fn create(path: &Path, key: &SecretKey, state: &State) -> Result<Self, StoreError> {
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE;
        let db = Connection::open_with_flags(path, flags).map_err(|_| StoreError::Refused)?;
        let store = XNonce::generate().to_vec(); // random label, not a nonce here
        let first = State::default();
        let sealed = seal::seal(key, &context(&store, 0), &encode(&first))?;
        db.execute_batch(SCHEMA)
            .and_then(|()| {
                db.execute(
                    "INSERT INTO state VALUES (1, ?1, 0, ?2)",
                    params![store, sealed],
                )
            })
            .and_then(|_| durable(&db))
            .map_err(|_| StoreError::Refused)?;
        let mut created = Self {
            db,
            key: *key,
            store,
        };
        created.save(state)?;
        Ok(created)
    }

    fn open(path: &Path, key: &SecretKey) -> Result<Self, StoreError> {
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)
            .map_err(|_| StoreError::Unreadable)?;
        let store = durable(&db)
            .and_then(|()| db.query_row("SELECT store FROM state", [], |row| row.get(0)))
            .map_err(|_| StoreError::Unreadable)?;
        let opened = Self {
            db,
            key: *key,
            store,
        };
        opened.load()?;
        Ok(opened)
    }

    fn load(&self) -> Result<State, StoreError> {
        let (generation, sealed) = self
            .db
            .query_row("SELECT generation, sealed FROM state", [], |row| {
                Ok((row.get::<_, i64>(0)? as u64, row.get::<_, Vec<u8>>(1)?))
            })
            .map_err(|_| StoreError::Unreadable)?;
        let opened = seal::open(&self.key, &context(&self.store, generation), &sealed)?;
        decode(generation, &opened).ok_or(StoreError::Unreadable)
    }

    fn save(&mut self, state: &State) -> Result<(), StoreError> {
        let context = context(&self.store, state.generation);
        let sealed = seal::seal(&self.key, &context, &encode(state))?;
        let write = |db: &mut Connection| -> rusqlite::Result<usize> {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let changed = tx.execute(
                "UPDATE state SET generation = ?1, sealed = ?2 WHERE generation = ?1 - 1",
                params![state.generation as i64, sealed],
            )?;
            tx.commit()?;
            Ok(changed)
        };
        match write(&mut self.db) {
            Ok(1) => Ok(()),
            Ok(_) => Err(StoreError::StaleGeneration),
            Err(_) => Err(StoreError::Refused),
        }
    }

    fn limit_growth(&self) -> Result<(), StoreError> {
        no_growth(&self.db).map_err(|_| StoreError::Refused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoder_refuses_truncation_trailing_bytes_and_huge_counts() {
        let state = State {
            generation: 3,
            records: vec![Record {
                id: 1,
                chamber: 2,
                payload: b"synthetic".to_vec(),
            }],
            history: vec![(1, 2)],
            aliases: vec![Alias {
                name: "example".into(),
                record: 1,
                retired: true,
            }],
        };
        let bytes = encode(&state);
        assert_eq!(decode(3, &bytes), Some(state));
        for length in 0..bytes.len() {
            assert_eq!(decode(3, &bytes[..length]), None);
        }
        assert_eq!(decode(3, &[&bytes[..], &[0]].concat()), None);
        assert_eq!(decode(3, &u64::MAX.to_be_bytes()), None);
        assert_eq!(decode(3, &(MAX_ITEMS).to_be_bytes()), None);
    }
}
