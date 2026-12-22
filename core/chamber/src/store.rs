// SPDX-License-Identifier: GPL-3.0-only
//! One sealed chamber in one SQLite file, checked against an outside counter.
//!
//! SQLite supplies atomic, durable replacement and writer exclusion. It is not
//! trusted for secrecy or authenticity; the sealed value provides both.

use crate::anchor::{Anchor, AnchorError, Mark, StoreId};
use crate::contents::Contents;
use crate::envelope::{self, ChamberKey, EnvelopeError, HEADER, Header, MAX_SEALED};
use goreecloud_vault_catalog::ChamberId;
use rusqlite::config::DbConfig;
use rusqlite::{Connection, ErrorCode, OpenFlags, Transaction, TransactionBehavior};
use std::path::Path;

const TABLE: &str =
    "CREATE TABLE chamber (one INTEGER PRIMARY KEY CHECK (one = 1), sealed BLOB NOT NULL) STRICT";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StoreError {
    /// Wrong key, damage, or not a chamber file. Deliberately not separated.
    Unreadable,
    WrongChamber,
    /// Authentic, but not the save the counter calls current.
    Stale,
    /// The counter does not know this store. Restoring needs a decision.
    Unanchored,
    /// The counter gave no answer, so nothing can be called current.
    AnchorUnavailable,
    /// Another process is using the file.
    Busy,
    /// Someone else saved first. Reopen to continue from their version.
    Changed,
    /// Uncertain whether the save landed. Reopen to find out.
    Interrupted,
    InvalidContents,
    AlreadyExists,
    /// Nothing was changed.
    Refused,
}

impl From<EnvelopeError> for StoreError {
    fn from(error: EnvelopeError) -> Self {
        match error {
            EnvelopeError::Unreadable => Self::Unreadable,
            EnvelopeError::InvalidContents => Self::InvalidContents,
            EnvelopeError::NoRandomness => Self::Refused,
        }
    }
}

fn unreadable(error: rusqlite::Error) -> StoreError {
    match error.sqlite_error_code() {
        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => StoreError::Busy,
        _ => StoreError::Unreadable,
    }
}

fn connect(path: &Path) -> Result<Connection, StoreError> {
    let setup = || -> rusqlite::Result<Connection> {
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW;
        let db = Connection::open_with_flags(path, flags)?;
        // The file may be hostile: run nothing that its schema defines.
        db.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
        db.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)?;
        db.set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_TRIGGER, false)?;
        db.set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_VIEW, false)?;
        db.busy_timeout(std::time::Duration::ZERO)?;
        db.pragma_update_and_check(None, "journal_mode", "DELETE", |_| Ok(()))?;
        db.pragma_update(None, "synchronous", "EXTRA")?;
        // Overwrite replaced ciphertext instead of leaving older saves behind.
        db.pragma_update_and_check(None, "secure_delete", "ON", |_| Ok(()))?;
        Ok(db)
    };
    setup().map_err(unreadable)
}

/// Take the write lock first, so no save is half way while we look.
fn lock(db: &mut Connection) -> Result<Transaction<'_>, StoreError> {
    db.transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(unreadable)
}

fn sealed_value(tx: &Transaction<'_>) -> Result<Vec<u8>, StoreError> {
    let read = || -> rusqlite::Result<Option<Vec<u8>>> {
        let expected: bool = tx.query_row(
            "SELECT count(*) = 1 AND max(sql) IS ?1 FROM sqlite_schema",
            [TABLE],
            |row| row.get(0),
        )?;
        if !expected {
            return Ok(None);
        }
        let size: i64 = tx.query_row("SELECT length(sealed) FROM chamber", [], |r| r.get(0))?;
        if usize::try_from(size).is_ok_and(|size| size <= MAX_SEALED) {
            return tx.query_row("SELECT sealed FROM chamber", [], |r| r.get(0));
        }
        Ok(None)
    };
    read().map_err(unreadable)?.ok_or(StoreError::Unreadable)
}

fn anchor_failed(error: AnchorError) -> StoreError {
    match error {
        AnchorError::Unavailable => StoreError::AnchorUnavailable,
        AnchorError::Unknown => StoreError::Unanchored,
        AnchorError::AlreadyRegistered | AnchorError::Conflict => StoreError::Stale,
    }
}

/// Create an empty private file. Never replaces or follows anything.
fn claim(path: &Path) -> Result<(), StoreError> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path).map(drop).map_err(|error| {
        if error.kind() == std::io::ErrorKind::AlreadyExists {
            StoreError::AlreadyExists
        } else {
            StoreError::Refused
        }
    })
}

pub struct ChamberStore<A: Anchor> {
    db: Connection,
    key: ChamberKey,
    anchor: A,
    header: Header,
    /// False after an uncertain save. Only reopening can clear it.
    certain: bool,
}

