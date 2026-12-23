// SPDX-License-Identifier: GPL-3.0-only
//! Vault, Keyring's service as a program of its own, and a simulated TPM. Here
//! the counter resists what an ordinary file cannot: putting back everything on
//! the disk at once. Made-up data only, and never a real TPM.
//!
//! How to start the simulator comes from Keyring's own tests (Apache-2.0).
#![cfg(feature = "tpm")]

mod support;

use goreecloud_vault_chamber::roster::DeviceName;
use goreecloud_vault_chamber::store::{StoreError, restore_backup, retire, review_backup};
use goreecloud_vault_chamber::unlock::Unlock;
use goreecloud_vault_keyring_counter::{KeyringCounter, Trouble};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicU16, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant};
use support::{Scratch, add, chamber, create, key, me, open, ready, texts, why};

const LIMIT: [u32; 2] = [2_500, 3_125];

/// A computer with a disk, a simulated TPM and the service.
struct Computer {
    scratch: Scratch,
    port: u16,
    tpm: Option<Child>,
    service: Option<Child>,
}

fn stop(child: &mut Option<Child>) {
    if let Some(mut child) = child.take() {
        child.kill().unwrap();
        child.wait().unwrap();
    }
}

/// Whether somebody listens there. Asking the kernel disturbs nobody.
fn listening(port: u16) -> bool {
    let place = format!(":{port:04X}");
    let table = std::fs::read_to_string("/proc/net/tcp").unwrap();
    table.lines().any(|line| {
        let mut words = line.split_whitespace().skip(1);
        words.next().is_some_and(|own| own.ends_with(&place)) && words.nth(1) == Some("0A")
    })
}

impl Computer {
    fn new() -> Self {
        static NEXT: AtomicU16 = AtomicU16::new(0);
        let scratch = Scratch::new();
        scratch.folder("tpm");
        scratch.folder("disk");
        // The library also uses the next port.
        let first = 20_000 + (std::process::id() % 200) as u16 * 40;
        let mut computer = Self {
            scratch,
            port: first + NEXT.fetch_add(1, Ordering::Relaxed) * 2,
            tpm: None,
            service: None,
        };
        computer.power_on();
        let done = computer.program("set-up", LIMIT);
        assert!(done.status.success(), "{done:?}");
        computer
    }

    fn disk(&self) -> PathBuf {
        self.scratch.0.join("disk")
    }

    fn file(&self) -> PathBuf {
        self.disk().join("chamber.db")
    }

    fn power_on(&mut self) {
        for _ in 0..5 {
            let child = Command::new("swtpm")
                .args(["socket", "--tpm2", "--flags", "not-need-init,startup-clear"])
                .arg("--tpmstate")
                .arg(format!("dir={}", self.scratch.0.join("tpm").display()))
                .arg("--server")
                .arg(format!("type=tcp,port={},disconnect", self.port))
                .arg("--ctrl")
                .arg(format!("type=tcp,port={}", self.port + 1))
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            self.tpm = Some(child);
            let end = Instant::now() + Duration::from_secs(3);
            while Instant::now() < end {
                if self.tpm.as_mut().unwrap().try_wait().unwrap().is_some() {
                    break;
                }
                if listening(self.port) && listening(self.port + 1) {
                    return;
                }
                sleep(Duration::from_millis(10));
            }
            stop(&mut self.tpm);
        }
        panic!("the simulator did not start");
    }

    /// Everything stops at once, in the middle of whatever it does.
    fn crash(&mut self) {
        stop(&mut self.tpm);
        stop(&mut self.service);
    }

    fn command(&self, task: &str, limit: [u32; 2]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_simulated-tpm-service"));
        command.env("TSS2_LOG", "all+none");
        command
            .arg(task)
            .arg(self.disk())
            .arg(self.port.to_string());
        command.args(limit.map(|n| n.to_string()));
        command.arg(me().to_string());
        command
    }

    fn program(&self, task: &str, limit: [u32; 2]) -> Output {
        self.command(task, limit).output().unwrap()
    }

    fn start(&mut self) {
        self.start_with(LIMIT);
    }

    fn start_with(&mut self, limit: [u32; 2]) {
        stop(&mut self.service);
        let mut command = self.command("serve", limit);
        let mut child = command.stdout(Stdio::piped()).spawn().unwrap();
        let mut line = String::new();
        let out = child.stdout.take().unwrap();
        BufReader::new(out).read_line(&mut line).unwrap();
        self.service = Some(child);
        assert_eq!(line, "Ready.\n");
    }

