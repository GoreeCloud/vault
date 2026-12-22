// SPDX-License-Identifier: GPL-3.0-only
//! Shared test counter and scratch directory.
#![allow(dead_code, reason = "each test file uses a different part")]

use goreecloud_vault_catalog::ChamberId;
use goreecloud_vault_chamber::anchor::{Anchor, AnchorError, Anchored, Mark, StoreId};
use goreecloud_vault_chamber::envelope::ChamberKey;
use rusqlite::{Connection, OptionalExtension, params};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Fault {
    #[default]
    None,
    Read,
    BeforePrepare,
    /// The change happened, but the caller never hears about it.
    AfterPrepare,
    BeforeSettle,
    AfterSettle,
}

/// Test counter in a second file. A real one must live somewhere that cannot
/// be rolled back together with the chamber; this one can, and must not ship.
#[derive(Clone)]
pub struct TestAnchor {
    pub db: Rc<Connection>,
    pub fault: Rc<Cell<Fault>>,
    /// Block this path once, right after the next `prepare` is recorded.
    pub obstruct: Rc<Cell<Option<PathBuf>>>,
}

impl TestAnchor {
    pub fn at(path: &Path) -> Self {
        let db = Connection::open(path).unwrap();
        db.pragma_update(None, "synchronous", "FULL").unwrap();
        db.busy_timeout(Duration::from_secs(2)).unwrap();
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS anchor (store BLOB PRIMARY KEY, generation INTEGER,
             save BLOB, next_generation INTEGER, next_save BLOB)",
        )
        .unwrap();
        Self {
            db: Rc::new(db),
            fault: Rc::default(),
            obstruct: Rc::default(),
        }
    }

    fn fail(&self, fault: Fault) -> Result<(), AnchorError> {
        if self.fault.get() == fault {
            return Err(AnchorError::Unavailable);
        }
        Ok(())
    }

    fn put(&self, store: &StoreId, state: Anchored) {
        let next = state
            .pending
            .map(|mark| (mark.generation as i64, mark.save));
        self.db
            .execute(
                "REPLACE INTO anchor VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    store,
                    state.current.generation as i64,
                    state.current.save,
                    next.map(|n| n.0),
                    next.map(|n| n.1)
                ],
            )
            .unwrap();
    }

    fn state(&self, store: &StoreId) -> Option<Anchored> {
        self.db
            .query_row("SELECT * FROM anchor WHERE store = ?1", [store], |row| {
                let mark = |at: usize| -> rusqlite::Result<Option<Mark>> {
                    let Some(generation) = row.get::<_, Option<i64>>(at)? else {
                        return Ok(None);
                    };
                    Ok(Some(Mark {
                        generation: generation as u64,
                        save: row.get(at + 1)?,
                    }))
                };
                Ok(Anchored {
                    current: mark(1)?.unwrap(),
                    pending: mark(3)?,
                })
            })
            .optional()
            .unwrap()
    }
}

impl Anchor for TestAnchor {
    fn read(&self, store: &StoreId) -> Result<Option<Anchored>, AnchorError> {
        self.fail(Fault::Read)?;
        Ok(self.state(store))
    }

    fn register(&mut self, store: &StoreId, first: Mark) -> Result<(), AnchorError> {
        self.fail(Fault::BeforePrepare)?;
        if self.state(store).is_some() {
            return Err(AnchorError::AlreadyRegistered);
        }
        self.put(store, Anchored::first(first)?);
        Ok(())
    }

    fn prepare(&mut self, store: &StoreId, current: Mark, next: Mark) -> Result<(), AnchorError> {
        self.fail(Fault::BeforePrepare)?;
        let state = self.state(store).ok_or(AnchorError::Unknown)?;
        self.put(store, state.prepare(current, next)?);
        if let Some(path) = self.obstruct.take() {
            std::fs::create_dir(path).unwrap();
        }
        self.fail(Fault::AfterPrepare)
    }

    fn settle(&mut self, store: &StoreId, landed: Mark) -> Result<(), AnchorError> {
        self.fail(Fault::BeforeSettle)?;
        let state = self.state(store).ok_or(AnchorError::Unknown)?;
        self.put(store, state.settle(landed)?);
        self.fail(Fault::AfterSettle)
    }
}

/// A private directory, removed afterwards, with a counter in its own file.
pub struct Scratch {
    pub dir: PathBuf,
    pub anchor: TestAnchor,
}

impl Scratch {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "vault-chamber-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let dir = std::env::temp_dir().join(name);
        std::fs::create_dir(&dir).unwrap();
        let anchor = TestAnchor::at(&dir.join("anchor.db"));
        Self { dir, anchor }
    }

    pub fn file(&self) -> PathBuf {
        self.dir.join("chamber.db")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

pub fn key() -> ChamberKey {
    ChamberKey::new([0x41; 32])
}

pub fn chamber() -> ChamberId {
    ChamberId::new(7).unwrap()
}
