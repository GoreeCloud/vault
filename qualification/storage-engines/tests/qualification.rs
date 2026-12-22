// SPDX-License-Identifier: GPL-3.0-only
//! The same faults against every candidate. Synthetic data only.
//! Tests named `limit_` record a weakness that was observed, not a success.

use goreecloud_vault_storage_qualification::page::PageStore;
use goreecloud_vault_storage_qualification::row::RowStore;
use goreecloud_vault_storage_qualification::whole::WholeStore;
use goreecloud_vault_storage_qualification::{Alias, Record, SecretKey, State, Store, StoreError};
use rusqlite::Connection;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

const KEY: SecretKey = [0x41; 32];
const OTHER_KEY: SecretKey = [0x42; 32];
const PAYLOAD_MARK: &str = "SYNTHETIC-PAYLOAD-MARKER";
const ALIAS_MARK: &str = "synthetic-alias-marker";

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "vault-storage-qualification-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn file(&self) -> PathBuf {
        self.0.join("fixture.db")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Every part names its generation, so a mixture of generations is detectable.
fn state(generation: u64, records: u64) -> State {
    State {
        generation,
        records: (1..=records)
            .map(|id| Record {
                id,
                chamber: 1 + id % 2,
                payload: format!("{PAYLOAD_MARK}-{id}-{generation}-{}", "x".repeat(200)).into(),
            })
            .collect(),
        history: (1..=records).map(|id| (id, 1 + id % 2)).collect(),
        aliases: (1..=records)
            .map(|id| Alias {
                name: format!("{ALIAS_MARK}-{id:06}-{generation}"),
                record: id,
                retired: false,
            })
            .collect(),
    }
}

fn retired(from: &State, id: u64) -> State {
    let mut next = from.clone();
    next.generation += 1;
    next.retire(id).unwrap();
    next
}

fn make<S: Store>(path: &Path, state: &State) {
    drop(S::create(path, &KEY, state).unwrap());
}

fn read<S: Store>(path: &Path) -> Result<State, StoreError> {
    S::open(path, &KEY)?.load()
}

fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read(path).unwrap())
        })
        .collect()
}

fn on_disk(dir: &Path, mark: &str) -> bool {
    files(dir)
        .iter()
        .any(|(_, bytes)| bytes.windows(mark.len()).any(|w| w == mark.as_bytes()))
}

fn round_trip_and_wrong_key<S: Store>() {
    let scratch = Scratch::new();
    let first = state(1, 8);
    make::<S>(&scratch.file(), &first);
    assert_eq!(read::<S>(&scratch.file()), Ok(first), "{}", S::NAME);
    let wrong = S::open(&scratch.file(), &OTHER_KEY).and_then(|store| store.load());
    assert_eq!(wrong, Err(StoreError::Unreadable), "{}", S::NAME);
}

fn retirement_is_one_change<S: Store>() {
    let scratch = Scratch::new();
    let first = state(1, 4);
    make::<S>(&scratch.file(), &first);
    let second = retired(&first, 2);
    S::open(&scratch.file(), &KEY)
        .unwrap()
        .save(&second)
        .unwrap();
    let stored = read::<S>(&scratch.file()).unwrap();
    assert_eq!(stored, second);
    assert_eq!(stored.records.len(), 3);
    assert_eq!(stored.history.len(), 4, "history outlives the record");
    assert!(stored.aliases.iter().all(|a| a.retired == (a.record == 2)));
}

fn stale_writer_is_refused<S: Store>() {
    let scratch = Scratch::new();
    make::<S>(&scratch.file(), &state(1, 2));
    let mut one = S::open(&scratch.file(), &KEY).unwrap();
    let mut two = S::open(&scratch.file(), &KEY).unwrap();
    one.save(&state(2, 2)).unwrap();
    assert_eq!(two.save(&state(2, 3)), Err(StoreError::StaleGeneration));
    assert_eq!(two.save(&state(9, 3)), Err(StoreError::StaleGeneration));
    assert_eq!(two.load(), Ok(state(2, 2)));
}

fn full_disk_keeps_previous_state<S: Store>() {
    let scratch = Scratch::new();
    let first = state(1, 4);
    make::<S>(&scratch.file(), &first);
    let mut store = S::open(&scratch.file(), &KEY).unwrap();
    store.limit_growth().unwrap();
    assert_eq!(store.save(&state(2, 400)), Err(StoreError::Refused));
    assert_eq!(store.load(), Ok(first.clone()));
    drop(store);
    assert_eq!(read::<S>(&scratch.file()), Ok(first));
}

