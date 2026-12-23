// SPDX-License-Identifier: GPL-3.0-only
//! Whole visits to the tool, as a person would make them.

use goreecloud_vault_catalog::{ChamberId, RecordKind};
use goreecloud_vault_chamber::anchor::{Anchor, AnchorError, Mark, Wear};
use goreecloud_vault_chamber::live::LiveChamber;
use goreecloud_vault_chamber::unlock::{Passphrase, RecoveryKey, Unlock};
use goreecloud_vault_trial::counter::{FileCounter, LIMIT, WARN};
use goreecloud_vault_trial::folder::Folder;
use goreecloud_vault_trial::{Console, run};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use zeroize::Zeroizing;

const FIRST: &str = "made up phrase one";
const SECOND: &str = "made up phrase two";

/// Typed answers. `#1` stands for the first recovery key that was shown.
struct Script {
    answers: VecDeque<String>,
    shown: String,
    keys: Vec<String>,
}

impl Script {
    fn next(&mut self, prompt: &str) -> Option<Zeroizing<String>> {
        self.shown += prompt;
        let answer = self.answers.pop_front()?;
        let answer = match answer.strip_prefix('#') {
            Some(number) => self.keys[number.parse::<usize>().unwrap() - 1].clone(),
            None => answer,
        };
        Some(answer.into())
    }
}

impl Console for Script {
    fn say(&mut self, text: &str) {
        if RecoveryKey::parse(text).is_some() {
            self.keys.push(text.into());
        }
        self.shown += text;
        self.shown += "\n";
    }

    fn ask(&mut self, prompt: &str) -> Option<Zeroizing<String>> {
        self.next(prompt)
    }

    fn ask_hidden(&mut self, prompt: &str) -> Option<Zeroizing<String>> {
        self.next(&format!("(hidden) {prompt}"))
    }
}

