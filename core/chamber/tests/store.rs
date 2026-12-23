// SPDX-License-Identifier: GPL-3.0-only
//! Interruption, replay and recovery. Synthetic data only.

mod support;

use goreecloud_vault_catalog::{ChamberId, RecordKind};
use goreecloud_vault_chamber::anchor::{Mark, Wear};
use goreecloud_vault_chamber::body::Body;
use goreecloud_vault_chamber::contents::{Contents, MAX_PAYLOAD, Named};
use goreecloud_vault_chamber::store::{ChamberStore, StoreError, restore_backup, review_backup};
use goreecloud_vault_chamber::unlock::Unlock;
use rusqlite::Connection;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use support::{Fault, PASSPHRASE, Scratch, TestAnchor, chamber, key, passphrase, unlock};

const MARKER: &str = "SYNTHETIC-CHAMBER-MARKER";

trait StoreScratch {
    fn create(&self, body: &Body) -> ChamberStore<TestAnchor>;
    fn open(&self) -> Result<(ChamberStore<TestAnchor>, Body), StoreError>;
    fn generation(&self) -> u64;
}

impl StoreScratch for Scratch {
    fn create(&self, body: &Body) -> ChamberStore<TestAnchor> {
        ChamberStore::create(&self.file(), key(), self.anchor.clone(), chamber(), body).unwrap()
    }

    fn open(&self) -> Result<(ChamberStore<TestAnchor>, Body), StoreError> {
        ChamberStore::open(&self.file(), &unlock(), self.anchor.clone(), chamber())
    }

    /// Generation held by the file, after a successful open.
    fn generation(&self) -> u64 {
        let (store, found) = self.open().map_err(|e| format!("{e:?}")).unwrap();
        let generation = store.mark().generation;
        assert!(is_save(&found.contents, generation), "one complete save");
        generation
    }
}

/// Saves in a closed file, counted without the key.
fn slots(path: &Path) -> i64 {
    Connection::open(path)
        .unwrap()
        .query_row("SELECT count(*) FROM chamber", [], |row| row.get(0))
        .unwrap()
}

/// Contents that name their generation everywhere, so a mixture would show.
fn contents(generation: u64, items: u64) -> Body {
    let made = Contents::default().edit(|draft| {
        let mut first = None;
        for text in payloads(generation, items) {
            let item = draft.add_record(RecordKind::Password, text.into_bytes().into())?;
            draft.link(*first.get_or_insert(item), item).ok();
        }
        let name = format!("vault://example/save-{generation}");
        first.map_or(Ok(()), |item| draft.add_reference(&name, item))
    });
    made.unwrap().0.into()
}

fn payloads(generation: u64, items: u64) -> impl Iterator<Item = String> {
    (1..=items).map(move |n| format!("{MARKER}-{n:02}-{generation}-{}", "x".repeat(400)))
}

/// Whether this is exactly what `contents(generation, 20)` makes.
fn is_save(found: &Contents, generation: u64) -> bool {
    let items = found.items().flat_map(|item| found.values(item));
    let mut texts: Vec<_> = items.map(|v| v.payload.to_vec()).collect();
    texts.sort();
    let expected = payloads(generation, 20).map(String::into_bytes);
    let name = format!("vault://example/save-{generation}");
    let named = matches!(found.named(&name), Named::Item(_));
    texts.into_iter().eq(expected)
        && found.links().count() == 19
        && found.names().len() == 1
        && named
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
    assert_eq!(slots(&scratch.file()), 1, "the old save is cleared");
    assert_eq!(scratch.generation(), 5);
}

#[test]
fn wrong_key_and_wrong_chamber_are_refused() {
    let scratch = Scratch::new();
    drop(scratch.create(&contents(1, 20)));
    let (other_key, _) = support::secrets(PASSPHRASE);
    let wrong = ChamberStore::open(
        &scratch.file(),
        &Unlock::Key(&other_key),
        scratch.anchor.clone(),
        chamber(),
    );
    assert_eq!(failure(wrong), StoreError::Unreadable);
    let other = ChamberId::new(8).unwrap();
    let wrong = ChamberStore::open(&scratch.file(), &unlock(), scratch.anchor.clone(), other);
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
    let (mut other, _) =
        ChamberStore::open(&rival.file(), &unlock(), rival_anchor, chamber()).unwrap();
    other.save(&contents(2, 20)).unwrap();
    drop(other);

    scratch.open().unwrap().0.save(&contents(2, 20)).unwrap();
    std::fs::copy(rival.file(), scratch.file()).unwrap();
    assert_eq!(failure(scratch.open()), StoreError::Stale);
}