/// A whole older file is valid to every candidate. Only a generation kept
/// somewhere else, which these candidates do not provide, can expose it.
fn limit_whole_file_replay_needs_a_separate_generation<S: Store>() {
    let scratch = Scratch::new();
    let first = state(1, 4);
    make::<S>(&scratch.file(), &first);
    let old = std::fs::read(scratch.file()).unwrap();
    S::open(&scratch.file(), &KEY)
        .unwrap()
        .save(&retired(&first, 1))
        .unwrap();
    std::fs::write(scratch.file(), old).unwrap();
    let store = S::open(&scratch.file(), &KEY).unwrap();
    assert_eq!(store.load(), Ok(first), "replay is accepted on its own");
    assert_eq!(store.load_at(2), Err(StoreError::StaleGeneration));
}

/// Change single bytes across the file. Returns how many went unnoticed and
/// altered the state. Unused space may change without affecting the state.
fn silent_changes<S: Store>(step: usize) -> usize {
    let scratch = Scratch::new();
    let first = state(1, 3);
    make::<S>(&scratch.file(), &first);
    let good = std::fs::read(scratch.file()).unwrap();
    let mut silent = 0;
    for at in (0..good.len()).step_by(step) {
        let mut bad = good.clone();
        bad[at] ^= 1;
        for (name, _) in files(&scratch.0) {
            std::fs::remove_file(scratch.0.join(name)).unwrap();
        }
        std::fs::write(scratch.file(), &bad).unwrap();
        if read::<S>(&scratch.file()).is_ok_and(|read| read != first) {
            silent += 1;
        }
    }
    silent
}

struct Mixtures {
    tried: usize,
    accepted: usize,
    /// Accepted although a retired alias had become active again.
    revived: usize,
}

/// Put each older page, alone, into a newer file. The reader requires the
/// newest generation, so anything accepted here defeats that check too.
fn mix_generations<S: Store>(sound: impl Fn(&S) -> bool) -> Mixtures {
    let scratch = Scratch::new();
    let first = state(1, 40);
    make::<S>(&scratch.file(), &first);
    let old = std::fs::read(scratch.file()).unwrap();
    let second = retired(&first, 1);
    S::open(&scratch.file(), &KEY)
        .unwrap()
        .save(&second)
        .unwrap();
    let new = std::fs::read(scratch.file()).unwrap();
    // Sizes may differ; only page positions present in both files are mixed.
    let mut found = Mixtures {
        tried: 0,
        accepted: 0,
        revived: 0,
    };
    for (page, (before, after)) in old.chunks(4096).zip(new.chunks(4096)).enumerate() {
        if before == after {
            continue;
        }
        found.tried += 1;
        let mut mixed = new.clone();
        mixed[page * 4096..][..4096].copy_from_slice(before);
        std::fs::write(scratch.file(), mixed).unwrap();
        let Ok(store) = S::open(&scratch.file(), &KEY) else {
            continue;
        };
        if let Ok(read) = store.load_at(2)
            && read != second
            && sound(&store)
        {
            found.accepted += 1;
            found.revived += usize::from(read.aliases.iter().any(|a| a.record == 1 && !a.retired));
        }
    }
    println!(
        "{}: {} older pages tried, {} accepted, {} revived a retired alias",
        S::NAME,
        found.tried,
        found.accepted,
        found.revived
    );
    found
}

/// Kill a writer without warning, repeatedly. Every acknowledged generation
/// must survive, and nothing may be a mixture. Process death only: this says
/// nothing about power loss or a storage device that lies about flushing.
fn killed_writer_leaves_one_complete_generation<S: Store>(candidate: &str) {
    let scratch = Scratch::new();
    make::<S>(&scratch.file(), &state(1, 20));
    let mut reached = 1;
    for round in 0..12 {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "crash_writer", "--nocapture"])
            .env("VAULT_QUALIFICATION_CANDIDATE", candidate)
            .env("VAULT_QUALIFICATION_FILE", scratch.file())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut acknowledged = reached;
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        for line in lines.by_ref().map_while(Result::ok) {
            if let Some(done) = line.strip_prefix("saved ") {
                acknowledged = done.parse().unwrap();
                break;
            }
        }
        std::thread::sleep(Duration::from_micros(700 * round));
        child.kill().unwrap();
        child.wait().unwrap();
        for line in lines.map_while(Result::ok) {
            if let Some(done) = line.strip_prefix("saved ") {
                acknowledged = done.parse().unwrap();
            }
        }
        let found = read::<S>(&scratch.file()).unwrap();
        assert!(acknowledged > reached, "the writer made progress");
        assert!(found.generation >= acknowledged, "{}", S::NAME);
        assert_eq!(found, state(found.generation, 20), "{}", S::NAME);
        reached = found.generation;
    }
}