/// One visit. Every answer must be used, so that no question is missed.
fn visit(folder: &Path, answers: &[&str]) -> (String, Vec<String>) {
    let mut script = Script {
        answers: answers.iter().map(|&a| a.to_owned()).collect(),
        shown: String::new(),
        keys: Vec::new(),
    };
    run(&mut script, folder).unwrap();
    assert!(script.answers.is_empty(), "unused: {:?}", script.answers);
    (script.shown, script.keys)
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("vault-trial-test-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn folder(&self) -> PathBuf {
        self.0.join("trial")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn assert_in_order(shown: &str, parts: &[&str]) {
    let mut rest = shown;
    for part in parts {
        let at = rest.find(part);
        let at = at.unwrap_or_else(|| panic!("missing: {part}\n---\n{shown}"));
        rest = &rest[at + part.len()..];
    }
}

const WRONG: &str = "That did not open it.";

#[test]
fn a_whole_life_of_a_chamber() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    let create = [FIRST, FIRST, "#1", "4"];
    let (shown, first_keys) = visit(&folder, &create);
    assert_in_order(
        &shown,
        &["TEST ONLY", "Write it down", "ready", "locked", "Goodbye"],
    );

    // Two items, a backup, then a removal. The backup is now an old copy.
    let answers = [
        "1", FIRST, "2", "2", "6", "5", "6", "3", "1", "6", "1", "7", "4",
    ];
    let (shown, _) = visit(&folder, &answers);
    let expected = [
        "Added item 1",
        "Added item 2",
        "Make a backup first",
        "Backup 1 was made, and it opens",
        "still the newest save",
        "Removed item 1",
        "Refused, as it should be",
        "  2  Made-up item 2",
        "Removed so far: 1",
        "The chamber is locked",
    ];
    assert_in_order(&shown, &expected);
    assert!(!folder.join("old-copy-test").exists());

    // Forgotten passphrase: use the recovery key and choose a new one.
    let old_key = first_keys[0].to_lowercase();
    let answers = ["2", &old_key, "4", SECOND, SECOND, "#1", "2", "7", "4"];
    let (shown, second_keys) = visit(&folder, &answers);
    assert_in_order(&shown, &["Write it down", "Changed.", "Added item 3"]);
    assert_ne!(first_keys, second_keys);

    // Neither passphrase can be chosen again.
    let answers = [
        "1", SECOND, "4", FIRST, FIRST, "4", SECOND, SECOND, "7", "4",
    ];
    let (shown, keys) = visit(&folder, &answers);
    let used = "already used for this chamber. Nothing was changed.";
    assert_in_order(&shown, &[used, used]);
    assert!(keys.is_empty());

    // The earlier secrets fail; both new ones work, and the old copy still fails.
    let new_key = &second_keys[0];
    let answers = [
        "1", FIRST, "2", &old_key, "1", SECOND, "6", "7", "2", new_key, "1", "7", "4",
    ];
    let (shown, _) = visit(&folder, &answers);
    let expected = [
        WRONG,
        WRONG,
        "Refused, as it should be",
        "  3  Made-up item 3",
    ];
    assert_in_order(&shown, &expected);

    // The backup opens with the passphrase of its time, in a new folder.
    let answers = [
        "3", "1", "p", SECOND, "3", "1", "p", FIRST, "no", "3", "1", "r", &old_key, "yes", "4",
    ];
    let (shown, _) = visit(&folder, &answers);
    let expected = [
        WRONG,
        "holds save 3",
        "Stopped",
        "holds save 3",
        "Restored.",
    ];
    assert_in_order(&shown, &expected);
    let restored = scratch.0.join("trial-restored-1");
    let (shown, _) = visit(&restored, &["1", FIRST, "1", "7", "4"]);
    assert_in_order(&shown, &["  1  Made-up item 1", "  2  Made-up item 2"]);
    let (shown, _) = visit(&folder, &["1", SECOND, "1", "7", "4"]);
    assert_in_order(
        &shown,
        &["  2  Made-up", "  3  Made-up", "Removed so far: 1"],
    );
}

#[test]
fn stopping_or_mistyping_while_creating_leaves_nothing_behind() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    let other = "008J-4CT4-ANK7-F24S-NAXW-SQFE-ZYYK-K2HS";
    let answers = [
        "too short",
        FIRST,
        SECOND,
        FIRST,
        FIRST,
        "typing mistake",
        other,
        "",
    ];
    let (shown, _) = visit(&folder, &answers);
    let expected = [
        "at least 15 characters",
        "Those were different",
        "typing mistake in that",
        "different recovery key",
        "Nothing was changed",
        "Goodbye",
    ];
    assert_in_order(&shown, &expected);
    for answers in [&[""][..], &[FIRST], &[FIRST, FIRST]] {
        visit(&folder, answers);
        assert!(!folder.exists());
    }
}

#[test]
fn passphrases_are_never_shown() {
    let scratch = Scratch::new();
    let answers = [FIRST, FIRST, "#1", "1", SECOND, "1", FIRST, "7", "4"];
    let (shown, _) = visit(&scratch.folder(), &answers);
    assert_eq!(shown.matches("(hidden)").count(), 4);
    assert!(!shown.contains(FIRST) && !shown.contains(SECOND));
}

#[test]
fn other_folders_and_files_are_never_touched() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("letter.txt"), "keep").unwrap();
    std::fs::write(folder.join("TEST-ONLY.txt"), "something else").unwrap();
    let mut script = Script {
        answers: VecDeque::new(),
        shown: String::new(),
        keys: Vec::new(),
    };
    for path in [&folder, &folder.join("letter.txt")] {
        let refused = run(&mut script, path).unwrap_err();
        assert!(refused.contains("Nothing was touched"));
        assert!(Folder::create(path).is_err());
    }
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2);
}

#[test]
fn a_folder_is_used_by_one_program_at_a_time() {
    let scratch = Scratch::new();
    let held = Folder::create(&scratch.folder()).unwrap();
    let refused = Folder::open(&scratch.folder()).err().unwrap();
    assert!(refused.contains("Another vault-trial"));
    drop(held);
    assert!(Folder::open(&scratch.folder()).is_ok());
}

