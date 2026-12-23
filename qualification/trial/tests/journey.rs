// SPDX-License-Identifier: GPL-3.0-only
//! Whole visits to the tool, as a person would make them.

use goreecloud_vault_catalog::{ChamberId, RecordKind};
use goreecloud_vault_chamber::anchor::{Anchor, AnchorError, Mark};
use goreecloud_vault_chamber::arrival::DeviceCode;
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

/// Typed answers. `#1` stands for the first recovery key that was shown, and `@1`
/// for the first code of a device.
struct Script {
    answers: VecDeque<String>,
    shown: String,
    keys: Vec<String>,
    codes: Vec<String>,
}

impl Script {
    fn next(&mut self, prompt: &str) -> Option<Zeroizing<String>> {
        self.shown += prompt;
        let answer = self.answers.pop_front()?;
        let number = |text: &str| text.parse::<usize>().unwrap() - 1;
        let answer = match answer.split_at_checked(1) {
            Some(("#", at)) => self.keys[number(at)].clone(),
            Some(("@", at)) => self.codes[number(at)].clone(),
            _ => answer,
        };
        Some(answer.into())
    }
}

impl Console for Script {
    fn say(&mut self, text: &str) {
        if RecoveryKey::parse(text).is_some() {
            self.keys.push(text.into());
        }
        if DeviceCode::parse(text).is_some() {
            self.codes.push(text.into());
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
        codes: Vec::new(),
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
        "Numbers no longer in use: 1",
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
        "3", "p", SECOND, "t", "p", FIRST, "1", "no", "", "3", "r", &old_key, "1", "yes", "4",
    ];
    let (shown, _) = visit(&folder, &answers);
    let expected = [
        "Backup 1 did not open with that.",
        "  1  Backup 1: 2 items, last saved less than an hour ago",
        "OLD: ",
        "holds save 3",
        "Not restored.",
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
        &[
            "  2  Made-up",
            "  3  Made-up",
            "Numbers no longer in use: 1",
        ],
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
        codes: Vec::new(),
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

/// The counter goes away while the chamber is open, after some answers.
struct Unplugged {
    script: Script,
    after: usize,
    counter: PathBuf,
}

impl Unplugged {
    fn next(&mut self, hidden: bool, prompt: &str) -> Option<Zeroizing<String>> {
        if self.after == 0 {
            let _ = std::fs::remove_file(&self.counter);
        }
        self.after = self.after.wrapping_sub(1);
        match hidden {
            true => self.script.ask_hidden(prompt),
            false => self.script.ask(prompt),
        }
    }
}

impl Console for Unplugged {
    fn say(&mut self, text: &str) {
        self.script.say(text);
    }

    fn ask(&mut self, prompt: &str) -> Option<Zeroizing<String>> {
        self.next(false, prompt)
    }

    fn ask_hidden(&mut self, prompt: &str) -> Option<Zeroizing<String>> {
        self.next(true, prompt)
    }
}

#[test]
fn a_person_is_told_that_the_counter_does_not_answer() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    visit(&folder, &[FIRST, FIRST, "#1", "1", FIRST, "2", "7", "4"]);
    let answers = ["1", FIRST, "1", "1", "2", "1", FIRST, "4"];
    let script = Script {
        answers: answers.map(String::from).into(),
        shown: String::new(),
        keys: Vec::new(),
        codes: Vec::new(),
    };
    let counter = folder.join("counter.txt");
    let after = 2; // it is open then
    let mut console = Unplugged {
        script,
        after,
        counter,
    };
    run(&mut console, &folder).unwrap();
    let shown = console.script.shown;
    let expected = [
        "The chamber is unlocked.",
        "The counter does not answer. Nothing can be saved until it does.",
        "  1  Made-up item 1",
        "It is unclear whether the change was saved.",
        "The counter file is missing or damaged.",
    ];
    assert_in_order(&shown, &expected);
    assert_eq!(shown.matches("does not answer").count(), 1, "said once");
    assert!(!shown.contains("HAS REACHED ITS LIMIT"));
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
                AnchorError::Full => "full",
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
        Err(AnchorError::Unavailable),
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
    assert!(shown.contains("  x1  \\u{1b}[2Jhidden\\nline"));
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
    let answers = ["1", FIRST, "7", "3", "p", FIRST, "1", "yes", "4"];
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

const SAME: &str = "Both devices now have the same items.";
const LAPTOP: &str = "Change 1, made on the laptop";
const PHONE: &str = "Change 2, made on the phone";

/// Unlock a chamber with one item, and change that item on both devices.
fn disagreement(folder: &Path, then: &[&str]) -> String {
    visit(folder, &[FIRST, FIRST, "#1", "1", FIRST, "2", "7", "4"]);
    let start = ["1", FIRST, "10", "3", "1", "5", "3", "1", "6"];
    visit(folder, &[&start, then].concat()).0
}

#[test]
fn a_person_sees_both_values_and_the_chosen_one_is_on_both_devices() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    let answers = [
        "1", "7", "3", "0", "two", "2", // choose on the phone
        "1", "5", "1", "6", "1", "8", // the laptop follows
        "1", "9", "7", "4",
    ];
    let shown = disagreement(&folder, &answers);
    let expected = [
        "You are using the laptop",
        LAPTOP,
        "You are using the phone",
        PHONE,
        SAME,
        "1 item was changed on both",
        "  1  2 values. Please choose one of:\n       Change 1",
        "       Change 2",
        "Item 1 has 2 values:\n  1  Change 1, made on the laptop\n  2  Change 2, made on the phone\n",
        "Please type one of the numbers shown.",
        "Please type one of the numbers shown.",
        "Please type one of the numbers shown.",
        "Item 1 is now: Change 2",
        "The laptop still has every value until you exchange copies",
        "  1  Change 2, made on the phone\n",
        "You are using the laptop",
        "  1  2 values", // not told yet
        SAME,
        "  1  Change 2, made on the phone\n",
        "The phone is gone. The laptop keeps everything.",
        "  1  Change 2, made on the phone\n",
        "nothing to choose",
    ];
    assert_in_order(&shown, &expected);
    assert_eq!(shown.matches("changed on both").count(), 1);
    assert!(!folder.join("pretend-phone").exists());
}

/// Nobody has to decide at once, and nothing decides for them.
#[test]
fn an_undecided_item_stays_undecided_until_somebody_chooses() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    let shown = disagreement(&folder, &["7", "", "3", "1", "6", "8", "7", "4"]);
    let expected = [
        "1 item was changed on both",
        "All values are still there",
        "choose one of them first",
        SAME,
        "1 item was changed on both",
        "The laptop keeps everything",
    ];
    assert_in_order(&shown, &expected);
    assert!(!shown.contains("Change 3"));
    let answers = ["1", FIRST, "1", "9", "1", "1", "7", "4"];
    let (shown, _) = visit(&folder, &answers);
    let expected = [
        "2 values",
        "Item 1 has 2 values",
        "is now: Change 1",
        "  1  Change 1",
    ];
    assert_in_order(&shown, &expected);
    assert!(
        !shown.contains("exchange copies"),
        "there is no other device"
    );
}

#[test]
fn different_choices_on_both_devices_are_asked_about_again() {
    let scratch = Scratch::new();
    let answers = [
        "7", "1", "5", "7", "2", "6", "7", "1", "6", "5", "1", "8", "7", "4",
    ];
    let shown = disagreement(&scratch.folder(), &answers);
    let expected = [
        "is now: Change 1",
        "is now: Change 2",
        "1 item was changed on both",
        "is now: Change 1",
        SAME,
        "  1  Change 1",
    ];
    assert_in_order(&shown, &expected);
}

/// New items on both, and one that is removed here and changed there.
#[test]
fn nothing_is_lost_when_the_devices_did_different_things() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    visit(&folder, &[FIRST, FIRST, "#1", "1", FIRST, "2", "7", "4"]);
    let answers = [
        "1", FIRST, "10", "2", "4", "1", "5", "2", "3", "1", "2", "6", "1", // together
        "4", "x1", "4", "1", "6", "1", "8", "7", "4",
    ];
    let (shown, _) = visit(&folder, &answers);
    let expected = [
        "Added item 2 on the laptop",
        "Removed item 1",
        "Added item phone-1 on the phone",
        "Item 1 is now: Change 1, made on the phone",
        "Added item phone-2",
        SAME,
        "  2  Made-up item 2\n  phone-1  Made-up item phone-1\n  phone-2  Made-up item phone-2\n  x1  Change 1",
        "An item marked x has no number",
        "Numbers no longer in use: 1.",
        "Removed item x1",
        "There is no such item",
        SAME,
        "  2  Made-up item 2\n  phone-1  Made-up item phone-1\n  phone-2",
    ];
    assert_in_order(&shown, &expected);
}