fn write_until_killed<S: Store>(path: &Path) {
    let mut store = S::open(path, &KEY).unwrap();
    let mut generation = store.load().unwrap().generation;
    loop {
        generation += 1;
        store.save(&state(generation, 20)).unwrap();
        println!("\nsaved {generation}");
    }
}

/// Helper process for the kill test. Does nothing in an ordinary run.
#[test]
fn crash_writer() {
    let Some(path) = std::env::var_os("VAULT_QUALIFICATION_FILE") else {
        return;
    };
    match std::env::var("VAULT_QUALIFICATION_CANDIDATE").as_deref() {
        Ok("page") => write_until_killed::<PageStore>(path.as_ref()),
        Ok("row") => write_until_killed::<RowStore>(path.as_ref()),
        _ => write_until_killed::<WholeStore>(path.as_ref()),
    }
}

macro_rules! for_each_candidate {
    ($($test:ident),+ $(,)?) => {
        mod page_candidate { $(#[test] fn $test() { super::$test::<super::PageStore>(); })+ }
        mod row_candidate { $(#[test] fn $test() { super::$test::<super::RowStore>(); })+ }
        mod whole_candidate { $(#[test] fn $test() { super::$test::<super::WholeStore>(); })+ }
    };
}

for_each_candidate!(
    round_trip_and_wrong_key,
    retirement_is_one_change,
    stale_writer_is_refused,
    full_disk_keeps_previous_state,
    limit_whole_file_replay_needs_a_separate_generation,
);

#[test]
fn killed_writers_leave_one_complete_generation() {
    killed_writer_leaves_one_complete_generation::<PageStore>("page");
    killed_writer_leaves_one_complete_generation::<RowStore>("row");
    killed_writer_leaves_one_complete_generation::<WholeStore>("whole");
}

/// Checked while the store is open, so the write-ahead log is included.
#[test]
fn page_and_whole_leave_no_marker_on_disk() {
    fn check<S: Store>() {
        let scratch = Scratch::new();
        let mut store = S::create(&scratch.file(), &KEY, &state(1, 8)).unwrap();
        store.save(&state(2, 8)).unwrap();
        assert!(
            files(&scratch.0)
                .iter()
                .any(|(name, _)| name.ends_with("-wal"))
        );
        assert!(!on_disk(&scratch.0, PAYLOAD_MARK), "{}", S::NAME);
        assert!(!on_disk(&scratch.0, ALIAS_MARK), "{}", S::NAME);
    }
    check::<PageStore>();
    check::<WholeStore>();
}

#[test]
fn limit_row_sealing_leaves_metadata_readable() {
    let scratch = Scratch::new();
    make::<RowStore>(&scratch.file(), &state(1, 8));
    assert!(!on_disk(&scratch.0, PAYLOAD_MARK));
    assert!(on_disk(&scratch.0, ALIAS_MARK));
    let db = Connection::open(scratch.file()).unwrap();
    let count = |sql| db.query_row(sql, [], |row| row.get::<_, i64>(0)).unwrap();
    assert_eq!(count("SELECT count(*) FROM record"), 8);
    assert_eq!(count("SELECT count(DISTINCT chamber) FROM history"), 2);
}

#[test]
fn page_and_whole_refuse_every_sampled_byte_change() {
    assert_eq!(silent_changes::<PageStore>(29), 0);
    assert_eq!(silent_changes::<WholeStore>(3), 0);
}

#[test]
fn limit_row_sealing_accepts_changed_metadata() {
    assert!(silent_changes::<RowStore>(3) > 0);
}

#[test]
fn limit_row_sealing_accepts_deletion_and_revival_without_the_key() {
    let scratch = Scratch::new();
    let first = state(1, 4);
    make::<RowStore>(&scratch.file(), &first);
    RowStore::open(&scratch.file(), &KEY)
        .unwrap()
        .save(&retired(&first, 1))
        .unwrap();
    let attacker = Connection::open(scratch.file()).unwrap();
    attacker
        .execute_batch("DELETE FROM record WHERE id = 2; UPDATE alias SET retired = 0;")
        .unwrap();
    drop(attacker);
    let read = RowStore::open(&scratch.file(), &KEY)
        .unwrap()
        .load_at(2)
        .expect("the change is not noticed");
    assert_eq!(read.records.len(), 2);
    assert!(read.aliases.iter().all(|alias| !alias.retired));
}

/// Each page is authentic on its own, so an older page fits a newer file.
/// The engine's own integrity check is required to pass here as well.
#[test]
fn limit_page_encryption_accepts_older_pages_in_a_newer_file() {
    let found = mix_generations::<PageStore>(PageStore::engine_reports_intact);
    assert!(found.accepted > 0);
    assert!(found.revived > 0);
}

#[test]
fn whole_state_refuses_every_mixture_of_generations() {
    let found = mix_generations::<WholeStore>(|_| true);
    assert!(found.tried > 1, "the sealed value must span several pages");
    assert_eq!(found.accepted, 0);
}

#[test]
fn whole_state_cannot_move_between_stores_even_with_one_key() {
    let (a, b) = (Scratch::new(), Scratch::new());
    make::<WholeStore>(&a.file(), &state(1, 2));
    make::<WholeStore>(&b.file(), &state(1, 3));
    let take = Connection::open(a.file()).unwrap();
    let sealed: Vec<u8> = take
        .query_row("SELECT sealed FROM state", [], |row| row.get(0))
        .unwrap();
    let put = Connection::open(b.file()).unwrap();
    put.execute("UPDATE state SET sealed = ?1", [sealed])
        .unwrap();
    drop(put);
    assert_eq!(read::<WholeStore>(&b.file()), Err(StoreError::Unreadable));
}

#[test]
fn limit_sqlcipher_writes_plaintext_when_the_key_is_forgotten() {
    let scratch = Scratch::new();
    let db = Connection::open(scratch.file()).unwrap();
    db.execute_batch(&format!(
        "CREATE TABLE t (v TEXT); INSERT INTO t VALUES ('{PAYLOAD_MARK}');"
    ))
    .unwrap();
    drop(db);
    assert!(on_disk(&scratch.0, PAYLOAD_MARK));
    // The wrapper refuses to treat such a file as an encrypted store.
    assert!(matches!(
        PageStore::open(&scratch.file(), &KEY),
        Err(StoreError::NotEncrypted)
    ));
}

#[test]
fn linked_engine_is_the_reviewed_version() {
    let db = Connection::open_in_memory().unwrap();
    let cipher: String = db
        .pragma_query_value(None, "cipher_version", |row| row.get(0))
        .unwrap();
    let sqlite: String = db
        .query_row("SELECT sqlite_version()", [], |row| row.get(0))
        .unwrap();
    assert!(cipher.starts_with("4.21.0"), "{cipher}");
    assert_eq!(sqlite, "3.54.1");
}

/// Timings vary by machine, so nothing is asserted. Run with
/// `cargo test --release --locked -- --ignored --nocapture measure`.
#[test]
#[ignore = "measurement, not a check"]
fn measure() {
    fn run<S: Store>(records: u64) {
        let scratch = Scratch::new();
        let mut store = S::create(&scratch.file(), &KEY, &state(1, records)).unwrap();
        let start = Instant::now();
        for generation in 2..=11 {
            store.save(&state(generation, records)).unwrap();
        }
        let save = start.elapsed() / 10;
        drop(store);
        let start = Instant::now();
        read::<S>(&scratch.file()).unwrap();
        let load = start.elapsed();
        let size = std::fs::metadata(scratch.file()).unwrap().len() / 1024;
        println!(
            "{:24} {records:6} records  save {save:>9.2?}  open+load {load:>9.2?}  {size:6} KiB",
            S::NAME
        );
    }
    for records in [100, 1_000, 10_000] {
        run::<PageStore>(records);
        run::<RowStore>(records);
        run::<WholeStore>(records);
    }
}
