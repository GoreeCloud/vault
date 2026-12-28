// SPDX-License-Identifier: GPL-3.0-only
//! Two chambers that a person opens with the same secrets, and changes together.
//! Synthetic secrets only.

mod support;

use goreecloud_vault_catalog::{ChamberId, RecordKind};
use goreecloud_vault_chamber::contents::ItemId;
use goreecloud_vault_chamber::live::{LiveChamber, LiveError, Refusal};
use goreecloud_vault_chamber::store::{StoreError, interrupted};
use goreecloud_vault_chamber::unlock::{Proposal, RecoveryKey, Unlock};
use support::{Fault, PASSPHRASE, Scratch, TestAnchor, chamber, passphrase};

const NEW: &str = "another synthetic passphrase";
type Live = LiveChamber<TestAnchor>;

fn second() -> ChamberId {
    ChamberId::new(77).unwrap()
}

/// Both files, and what is on the paper.
fn pair(scratch: &Scratch) -> (Live, Live, RecoveryKey) {
    let secret = passphrase(PASSPHRASE);
    let first = Proposal::new(&secret).unwrap();
    let beside = first.beside(&secret).unwrap();
    let paper = first.recovery_text();
    let anchor = || scratch.anchor.clone();
    let (a, b) = (
        first.confirm(&paper).unwrap(),
        beside.confirm(&paper).unwrap(),
    );
    let one = Live::create(&scratch.file(), a, anchor(), chamber()).unwrap();
    let mut two = Live::create(&beside_file(scratch), b, anchor(), second()).unwrap();
    add(&mut two);
    (one, two, RecoveryKey::parse(&paper).unwrap())
}

fn beside_file(scratch: &Scratch) -> std::path::PathBuf {
    scratch.dir.join("beside.db")
}

fn add(live: &mut Live) {
    let payload = b"SYNTHETIC-PAYLOAD".to_vec().into();
    live.change(|draft| draft.add_record(RecordKind::Totp, payload))
        .unwrap();
}

fn open(scratch: &Scratch, text: &str, finish: bool) -> Result<usize, LiveError> {
    let (file, anchor) = (beside_file(scratch), scratch.anchor.clone());
    let secret = passphrase(text);
    let unlock = Unlock::Passphrase(&secret);
    let live = match finish {
        true => Live::open_and_finish(&file, &unlock, anchor, second()),
        false => Live::open(&file, &unlock, anchor, second()),
    };
    live.map(|live| live.contents().items().len())
}

const WRONG: Result<usize, LiveError> = Err(LiveError::Store(StoreError::Unreadable));

#[test]
fn the_same_secrets_open_both_and_no_key_opens_the_other() {
    let scratch = Scratch::new();
    let (one, two, paper) = pair(&scratch);
    let (key_one, key_two) = (one.key().clone(), two.key().clone());
    drop((one, two));
    let anchor = || scratch.anchor.clone();
    let secret = passphrase(PASSPHRASE);
    for unlock in [Unlock::Passphrase(&secret), Unlock::Recovery(&paper)] {
        assert!(Live::open(&scratch.file(), &unlock, anchor(), chamber()).is_ok());
        assert!(Live::open(&beside_file(&scratch), &unlock, anchor(), second()).is_ok());
    }
    let wrong = |file, key, id| {
        let opened = Live::open(file, &Unlock::Key(key), anchor(), id);
        assert_eq!(opened.err(), WRONG.err());
    };
    wrong(&beside_file(&scratch), &key_one, second());
    wrong(&scratch.file(), &key_two, chamber());
    // Nor can one file stand in for the other.
    let unlock = Unlock::Passphrase(&secret);
    let swapped = Live::open(&beside_file(&scratch), &unlock, anchor(), chamber());
    let other = LiveError::Store(StoreError::WrongChamber);
    assert_eq!(swapped.err(), Some(other));
}

#[test]
fn a_later_one_needs_both_secrets_of_the_first() {
    let scratch = Scratch::new();
    let (one, _, paper) = pair(&scratch);
    let (right, wrong) = (passphrase(PASSPHRASE), passphrase(NEW));
    let other = Proposal::new(&right).unwrap().recovery_text();
    let other = RecoveryKey::parse(&other).unwrap();
    assert!(one.key_beside(&wrong, &paper).unwrap().is_none());
    assert!(one.key_beside(&right, &other).unwrap().is_none());
    let key = one.key_beside(&right, &paper).unwrap().unwrap();
    let file = scratch.dir.join("third.db");
    drop(Live::create(&file, key, scratch.anchor.clone(), second()).unwrap());
    for unlock in [Unlock::Passphrase(&right), Unlock::Recovery(&paper)] {
        assert!(Live::open(&file, &unlock, scratch.anchor.clone(), second()).is_ok());
    }
}