impl<A: Anchor> ChamberStore<A> {
    pub fn create(
        path: &Path,
        key: ChamberKey,
        mut anchor: A,
        chamber: ChamberId,
        contents: &Contents,
    ) -> Result<Self, StoreError> {
        let mut store: StoreId = [0; 16];
        getrandom::fill(&mut store).map_err(|_| StoreError::Refused)?;
        let (header, sealed) = envelope::seal(&key, store, chamber, 1, contents)?;
        claim(path)?;
        // Registered first: a leftover entry is harmless, but a chamber the
        // counter has never heard of could not be opened again.
        let written = anchor
            .register(&store, header.mark)
            .map_err(anchor_failed)
            .and_then(|()| {
                let mut db = connect(path)?;
                let tx = lock(&mut db)?;
                tx.execute_batch(TABLE)
                    .and_then(|()| tx.execute("INSERT INTO chamber VALUES (1, ?1)", [&sealed]))
                    .and_then(|_| tx.commit())
                    .map_err(|_| StoreError::Refused)?;
                Ok(db)
            });
        match written {
            Ok(db) => Ok(Self {
                db,
                key,
                anchor,
                header,
                certain: true,
            }),
            Err(error) => {
                let _ = std::fs::remove_file(path); // ours: `claim` made it
                Err(error)
            }
        }
    }

    /// Open the current save. Finishes or abandons an interrupted one.
    pub fn open(
        path: &Path,
        key: ChamberKey,
        mut anchor: A,
        chamber: ChamberId,
    ) -> Result<(Self, Contents), StoreError> {
        let mut db = connect(path)?;
        let tx = lock(&mut db)?;
        let (header, contents) = envelope::open(&key, &sealed_value(&tx)?)?;
        if header.chamber != chamber {
            return Err(StoreError::WrongChamber);
        }
        let known = anchor
            .read(&header.store)
            .map_err(anchor_failed)?
            .ok_or(StoreError::Unanchored)?;
        if known.current != header.mark || known.pending.is_some() {
            anchor
                .settle(&header.store, header.mark)
                .map_err(anchor_failed)?;
        }
        drop(tx);
        let store = Self {
            db,
            key,
            anchor,
            header,
            certain: true,
        };
        Ok((store, contents))
    }

    /// Replace the chamber. On `Changed`, `AnchorUnavailable` or `Interrupted`
    /// this handle refuses further saves until the chamber is reopened.
    pub fn save(&mut self, contents: &Contents) -> Result<(), StoreError> {
        if !self.certain {
            return Err(StoreError::Interrupted);
        }
        let Header {
            store,
            chamber,
            mark,
        } = self.header;
        let generation = mark.generation.checked_add(1).ok_or(StoreError::Refused)?;
        let (next, sealed) = envelope::seal(&self.key, store, chamber, generation, contents)?;

        // A disk problem here is not a sign of a wrong key or damaged chamber.
        let not_started = |error| match error {
            StoreError::Busy => StoreError::Busy,
            _ => StoreError::Refused,
        };
        let tx = lock(&mut self.db).map_err(not_started)?;
        let stored: Vec<u8> = tx
            .query_row(
                "SELECT substr(sealed, 1, ?1) FROM chamber",
                [HEADER as i64],
                |row| row.get(0),
            )
            .map_err(|error| not_started(unreadable(error)))?;
        self.certain = false;
        if Header::parse(&stored) != Some(self.header) {
            return Err(StoreError::Changed);
        }
        self.anchor
            .prepare(&store, mark, next.mark)
            .map_err(anchor_failed)?;
        tx.execute("UPDATE chamber SET sealed = ?1", [&sealed])
            .and_then(|_| tx.commit())
            .map_err(|_| StoreError::Interrupted)?;
        self.anchor
            .settle(&store, next.mark)
            .map_err(|_| StoreError::Interrupted)?;
        self.header = next;
        self.certain = true;
        Ok(())
    }

    pub fn mark(&self) -> Mark {
        self.header.mark
    }
}

/// Authenticate a backup without asking whether it is current.
pub fn review_backup(
    path: &Path,
    key: &ChamberKey,
    chamber: ChamberId,
) -> Result<(Mark, Contents), StoreError> {
    let mut db = connect(path)?;
    let tx = lock(&mut db)?;
    let (header, contents) = envelope::open(key, &sealed_value(&tx)?)?;
    if header.chamber != chamber {
        return Err(StoreError::WrongChamber);
    }
    Ok((header.mark, contents))
}

/// Restore a backup into a new file, as a new store with its own counter entry.
///
/// `accepted` is the exact save the person agreed to after seeing its age.
/// The backup, any existing chamber and its counter are left untouched.
pub fn restore_backup<A: Anchor>(
    backup: &Path,
    destination: &Path,
    key: ChamberKey,
    anchor: A,
    chamber: ChamberId,
    accepted: Mark,
) -> Result<ChamberStore<A>, StoreError> {
    let (mark, contents) = review_backup(backup, &key, chamber)?;
    if mark != accepted {
        return Err(StoreError::Changed);
    }
    ChamberStore::create(destination, key, anchor, chamber, &contents)
}