#[test]
fn a_save_changes_the_counter_once_and_opening_never_does() {
    let scratch = Scratch::new();
    let changes = || scratch.anchor.changes.get();
    drop(scratch.create(&contents(1, 20)));
    assert_eq!(changes(), 1);
    for generation in 2..=50 {
        let (mut store, _) = scratch.open().unwrap();
        store.save(&contents(generation, 20)).unwrap();
        assert_eq!(changes(), generation);
    }
}

/// The counter fails before or after switching, or its reply is lost.
#[test]
fn a_save_counts_exactly_when_the_counter_switched() {
    for (fault, lands_on) in [(Fault::BeforeAdvance, 1), (Fault::AfterAdvance, 2)] {
        let scratch = Scratch::new();
        let mut store = scratch.create(&contents(1, 20));
        scratch.anchor.fault.set(fault);
        let unclear = failure(store.save(&contents(2, 20)));
        assert_eq!(unclear, StoreError::Interrupted, "{fault:?}");
        scratch.anchor.fault.set(Fault::None);
        let again = failure(store.save(&contents(2, 20)));
        assert_eq!(again, StoreError::Interrupted, "must be reopened first");
        drop(store);
        assert_eq!(slots(&scratch.file()), 2, "both saves are still there");

        assert_eq!(scratch.generation(), lands_on, "{fault:?}");
        assert_eq!(slots(&scratch.file()), 1, "the other one is removed");
        let (mut store, _) = scratch.open().unwrap();
        store.save(&contents(lands_on + 1, 20)).unwrap();
        drop(store);
        assert_eq!(scratch.generation(), lands_on + 1, "{fault:?}");
    }
}

/// The file exactly as it is at the moment of switching must open correctly
/// whether or not the switch happened. This is the crash that matters most.
#[test]
fn a_crash_at_the_moment_of_switching_opens_the_right_save() {
    for switched in [false, true] {
        let scratch = Scratch::new();
        let mut store = scratch.create(&contents(1, 20));
        let before = store.mark();
        let copy = scratch.dir.join("crash.db");
        scratch
            .anchor
            .watch
            .set(Some((scratch.file(), copy.clone())));
        store.save(&contents(2, 20)).unwrap();
        drop(store);
        assert_eq!(slots(&copy), 2);
        std::fs::copy(&copy, scratch.file()).unwrap();
        if !switched {
            let ids = "SELECT store FROM anchor";
            let store = scratch.anchor.db.query_row(ids, [], |row| row.get(0));
            scratch.anchor.put(&store.unwrap(), before);
        }
        assert_eq!(scratch.generation(), 1 + u64::from(switched));
        assert_eq!(slots(&scratch.file()), 1);
    }
}

/// A save that was never switched to must stay dead, even if its file returns.
#[test]
fn an_abandoned_save_cannot_come_back() {
    let scratch = Scratch::new();
    let mut store = scratch.create(&contents(1, 20));
    scratch.anchor.fault.set(Fault::BeforeAdvance);
    assert!(store.save(&contents(2, 20)).is_err());
    scratch.anchor.fault.set(Fault::None);
    drop(store);
    let abandoned = std::fs::read(scratch.file()).unwrap();
    scratch.open().unwrap().0.save(&contents(2, 20)).unwrap();
    let good = std::fs::read(scratch.file()).unwrap();
    std::fs::write(scratch.file(), abandoned).unwrap();
    assert_eq!(failure(scratch.open()), StoreError::Stale);
    std::fs::write(scratch.file(), good).unwrap();
    assert_eq!(scratch.generation(), 2);
}

/// Replacing the file under an open chamber must not strand its next save.
#[test]
fn a_file_replaced_while_open_is_noticed_before_switching() {
    for removed in [false, true] {
        let scratch = Scratch::new();
        let mut store = scratch.create(&contents(1, 20));
        let aside = scratch.dir.join("aside.db");
        std::fs::copy(scratch.file(), &aside).unwrap();
        if removed {
            std::fs::remove_file(scratch.file()).unwrap();
        } else {
            std::fs::rename(&aside, scratch.file()).unwrap();
        }
        assert_eq!(failure(store.save(&contents(2, 20))), StoreError::Moved);
        drop(store);
        if removed {
            std::fs::rename(&aside, scratch.file()).unwrap();
        }
        assert_eq!(scratch.generation(), 1, "the file at the path still opens");
    }
}

