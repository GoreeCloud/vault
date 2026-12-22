// SPDX-License-Identifier: GPL-3.0-only
//! Candidate B: plain SQLite; only each record payload is sealed. The context
//! binds a payload to its chamber, record and generation. Everything else,
//! including alias names, history and the generation, is readable plaintext.

use crate::{Alias, Record, SecretKey, State, Store, StoreError, durable, no_growth, seal};
use rusqlite::{Connection, OpenFlags, TransactionBehavior, params};
use std::path::Path;

const SCHEMA: &str = "
CREATE TABLE meta (one INTEGER PRIMARY KEY CHECK (one = 1), generation INTEGER NOT NULL) STRICT;
CREATE TABLE record (id INTEGER PRIMARY KEY, chamber INTEGER NOT NULL, generation INTEGER NOT NULL, payload BLOB NOT NULL) STRICT;
CREATE TABLE history (record INTEGER PRIMARY KEY, chamber INTEGER NOT NULL) STRICT;
CREATE TABLE alias (name TEXT PRIMARY KEY, record INTEGER NOT NULL, retired INTEGER NOT NULL) STRICT;
INSERT INTO meta VALUES (1, 0);";

pub struct RowStore {
    db: Connection,
    key: SecretKey,
}

fn context(chamber: u64, record: u64, generation: u64) -> Vec<u8> {
    let mut context = b"vault-qualification/row/1".to_vec();
    for part in [chamber, record, generation] {
        context.extend(part.to_be_bytes());
    }
    context
}

impl Store for RowStore {
    const NAME: &'static str = "row (AEAD per record)";

    fn create(path: &Path, key: &SecretKey, state: &State) -> Result<Self, StoreError> {
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE;
        let db = Connection::open_with_flags(path, flags).map_err(|_| StoreError::Refused)?;
        db.execute_batch(SCHEMA).map_err(|_| StoreError::Refused)?;
        durable(&db).map_err(|_| StoreError::Refused)?;
        let mut store = Self { db, key: *key };
        store.save(state)?;
        Ok(store)
    }

    fn open(path: &Path, key: &SecretKey) -> Result<Self, StoreError> {
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)
            .map_err(|_| StoreError::Unreadable)?;
        durable(&db).map_err(|_| StoreError::Unreadable)?;
        Ok(Self { db, key: *key })
    }

    fn load(&self) -> Result<State, StoreError> {
        let read = || -> rusqlite::Result<State> {
            let db = &self.db;
            let generation: i64 = db.query_row("SELECT generation FROM meta", [], |r| r.get(0))?;
            let records = db
                .prepare("SELECT id, chamber, payload, generation FROM record ORDER BY id")?
                .query_map([], |r| {
                    let id = r.get::<_, i64>(0)? as u64;
                    let chamber = r.get::<_, i64>(1)? as u64;
                    let context = context(chamber, id, r.get::<_, i64>(3)? as u64);
                    let payload = seal::open(&self.key, &context, &r.get::<_, Vec<u8>>(2)?)
                        .map_err(|_| rusqlite::Error::InvalidQuery)?;
                    Ok(Record {
                        id,
                        chamber,
                        payload,
                    })
                })?
                .collect::<Result<_, _>>()?;
            let history = db
                .prepare("SELECT record, chamber FROM history ORDER BY record")?
                .query_map([], |r| {
                    Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)? as u64))
                })?
                .collect::<Result<_, _>>()?;
            let aliases = db
                .prepare("SELECT name, record, retired FROM alias ORDER BY name")?
                .query_map([], |r| {
                    Ok(Alias {
                        name: r.get(0)?,
                        record: r.get::<_, i64>(1)? as u64,
                        retired: r.get(2)?,
                    })
                })?
                .collect::<Result<_, _>>()?;
            Ok(State {
                generation: generation as u64,
                records,
                history,
                aliases,
            })
        };
        read().map_err(|_| StoreError::Unreadable)
    }

    fn save(&mut self, state: &State) -> Result<(), StoreError> {
        let key = self.key;
        let write = |db: &mut Connection| -> rusqlite::Result<bool> {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let generation = state.generation as i64;
            if tx.execute(
                "UPDATE meta SET generation = ?1 WHERE generation = ?1 - 1",
                [generation],
            )? != 1
            {
                return Ok(false);
            }
            tx.execute_batch("DELETE FROM record; DELETE FROM history; DELETE FROM alias;")?;
            {
                let mut insert = tx.prepare("INSERT INTO record VALUES (?1, ?2, ?3, ?4)")?;
                for r in &state.records {
                    let context = context(r.chamber, r.id, state.generation);
                    let sealed = seal::seal(&key, &context, &r.payload)
                        .map_err(|_| rusqlite::Error::InvalidQuery)?;
                    insert.execute(params![r.id as i64, r.chamber as i64, generation, sealed])?;
                }
                let mut insert = tx.prepare("INSERT INTO history VALUES (?1, ?2)")?;
                for &(record, chamber) in &state.history {
                    insert.execute(params![record as i64, chamber as i64])?;
                }
                let mut insert = tx.prepare("INSERT INTO alias VALUES (?1, ?2, ?3)")?;
                for a in &state.aliases {
                    insert.execute(params![a.name, a.record as i64, a.retired])?;
                }
            }
            tx.commit()?;
            Ok(true)
        };
        match write(&mut self.db) {
            Ok(true) => Ok(()),
            Ok(false) => Err(StoreError::StaleGeneration),
            Err(_) => Err(StoreError::Refused),
        }
    }

    fn limit_growth(&self) -> Result<(), StoreError> {
        no_growth(&self.db).map_err(|_| StoreError::Refused)
    }
}
