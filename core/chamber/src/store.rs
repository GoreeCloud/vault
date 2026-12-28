// SPDX-License-Identifier: GPL-3.0-only
//! One sealed chamber in one SQLite file, checked against an outside counter.
//!
//! The file has two slots. A new save goes into the free slot while the current
//! one stays untouched. The counter then switches to it in a single step, and
//! the old slot is cleared. Whatever interrupts this, the save that the counter
//! names is complete in one of the slots.
//!
//! SQLite supplies atomic, durable writes and keeps other programs out for as
//! long as a chamber is open. It is not trusted for secrecy or authenticity;
//! the sealed values provide both.

use crate::anchor::{Anchor, AnchorError, Mark, StoreId, Wear};
use crate::body::Body;
use crate::envelope::{self, EnvelopeError, Header, MAX_SEALED};
use crate::review::Reviewed;
use crate::unlock::{ChamberKey, Unlock};
use goreecloud_vault_catalog::ChamberId;
use rusqlite::config::DbConfig;
use rusqlite::{Connection, ErrorCode, OpenFlags, Transaction, TransactionBehavior, params};
use std::path::{Path, PathBuf};

const TABLE: &str = "CREATE TABLE chamber (slot INTEGER PRIMARY KEY CHECK (slot IN (1, 2)), sealed BLOB NOT NULL) STRICT";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StoreError {
    /// Wrong secret, damage, or not a chamber file. Deliberately not separated.
    Unreadable,
    WrongChamber,
    /// Not the save the counter calls current.
    Stale,
    /// The counter does not know this store. Restoring needs a decision.
    Unanchored,
    /// The counter gave no answer, so nothing can be called current.
    AnchorUnavailable,
    /// The chamber is already open somewhere.
    Busy,
    /// The file was moved or replaced while open. The save was not made.
    Moved,
    /// Uncertain whether the save landed. Reopen to find out.
    Interrupted,
    /// The counter reached its write limit. The save was not made, and trying
    /// again will not help. The chamber still opens as it was.
    LimitReached,
    /// The counter had too many changes in a short time. The save was not made.
    /// The chamber stays open, and saving works again after a while.
    TryLater,
    /// The counter has no room for another chamber. None was made.
    NoRoom,
    /// More than a chamber can hold. Nothing was changed.
    InvalidContents,
    AlreadyExists,
    /// The backup does not hold the save that was agreed to.
    BackupMismatch,
    /// Nothing was changed.
    Refused,
    /// Checking a passphrase needs 256 MiB. The passphrase may be right.
    NoMemory,
}

impl From<EnvelopeError> for StoreError {
    fn from(error: EnvelopeError) -> Self {
        match error {
            EnvelopeError::Unreadable => Self::Unreadable,
            EnvelopeError::InvalidBody => Self::InvalidContents,
            EnvelopeError::NoRandomness => Self::Refused,
            EnvelopeError::NoMemory => Self::NoMemory,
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
        // Keep the lock between transactions, until this connection closes.
        db.pragma_update_and_check(None, "locking_mode", "EXCLUSIVE", |_| Ok(()))?;
        db.pragma_update_and_check(None, "journal_mode", "DELETE", |_| Ok(()))?;
        db.pragma_update(None, "synchronous", "EXTRA")?;
        // Overwrite replaced ciphertext instead of leaving older saves behind.
        db.pragma_update_and_check(None, "secure_delete", "ON", |_| Ok(()))?;
        Ok(db)
    };
    setup().map_err(unreadable)
}

/// Take the only lock there is. It is held until the connection closes.
fn lock(db: &mut Connection) -> Result<Transaction<'_>, StoreError> {
    db.transaction_with_behavior(TransactionBehavior::Exclusive)
        .map_err(unreadable)
}

/// One occupied slot. Its header is only a claim until the save is opened.
struct Stored {
    slot: i64,
    header: Header,
    sealed: Vec<u8>,
}