/// The same cases that Vault's rules and Keyring's counter run.
#[test]
fn the_test_counter_follows_the_shared_contract() {
    let scratch = Scratch::new();
    let path = scratch.0.join("counter.txt");
    FileCounter::create(&path).unwrap();
    // The shared cases do not cover the limit, so keep it out of the way.
    std::fs::write(&path, "changes 0 of 1000\n").unwrap();
    let mark = |text: &str| {
        let (generation, save) = text.split_once(':').unwrap();
        Mark {
            generation: generation.parse().unwrap(),
            save: [save.parse().unwrap(); 24],
        }
    };
    let cases = include_str!("../../../core/chamber/tests/fixtures/counter-contract-v2.txt");
    let mut store = [0; 16];
    let mut checked = 0;
    for line in cases
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        if line.starts_with("store ") {
            store[0] += 1;
            continue;
        }
        let (call, expected) = line.split_once(" => ").unwrap();
        let words: Vec<_> = call.split(' ').collect();
        // Opened again for every call, so everything comes from the file.
        let mut counter = FileCounter::at(&path);
        let outcome = match words[0] {
            "read" => counter.read(&store).map(|found| match found {
                Some(m) => format!("{}:{}", m.generation, m.save[0]),
                None => "unknown".into(),
            }),
            "register" => counter
                .register(&store, mark(words[1]))
                .map(|()| "ok".into()),
            _ => counter
                .advance(&store, mark(words[1]), mark(words[2]))
                .map(|()| "ok".into()),
        };
        let shown = outcome.unwrap_or_else(|error| {
            match error {
                AnchorError::Conflict => "conflict",
                AnchorError::AlreadyRegistered => "exists",
                AnchorError::Unknown => "unknown",
                AnchorError::Unavailable => "unavailable",
                AnchorError::Exhausted => "exhausted",
                AnchorError::Later => "later",
            }
            .into()
        });
        assert_eq!(shown, expected, "{line}");
        checked += 1;
    }
    assert_eq!(checked, 33);
    // Changing one store never disturbs another.
    let first = [1; 16];
    let mut counter = FileCounter::at(&path);
    assert_eq!(counter.read(&first), Ok(None));
    counter.register(&first, mark("1:1")).unwrap();
    counter.register(&[2; 16], mark("1:2")).unwrap();
    counter.advance(&[2; 16], mark("1:2"), mark("2:3")).unwrap();
    assert_eq!(counter.read(&first), Ok(Some(mark("1:1"))));
}

#[test]
fn a_missing_or_damaged_counter_is_no_answer() {
    let scratch = Scratch::new();
    let path = scratch.0.join("counter.txt");
    let answer = || FileCounter::at(&path).read(&[0; 16]);
    assert_eq!(answer(), Err(AnchorError::Unavailable));
    assert_eq!(
        FileCounter::at(&path).wear(),
        Some(Wear {
            left: 0,
            warn: true
        }),
        "no answer is never good news"
    );
    let line = format!("{} 1 {}", "00".repeat(16), "07".repeat(24));
    let good = format!("changes 1 of 12\n{line}");
    std::fs::write(&path, &good).unwrap();
    assert_eq!(answer().unwrap().unwrap().save, [7; 24]);
    for bad in [
        &good[1..],
        &line,
        &format!("changes 1\n{line}"),
        &format!("changes 1 of\n{line}"),
        &format!("changes -1 of 12\n{line}"),
        &format!("changes 1 of 12 \n{line}"),
        &good[..good.len() - 3],
        &good[..good.len() - 1],
        &format!("{good} x"),
        "\n",
        "é",
    ] {
        std::fs::write(&path, bad).unwrap();
        assert_eq!(answer(), Err(AnchorError::Unavailable), "{bad:?}");
    }
}