#[test]
fn leaving_the_phone_with_unsent_changes_takes_a_clear_yes() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    visit(&folder, &[FIRST, FIRST, "#1", "1", FIRST, "2", "7", "4"]);
    let answers = [
        "1", FIRST, "10", "5", "3", "1", "8", "", "8", "yes", "1", "10", "8", "7", "4",
    ];
    let (shown, _) = visit(&folder, &answers);
    let expected = [
        "will be lost unless you exchange",
        "You are using the phone",
        "will be lost unless you exchange",
        "with those changes",
        "  1  Made-up item 1",
        "The laptop keeps everything",
    ];
    assert_in_order(&shown, &expected);
    // The input ends in the middle. The phone is cleaned up all the same.
    let (shown, _) = visit(&folder, &["1", FIRST, "10", "5"]);
    assert_in_order(&shown, &["You are using the phone", "Goodbye"]);
    assert!(!folder.join("pretend-phone").exists());
}

/// The laptop cannot take the copy in, says so, and can after more changes are
/// allowed. The phone's change waits.
#[test]
fn a_worn_counter_costs_no_change_from_the_phone() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    visit(&folder, &[FIRST, FIRST, "#1", "4"]);
    let mut answers = vec!["1", FIRST];
    answers.extend(vec!["2"; (LIMIT - 1) as usize]);
    answers.extend([
        "10", "5", "3", "1", "6", "1", "9", "6", "5", "1", "8", "7", "4",
    ]);
    let (shown, _) = visit(&folder, &answers);
    let expected = [
        "HAS REACHED ITS LIMIT",
        "is now: Change 1, made on the phone",
        "Not saved: the counter has reached its limit",
        "  1  Change 1, made on the phone",
        "12 more changes",
        SAME,
        "You are using the laptop",
        "  1  Change 1, made on the phone",
    ];
    assert_in_order(&shown, &expected);
}