    /// What the service says when it does not start.
    fn refusal(&self) -> String {
        let mut child = self
            .command("serve", LIMIT)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        out.read_line(&mut line).unwrap();
        let _ = child.kill();
        assert_eq!(line, "", "it started");
        String::from_utf8(child.wait_with_output().unwrap().stderr).unwrap()
    }

    fn counter(&self) -> KeyringCounter {
        KeyringCounter::new(&self.disk(), me())
    }
}

impl Drop for Computer {
    fn drop(&mut self) {
        self.crash();
    }
}

fn copy(from: &Path, to: &Path) {
    let _ = std::fs::remove_dir_all(to);
    let done = Command::new("cp").arg("-a").arg(from).arg(to).status();
    assert!(done.unwrap().success());
}

/// The service and the TPM lose power at any moment while Vault saves.
#[test]
fn whatever_was_confirmed_survives_a_crash() {
    let mut computer = Computer::new();
    computer.start();
    let file = computer.file();
    drop(ready(create(&file, computer.counter())));
    let (mut there, mut cut_off, mut landed) = (0, 0, 0);
    for round in 0..25_u64 {
        let counter = computer.counter().with_patience(Duration::from_secs(5));
        let mut live = ready(open(&file, counter));
        assert_eq!(texts(&live).len(), there, "round {round}");
        let saving = std::thread::spawn(move || {
            let mut confirmed = 0;
            loop {
                match add(&mut live, &format!("{round} {confirmed}")) {
                    None => confirmed += 1,
                    Some(error) => return (confirmed, error),
                }
            }
        });
        sleep(Duration::from_millis(round * 37 % 211));
        computer.crash();
        let (confirmed, error) = saving.join().unwrap();
        computer.power_on();
        computer.start();
        let found = texts(&ready(open(&file, computer.counter()))).len();
        // The last one, whose answer never came, is there as a whole or not.
        let last = usize::from(error == StoreError::Interrupted);
        let possible = there + confirmed..=there + confirmed + last;
        assert!(
            possible.contains(&found),
            "{found} in {possible:?}, {error:?}"
        );
        cut_off += last;
        landed += found - there - confirmed;
        there = found;
    }
    println!("{there} saves, {cut_off} rounds cut off in one, which then was there {landed} times");
    assert!(cut_off > 0 && there > 0);
}

/// Somebody puts back the chamber and all of the counter's files together.
#[test]
fn putting_back_the_whole_disk_is_noticed() {
    let mut computer = Computer::new();
    computer.start();
    let file = computer.file();
    let mut live = ready(create(&file, computer.counter()));
    assert_eq!(add(&mut live, "one"), None);
    drop(live);
    stop(&mut computer.service);
    let (disk, old) = (computer.disk(), computer.scratch.0.join("old"));
    copy(&disk, &old);
    computer.start();
    let mut live = ready(open(&file, computer.counter()));
    assert_eq!(add(&mut live, "two"), None);
    drop(live);
    stop(&mut computer.service);
    let new = computer.scratch.0.join("new");
    copy(&disk, &new);

    copy(&old, &disk);
    let said = computer.refusal();
    assert!(said.contains("older than the TPM says"), "{said}");
    let refused = why(open(&file, computer.counter()));
    assert_eq!(refused, StoreError::AnchorUnavailable);
    assert_eq!(computer.counter().trouble(), Some(Trouble::NotRunning));

    // Only the chamber is old: the counter works and says so.
    copy(&new, &disk);
    std::fs::copy(old.join("chamber.db"), &file).unwrap();
    computer.start();
    let refused = why(open(&file, computer.counter()));
    assert_eq!(refused, StoreError::Stale);
    std::fs::copy(new.join("chamber.db"), &file).unwrap();
    let live = ready(open(&file, computer.counter()));
    assert_eq!(texts(&live), ["one", "two"]);
}