/// Damage to the slot that is not current must not matter, and damage to the
/// current one must not promote the other.
#[test]
fn only_the_current_slot_decides() {
    for (damaged, expected) in [(1, Ok(2)), (2, Err(StoreError::Stale))] {
        let scratch = Scratch::new();
        let mut store = scratch.create(&contents(1, 20));
        scratch.anchor.fault.set(Fault::AfterAdvance);
        assert!(store.save(&contents(2, 20)).is_err());
        scratch.anchor.fault.set(Fault::None);
        drop(store);
        let db = Connection::open(scratch.file()).unwrap();
        let spoil = "UPDATE chamber SET sealed = zeroblob(8276) WHERE slot = ?1";
        assert_eq!(db.execute(spoil, [damaged]).unwrap(), 1);
        drop(db);
        let opened = scratch.open().map(|(store, _)| store.mark().generation);
        assert_eq!(opened, expected, "slot {damaged}");
    }
}

/// A valid save of another store, even with the same key, is not accepted.
#[test]
fn saves_of_two_stores_cannot_be_mixed() {
    let (a, b) = (Scratch::new(), Scratch::new());
    drop(a.create(&contents(1, 20)));
    drop(b.create(&contents(1, 20)));
    let other = Connection::open(b.file()).unwrap();
    let sealed: Vec<u8> = other
        .query_row("SELECT sealed FROM chamber", [], |row| row.get(0))
        .unwrap();
    let db = Connection::open(a.file()).unwrap();
    db.execute("INSERT INTO chamber VALUES (2, ?1)", [sealed])
        .unwrap();
    drop(db);
    assert_eq!(failure(a.open()), StoreError::Unreadable);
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
fn an_open_chamber_belongs_to_one_program() {
    let scratch = Scratch::new();
    let mut first = scratch.create(&contents(1, 20));
    assert_eq!(failure(scratch.open()), StoreError::Busy);
    let backup = review_backup(&scratch.file(), &unlock(), chamber());
    assert_eq!(failure(backup), StoreError::Busy);
    first.save(&contents(2, 20)).unwrap();
    assert_eq!(failure(scratch.open()), StoreError::Busy);
    drop(first);
    let (second, _) = scratch.open().unwrap();
    assert_eq!(
        failure(scratch.open()),
        StoreError::Busy,
        "also after opening"
    );
    drop(second);
    assert_eq!(scratch.generation(), 2);
}

#[test]
fn invalid_contents_change_nothing() {
    let scratch = Scratch::new();
    let mut store = scratch.create(&contents(1, 20));
    let (bad, ()) = Contents::default()
        .edit(|draft| {
            for _ in 0..1024 {
                draft.add_record(RecordKind::SecureNote, vec![0; MAX_PAYLOAD].into())?;
            }
            Ok(())
        })
        .unwrap();
    let too_much = failure(store.save(&bad.into()));
    assert_eq!(too_much, StoreError::InvalidContents);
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
            Ok((_, found)) => assert!(is_save(&found.contents, 2), "page {page}"),
            Err(_) => refused += 1,
        }
    }
    assert!(refused > 1, "the value must span several pages");
}

/// A copy taken in the middle of a save holds two saves. Both are offered.
#[test]
fn a_backup_made_during_a_save_shows_both_saves() {
    let scratch = Scratch::new();
    let mut store = scratch.create(&contents(1, 20));
    let copy = scratch.dir.join("backup.db");
    let watch = Some((scratch.file(), copy.clone()));
    scratch.anchor.watch.set(watch);
    store.save(&contents(2, 20)).unwrap();
    let found = review_backup(&copy, &unlock(), chamber()).unwrap();
    let generations: Vec<_> = found.iter().map(|save| save.mark().generation).collect();
    assert_eq!(generations, [2, 1]);
    for save in found {
        let accepted = save.mark();
        let restored = scratch.dir.join(format!("from-{}.db", accepted.generation));
        let anchor = scratch.anchor.clone();
        drop(restore_backup(&copy, &restored, &unlock(), anchor, chamber(), accepted).unwrap());
        let anchor = scratch.anchor.clone();
        let (_, back) = ChamberStore::open(&restored, &unlock(), anchor, chamber()).unwrap();
        assert!(back.contents == *save.contents());
    }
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

    let as_current = ChamberStore::open(&backup, &unlock(), scratch.anchor.clone(), chamber());
    assert_eq!(failure(as_current), StoreError::Stale);
    let found = review_backup(&backup, &unlock(), chamber()).unwrap();
    let [ref save] = found[..] else {
        panic!("one save");
    };
    let mark = save.mark();
    assert_eq!(mark.generation, 1);
    assert!(is_save(save.contents(), 1));

    let restored = scratch.dir.join("restored.db");
    let restore = |destination: &Path, accepted: Mark| {
        let anchor = scratch.anchor.clone();
        restore_backup(&backup, destination, &unlock(), anchor, chamber(), accepted)
    };
    let wrong = failure(restore(&restored, current));
    assert_eq!(wrong, StoreError::BackupMismatch);
    assert!(!restored.exists());
    let existing = failure(restore(&scratch.file(), mark));
    assert_eq!(existing, StoreError::AlreadyExists);

    let mut copy = restore(&restored, mark).unwrap();
    copy.save(&contents(2, 20)).unwrap();
    drop(copy);
    let (_, found) =
        ChamberStore::open(&restored, &unlock(), scratch.anchor.clone(), chamber()).unwrap();
    assert!(is_save(&found.contents, 2));
    assert_eq!(scratch.generation(), 2, "the original still opens");
}