/// After a loss a person must see which value a thief may know.
#[test]
fn a_value_that_a_lost_device_may_have_is_marked_when_choosing() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    disagreement(&folder, &["8", "7", "4"]);
    let secret = Passphrase::new(FIRST).unwrap();
    let mut live = LiveChamber::open(
        &folder.join("chamber.db"),
        &Unlock::Passphrase(&secret),
        FileCounter::at(&folder.join("counter.txt")),
        ChamberId::new(1).unwrap(),
    )
    .map_err(|error| format!("{error:?}"))
    .unwrap();
    let proposal = live
        .propose(&Passphrase::new(SECOND).unwrap(), true)
        .unwrap();
    let key = proposal.confirm(&proposal.recovery_text()).unwrap();
    live.report_loss(key, None).unwrap();
    drop(live);
    let (shown, _) = visit(&folder, &["1", SECOND, "9", "1", "1", "7", "4"]);
    let note = "(a lost device may have this one)";
    let expected = [
        "  1  Change 1",
        note,
        "  2  Change 2",
        note,
        "is now",
        note,
        "  1  Change 1",
        note,
    ];
    assert_in_order(&shown, &expected);
}

/// Three items and a backup. The phone then removes item 1 and changes item 2,
/// and the laptop takes that in.
fn robbed(folder: &Path, then: &[&str]) -> (String, Vec<String>) {
    let start = ["1", FIRST, "2", "2", "2", "5", "7", "4"];
    visit(folder, &[FIRST, FIRST, "#1", "4"]);
    visit(folder, &start);
    let thief = [
        "1", FIRST, "10", "5", "4", "1", "3", "2", "6", "5", // back on the laptop
    ];
    visit(folder, &[&thief, then].concat())
}

const REPORTED: &str = "The chamber has a new key";

#[test]
fn a_lost_phone_is_shut_out_and_a_backup_undoes_what_it_did() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    let answers = [
        "1", "10", "9", "1", SECOND, SECOND, "#1", "1", // reported
        "2", "5", "4", "2", "2", "6", "3", "3", "6", "1", "5", "1", // the thief goes on
        "8", "7", "4",
    ];
    let (shown, keys) = robbed(&folder, &answers);
    let expected = [
        "Numbers no longer in use: 1",
        "Assume the worst",
        "This is what the laptop has now:\n  2  Change 1, made on the phone",
        "There is no such backup",
        "Backup 1 holds:\n  1  Made-up item 1\n  2  Made-up item 2\n  3  Made-up item 3",
        "Write it down",
        REPORTED,
        "  1  Made-up item 1 (a lost device may have this one)",
        "  2  2 values",
        "       Change 1, made on the phone (a lost device may have this one)",
        "       Made-up item 2 (a lost device may have this one)",
        "  3  Made-up item 3 (a lost device may have this one)",
        "Added item 4 on the laptop",
        "You are using the phone, as whoever has it now",
        "Removed item 2",
        "Added item phone-1",
        "The laptop refused the phone's copy",
        "The phone cannot open the laptop's copy",
        "Item 3 is now: Change 2, made on the phone",
        "The laptop refused the phone's copy",
        "The phone cannot open the laptop's copy",
        "  3  Change 2, made on the phone\n  phone-1", // the phone, without item 4
        "You are using the laptop.",
        "  1  Made-up item 1 (a lost",
        "  2  2 values",
        "  3  Made-up item 3 (a lost",
        "  4  Made-up item 4\n",
        "The phone is gone. The laptop keeps everything.",
    ];
    assert_in_order(&shown, &expected);
    assert_eq!(keys.len(), 1);

    // The old secrets are of no use, and the new ones work.
    let answers = ["1", FIRST, "1", SECOND, "7", "2", &keys[0], "7", "4"];
    let (shown, _) = visit(&folder, &answers);
    assert_in_order(&shown, &[WRONG, "unlocked", "unlocked"]);
}

/// An item leaves the list only when the person says that its password was
/// changed. Editing it, choosing a value or coming back later does not do it.
#[test]
fn the_list_of_passwords_to_change_shrinks_only_on_the_persons_word() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    let answers = [
        "10", "1", SECOND, SECOND, "#1", "2", "10", "4", "2", // item 4 is new; 2 is open
        "7", "2", "3", "3", "10", "3", "", "8", "7", "4",
    ];
    let (shown, _) = robbed(&folder, &answers);
    let expected = [
        REPORTED,
        "Added item 4",
        "may have 3 of your items:\n  1  Made-up item 1\n",
        "  2  Change 1, made on the phone (a lost device may have this one)\n",
        "  2  Made-up item 2 (a lost device may have this one)\n",
        "That is not on the list",
        "may have 3 of your items",
        "choose one of them first",
        "Item 2 is now: Made-up item 2 (a lost device may have this one)",
        "Item 3 is now: Change 2, made on the laptop",
        "may have 3 of your items",
        "  3  Change 2, made on the laptop\n",
        "Item 3 is off the list",
        "may have 2 of your items:\n  1  Made-up item 1\n  2  Made-up item 2\n",
    ];
    assert_in_order(&shown, &expected);
    assert!(
        !shown.contains("until you exchange copies.\n"),
        "with whom?"
    );

    let (shown, _) = visit(&folder, &["1", SECOND, "11", "1", "2", "11", "1", "7", "4"]);
    let expected = [
        "may have 2 of your items",
        "Item 1 is off the list",
        "may have 1 of your items",
        "Item 2 is off the list",
        "No password needs to be changed",
        "No password needs to be changed",
        "  1  New made-up password for item 1\n  2  New made-up password for item 2\n  3  New",
    ];
    assert_in_order(&shown, &expected);
}

