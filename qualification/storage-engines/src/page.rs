// SPDX-License-Identifier: GPL-3.0-only
//! Candidate A: SQLCipher page encryption with a caller-supplied raw key.

use crate::{Alias, Record, SecretKey, State, Store, StoreError, durable, no_growth};
use rusqlite::{Connection, OpenFlags, TransactionBehavior, params};
use std::io::Read;
use std::path::Path;

const SCHEMA: &str = "
CREATE TABLE meta (one INTEGER PRIMARY KEY CHECK (one = 1), generation INTEGER NOT NULL) STRICT;
CREATE TABLE record (id INTEGER PRIMARY KEY, chamber INTEGER NOT NULL, payload BLOB NOT NULL) STRICT;
CREATE TABLE history (record INTEGER PRIMARY KEY, chamber INTEGER NOT NULL) STRICT;
CREATE TABLE alias (name TEXT PRIMARY KEY, record INTEGER NOT NULL, retired INTEGER NOT NULL) STRICT;
INSERT INTO meta VALUES (1, 0);";

pub struct PageStore(Connection);

fn unlock(path: &Path, key: &SecretKey, flags: OpenFlags) -> Result<Connection, StoreError> {
    let db = Connection::open_with_flags(path, flags).map_err(|_| StoreError::Unreadable)?;
    // Without this check a build lacking the codec would silently use plaintext.
    db.pragma_query_value(None, "cipher_version", |row| row.get::<_, String>(0))
        .map_err(|_| StoreError::NotEncrypted)?;
    // SQLCipher reports errors on standard error by default; a vault must not.
    db.pragma_update_and_check(None, "cipher_log_level", "NONE", |_| Ok(()))
        .map_err(|_| StoreError::Unreadable)?;
    let hex: String = key.iter().map(|byte| format!("{byte:02x}")).collect();
    db.pragma_update(None, "key", format!("x'{hex}'"))
        .map_err(|_| StoreError::Unreadable)?;
    db.query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))
        .map_err(|_| StoreError::Unreadable)?;
    Ok(db)
}

/// Read back the file header rather than trusting the engine's own status.
fn require_encrypted(path: &Path) -> Result<(), StoreError> {
    let mut header = [0; 16];
    std::fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut header))
        .map_err(|_| StoreError::NotEncrypted)?;
    if header == *b"SQLite format 3\0" {
        return Err(StoreError::NotEncrypted);
    }
    Ok(())
}

impl PageStore {
    /// SQLCipher's own page authentication sweep. True when no page fails.
    pub fn engine_reports_intact(&self) -> bool {
        let Ok(mut query) = self.0.prepare("PRAGMA cipher_integrity_check") else {
            return false;
        };
        query
            .query([])
            .is_ok_and(|mut rows| matches!(rows.next(), Ok(None)))
    }
}

impl Store for PageStore {
    const NAME: &'static str = "page (SQLCipher)";

    fn create(path: &Path, key: &SecretKey, state: &State) -> Result<Self, StoreError> {
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE;
        let db = unlock(path, key, flags)?;
        db.execute_batch(SCHEMA).map_err(|_| StoreError::Refused)?;
        require_encrypted(path)?;
        durable(&db).map_err(|_| StoreError::Refused)?;
        let mut store = Self(db);
        store.save(state)?;
        Ok(store)
    }

    fn open(path: &Path, key: &SecretKey) -> Result<Self, StoreError> {
        require_encrypted(path)?;
        let db = unlock(path, key, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        durable(&db).map_err(|_| StoreError::Unreadable)?;
        Ok(Self(db))
    }

    fn load(&self) -> Result<State, StoreError> {
        let read = || -> rusqlite::Result<State> {
            let db = &self.0;
            let generation: i64 = db.query_row("SELECT generation FROM meta", [], |r| r.get(0))?;
            let records = db
                .prepare("SELECT id, chamber, payload FROM record ORDER BY id")?
                .query_map([], |r| {
                    Ok(Record {
                        id: r.get::<_, i64>(0)? as u64,
                        chamber: r.get::<_, i64>(1)? as u64,
                        payload: r.get(2)?,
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
                let mut insert = tx.prepare("INSERT INTO record VALUES (?1, ?2, ?3)")?;
                for r in &state.records {
                    insert.execute(params![r.id as i64, r.chamber as i64, r.payload])?;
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
        match write(&mut self.0) {
            Ok(true) => Ok(()),
            Ok(false) => Err(StoreError::StaleGeneration),
            Err(_) => Err(StoreError::Refused),
        }
    }

    fn limit_growth(&self) -> Result<(), StoreError> {
        no_growth(&self.0).map_err(|_| StoreError::Refused)
    }
}
