// SPDX-License-Identifier: GPL-3.0-only
//! Interruption, replay and recovery. Synthetic data only.

use goreecloud_vault_catalog::{ChamberId, RecordId, RecordKind};
use goreecloud_vault_chamber::anchor::{Anchor, AnchorError, Anchored, Mark, StoreId};
use goreecloud_vault_chamber::contents::{Contents, StoredRecord, StoredReference};
use goreecloud_vault_chamber::envelope::ChamberKey;
use goreecloud_vault_chamber::store::{ChamberStore, StoreError, restore_backup, review_backup};
use rusqlite::{Connection, OptionalExtension, params};
use std::cell::Cell;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

const MARKER: &str = "SYNTHETIC-CHAMBER-MARKER";

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Fault {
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
struct TestAnchor {
    db: Rc<Connection>,
    fault: Rc<Cell<Fault>>,
    /// Block this path once, right after the next `prepare` is recorded.
    obstruct: Rc<Cell<Option<PathBuf>>>,
}

impl TestAnchor {
    fn at(path: &Path) -> Self {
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

struct Scratch {
    dir: PathBuf,
    anchor: TestAnchor,
}

impl Scratch {
    fn new() -> Self {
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

    fn file(&self) -> PathBuf {
        self.dir.join("chamber.db")
    }

    fn create(&self, contents: &Contents) -> ChamberStore<TestAnchor> {
        ChamberStore::create(
            &self.file(),
            key(),
            self.anchor.clone(),
            chamber(),
            contents,
        )
        .unwrap()
    }

    fn open(&self) -> Result<(ChamberStore<TestAnchor>, Contents), StoreError> {
        ChamberStore::open(&self.file(), key(), self.anchor.clone(), chamber())
    }

    /// Generation held by the file, after a successful open.
    fn generation(&self) -> u64 {
        let (store, found) = self.open().map_err(|e| format!("{e:?}")).unwrap();
        let generation = store.mark().generation;
        assert!(found == contents(generation, 20), "one complete save");
        generation
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn key() -> ChamberKey {
    ChamberKey::new([0x41; 32])
}

fn chamber() -> ChamberId {
    ChamberId::new(7).unwrap()
}

fn id(n: u64) -> RecordId {
    RecordId::new(n).unwrap()
}

/// Contents that name their generation everywhere, so a mixture would show.
fn contents(generation: u64, records: u64) -> Contents {
    Contents {
        records: (1..=records)
            .map(|n| StoredRecord {
                id: id(n),
                kind: RecordKind::Password,
                payload: format!("{MARKER}-{n}-{generation}-{}", "x".repeat(400))
                    .into_bytes()
                    .into(),
            })
            .collect(),
        issued: (1..=records + generation).map(id).collect(),
        links: vec![(id(1), id(2))],
        references: vec![StoredReference {
            reference: format!("vault://example/save-{generation}"),
            record: id(1),
            retired: false,
        }],
    }
}

fn failure<T>(result: Result<T, StoreError>) -> StoreError {
    result.err().expect("expected a refusal")
}

#[test]
fn saves_and_reopens() {
    let scratch = Scratch::new();
    let mut store = scratch.create(&contents(1, 20));
    for generation in 2..=5 {
        store.save(&contents(generation, 20)).unwrap();
    }
    drop(store);
    assert_eq!(scratch.generation(), 5);
}

#[test]
fn wrong_key_and_wrong_chamber_are_refused() {
    let scratch = Scratch::new();
    drop(scratch.create(&contents(1, 20)));
    let other_key = ChamberKey::new([0x42; 32]);
    let wrong = ChamberStore::open(
        &scratch.file(),
        other_key,
        scratch.anchor.clone(),
        chamber(),
    );
    assert_eq!(failure(wrong), StoreError::Unreadable);
    let other = ChamberId::new(8).unwrap();
    let wrong = ChamberStore::open(&scratch.file(), key(), scratch.anchor.clone(), other);
    assert_eq!(failure(wrong), StoreError::WrongChamber);
}

#[test]
fn an_older_complete_file_is_refused() {
    let scratch = Scratch::new();
    let mut store = scratch.create(&contents(1, 20));
    let old = std::fs::read(scratch.file()).unwrap();
    store.save(&contents(2, 20)).unwrap();
    drop(store);
    let new = std::fs::read(scratch.file()).unwrap();
    std::fs::write(scratch.file(), old).unwrap();
    assert_eq!(failure(scratch.open()), StoreError::Stale);
    std::fs::write(scratch.file(), new).unwrap();
    assert_eq!(scratch.generation(), 2);
}

/// Two histories of one store reach the same number. The counter tells them
/// apart by the save label, not the number.
#[test]
fn a_rival_save_with_the_same_generation_is_refused() {
    let scratch = Scratch::new();
    drop(scratch.create(&contents(1, 20)));
    let rival = Scratch::new();
    std::fs::copy(scratch.file(), rival.file()).unwrap();
    std::fs::copy(scratch.dir.join("anchor.db"), rival.dir.join("anchor.db")).unwrap();
    let rival_anchor = TestAnchor::at(&rival.dir.join("anchor.db"));
    let (mut other, _) = ChamberStore::open(&rival.file(), key(), rival_anchor, chamber()).unwrap();
    other.save(&contents(2, 20)).unwrap();
    drop(other);

    scratch.open().unwrap().0.save(&contents(2, 20)).unwrap();
    std::fs::copy(rival.file(), scratch.file()).unwrap();
    assert_eq!(failure(scratch.open()), StoreError::Stale);
}

/// Every point where a save can be cut short, including lost replies.
#[test]
fn an_interrupted_save_is_finished_or_abandoned_on_reopening() {
    for (fault, error, lands_on) in [
        (Fault::BeforePrepare, StoreError::AnchorUnavailable, 1),
        (Fault::AfterPrepare, StoreError::AnchorUnavailable, 1),
        (Fault::BeforeSettle, StoreError::Interrupted, 2),
        (Fault::AfterSettle, StoreError::Interrupted, 2),
    ] {
        let scratch = Scratch::new();
        let mut store = scratch.create(&contents(1, 20));
        scratch.anchor.fault.set(fault);
        assert_eq!(failure(store.save(&contents(2, 20))), error, "{fault:?}");
        scratch.anchor.fault.set(Fault::None);
        let again = failure(store.save(&contents(2, 20)));
        assert_eq!(again, StoreError::Interrupted, "must be reopened first");
        drop(store);

        assert_eq!(scratch.generation(), lands_on, "{fault:?}");
        let (mut store, _) = scratch.open().unwrap();
        store.save(&contents(lands_on + 1, 20)).unwrap();
        drop(store);
        assert_eq!(scratch.generation(), lands_on + 1, "{fault:?}");
    }
}

/// The disk fails before the save starts, or after the counter was told.
#[test]
fn a_failed_write_keeps_the_previous_save() {
    let scratch = Scratch::new();
    let mut store = scratch.create(&contents(1, 20));
    // SQLite cannot use its journal while a directory has that name.
    let journal = scratch.dir.join("chamber.db-journal");
    std::fs::create_dir(&journal).unwrap();
    assert_eq!(failure(store.save(&contents(2, 20))), StoreError::Refused);
    std::fs::remove_dir(&journal).unwrap();
    store.save(&contents(2, 20)).unwrap(); // refused means nothing happened

    scratch.anchor.obstruct.set(Some(journal.clone()));
    let error = failure(store.save(&contents(3, 20)));
    assert_eq!(error, StoreError::Interrupted);
    assert!(journal.is_dir(), "the write failed after prepare");
    std::fs::remove_dir(&journal).unwrap();
    drop(store);
    assert_eq!(scratch.generation(), 2);
    scratch.open().unwrap().0.save(&contents(3, 20)).unwrap();
    assert_eq!(scratch.generation(), 3);
}

#[test]
fn without_a_counter_answer_nothing_is_called_current() {
    let scratch = Scratch::new();
    drop(scratch.create(&contents(1, 20)));
    scratch.anchor.fault.set(Fault::Read);
    assert_eq!(failure(scratch.open()), StoreError::AnchorUnavailable);
    scratch.anchor.fault.set(Fault::None);
    scratch.anchor.db.execute("DELETE FROM anchor", []).unwrap();
    assert_eq!(failure(scratch.open()), StoreError::Unanchored);
}

#[test]
fn a_second_writer_is_told_to_reopen() {
    let scratch = Scratch::new();
    let mut first = scratch.create(&contents(1, 20));
    let (mut second, _) = scratch.open().unwrap();
    first.save(&contents(2, 20)).unwrap();
    assert_eq!(failure(second.save(&contents(2, 20))), StoreError::Changed);
    assert_eq!(scratch.generation(), 2);

    let blocker = Connection::open(scratch.file()).unwrap();
    blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
    assert_eq!(failure(first.save(&contents(3, 20))), StoreError::Busy);
    assert_eq!(failure(scratch.open()), StoreError::Busy);
    drop(blocker);
    first.save(&contents(3, 20)).unwrap(); // busy changed nothing
    assert_eq!(scratch.generation(), 3);
}

#[test]
fn invalid_contents_change_nothing() {
    let scratch = Scratch::new();
    let mut store = scratch.create(&contents(1, 20));
    let mut bad = contents(2, 20);
    bad.links = vec![(id(1), id(999))];
    assert_eq!(failure(store.save(&bad)), StoreError::InvalidContents);
    store.save(&contents(2, 20)).unwrap();
    drop(store);
    assert_eq!(scratch.generation(), 2);
}

#[test]
fn older_pages_in_a_newer_file_are_refused() {
    let scratch = Scratch::new();
    let mut store = scratch.create(&contents(1, 20));
    let old = std::fs::read(scratch.file()).unwrap();
    store.save(&contents(2, 20)).unwrap();
    drop(store);
    let new = std::fs::read(scratch.file()).unwrap();
    let mut refused = 0;
    for (page, (before, after)) in old.chunks(4096).zip(new.chunks(4096)).enumerate() {
        if before == after {
            continue;
        }
        let mut mixed = new.clone();
        mixed[page * 4096..][..4096].copy_from_slice(before);
        std::fs::write(scratch.file(), mixed).unwrap();
        match scratch.open() {
            Ok((_, found)) => assert!(found == contents(2, 20), "page {page}"),
            Err(_) => refused += 1,
        }
    }
    assert!(refused > 1, "the value must span several pages");
}

/// A backup is authentic but not current. Using it takes an explicit choice,
/// makes a separate store, and leaves the original alone.
#[test]
fn restoring_a_backup_is_deliberate_and_separate() {
    let scratch = Scratch::new();
    let mut store = scratch.create(&contents(1, 20));
    let backup = scratch.dir.join("backup.db");
    std::fs::copy(scratch.file(), &backup).unwrap();
    store.save(&contents(2, 20)).unwrap();
    let current = store.mark();
    drop(store);

    let as_current = ChamberStore::open(&backup, key(), scratch.anchor.clone(), chamber());
    assert_eq!(failure(as_current), StoreError::Stale);
    let (mark, found) = review_backup(&backup, &key(), chamber()).unwrap();
    assert_eq!(mark.generation, 1);
    assert!(found == contents(1, 20));

    let restored = scratch.dir.join("restored.db");
    let restore = |destination: &Path, accepted: Mark| {
        let anchor = scratch.anchor.clone();
        restore_backup(&backup, destination, key(), anchor, chamber(), accepted)
    };
    assert_eq!(failure(restore(&restored, current)), StoreError::Changed);
    assert!(!restored.exists());
    let existing = failure(restore(&scratch.file(), mark));
    assert_eq!(existing, StoreError::AlreadyExists);

    let mut copy = restore(&restored, mark).unwrap();
    copy.save(&contents(2, 20)).unwrap();
    drop(copy);
    let (_, found) =
        ChamberStore::open(&restored, key(), scratch.anchor.clone(), chamber()).unwrap();
    assert!(found == contents(2, 20));
    assert_eq!(scratch.generation(), 2, "the original still opens");
}

#[test]
fn failed_creation_leaves_no_file() {
    let scratch = Scratch::new();
    scratch.anchor.fault.set(Fault::BeforePrepare);
    let anchor = scratch.anchor.clone();
    let made = ChamberStore::create(&scratch.file(), key(), anchor, chamber(), &contents(1, 20));
    assert_eq!(failure(made), StoreError::AnchorUnavailable);
    assert!(!scratch.file().exists());
}

#[test]
fn files_with_any_other_schema_are_refused() {
    for extra in [
        "CREATE TABLE more (x)",
        "CREATE TRIGGER t AFTER UPDATE ON chamber BEGIN DELETE FROM chamber; END",
        "CREATE VIEW v AS SELECT 1",
    ] {
        let scratch = Scratch::new();
        drop(scratch.create(&contents(1, 20)));
        let hostile = Connection::open(scratch.file()).unwrap();
        hostile.execute_batch(extra).unwrap();
        drop(hostile);
        assert_eq!(failure(scratch.open()), StoreError::Unreadable, "{extra}");
    }
    let scratch = Scratch::new();
    std::fs::write(
        scratch.file(),
        b"not a database, but long enough to be read",
    )
    .unwrap();
    assert_eq!(failure(scratch.open()), StoreError::Unreadable);
}

#[test]
fn nothing_readable_reaches_the_disk() {
    let scratch = Scratch::new();
    let mut store = scratch.create(&contents(1, 20));
    store.save(&contents(2, 20)).unwrap();
    for entry in std::fs::read_dir(&scratch.dir).unwrap() {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap();
        for text in [MARKER, "vault://"] {
            assert!(!bytes.windows(text.len()).any(|w| w == text.as_bytes()));
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(scratch.file()).unwrap().permissions();
        assert_eq!(mode.mode() & 0o777, 0o600);
    }
}

/// Kill a writer without warning, many times, with a counter that also has to
/// survive. Process death only: this does not simulate power loss.
#[test]
fn a_killed_writer_always_leaves_one_current_save() {
    let scratch = Scratch::new();
    drop(scratch.create(&contents(1, 20)));
    let mut reached = 1;
    for round in 0..40_u64 {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "crash_writer", "--nocapture"])
            .env("VAULT_CHAMBER_TEST_DIR", &scratch.dir)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut acknowledged = 0;
        let mut lines = BufReader::new(child.stdout.take().unwrap())
            .lines()
            .map_while(Result::ok)
            .filter_map(|line| line.strip_prefix("saved ")?.parse::<u64>().ok());
        if let Some(first) = lines.next() {
            acknowledged = first;
        }
        std::thread::sleep(Duration::from_micros(230 * round));
        child.kill().unwrap();
        child.wait().unwrap();
        acknowledged = lines.last().unwrap_or(acknowledged);
        let found = scratch.generation();
        assert!(acknowledged > reached, "the writer made progress");
        assert!(found >= acknowledged, "an acknowledged save was lost");
        reached = found;
    }
}

/// Helper process for the kill test. Does nothing in an ordinary run.
#[test]
fn crash_writer() {
    let Some(dir) = std::env::var_os("VAULT_CHAMBER_TEST_DIR").map(PathBuf::from) else {
        return;
    };
    let anchor = TestAnchor::at(&dir.join("anchor.db"));
    let (mut store, _) =
        ChamberStore::open(&dir.join("chamber.db"), key(), anchor, chamber()).unwrap();
    loop {
        let generation = store.mark().generation + 1;
        store.save(&contents(generation, 20)).unwrap();
        println!("\nsaved {generation}");
    }
}

/// Writes a chamber for `qualification/storage/read_chamber.py`, a separate
/// reader made from the format document.
#[test]
#[ignore = "writes a file for the independent reader"]
fn write_sample() {
    let dir = PathBuf::from(std::env::var_os("VAULT_CHAMBER_SAMPLE_DIR").unwrap());
    let anchor = TestAnchor::at(&dir.join("anchor.db"));
    let file = dir.join("chamber.db");
    let mut store =
        ChamberStore::create(&file, key(), anchor, chamber(), &contents(1, 20)).unwrap();
    store.save(&contents(2, 20)).unwrap();
}