#[test]
fn without_a_backup_the_person_is_told_what_cannot_come_back() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    visit(
        &folder,
        &[FIRST, FIRST, "#1", "1", FIRST, "2", "2", "7", "4"],
    );
    let answers = [
        "1", FIRST, "10", "5", "4", "1", "6", "5", "10", SECOND, SECOND, "#1", "10", "", "8", "7",
        "4",
    ];
    let (shown, _) = visit(&folder, &answers);
    let expected = [
        "There is no backup",
        "stays\nremoved",
        REPORTED,
        "may have 1 of your items:\n  2  Made-up item 2",
    ];
    assert_in_order(&shown, &expected);
}

/// Declining the backup, stopping, or choosing a passphrase that the thief
/// knows: each time it is clear whether the loss was reported.
#[test]
fn a_report_that_was_not_finished_changes_nothing_and_says_so() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    let answers = [
        "10", "", "", "10", "", FIRST, FIRST, "10", "", SECOND, SECOND, "", // three attempts
        "1", "6", "10", "", SECOND, SECOND, "#2", "1", "8", "7", "4",
    ];
    let (shown, _) = robbed(&folder, &answers);
    let not = "The phone was not reported as lost.";
    let expected = [
        "not possible later",
        not,
        "already used for this chamber",
        not,
        "Write it down",
        not,
        "  2  Change 1, made on the phone\n  3  Made-up item 3\n",
        SAME, // so the phone is still trusted
        "Write it down",
        REPORTED,
        "  2  Change 1, made on the phone (a lost",
        "  3  Made-up item 3 (a lost",
        "Numbers no longer in use: 1",
    ];
    assert_in_order(&shown, &expected);
}

/// The only backup is older than the passphrase that the phone knew.
#[test]
fn a_backup_with_an_earlier_passphrase_can_be_used_as_well() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    let third = "made up phrase three";
    let answers = [
        "1", FIRST, "2", "5", "4", SECOND, SECOND, "#1", "3", "1", "10", "10", // report
        "1", "x", "1", "p", SECOND, "1", "p", FIRST, third, third, "#2", "8", "1", "7", "4",
    ];
    visit(&folder, &[FIRST, FIRST, "#1", "4"]);
    let (shown, _) = visit(&folder, &answers);
    let expected = [
        "Removed item 1",
        "There are no items",
        "made with an earlier passphrase",
        "Please type p or r",
        "made with an earlier passphrase",
        "That did not open the backup",
        "Backup 1 holds:\n  1  Made-up item 1",
        REPORTED,
        "  1  Made-up item 1 (a lost device may have this one)",
    ];
    assert_in_order(&shown, &expected);
}

/// Nobody writes down a recovery key that cannot be used.
#[test]
fn at_the_limit_a_loss_cannot_be_reported_until_more_changes_are_allowed() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    visit(&folder, &[FIRST, FIRST, "#1", "4"]);
    let mut answers = vec!["1", FIRST];
    answers.extend(vec!["2"; (LIMIT - 1) as usize]);
    answers.extend(["10", "10", "9", "10", SECOND, SECOND, "#1", "8", "7", "4"]);
    let (shown, keys) = visit(&folder, &answers);
    let expected = [
        "Report the phone as lost",
        "Not saved: the counter has reached its limit",
        "12 more changes",
        "Assume the worst",
        REPORTED,
    ];
    assert_in_order(&shown, &expected);
    assert_eq!(keys.len(), 1);
}

/// The server keeps handing out an old copy of the phone. The laptop looks fine
/// until the person asks when each device last saved.
#[test]
fn a_person_can_notice_that_a_devices_copies_do_not_arrive() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    visit(&folder, &[FIRST, FIRST, "#1", "1", FIRST, "2", "7", "4"]);
    let answers = [
        "1", FIRST, "10", "11", "5", "11", "", "5", // before the first exchange
        "6", "11", "", // together
        "13", "5", "3", "1", "6", "12", "6", "11", "", // the phone changes and sends
        "5", "1", "11", "", // the laptop has not heard of it
        "13", "6", "11", "", "1", "8", "7", "4", // and now it has
    ];
    let (shown, _) = visit(&folder, &answers);
    let recent = "last saved less than an hour ago, 20";
    let laptop = format!("  1  laptop (this device), {recent}");
    let expected = [
        &laptop[..],
        "No other device shares this chamber",
        &format!("  1  phone (this device), {recent}"),
        &format!("  2  laptop, {recent}"),
        SAME,
        &laptop,
        &format!("  2  phone, {recent}"),
        "gives the laptop only the copy that the phone\nhas now",
        "is now: Change 1, made on the phone",
        "The laptop got a copy and noticed nothing",
        "10 days have passed",
        "The laptop got a copy and noticed nothing",
        &format!("  1  phone (this device), {recent}"),
        &format!("  2  laptop, {recent}"),
        "You are using the laptop",
        "  1  Made-up item 1\n",
        &laptop,
        "  2  QUIET: phone, last saved 10 days ago, 20",
        "if it says that it\nsaved since then, its copies do not arrive here",
        "hands out the phone's copies again",
        SAME,
        &laptop,
        &format!("  2  phone, {recent}"),
        "  1  Change 1, made on the phone\n",
    ];
    assert_in_order(&shown, &expected);
    assert_eq!(
        shown.matches("QUIET").count(),
        2,
        "one line and what it means"
    );
}