/// An unclear reply may mean that the store exists, so its file must stay.
#[test]
fn an_unclear_creation_keeps_the_only_copy() {
    for (fault, usable) in [(Fault::BeforeRegister, false), (Fault::AfterRegister, true)] {
        let scratch = Scratch::new();
        scratch.anchor.fault.set(fault);
        let anchor = scratch.anchor.clone();
        let made =
            ChamberStore::create(&scratch.file(), key(), anchor, chamber(), &contents(1, 20));
        assert_eq!(failure(made), StoreError::Interrupted);
        scratch.anchor.fault.set(Fault::None);
        if usable {
            assert_eq!(scratch.generation(), 1);
        } else {
            assert_eq!(failure(scratch.open()), StoreError::Unanchored);
        }
    }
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
    // The first version of this file had a single slot.
    let scratch = Scratch::new();
    drop(scratch.create(&contents(1, 20)));
    let old = Connection::open(scratch.file()).unwrap();
    old.execute_batch(
        "ALTER TABLE chamber RENAME TO two;
         CREATE TABLE chamber (one INTEGER PRIMARY KEY CHECK (one = 1), sealed BLOB NOT NULL) STRICT;
         INSERT INTO chamber SELECT 1, sealed FROM two; DROP TABLE two;",
    )
    .unwrap();
    drop(old);
    assert_eq!(failure(scratch.open()), StoreError::Unreadable);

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
        let shut = failure(scratch.open());
        assert_eq!(shut, StoreError::Busy, "held by the other program");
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
    let secret = passphrase(PASSPHRASE);
    let unlock = Unlock::Passphrase(&secret);
    let (mut store, _) =
        ChamberStore::open(&dir.join("chamber.db"), &unlock, anchor, chamber()).unwrap();
    loop {
        let generation = store.mark().generation + 1;
        store.save(&contents(generation, 20)).unwrap();
        println!("\nsaved {generation}");
    }
}

/// A worn counter ends saving for good, so it must be told apart from a save
/// that may have landed, and it must never cost the data.
#[test]
fn at_the_write_limit_a_save_is_refused_and_the_chamber_still_opens() {
    let scratch = Scratch::new();
    let wear = |left, warn| Ok(Some(Wear { left, warn }));
    let mut store = scratch.create(&contents(1, 20));
    assert_eq!(store.wear(), Ok(None), "a counter that does not wear out");
    scratch.anchor.limit.set(Some(3));
    assert_eq!(store.wear(), wear(2, false));
    store.save(&contents(2, 20)).unwrap();
    assert_eq!(store.wear(), wear(1, true), "warned before the end");
    store.save(&contents(3, 20)).unwrap();
    assert_eq!(store.wear(), wear(0, true));

    let before = store.mark();
    for _ in 0..2 {
        let refused = failure(store.save(&contents(4, 20)));
        assert_eq!(refused, StoreError::LimitReached, "each time");
    }
    assert_eq!(store.mark(), before);
    assert_eq!(
        scratch.anchor.changes.get(),
        3,
        "the counter was not changed"
    );
    drop(store);
    assert_eq!(slots(&scratch.file()), 1, "the refused save is gone");
    assert_eq!(scratch.generation(), 3);

    // With a new limit, the same open chamber can simply save again.
    let (mut store, _) = scratch.open().unwrap();
    assert_eq!(
        failure(store.save(&contents(4, 20))),
        StoreError::LimitReached
    );
    scratch.anchor.limit.set(Some(9));
    store.save(&contents(4, 20)).unwrap();
    drop(store);
    assert_eq!(scratch.generation(), 4);
}