/// What the file holds: one save, or two around an interruption.
fn saves(tx: &Transaction<'_>, chamber: ChamberId) -> Result<Vec<Stored>, StoreError> {
    let read = || -> rusqlite::Result<Vec<(i64, Option<Vec<u8>>)>> {
        let expected: bool = tx.query_row(
            "SELECT count(*) = 1 AND max(sql) IS ?1 FROM sqlite_schema",
            [TABLE],
            |row| row.get(0),
        )?;
        if !expected {
            return Ok(Vec::new());
        }
        // An oversized value is never loaded.
        tx.prepare(
            "SELECT slot, CASE WHEN length(sealed) <= ?1 THEN sealed END FROM chamber ORDER BY slot",
        )?
        .query_map([MAX_SEALED as i64], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect()
    };
    let found: Vec<Stored> = read()
        .map_err(unreadable)?
        .into_iter()
        .filter_map(|(slot, sealed)| {
            let sealed = sealed?;
            let header = Header::parse(&sealed)?; // damaged; the other slot decides
            Some(Stored {
                slot,
                header,
                sealed,
            })
        })
        .collect();
    let first = found.first().ok_or(StoreError::Unreadable)?.header;
    if found.iter().any(|f| f.header.store != first.store) {
        return Err(StoreError::Unreadable); // two stores were mixed
    }
    if found.iter().any(|f| f.header.chamber != chamber) {
        return Err(StoreError::WrongChamber);
    }
    Ok(found)
}

/// Where the save is that the counter calls current.
fn current(found: &[Stored], anchor: &impl Anchor) -> Result<usize, StoreError> {
    let mark = anchor
        .read(&found[0].header.store)
        .map_err(anchor_failed)?
        .ok_or(StoreError::Unanchored)?;
    let mut marks = found.iter().map(|f| f.header.mark);
    marks.position(|m| m == mark).ok_or(StoreError::Stale)
}

/// Whether this is the very next save, and under another key.
fn follows(next: &Header, now: &Header) -> bool {
    Some(next.mark.generation) == now.mark.generation.checked_add(1) && next.key != now.key
}

fn put(tx: &Transaction<'_>, slot: i64, sealed: &[u8]) -> rusqlite::Result<usize> {
    tx.execute(
        "INSERT INTO chamber VALUES (?1, ?2) ON CONFLICT (slot) DO UPDATE SET sealed = excluded.sealed",
        params![slot, sealed],
    )
}

/// Remove the save that is not current. Failure is harmless: the counter still
/// says which one counts, and the next save or opening tries again.
fn clear_all_but(db: &mut Connection, slot: i64) {
    let _ = db.execute("DELETE FROM chamber WHERE slot <> ?1", [slot]);
}

/// Identity of the file at a path, to notice when another one takes its place.
#[cfg(unix)]
fn identity(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let found = std::fs::symlink_metadata(path).ok()?;
    Some((found.dev(), found.ino()))
}

/// Not checked on this platform.
#[cfg(not(unix))]
fn identity(path: &Path) -> Option<(u64, u64)> {
    path.exists().then_some((0, 0))
}

fn anchor_failed(error: AnchorError) -> StoreError {
    match error {
        AnchorError::Unavailable => StoreError::AnchorUnavailable,
        AnchorError::Unknown => StoreError::Unanchored,
        AnchorError::AlreadyRegistered | AnchorError::Conflict => StoreError::Stale,
        AnchorError::Exhausted => StoreError::LimitReached,
        AnchorError::Later => StoreError::TryLater,
        AnchorError::Full => StoreError::NoRoom,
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

/// A save that is written and not current yet.
pub(crate) struct Next {
    header: Header,
    key: ChamberKey,
}

pub struct ChamberStore<A: Anchor> {
    db: Connection,
    path: PathBuf,
    identity: Option<(u64, u64)>,
    key: ChamberKey,
    anchor: A,
    header: Header,
    /// Slot of the current save.
    slot: i64,
    /// False after an uncertain save. Only reopening can clear it.
    certain: bool,
}

impl<A: Anchor> ChamberStore<A> {
    pub fn create(
        path: &Path,
        key: ChamberKey,
        mut anchor: A,
        chamber: ChamberId,
        body: &Body,
    ) -> Result<Self, StoreError> {
        let mut store: StoreId = [0; 16];
        getrandom::fill(&mut store).map_err(|_| StoreError::Refused)?;
        let (header, sealed) = envelope::seal(&key, store, chamber, 1, body)?;
        claim(path)?;
        // Registered last: until then the file is only an unused draft, and a
        // refusal leaves nothing behind in the counter.
        let mut write = || {
            let mut db = connect(path)?;
            let tx = lock(&mut db)?;
            tx.execute_batch(TABLE)
                .and_then(|()| put(&tx, 1, &sealed))
                .and_then(|_| tx.commit())
                .map_err(|_| StoreError::Refused)?;
            anchor
                .register(&store, header.mark)
                .map_err(anchor_failed)?;
            Ok(db)
        };
        match write() {
            Ok(db) => Ok(Self {
                db,
                path: path.to_owned(),
                identity: identity(path),
                key,
                anchor,
                header,
                slot: 1,
                certain: true,
            }),
            // An unclear reply may mean that the store now exists: keep it.
            Err(StoreError::AnchorUnavailable) => Err(StoreError::Interrupted),
            Err(error) => {
                let _ = std::fs::remove_file(path); // ours: `claim` made it
                Err(error)
            }
        }
    }

    /// Open the current save. An interrupted one counts only if the counter
    /// had already switched to it; otherwise it is removed.
    pub fn open(
        path: &Path,
        unlock: &Unlock,
        anchor: A,
        chamber: ChamberId,
    ) -> Result<(Self, Body), StoreError> {
        Self::open_as(path, unlock, anchor, chamber, false)
    }

    /// With `finish`, a prepared key counts too if `unlock` opens it, and does
    /// not open the current save. See `LiveChamber::open_and_finish`.
    pub(crate) fn open_as(
        path: &Path,
        unlock: &Unlock,
        mut anchor: A,
        chamber: ChamberId,
        finish: bool,
    ) -> Result<(Self, Body), StoreError> {
        let mut db = connect(path)?;
        let tx = lock(&mut db)?;
        let mut found = saves(&tx, chamber)?;
        drop(tx); // the file stays locked
        let at = current(&found, &anchor)?;
        let Stored {
            slot,
            sealed,
            header,
        } = found.swap_remove(at);
        let (now, next) = (header, found.pop().filter(|_| finish));
        let (slot, (header, key, body)) = match (envelope::open(unlock, &sealed), next) {
            (Err(EnvelopeError::Unreadable), Some(next)) if follows(&next.header, &now) => {
                let opened = envelope::open(unlock, &next.sealed)?;
                anchor
                    .advance(&now.store, now.mark, next.header.mark)
                    .map_err(anchor_failed)?;
                (next.slot, opened)
            }
            (opened, _) => (slot, opened?),
        };
        // Only after authentication: nothing is removed on a mere claim.
        clear_all_but(&mut db, slot);
        let store = Self {
            db,
            path: path.to_owned(),
            identity: identity(path),
            key,
            anchor,
            header,
            slot,
            certain: true,
        };
        Ok((store, body))
    }

    /// Replace the chamber's contents.
    ///
    /// `Refused` and `InvalidContents` mean nothing happened and saving may be
    /// tried again; after `TryLater`, only once some time has passed.
    /// `LimitReached` also means nothing happened, but every later save will be
    /// refused too. After any other error this handle refuses to save until the
    /// chamber is reopened, which also shows whether the save landed.
    pub fn save(&mut self, body: &Body) -> Result<(), StoreError> {
        self.save_with_key(body, self.key.clone())
    }

    /// Save under a new key, so that the earlier passphrase, recovery key and
    /// chamber key open neither this save nor any later one.
    ///
    /// The change happens together with the save. If it is interrupted, exactly
    /// one of the two passphrases opens the chamber afterwards.
    pub(crate) fn save_with_key(&mut self, body: &Body, key: ChamberKey) -> Result<(), StoreError> {
        let next = self.prepare(body, key)?;
        self.switch(next)
    }

    /// The first half of a save. The current one is untouched and still counts,
    /// and whoever does not go on to [`Self::switch`] has changed nothing.
    pub(crate) fn prepare(&mut self, body: &Body, key: ChamberKey) -> Result<Next, StoreError> {
        if !self.certain {
            return Err(StoreError::Interrupted);
        }
        let Header {
            store,
            chamber,
            mark,
            ..
        } = self.header;
        let generation = mark.generation.checked_add(1).ok_or(StoreError::Refused)?;
        let (next, sealed) = envelope::seal(&key, store, chamber, generation, body)?;

        // 1. Store the new save beside the current one.
        let free = 3 - self.slot;
        let tx = lock(&mut self.db).map_err(|_| StoreError::Refused)?;
        put(&tx, free, &sealed)
            .and_then(|_| tx.commit())
            .map_err(|_| StoreError::Refused)?;
        Ok(Next { header: next, key })
    }

    /// Remove what [`Self::prepare`] wrote.
    pub(crate) fn forget_next(&mut self) {
        clear_all_but(&mut self.db, self.slot);
    }

    pub(crate) fn switch(&mut self, next: Next) -> Result<(), StoreError> {
        let Next { header: next, key } = next;
        let Header { store, mark, .. } = self.header;
        let free = 3 - self.slot;
        // Something else may have been saved, or tried, meanwhile. Then this one is
        // gone, and the counter must never name a save that is not there.
        if !self.certain || self.header_in(free)? != Some(next) {
            return Err(StoreError::Refused);
        }

        // 2. Switch. Never to a save that nobody could find afterwards.
        self.certain = false;
        if self.identity.is_none() || identity(&self.path) != self.identity {
            return Err(StoreError::Moved);
        }
        match self.anchor.advance(&store, mark, next.mark) {
            Ok(()) => {}
            // Remove the refused save, or a backup would show it as the newest.
            // Look first: only the counter knows that it is not the current one.
            Err(refused @ (AnchorError::Exhausted | AnchorError::Later))
                if self.anchor.read(&store) == Ok(Some(mark)) =>
            {
                clear_all_but(&mut self.db, self.slot);
                self.certain = true;
                return Err(anchor_failed(refused));
            }
            Err(AnchorError::Unavailable | AnchorError::Exhausted | AnchorError::Later) => {
                return Err(StoreError::Interrupted);
            }
            Err(other) => return Err(anchor_failed(other)),
        }
        self.header = next;
        self.key = key;
        self.slot = free;
        self.certain = true;

        // 3. Remove the old save.
        clear_all_but(&mut self.db, free);
        Ok(())
    }

    /// Keep a copy to reopen the chamber without asking for the passphrase.
    pub fn key(&self) -> &ChamberKey {
        &self.key
    }

    pub fn mark(&self) -> Mark {
        self.header.mark
    }

    pub fn store_id(&self) -> StoreId {
        self.header.store
    }

    fn header_in(&self, slot: i64) -> Result<Option<Header>, StoreError> {
        let sql = "SELECT sealed FROM chamber WHERE slot = ?1";
        let mut found = self.db.prepare(sql).map_err(unreadable)?;
        let mut found = found.query([slot]).map_err(unreadable)?;
        let row = found.next().map_err(unreadable)?;
        let sealed: Option<Vec<u8>> = row.map(|row| row.get(0)).transpose().map_err(unreadable)?;
        Ok(sealed.and_then(|sealed| Header::parse(&sealed)))
    }

    /// The current save exactly as it is stored.
    pub(crate) fn sealed(&self) -> Result<Vec<u8>, StoreError> {
        if !self.certain {
            return Err(StoreError::Interrupted);
        }
        let sql = "SELECT sealed FROM chamber WHERE slot = ?1";
        let sealed: Vec<u8> = self
            .db
            .query_row(sql, [self.slot], |row| row.get(0))
            .map_err(unreadable)?;
        let same = Header::parse(&sealed) == Some(self.header);
        same.then_some(sealed).ok_or(StoreError::Unreadable)
    }

    /// How much use the counter has left, or `None` if it does not wear out.
    pub fn wear(&self) -> Result<Option<Wear>, StoreError> {
        self.anchor.wear().map_err(anchor_failed)
    }
}

/// What the counter says about a file, without opening it: `Ok` if it knows one
/// of its saves as the current one. The file is not authenticated here, so use
/// the answer only to tell a person what comes next.
pub fn check(path: &Path, anchor: &impl Anchor, chamber: ChamberId) -> Result<(), StoreError> {
    let mut db = connect(path)?;
    let tx = lock(&mut db)?;
    current(&saves(&tx, chamber)?, anchor).map(drop)
}

/// Whether a second save lies beside the current one, because something was
/// interrupted. Nothing is authenticated here.
pub fn interrupted(path: &Path, chamber: ChamberId) -> Result<bool, StoreError> {
    let mut db = connect(path)?;
    let tx = lock(&mut db)?;
    Ok(saves(&tx, chamber)?.len() > 1)
}

/// Open a copy without asking whether it is current. Newest first; a copy made
/// during a save can hold two saves, and each one that this secret opens is
/// shown. The copy itself is not changed.
pub fn review_backup(
    path: &Path,
    unlock: &Unlock,
    chamber: ChamberId,
) -> Result<Vec<Reviewed>, StoreError> {
    let mut db = connect(path)?;
    let tx = lock(&mut db)?;
    let mut found = Vec::new();
    for stored in saves(&tx, chamber)? {
        match envelope::open(unlock, &stored.sealed) {
            Ok((header, key, body)) => found.push(Reviewed { header, key, body }),
            Err(EnvelopeError::Unreadable) => {}
            Err(error) => return Err(error.into()),
        }
    }
    if found.is_empty() {
        return Err(StoreError::Unreadable);
    }
    found.sort_by_key(|save| std::cmp::Reverse(save.header.mark.generation));
    Ok(found)
}

/// Restore a backup into a new file, as a new store with its own counter entry.
///
/// `accepted` is the exact save the person agreed to after seeing its age.
/// The passphrase and recovery key of that save keep working for the new store.
/// The backup, any existing chamber and its counter are left untouched. If the
/// new store takes the place of an earlier one, `retire` that one afterwards.
pub fn restore_backup<A: Anchor>(
    backup: &Path,
    destination: &Path,
    unlock: &Unlock,
    anchor: A,
    chamber: ChamberId,
    accepted: Mark,
) -> Result<ChamberStore<A>, StoreError> {
    let Reviewed { key, body, .. } = review_backup(backup, unlock, chamber)?
        .into_iter()
        .find(|save| save.mark() == accepted)
        .ok_or(StoreError::BackupMismatch)?;
    ChamberStore::create(destination, key, anchor, chamber, &body)
}

/// Make sure that no file of a store ever opens again, because a restored one
/// has taken its place. Whoever kept its very last file could otherwise put
/// that back, and it would open.
///
/// The counter is moved on to a save that nobody made. Its label is random and
/// not kept, and the counter never goes back. The files stay as they are, and
/// can still be restored from. A store that the counter does not know needs
/// nothing.
///
/// `Ok` means that it is certain. After an error the store may still open, and
/// it can simply be tried again.
pub fn retire(anchor: &mut impl Anchor, store: &StoreId) -> Result<(), StoreError> {
    let Some(last) = anchor.read(store).map_err(anchor_failed)? else {
        return Ok(());
    };
    let mut nobody = Mark {
        generation: last.generation.checked_add(1).ok_or(StoreError::Refused)?,
        save: [0; 24],
    };
    getrandom::fill(&mut nobody.save).map_err(|_| StoreError::Refused)?;
    match anchor.advance(store, last, nobody) {
        Ok(()) => Ok(()),
        // The reply may be lost or wrong. Only what the counter names counts.
        Err(error) => match anchor.read(store) {
            Ok(Some(now)) if now == nobody => Ok(()),
            Ok(_) => Err(anchor_failed(error)),
            Err(silent) => Err(anchor_failed(silent)),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anchor::{advanced, registered};
    use crate::contents::SaveLabel;
    use goreecloud_vault_catalog::RecordKind;

    #[derive(Default)]
    struct Memory(Option<Mark>);

    impl Anchor for Memory {
        fn read(&self, _: &StoreId) -> Result<Option<Mark>, AnchorError> {
            Ok(self.0)
        }
        fn register(&mut self, _: &StoreId, first: Mark) -> Result<(), AnchorError> {
            self.0 = Some(registered(self.0, first)?);
            Ok(())
        }
        fn advance(&mut self, _: &StoreId, now: Mark, next: Mark) -> Result<(), AnchorError> {
            self.0 = Some(advanced(self.0, now, next)?);
            Ok(())
        }
        fn wear(&self) -> Result<Option<Wear>, AnchorError> {
            Ok(None)
        }
    }

    /// Beyond the last number there is nothing to move on to.
    #[test]
    fn a_store_at_the_last_number_is_not_called_retired() {
        let last = Mark {
            generation: u64::MAX,
            save: [1; 24],
        };
        let mut anchor = Memory(Some(last));
        assert_eq!(retire(&mut anchor, &[7; 16]), Err(StoreError::Refused));
        assert_eq!(anchor.0, Some(last));
    }

    /// Answers once, and falls silent while the store is being retired.
    struct FallsSilent {
        asked: std::cell::Cell<bool>,
        last: Mark,
    }

    impl Anchor for FallsSilent {
        fn read(&self, _: &StoreId) -> Result<Option<Mark>, AnchorError> {
            if self.asked.replace(true) {
                return Err(AnchorError::Unavailable);
            }
            Ok(Some(self.last))
        }
        fn register(&mut self, _: &StoreId, _: Mark) -> Result<(), AnchorError> {
            unreachable!("nothing is registered")
        }
        fn advance(&mut self, _: &StoreId, _: Mark, _: Mark) -> Result<(), AnchorError> {
            Err(AnchorError::Later)
        }
        fn wear(&self) -> Result<Option<Wear>, AnchorError> {
            Err(AnchorError::Unavailable)
        }
    }

    #[test]
    fn a_counter_that_falls_silent_has_not_retired_anything() {
        let last = Mark {
            generation: 3,
            save: [1; 24],
        };
        let mut anchor = FallsSilent {
            asked: false.into(),
            last,
        };
        let retired = retire(&mut anchor, &[7; 16]);
        assert_eq!(retired, Err(StoreError::AnchorUnavailable));
    }

    /// The disk fills up while the new save is stored beside the current one.
    #[test]
    fn a_full_disk_refuses_the_save_and_changes_nothing() {
        let name = format!("vault-chamber-full-{}.db", std::process::id());
        let path = std::env::temp_dir().join(name);
        let chamber = ChamberId::new(7).unwrap();
        let key = ChamberKey::for_test(0x41);
        let empty = Body::default();
        let mut store =
            ChamberStore::create(&path, key, Memory::default(), chamber, &empty).unwrap();
        let pages: i64 = store
            .db
            .pragma_query_value(None, "page_count", |row| row.get(0))
            .unwrap();
        let allow = |store: &ChamberStore<Memory>, pages: i64| {
            store
                .db
                .pragma_update_and_check(None, "max_page_count", pages, |_| Ok(()))
                .unwrap();
        };
        let mut draft = empty.contents.begin(SaveLabel([1; 16])).unwrap();
        let payload = vec![0; 60_000].into();
        draft.add_record(RecordKind::SecureNote, payload).unwrap();
        let large = draft.finish().into();
        allow(&store, pages);
        let before = store.mark();
        assert_eq!(store.save(&large), Err(StoreError::Refused));
        assert_eq!((store.mark(), store.anchor.0), (before, Some(before)));
        allow(&store, 1_000_000);
        store.save(&large).unwrap(); // refused means it can simply be retried
        assert_eq!(store.anchor.0, Some(store.mark()));
        drop(store);
        std::fs::remove_file(&path).unwrap();
    }
}