/// Nobody changed anything for ten days, but both devices were in use.
#[test]
fn a_device_that_only_reads_does_not_look_quiet() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    visit(&folder, &[FIRST, FIRST, "#1", "1", FIRST, "2", "7", "4"]);
    let answers = [
        "1", FIRST, "10", "6", "12", "11", "", "6", "11", "", "6", "6", "8", "7", "4",
    ];
    let (shown, _) = visit(&folder, &answers);
    let expected = [
        "10 days have passed",
        "  1  laptop (this device), last saved 10 days ago", // it is in use right now
        "  2  QUIET: phone, last saved 10 days ago",
        SAME,
        "  1  laptop (this device), last saved less than an hour ago",
        "  2  phone, last saved less than an hour ago",
    ];
    assert_in_order(&shown, &expected);
    // Made, one item, the phone's first word, one sign of life and the phone's.
    // Exchanging twice more cost nothing.
    let text = std::fs::read_to_string(folder.join("counter.txt")).unwrap();
    assert!(text.starts_with("changes 5 of 12\n"), "{text}");
}

#[test]
fn a_phone_that_is_no_longer_used_can_be_taken_off_the_list() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    visit(&folder, &[FIRST, FIRST, "#1", "1", FIRST, "2", "7", "4"]);
    let answers = [
        "1", FIRST, "10", "6", "12", "8", // the first phone, given up
        "10", "6", "8", // another one
        "12", "1", "12", "x", "12", "0", "12", "4", "12", "2", "12", "", "7", "4",
    ];
    let (shown, _) = visit(&folder, &answers);
    let list = [
        "  1  laptop (this device), last saved less than an hour ago",
        "  2  QUIET: phone, last saved 10 days ago",
        "  3  phone 2, last saved less than an hour ago",
    ];
    let not = "That is not another device on the list. Nothing was changed.";
    let refused = [list[0], list[1], list[2], not];
    let expected = [
        &["The phone is gone", "The phone is gone"][..],
        &refused,
        &refused,
        &refused,
        &refused,
        &list,
        &["The phone is off the list.\nThat does not shut it out"],
        &[list[0], "  2  phone 2, last saved less than an hour ago"],
    ];
    assert_in_order(&shown, &expected.concat());

    // It is stored, and the days that passed are not taken back.
    let (shown, _) = visit(&folder, &["1", FIRST, "12", "", "7", "4"]);
    assert_in_order(
        &shown,
        &[list[0], "  2  phone 2, last saved less than an hour"],
    );
    assert!(!shown.contains("QUIET") && !shown.contains("WRONG"));
}

#[test]
fn after_a_loss_the_list_shows_where_the_new_passphrase_is_missing() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    let answers = [
        "10", "", SECOND, SECOND, "#1", // reported
        "5", "11", "", "5", "11", "2", "6", "11", "8", "7", "4",
    ];
    let (shown, _) = robbed(&folder, &answers);
    let laptop = "  1  laptop (this device), last saved less than an hour ago";
    let phone = "  2  OLD PASSPHRASE: phone, last saved less than an hour ago";
    let expected = [
        REPORTED,
        "shows where it is still missing",
        laptop,
        phone,
        "unless it is the one that you lost",
        "as whoever has it now",
        "  1  phone (this device)",
        "  2  laptop, last saved less", // it has heard nothing of the report
        "You are using the laptop",
        laptop,
        phone,
        "The phone is off the list.\nIt does not have the new passphrase",
        "The laptop refused the phone's copy",
        laptop,
        "No other device shares this chamber",
    ];
    assert_in_order(&shown, &expected);
    assert!(!shown.contains("QUIET"));
}

const LAPTOP_ASKS: &str = "ON THE LAPTOP\nA device that calls itself \"phone\" asks";
const NOTHING_SENT: &str = "Nothing was sent to any device.";
const NOT_YOURS: &str = "Either the passphrase is wrong, or somebody\nhanded out a chamber";

/// A chamber with one item, and one visit in which a phone is to be added.
fn adding(folder: &Path, then: &[&str]) -> String {
    visit(folder, &[FIRST, FIRST, "#1", "1", FIRST, "2", "7", "4"]);
    let (shown, _) = visit(folder, &[&["1", FIRST, "13"], then].concat());
    for left in ["pretend-phone", "stranger"] {
        assert!(!folder.join(left).exists(), "{left}");
    }
    shown
}

fn changes(folder: &Path) -> String {
    let text = std::fs::read_to_string(folder.join("counter.txt")).unwrap();
    text.lines().next().unwrap().to_owned()
}

#[test]
fn a_phone_is_added_with_its_code_and_the_passphrase() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    let answers = [
        "1", "TA95", "@1", "yes", SECOND, FIRST, // a typing mistake on each device
        "5", "1", "5", "6", "11", "", "8", "7", "4",
    ];
    let shown = adding(&folder, &answers);
    let expected = [
        "ON THE PHONE\nThe phone asks to share a chamber. It shows this code",
        LAPTOP_ASKS,
        "only if you read it from a device in your own hand",
        "typing mistake in that",
        "The code belongs to \"phone\"",
        "Type yes to add it",
        "From now on, and not before, it may fetch the sealed copy",
        "ON THE PHONE\nA sealed copy has arrived",
        NOT_YOURS,
        "It opened, so it is your chamber",
        "  1  phone (this device), last saved less than an hour ago",
        "  2  laptop, last saved less than an hour ago",
        "You are using the phone",
        "  1  Made-up item 1\n",
        SAME,
        "  2  phone, last saved less than an hour ago",
    ];
    assert_in_order(&shown, &expected);
    assert!(!shown.contains(FIRST) && !shown.contains(SECOND));
}

