// SPDX-License-Identifier: GPL-3.0-only
//! Shared test counter and scratch directory.
#![allow(dead_code, reason = "each test file uses a different part")]

use goreecloud_vault_catalog::ChamberId;
use goreecloud_vault_chamber::anchor::{
    Anchor, AnchorError, Mark, StoreId, Wear, advanced, registered,
};
use goreecloud_vault_chamber::unlock::{ChamberKey, Passphrase, Proposal, RecoveryKey, Unlock};
use rusqlite::{Connection, OptionalExtension, params};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Fault {
    #[default]
    None,
    Read,
    BeforeRegister,
    BeforeAdvance,
    /// The change happened, but the caller never hears about it.
    AfterRegister,
    AfterAdvance,
    /// Says that the limit is reached although the change happened.
    FalseLimit,
    /// Says that the limit is reached, and then answers nothing.
    LimitThenSilent,
    /// Too many changes for now. The change did not happen.
    Later,
    /// Says the same although the change happened.
    FalseLater,
    /// Says the same, and then answers nothing.
    LaterThenSilent,
    /// No room for another store. Nothing happened.
    Full,
}

/// Test counter in a second file. A real one must live somewhere that cannot
/// be rolled back together with the chamber; this one can, and must not ship.
#[derive(Clone)]
pub struct TestAnchor {
    pub db: Rc<Connection>,
    pub fault: Rc<Cell<Fault>>,
    /// Copy this file at the instant the counter is asked to switch.
    pub watch: Rc<Cell<Option<(PathBuf, PathBuf)>>>,
    /// Changes made. Real counters wear out.
    pub changes: Rc<Cell<u64>>,
    /// Most changes this counter makes, if it wears out.
    pub limit: Rc<Cell<Option<u64>>>,
}

impl TestAnchor {
    pub fn at(path: &Path) -> Self {
        let db = Connection::open(path).unwrap();
        db.pragma_update(None, "synchronous", "FULL").unwrap();
        db.busy_timeout(Duration::from_secs(2)).unwrap();
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS anchor
             (store BLOB PRIMARY KEY, generation INTEGER NOT NULL, save BLOB NOT NULL)",
        )
        .unwrap();
        Self {
            db: Rc::new(db),
            fault: Rc::default(),
            watch: Rc::default(),
            changes: Rc::default(),
            limit: Rc::default(),
        }
    }

    fn fail(&self, fault: Fault) -> Result<(), AnchorError> {
        if self.fault.get() == fault {
            return Err(AnchorError::Unavailable);
        }
        Ok(())
    }

    fn worn(&self) -> Result<(), AnchorError> {
        match self.wear() {
            Ok(Some(Wear { left: 0, .. })) => Err(AnchorError::Exhausted),
            _ => Ok(()),
        }
    }

    pub fn put(&self, store: &StoreId, mark: Mark) {
        self.changes.set(self.changes.get() + 1);
        let row = params![store, mark.generation as i64, mark.save];
        self.db
            .execute("REPLACE INTO anchor VALUES (?1, ?2, ?3)", row)
            .unwrap();
    }

    fn recorded(&self, store: &StoreId) -> Option<Mark> {
        let sql = "SELECT generation, save FROM anchor WHERE store = ?1";
        self.db
            .query_row(sql, [store], |row| {
                Ok(Mark {
                    generation: row.get::<_, i64>(0)? as u64,
                    save: row.get(1)?,
                })
            })
            .optional()
            .unwrap()
    }
}

impl Anchor for TestAnchor {
    fn read(&self, store: &StoreId) -> Result<Option<Mark>, AnchorError> {
        self.fail(Fault::Read)?;
        self.fail(Fault::LimitThenSilent)?;
        self.fail(Fault::LaterThenSilent)?;
        Ok(self.recorded(store))
    }

    fn register(&mut self, store: &StoreId, first: Mark) -> Result<(), AnchorError> {
        self.fail(Fault::BeforeRegister)?;
        let first = registered(self.recorded(store), first)?;
        self.worn()?;
        if self.fault.get() == Fault::Later {
            return Err(AnchorError::Later);
        }
        if self.fault.get() == Fault::Full {
            return Err(AnchorError::Full);
        }
        self.put(store, first);
        self.fail(Fault::AfterRegister)
    }

    fn advance(&mut self, store: &StoreId, current: Mark, next: Mark) -> Result<(), AnchorError> {
        if let Some((file, copy)) = self.watch.take() {
            std::fs::copy(file, copy).unwrap();
        }
        self.fail(Fault::BeforeAdvance)?;
        let next = advanced(self.recorded(store), current, next)?;
        self.worn()?;
        if self.fault.get() == Fault::LimitThenSilent {
            return Err(AnchorError::Exhausted);
        }
        if matches!(self.fault.get(), Fault::Later | Fault::LaterThenSilent) {
            return Err(AnchorError::Later);
        }
        self.put(store, next);
        if self.fault.get() == Fault::FalseLater {
            return Err(AnchorError::Later);
        }
        if self.fault.get() == Fault::FalseLimit {
            return Err(AnchorError::Exhausted);
        }
        self.fail(Fault::AfterAdvance)
    }

    fn wear(&self) -> Result<Option<Wear>, AnchorError> {
        self.fail(Fault::Read)?;
        Ok(self.limit.get().map(|limit| {
            let left = limit.saturating_sub(self.changes.get());
            Wear {
                left,
                warn: left <= 1,
            }
        }))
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

    /// Every store that the counter knows.
    pub fn stores(&self) -> Vec<StoreId> {
        let mut found = self.anchor.db.prepare("SELECT store FROM anchor").unwrap();
        let rows = found.query_map([], |row| row.get(0)).unwrap();
        rows.map(Result::unwrap).collect()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

pub const PASSPHRASE: &str = "synthetic passphrase only";

pub fn passphrase(text: &str) -> Passphrase {
    Passphrase::new(text).unwrap()
}

/// New secrets, with the recovery key typed back as a person would.
pub fn secrets(text: &str) -> (ChamberKey, RecoveryKey) {
    let proposal = Proposal::new(&passphrase(text)).unwrap();
    let written = proposal.recovery_text();
    let recovery = RecoveryKey::parse(&written).unwrap();
    (proposal.confirm(&written).unwrap(), recovery)
}

/// One key for each test program. Making it is slow on purpose.
pub fn key_ref() -> &'static ChamberKey {
    static KEY: OnceLock<ChamberKey> = OnceLock::new();
    KEY.get_or_init(|| secrets(PASSPHRASE).0)
}

pub fn key() -> ChamberKey {
    key_ref().clone()
}

pub fn unlock() -> Unlock<'static> {
    Unlock::Key(key_ref())
}

pub fn chamber() -> ChamberId {
    ChamberId::new(7).unwrap()
}