/// The way through a cleared TPM, from the refusal to the next save.
#[test]
fn a_chamber_is_restored_after_the_tpm_was_cleared() {
    let mut computer = Computer::new();
    computer.start();
    let file = computer.file();
    let mut live = ready(create(&file, computer.counter()));
    live.identify(DeviceName::new("laptop").unwrap(), Box::new(|| 1_000));
    assert_eq!(add(&mut live, "one"), None);
    drop(live);
    computer.crash();
    let tpm = computer.scratch.0.join("tpm");
    std::fs::remove_dir_all(&tpm).unwrap();
    computer.scratch.folder("tpm");
    computer.power_on();
    let said = computer.refusal();
    assert!(said.contains("does not hold this counter"), "{said}");

    // Keyring's part, done by the person who runs the computer.
    assert!(computer.program("forget", LIMIT).status.success());
    assert!(computer.program("set-up", LIMIT).status.success());
    computer.start();
    let refused = why(open(&file, computer.counter()));
    assert_eq!(refused, StoreError::Unanchored);

    // Vault's part.
    let before = std::fs::read(&file).unwrap();
    let unlock = Unlock::Key(key());
    let chosen = review_backup(&file, &unlock, chamber()).unwrap().remove(0);
    let new = computer.scratch.0.join("restored.db");
    let (counter, mark) = (computer.counter(), chosen.mark());
    drop(restore_backup(&file, &new, &unlock, counter, chamber(), mark).unwrap());
    let mut live = ready(open(&new, computer.counter()));
    live.identify(DeviceName::new("laptop").unwrap(), Box::new(|| 2_000));
    live.take_place_of(chosen.store()).unwrap();
    assert_eq!(add(&mut live, "two"), None);
    assert_eq!(live.devices().len(), 1);
    // Setting up the counter, making the chamber, taking the old one's place,
    // and one item.
    let wear = live.wear().unwrap().unwrap();
    assert_eq!((wear.left, wear.warn), (3_125 - 4, false));
    drop(live);
    computer.crash();
    computer.power_on();
    computer.start();
    let live = ready(open(&new, computer.counter()));
    assert_eq!(texts(&live), ["one", "two"]);
    assert_eq!(std::fs::read(&file).unwrap(), before);
}

/// Somebody kept the very last file from before a restore. Keyring's rules are
/// enough to keep it out, also after the power was cut.
#[test]
fn the_last_file_from_before_a_restore_stays_out() {
    let mut computer = Computer::new();
    computer.start();
    let file = computer.file();
    let mut live = ready(create(&file, computer.counter()));
    assert_eq!(add(&mut live, "one"), None);
    drop(live);
    let (backup, last) = (
        computer.scratch.0.join("backup.db"),
        computer.scratch.0.join("last.db"),
    );
    std::fs::copy(&file, &backup).unwrap();
    let mut live = ready(open(&file, computer.counter()));
    assert_eq!(add(&mut live, "two"), None);
    let left = live.wear().unwrap().unwrap().left;
    drop(live);
    std::fs::copy(&file, &last).unwrap();

    let unlock = Unlock::Key(key());
    let chosen = review_backup(&backup, &unlock, chamber())
        .unwrap()
        .remove(0);
    let new = computer.scratch.0.join("restored.db");
    let (counter, mark) = (computer.counter(), chosen.mark());
    drop(restore_backup(&backup, &new, &unlock, counter, chamber(), mark).unwrap());
    drop(ready(open(&last, computer.counter()))); // a restore alone ends nothing
    retire(&mut computer.counter(), &chosen.store()).unwrap();
    for _ in 0..2 {
        for old in [&backup, &last, &file] {
            assert_eq!(why(open(old, computer.counter())), StoreError::Stale);
        }
        let live = ready(open(&new, computer.counter()));
        assert_eq!(texts(&live), ["one"]);
        // One write for the new chamber, and one to end the old one.
        assert_eq!(live.wear().unwrap().unwrap().left, left - 2);
        drop(live);
        computer.crash();
        computer.power_on();
        computer.start();
    }
}

#[test]
fn at_the_write_limit_nothing_is_lost_and_a_higher_one_helps() {
    let mut computer = Computer::new();
    computer.start_with([4, 6]);
    let file = computer.file();
    let mut live = ready(create(&file, computer.counter()));
    let left = |live: &support::Live| {
        let wear = live.wear().unwrap().unwrap();
        (wear.left, wear.warn)
    };
    let mut confirmed = 0;
    let said = loop {
        let before = left(&live);
        match add(&mut live, &format!("{confirmed}")) {
            None => confirmed += 1,
            Some(error) => break (before, error),
        }
        assert_eq!(left(&live).0, before.0 - 1);
        assert!(confirmed < 10);
    };
    assert_eq!(said, ((0, true), StoreError::LimitReached));
    // Setting up the counter was the first write, and the chamber the second.
    assert_eq!(confirmed, 4);
    drop(live);
    let live = ready(open(&file, computer.counter()));
    assert_eq!(texts(&live).len(), confirmed);
    drop(live);
    let more = computer.scratch.0.join("more.db");
    let refused = why(create(&more, computer.counter()));
    assert_eq!((refused, more.exists()), (StoreError::LimitReached, false));

    computer.start_with([40, 60]);
    let mut live = ready(open(&file, computer.counter()));
    assert_eq!(add(&mut live, "more"), None);
}