/// The server hands out the request of somebody else's phone with the same name.
#[test]
fn a_phone_that_was_put_in_between_is_refused_before_anything_is_sent() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    let shown = adding(&folder, &["2", "@1", "12", "7", "4"]);
    let expected = [
        LAPTOP_ASKS,
        "REFUSED: the request that arrived here does not belong to that code",
        NOTHING_SENT,
        "No other device shares this chamber",
    ];
    assert_in_order(&shown, &expected);
    assert!(!shown.contains("sealed copy") && !shown.contains("Type yes"));
    assert_eq!(changes(&folder), "changes 2 of 12");
}

/// The phone would otherwise fill itself with a chamber that somebody else can
/// read, and new passwords would go there.
#[test]
fn a_strangers_chamber_does_not_open_on_the_phone() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    let shown = adding(
        &folder,
        &["3", "@1", "yes", FIRST, FIRST, "", "1", "7", "4"],
    );
    let expected = [
        "it may fetch the sealed copy",
        NOT_YOURS,
        NOT_YOURS,
        "The phone kept nothing.",
        "The chamber is unlocked",
        "  1  Made-up item 1\n",
    ];
    assert_in_order(&shown, &expected);
    assert!(!shown.contains("It opened"));
    assert_eq!(changes(&folder), "changes 2 of 12");
}

#[test]
fn a_code_does_not_count_for_ever_and_a_person_can_always_refuse() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    let recovery = "008J-4CT4-ANK7-F24S-NAXW-SQFE-ZYYK-K2HS";
    let answers = [
        "4", "@1", // an hour later
        "13", "1", "", "13", "1", "@3", "no", "13", "1", "@4", "Yes", // refused three times
        "13", "1", "@1", // the code of an earlier try
        "13", "1", recovery, "", "13", "5", "13", "6", "7", "4",
    ];
    let shown = adding(&folder, &answers);
    let expected = [
        "That took too long",
        NOTHING_SENT,
        "Refused.",
        NOTHING_SENT,
        "Type yes to add it",
        "Refused.",
        NOTHING_SENT,
        "Type yes to add it",
        "Refused.",
        NOTHING_SENT,
        "REFUSED: the request that arrived",
        NOTHING_SENT,
        "That is a recovery key. It does not belong here",
        "Refused.",
        NOTHING_SENT,
        "Please type one of the numbers shown",
    ];
    assert_in_order(&shown, &expected);
    assert!(!shown.contains("sealed copy"));
    assert_eq!(changes(&folder), "changes 2 of 12");
}

/// The input ends while the phone is being added. Nothing of it stays.
#[test]
fn stopping_in_the_middle_leaves_no_phone_behind() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    adding(&folder, &["1", "@1", "yes"]);
    let (shown, _) = visit(&folder, &["1", FIRST, "13", "1", "@1", "yes", FIRST, "5"]);
    assert_in_order(&shown, &["You are using the phone", "Goodbye"]);
    assert!(!folder.join("pretend-phone").exists());
}

/// Everything in a folder except its lock.
fn files(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    for folder in [folder.to_owned(), folder.join("backups")] {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_file() && !path.ends_with("lock") {
                found.push((path.clone(), std::fs::read(path).unwrap()));
            }
        }
    }
    found.sort();
    found
}

const OWN: &str = "This chamber's own file";

/// A backup with one item, then a second item, then the counter is lost.
fn without_counter(folder: &Path) {
    visit(folder, &[FIRST, FIRST, "#1", "4"]);
    let answers = [
        "1", FIRST, "2", "5", "2", "7", "5", "no", "1", FIRST, "7", "5", "yes", "1", FIRST, "4",
    ];
    let (shown, _) = visit(folder, &answers);
    let expected = [
        "as if the security chip",
        "Stopped. Nothing was changed.",
        "The chamber is unlocked.",
        "The counter is lost",
        "Refused: the counter does not know this chamber.",
        "choose 3 to restore the chamber",
    ];
    assert_in_order(&shown, &expected);
}

#[test]
fn after_a_lost_counter_a_person_compares_the_copies_and_picks_one() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    without_counter(&folder);
    let before = files(&folder);
    let answers = ["3", "p", FIRST, "3", "0", "one", "2", "", "1", "yes", "4"];
    let (shown, _) = visit(&folder, &answers);
    let expected = [
        "nothing can say for you which copy is",
        "exchange copies with it",
        &format!("  1  {OWN}: 2 items, last saved less than an hour ago, 20"),
        "No copy here has changes that this one lacks.",
        "  2  Backup 1: 1 item, last saved less than an hour ago, 20",
        "OLDER than number 1, which has all of its changes and more.",
        "There is no such copy.",
        "There is no such copy.",
        "There is no such copy.",
        "Backup 1 holds save 2:",
        "  1  Made-up item 1",
        "  laptop, last saved less than an hour ago, 20",
        "OLDER than number 1",
        "Look for something that you changed recently.",
        "The copy stays as it is.",
        "Not restored. You can look at another copy.",
        &format!("{OWN} holds save 3:"),
        "  2  Made-up item 2",
        "Restored. To use it: vault-trial",
        "Goodbye.",
    ];
    assert_in_order(&shown, &expected);
    for absent in ["NEWEST", "OLD:", "DIFFERENT", "BEFORE", "Not every file"] {
        assert!(!shown.contains(absent), "{absent}");
    }
    assert!(files(&folder) == before, "nothing here was changed");

    // The new chamber works, and the list has this computer once.
    let restored = scratch.0.join("trial-restored-1");
    let (shown, _) = visit(&restored, &["1", FIRST, "1", "12", "2", "7", "4"]);
    let expected = [
        "  2  Made-up item 2",
        "  1  laptop (this device), last saved less than an hour ago",
        "No other device shares this chamber.",
        "Added item 3.",
    ];
    assert_in_order(&shown, &expected);
    let counter = std::fs::read_to_string(restored.join("counter.txt")).unwrap();
    assert!(counter.starts_with("changes 3 of 12\n"), "{counter}");
}