/// A file from elsewhere could hold codes that control a terminal.
#[test]
fn item_text_cannot_control_the_terminal() {
    let scratch = Scratch::new();
    visit(&scratch.folder(), &[FIRST, FIRST, "#1", "4"]);
    let secret = Passphrase::new(FIRST).unwrap();
    let mut live = LiveChamber::open(
        &scratch.folder().join("chamber.db"),
        &Unlock::Passphrase(&secret),
        FileCounter::at(&scratch.folder().join("counter.txt")),
        ChamberId::new(1).unwrap(),
    )
    .map_err(|error| format!("{error:?}"))
    .unwrap();
    let payload = b"\x1b[2Jhidden\nline".to_vec().into();
    live.change(|draft| draft.add_record(RecordKind::SecureNote, payload))
        .unwrap();
    drop(live);
    let (shown, _) = visit(&scratch.folder(), &["1", FIRST, "1", "7", "4"]);
    assert!(shown.contains("  -  \\u{1b}[2Jhidden\\nline"));
    assert!(!shown.contains('\x1b'));
}

#[cfg(unix)]
#[test]
fn everything_is_private_to_its_owner() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch::new();
    let folder = scratch.folder();
    visit(&folder, &[FIRST, FIRST, "#1", "1", FIRST, "5", "7", "4"]);
    let mode = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&folder), 0o700);
    assert_eq!(mode(&folder.join("chamber.db")), 0o600);
    assert_eq!(mode(&folder.join("backups/backup-1.db")), 0o600);
}

/// A person uses the counter up, is warned in time, and loses nothing.
#[test]
fn the_counter_warns_and_then_stops_without_losing_anything() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    visit(&folder, &[FIRST, FIRST, "#1", "4"]);

    // Making the chamber was the first change. Add items until none are left.
    let adds = (LIMIT - 1) as usize;
    let mut answers = vec!["1", FIRST];
    answers.extend(vec!["2"; adds]);
    let refused = ["2", "3", "1", "4", "1", "5", "7", "4"];
    answers.extend(refused);
    let (shown, keys) = visit(&folder, &answers);
    let last_quiet = format!("Added item {}.", LIMIT - WARN - 2);
    let (quiet, loud) = shown.split_at(shown.find(&last_quiet).unwrap() + last_quiet.len());
    assert!(!quiet.contains("WARNING"), "not too early");
    let newest = format!("  {adds}  Made-up item {adds}");
    let expected = [
        "only 4 more changes",
        "only 3 more changes",
        "only 2 more changes",
        "only 1 more change.",
        "HAS REACHED ITS LIMIT",
        "Not saved: the counter has reached its limit", // adding
        "Number of the item to remove",
        "Not saved: the counter has reached its limit", // removing
        "passphrase cannot be changed",
        "  1  Made-up item 1", // showing
        &newest,
        "Backup 1 was made, and it opens",
    ];
    assert_in_order(loud, &expected);
    assert!(keys.is_empty(), "no recovery key was given out in vain");
    assert_eq!(loud.matches("HAS REACHED").count(), 1, "said once a visit");

    // The next visit says so at once. A backup still leads to a working chamber.
    let answers = ["1", FIRST, "7", "3", "1", "p", FIRST, "yes", "4"];
    let (shown, _) = visit(&folder, &answers);
    assert_in_order(
        &shown,
        &["Passphrase", "HAS REACHED ITS LIMIT", "Restored."],
    );
    let restored = scratch.0.join("trial-restored-1");
    let (shown, _) = visit(&restored, &["1", FIRST, "2", "7", "4"]);
    assert_in_order(&shown, &[&format!("Added item {}.", adds + 1)]);
    assert!(!shown.contains("WARNING") && !shown.contains("LIMIT"));

    // Raising the limit makes this chamber usable again too.
    let (shown, _) = visit(&folder, &["1", FIRST, "8", "2", "7", "4"]);
    let added = format!("Added item {}.", adds + 1);
    assert_in_order(&shown, &["HAS REACHED", "12 more changes", &added]);
    let text = std::fs::read_to_string(folder.join("counter.txt")).unwrap();
    assert!(text.starts_with("changes 13 of 24\n"), "{text}");
}