/// Change both, and stop at each point in between.
#[test]
fn a_change_of_both_can_stop_anywhere() {
    for stop in 0..4 {
        let scratch = Scratch::new();
        let (mut one, mut two, _) = pair(&scratch);
        let new = passphrase(NEW);
        let first = one.propose(&new, false).unwrap();
        let beside = two.propose_beside(&new, &first).unwrap();
        let paper = first.recovery_text();
        assert_eq!(paper, beside.recovery_text());
        let (a, b) = (
            first.confirm(&paper).unwrap(),
            beside.confirm(&paper).unwrap(),
        );
        if stop > 0 {
            let next = two.prepare_key(b).unwrap();
            if stop > 1 {
                one.change_key(a).unwrap();
            }
            if stop > 2 {
                two.finish_key(next).unwrap();
                add(&mut two);
            }
        }
        drop((one, two));
        let waits = interrupted(&beside_file(&scratch), second()).unwrap();
        assert_eq!(waits, stop == 1 || stop == 2, "stopped at {stop}");
        let (now, before) = match stop {
            0 | 1 => (PASSPHRASE, NEW),
            _ => (NEW, PASSPHRASE),
        };
        let anchor = scratch.anchor.clone();
        let secret = passphrase(now);
        let unlock = Unlock::Passphrase(&secret);
        assert!(Live::open(&scratch.file(), &unlock, anchor, chamber()).is_ok());
        // Without being asked to finish, nothing that waits ever counts.
        if stop == 2 {
            assert_eq!(open(&scratch, NEW, false), WRONG);
        }
        assert_eq!(open(&scratch, now, true), Ok(1 + usize::from(stop == 3)));
        assert_eq!(open(&scratch, before, true), WRONG, "stopped at {stop}");
        assert_eq!(open(&scratch, now, false), Ok(1 + usize::from(stop == 3)));
        assert_eq!(interrupted(&beside_file(&scratch), second()), Ok(false));
    }
}

/// The save from before opens with its own passphrase, so what waits is given up.
#[test]
fn whoever_has_the_earlier_secret_finishes_nothing() {
    let scratch = Scratch::new();
    let (one, mut two, _) = pair(&scratch);
    let new = passphrase(NEW);
    let first = one.propose(&new, false).unwrap();
    let beside = two.propose_beside(&new, &first).unwrap();
    let key = beside.confirm(&first.recovery_text()).unwrap();
    two.prepare_key(key).unwrap();
    drop((one, two));
    assert_eq!(open(&scratch, PASSPHRASE, true), Ok(1));
    assert_eq!(open(&scratch, NEW, true), WRONG);
}

#[test]
fn a_prepared_change_that_is_gone_never_counts() {
    let scratch = Scratch::new();
    let (one, mut two, _) = pair(&scratch);
    let refused = Err(LiveError::Store(StoreError::Refused));
    let prepare = |two: &mut Live| {
        let new = passphrase(NEW);
        let first = one.propose(&new, false).unwrap();
        let beside = two.propose_beside(&new, &first).unwrap();
        let key = beside.confirm(&first.recovery_text()).unwrap();
        two.prepare_key(key).unwrap()
    };
    // Something else was saved.
    let next = prepare(&mut two);
    add(&mut two);
    assert_eq!(two.finish_key(next), refused);
    // Something else was tried, and the counter refused it.
    let next = prepare(&mut two);
    scratch.anchor.fault.set(Fault::Later);
    let payload = b"SYNTHETIC".to_vec().into();
    let later = two.change(|draft| draft.add_record(RecordKind::Totp, payload));
    let too_soon = LiveError::Store(StoreError::TryLater);
    assert_eq!(later.err(), Some(too_soon));
    scratch.anchor.fault.set(Fault::None);
    assert_eq!(two.finish_key(next), refused);
    // It was given up.
    let next = prepare(&mut two);
    two.forget_key(next);
    drop(two);
    assert_eq!(interrupted(&beside_file(&scratch), second()), Ok(false));
    assert_eq!(open(&scratch, PASSPHRASE, true), Ok(2));
}

/// An earlier passphrase of either one is refused, as always.
#[test]
fn no_earlier_passphrase_comes_back() {
    let scratch = Scratch::new();
    let (one, two, _) = pair(&scratch);
    let first = one.propose(&passphrase(NEW), false).unwrap();
    let old = two.propose_beside(&passphrase(PASSPHRASE), &first);
    assert_eq!(old.err(), Some(LiveError::Refused(Refusal::OldPassphrase)));
}

#[test]
fn an_item_can_be_named_from_outside() {
    let scratch = Scratch::new();
    let (_, two, _) = pair(&scratch);
    let item = two.contents().items().next().unwrap();
    let bytes = item.to_bytes();
    assert_eq!(ItemId::from_bytes(&bytes), Some(item));
    assert_eq!(ItemId::from_bytes(&bytes[..23]), None);
    assert_eq!(ItemId::from_bytes(&[&bytes[..], &[0]].concat()), None);
    let mut far = bytes;
    far[16] = 1;
    assert_eq!(ItemId::from_bytes(&far), None, "more than a save can add");
}