/// Somebody put an earlier file back. The counter notices, and says which
/// backup is the newest. Without it, only the comparison is left.
#[test]
fn an_old_file_in_the_chambers_place_does_not_pass_for_the_newest() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    visit(&folder, &[FIRST, FIRST, "#1", "1", FIRST, "2", "7", "4"]);
    let old = std::fs::read(folder.join("chamber.db")).unwrap();
    visit(&folder, &["1", FIRST, "2", "5", "7", "4"]);
    // As long as the chamber can be used, only the backups are offered.
    let (shown, _) = visit(&folder, &["3", "p", FIRST, "", "4"]);
    assert_in_order(&shown, &["  1  Backup 1: 2 items", "NEWEST: the counter"]);
    assert!(!shown.contains(OWN) && !shown.contains("nothing can say"));

    std::fs::write(folder.join("chamber.db"), old).unwrap();
    let (shown, _) = visit(&folder, &["1", FIRST, "3", "p", FIRST, "1", "", "", "4"]);
    let expected = [
        "Refused: this is an old copy.",
        &format!("  1  {OWN}: 1 item,"),
        "OLD: the counter knows 1 later save.",
        "OLDER than number 2",
        "  2  Backup 1: 2 items",
        "NEWEST: the counter names exactly this save.",
        "holds save 2:",
        "Stopped.",
    ];
    assert_in_order(&shown, &expected);
    assert!(!shown.contains("nothing can say") && !shown.contains("Look for something"));

    let answers = ["5", "yes", "3", "p", FIRST, "2", "yes", "4"];
    let (shown, _) = visit(&folder, &answers);
    let expected = [
        "nothing can say",
        "OLDER than number 2",
        "No copy here has changes that this one lacks.",
        "Restored.",
    ];
    assert_in_order(&shown, &expected);
    assert!(!shown.contains("NEWEST"));
    let restored = scratch.0.join("trial-restored-1");
    let (shown, _) = visit(&restored, &["1", FIRST, "1", "7", "4"]);
    assert_in_order(&shown, &["  2  Made-up item 2"]);
}

#[test]
fn copies_under_two_passphrases_are_compared_too() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    visit(&folder, &[FIRST, FIRST, "#1", "4"]);
    let answers = [
        "1", FIRST, "2", "5", "4", SECOND, SECOND, "#1", "5", "7", "5", "yes", "4",
    ];
    visit(&folder, &answers);
    let answers = ["3", "p", SECOND, "t", "x", "t", "p", FIRST, "3", "yes", "4"];
    let (shown, _) = visit(&folder, &answers);
    let expected = [
        "Backup 1 did not open with that.",
        &format!("  1  {OWN}: 1 item"),
        "  2  Backup 2: 1 item",
        "The same changes as number 1.",
        "Not every file opened",
        "Please type p or r.",
        "These copies open:",
        "  2  Backup 2: 1 item",
        "  3  Backup 1: 1 item",
        "BEFORE THE NEW PASSPHRASE: only the earlier one opens it.",
        "OLDER than number 1",
        "Backup 1 holds save 2:",
        "BEFORE THE NEW PASSPHRASE",
        "Restored.",
    ];
    assert_in_order(&shown, &expected);
    assert_eq!(shown.matches("Not every file").count(), 1);
    assert_eq!(shown.matches("did not open").count(), 1);
    let restored = scratch.0.join("trial-restored-1");
    let (shown, _) = visit(&restored, &["1", SECOND, "1", FIRST, "7", "4"]);
    assert_in_order(&shown, &[WRONG, "The chamber is unlocked."]);
}

#[test]
fn a_copy_from_before_a_loss_comes_with_a_warning() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    visit(&folder, &[FIRST, FIRST, "#1", "4"]);
    let answers = [
        "1", FIRST, "2", "5", "10", "10", "", SECOND, SECOND, "#1", "8", "7", // reported
        "5", "yes", "3", "p", FIRST, "t", "p", SECOND, "2", "", "", "4",
    ];
    let (shown, _) = visit(&folder, &answers);
    let expected = [
        &format!("{OWN} did not open with that."),
        "  1  Backup 1: 1 item",
        "Not every file opened, and one of the others may be newer.",
        &format!("  1  {OWN}: 1 item"),
        "  2  Backup 1: 1 item",
        "BEFORE THE LOSS: made before you reported a lost device.",
        "Report the loss again if you use it.",
        "Backup 1 holds save 2:",
        "BEFORE THE LOSS",
        "Stopped.",
    ];
    assert_in_order(&shown, &expected);
    assert!(!shown.contains("BEFORE THE NEW PASSPHRASE"));
}