/// The claim is checked. If the counter did switch, or cannot be asked, then
/// nothing may be removed.
#[test]
fn a_doubtful_refusal_is_treated_as_an_interrupted_save() {
    for (fault, lands_on) in [
        (Fault::FalseLimit, 2),
        (Fault::LimitThenSilent, 1),
        (Fault::FalseLater, 2),
        (Fault::LaterThenSilent, 1),
    ] {
        let scratch = Scratch::new();
        let mut store = scratch.create(&contents(1, 20));
        scratch.anchor.fault.set(fault);
        let unclear = failure(store.save(&contents(2, 20)));
        assert_eq!(unclear, StoreError::Interrupted, "{fault:?}");
        scratch.anchor.fault.set(Fault::None);
        let again = failure(store.save(&contents(2, 20)));
        assert_eq!(again, StoreError::Interrupted, "must be reopened first");
        drop(store);
        assert_eq!(slots(&scratch.file()), 2, "{fault:?}: both are kept");
        assert_eq!(scratch.generation(), lands_on, "{fault:?}");
    }
}

#[test]
fn at_the_write_limit_no_chamber_can_be_made_and_none_is_left_behind() {
    let scratch = Scratch::new();
    scratch.anchor.limit.set(Some(0));
    let anchor = scratch.anchor.clone();
    let made = ChamberStore::create(&scratch.file(), key(), anchor, chamber(), &contents(1, 20));
    assert_eq!(failure(made), StoreError::LimitReached);
    assert!(!scratch.file().exists());
}

/// A program that saves too often is slowed down by the counter. The person
/// only has to wait: nothing is unclear, and nothing needs to be reopened.
#[test]
fn after_too_many_changes_saving_waits_and_the_chamber_stays_open() {
    let scratch = Scratch::new();
    let mut store = scratch.create(&contents(1, 20));
    let before = (store.mark(), scratch.anchor.changes.get());
    scratch.anchor.fault.set(Fault::Later);
    for _ in 0..3 {
        let refused = failure(store.save(&contents(2, 20)));
        assert_eq!(refused, StoreError::TryLater);
    }
    assert_eq!((store.mark(), scratch.anchor.changes.get()), before);
    // A backup made now must not show the refused save.
    let copy = scratch.dir.join("backup.db");
    std::fs::copy(scratch.file(), &copy).unwrap();
    assert_eq!(review_backup(&copy, &unlock(), chamber()).unwrap().len(), 1);

    scratch.anchor.fault.set(Fault::None);
    store.save(&contents(2, 20)).unwrap();
    drop(store);
    assert_eq!(scratch.generation(), 2);
}

#[test]
fn after_too_many_changes_no_chamber_is_made_and_none_is_left_behind() {
    let scratch = Scratch::new();
    scratch.anchor.fault.set(Fault::Later);
    let anchor = scratch.anchor.clone();
    let made = ChamberStore::create(&scratch.file(), key(), anchor, chamber(), &contents(1, 20));
    assert_eq!(failure(made), StoreError::TryLater);
    assert!(!scratch.file().exists());
}

/// The counter can only remember so many stores.
#[test]
fn without_room_in_the_counter_no_chamber_is_made_and_the_others_work() {
    let scratch = Scratch::new();
    let mut store = scratch.create(&contents(1, 20));
    let second = scratch.dir.join("second.db");
    let make = || {
        let anchor = scratch.anchor.clone();
        ChamberStore::create(&second, key(), anchor, chamber(), &contents(1, 20))
    };
    scratch.anchor.fault.set(Fault::Full);
    assert_eq!(failure(make()), StoreError::NoRoom);
    assert!(!second.exists());
    store.save(&contents(2, 20)).unwrap();
    scratch.anchor.fault.set(Fault::None);
    assert!(make().is_ok());
}

/// A person must not be told that all is well when nobody knows.
#[test]
fn a_silent_counter_is_not_taken_for_one_that_never_wears_out() {
    let scratch = Scratch::new();
    let store = scratch.create(&contents(1, 20));
    scratch.anchor.fault.set(Fault::Read);
    assert_eq!(store.wear(), Err(StoreError::AnchorUnavailable));
    scratch.anchor.fault.set(Fault::None);
    assert_eq!(store.wear(), Ok(None));
}