/// Two copies that went apart, as after work on a restored chamber.
#[test]
fn copies_that_went_apart_are_told_from_older_ones() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    without_counter(&folder);
    visit(&folder, &["3", "p", FIRST, "2", "yes", "4"]);
    let restored = scratch.0.join("trial-restored-1");
    visit(&restored, &["1", FIRST, "2", "5", "2", "5", "7", "4"]);
    for (from, to) in [(1, 2), (2, 3)] {
        let backup = |folder: &Path, n: u32| folder.join(format!("backups/backup-{n}.db"));
        std::fs::copy(backup(&restored, from), backup(&folder, to)).unwrap();
    }
    let (shown, _) = visit(&folder, &["3", "p", FIRST, "", "4"]);
    let expected = [
        &format!("  1  {OWN}: 2 items"),
        "DIFFERENT from number 2: each has changes that the other lacks.",
        "  2  Backup 3: 3 items",
        "DIFFERENT from number 1: each has changes that the other lacks.",
        "  3  Backup 2: 2 items",
        "OLDER than number 2, which has all",
        "  4  Backup 1: 1 item",
        "OLDER than number 1, which has all",
    ];
    assert_in_order(&shown, &expected);
    assert_eq!(shown.matches("DIFFERENT").count(), 2);
}

#[test]
fn stopping_or_damaged_files_never_harm_the_copies() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    visit(&folder, &[FIRST, FIRST, "#1", "3", "4"]);
    let (shown, _) = visit(&folder, &["3", "4"]);
    assert_in_order(&shown, &["There are no copies to restore from yet."]);
    let answers = ["1", FIRST, "2", "5", "2", "7", "5", "yes", "4"];
    visit(&folder, &answers);

    let restored = scratch.0.join("trial-restored-1");
    let before = files(&folder);
    let answers = ["3", "p", FIRST, "1", "yes"];
    for end in 1..answers.len() {
        visit(&folder, &answers[..end]);
        assert!(!restored.exists(), "after {end} answers");
    }
    for unsure in ["y", "no", "YES"] {
        visit(&folder, &["3", "p", FIRST, "1", unsure, "", "4"]);
        assert!(!restored.exists(), "after {unsure}");
    }
    assert!(files(&folder) == before);

    // Damage in one file leaves the other usable. A missing one is not listed.
    std::fs::write(folder.join("chamber.db"), "damaged").unwrap();
    let (shown, _) = visit(&folder, &["3", "p", FIRST, "", "4"]);
    let first = format!("{OWN} did not open");
    assert_in_order(&shown, &[&first, "  1  Backup 1: 1 item"]);
    std::fs::remove_file(folder.join("chamber.db")).unwrap();
    let (shown, _) = visit(&folder, &["3", "p", FIRST, "1", "yes", "4"]);
    assert_in_order(&shown, &["  1  Backup 1: 1 item", "Restored."]);
    assert!(!shown.contains(OWN) && !shown.contains("did not open"));
    assert!(
        !shown.contains("No copy here"),
        "there is nothing to compare"
    );
}

#[test]
fn copies_are_listed_once_and_days_that_passed_are_not_forgotten() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    visit(&folder, &[FIRST, FIRST, "#1", "4"]);
    // Ten days pass, the laptop saves, and a backup is made.
    let answers = ["1", FIRST, "10", "12", "2", "8", "5", "7", "5", "yes", "4"];
    visit(&folder, &answers);
    let answers = ["3", "p", FIRST, "t", "p", FIRST, "3", "", "4"];
    let (shown, _) = visit(&folder, &answers);
    let own = format!("  1  {OWN}: 1 item, last saved less than an hour ago");
    let backup = "  2  Backup 1: 1 item, last saved less than an hour ago";
    let expected = [&*own, backup, &own, backup, "There is no such copy."];
    assert_in_order(&shown, &expected);
}

/// The chamber's own file is neither the oldest nor the newest of three.
#[test]
fn an_older_copy_names_the_newest_one_and_not_one_in_between() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    visit(&folder, &[FIRST, FIRST, "#1", "4"]);
    visit(&folder, &["1", FIRST, "2", "5", "2", "7", "4"]);
    let between = std::fs::read(folder.join("chamber.db")).unwrap();
    visit(&folder, &["1", FIRST, "2", "5", "7", "5", "yes", "4"]);
    std::fs::write(folder.join("chamber.db"), between).unwrap();
    let (shown, _) = visit(&folder, &["3", "p", FIRST, "", "4"]);
    let expected = [
        &*format!("  1  {OWN}: 2 items"),
        "OLDER than number 2",
        "  2  Backup 2: 3 items",
        "No copy here has changes",
        "  3  Backup 1: 1 item",
        "OLDER than number 2",
    ];
    assert_in_order(&shown, &expected);
}

/// While the counter knows a chamber, it can go on saving. So a second one that
/// is restored beside it must not take it off the list of devices.
#[test]
fn a_chamber_that_can_still_be_used_stays_on_the_list_of_devices() {
    let scratch = Scratch::new();
    let folder = scratch.folder();
    visit(&folder, &[FIRST, FIRST, "#1", "4"]);
    let answers = ["1", FIRST, "2", "5", "7", "3", "p", FIRST, "1", "yes", "4"];
    visit(&folder, &answers);
    let restored = scratch.0.join("trial-restored-1");
    let (shown, _) = visit(&restored, &["1", FIRST, "2", "12", "", "7", "4"]);
    let expected = ["  1  laptop (this device), last", "  2  laptop, last saved"];
    assert_in_order(&shown, &expected);
}
