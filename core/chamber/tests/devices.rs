// SPDX-License-Identifier: GPL-3.0-only
//! One chamber on several devices, through real sealed files with real locks.
//! Each device has its own file and its own counter. A server may hand out any
//! copy it ever had, or a changed one. Synthetic secrets and data only.
//!
//! The rules themselves are tested further inside the crate, where thousands of
//! key changes are possible.

mod support;

use goreecloud_vault_catalog::{ChamberId, RecordKind};
use goreecloud_vault_chamber::contents::{Contents, EditError, ItemId, Named};
use goreecloud_vault_chamber::live::{LiveChamber, LiveError, Moved, Received, Refusal};
use goreecloud_vault_chamber::roster::DeviceName;
use goreecloud_vault_chamber::store::{StoreError, review_backup};
use goreecloud_vault_chamber::unlock::{ChamberKey, Unlock};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use support::{Fault, Scratch, TestAnchor, chamber, passphrase, secrets};

const FIRST: &str = "synthetic passphrase one";
const SECOND: &str = "synthetic passphrase two";
const THIRD: &str = "synthetic passphrase three";

type Live = LiveChamber<TestAnchor>;
type Outcome = Result<Live, LiveError>;

fn ready(outcome: Outcome) -> Live {
    outcome.map_err(|error| format!("{error:?}")).unwrap()
}

fn unreadable() -> LiveError {
    LiveError::Store(StoreError::Unreadable)
}

fn refused<T>(why: Refusal) -> Result<T, LiveError> {
    Err(LiveError::Refused(why))
}

/// A laptop whose chamber has one item, called "bank".
fn laptop(scratch: &Scratch) -> (Live, ItemId) {
    let (key, _) = secrets(FIRST);
    let anchor = scratch.anchor.clone();
    let mut live = ready(LiveChamber::create(&scratch.file(), key, anchor, chamber()));
    let bank = add(&mut live, "bank");
    live.change(|draft| draft.add_reference("vault://home/bank", bank))
        .unwrap();
    (live, bank)
}

fn join(scratch: &Scratch, copy: &[u8], text: &str) -> Outcome {
    let secret = passphrase(text);
    let unlock = Unlock::Passphrase(&secret);
    LiveChamber::join(
        &scratch.file(),
        copy,
        &unlock,
        scratch.anchor.clone(),
        chamber(),
    )
}

fn reopen(scratch: &Scratch, key: &ChamberKey) -> Outcome {
    let anchor = scratch.anchor.clone();
    LiveChamber::open(&scratch.file(), &Unlock::Key(key), anchor, chamber())
}

fn add(live: &mut Live, text: &str) -> ItemId {
    live.change(|draft| draft.add_record(RecordKind::Password, text.as_bytes().to_vec().into()))
        .unwrap()
}

fn replace(live: &mut Live, item: ItemId, text: &str) {
    live.change(|draft| draft.replace_payload(item, text.as_bytes().to_vec().into()))
        .unwrap();
}

fn copy(live: &Live) -> Vec<u8> {
    live.copy().unwrap().expect("nothing is open")
}

/// A new key, with the recovery key typed back.
fn proposed(live: &Live, text: &str, loss: bool) -> Result<ChamberKey, LiveError> {
    let proposal = live.propose(&passphrase(text), loss)?;
    Ok(proposal.confirm(&proposal.recovery_text()).unwrap())
}

fn texts(live: &Live) -> Vec<String> {
    let contents = live.contents();
    let values = contents.items().flat_map(|item| contents.values(item));
    let mut texts: Vec<_> = values
        .map(|v| String::from_utf8(v.payload.to_vec()).unwrap())
        .collect();
    texts.sort();
    texts
}

#[test]
fn a_save_on_one_device_is_accepted_on_the_other_and_an_older_file_is_refused() {
    let (at_laptop, at_phone) = (Scratch::new(), Scratch::new());
    let (mut laptop, _) = laptop(&at_laptop);
    let old = copy(&laptop);
    let mut phone = ready(join(&at_phone, &old, FIRST));
    let old_file = std::fs::read(at_phone.file()).unwrap();

    // Both save while apart, then exchange copies.
    add(&mut laptop, "mail");
    add(&mut phone, "shop");
    let from_phone = copy(&phone);
    assert_eq!(phone.receive(&copy(&laptop)), Ok(Received::Combined));
    assert_eq!(laptop.receive(&from_phone), Ok(Received::Combined));
    for device in [&laptop, &phone] {
        assert_eq!(texts(device), ["bank", "mail", "shop"]);
    }
    assert!(laptop.contents() == phone.contents());

    // The server hands out its old copy again: nothing changes, not even the
    // counter, so a misbehaving server cannot wear it out.
    let before = (phone.mark(), at_phone.anchor.changes.get());
    for known in [&old, &from_phone, &copy(&laptop)] {
        assert_eq!(phone.receive(known), Ok(Received::Combined));
    }
    assert_eq!((phone.mark(), at_phone.anchor.changes.get()), before);

    // An older file in the device's own place is refused by its own counter,
    // and so is the other device's file.
    let key = phone.key().clone();
    drop((laptop, phone));
    let good = std::fs::read(at_phone.file()).unwrap();
    std::fs::write(at_phone.file(), old_file).unwrap();
    let stale = reopen(&at_phone, &key).err();
    assert_eq!(stale, Some(LiveError::Store(StoreError::Stale)));
    std::fs::copy(at_laptop.file(), at_phone.file()).unwrap();
    let foreign = reopen(&at_phone, &key).err();
    assert_eq!(foreign, Some(LiveError::Store(StoreError::Unanchored)));
    std::fs::write(at_phone.file(), good).unwrap();
    let phone = ready(reopen(&at_phone, &key));
    assert_eq!(texts(&phone), ["bank", "mail", "shop"]);
}

#[test]
fn a_changed_or_foreign_copy_is_refused_and_changes_nothing() {
    let (at_laptop, at_phone, elsewhere) = (Scratch::new(), Scratch::new(), Scratch::new());
    let (mut laptop, _) = laptop(&at_laptop);
    let mut phone = ready(join(&at_phone, &copy(&laptop), FIRST));
    add(&mut laptop, "mail");
    let good = copy(&laptop);
    let before = phone.mark();
    // The generation, a lock, the contents and the last byte.
    for at in [43, 100, 1000, good.len() - 1] {
        let mut bad = good.clone();
        bad[at] ^= 1;
        let answer = phone.receive(&bad);
        assert_eq!(answer, refused(Refusal::Unreadable), "byte {at}");
    }
    assert_eq!(phone.receive(&good[..500]), refused(Refusal::Unreadable));
    // The label of the key is on the outside. Changed, it names no known key.
    let mut unknown = good.clone();
    unknown[70] ^= 1;
    let answer = phone.receive(&unknown);
    assert_eq!(answer, Ok(Received::AskForNewPassphrase));
    let answer = phone.move_to(&unknown, &passphrase(SECOND));
    assert_eq!(answer, refused(Refusal::WrongPassphrase));
    phone.nobody_changed_it().unwrap();

    // Another chamber with the very same passphrase.
    let anchor = elsewhere.anchor.clone();
    let other = ChamberId::new(8).unwrap();
    let (key, _) = secrets(FIRST);
    let stranger = LiveChamber::create(&elsewhere.file(), key, anchor, other);
    let foreign = copy(&ready(stranger));
    assert_eq!(phone.receive(&foreign), refused(Refusal::WrongChamber));
    let joined = join(&Scratch::new(), &foreign, FIRST).err();
    assert_eq!(joined, Some(LiveError::Refused(Refusal::WrongChamber)));
    assert_eq!(texts(&phone), ["bank"]);
    assert_eq!(
        phone.mark().generation,
        before.generation + 2,
        "the question"
    );
    assert_eq!(phone.receive(&good), Ok(Received::Combined));
    assert_eq!(texts(&phone), ["bank", "mail"]);
}

/// The whole phone is restored, its counter too, which no counter can notice.
/// It gets its own later work back from the laptop, and keeps its new work.
#[test]
fn a_restored_device_loses_nothing_that_another_device_has() {
    let (at_laptop, at_phone) = (Scratch::new(), Scratch::new());
    let (mut laptop, _) = laptop(&at_laptop);
    let mut phone = ready(join(&at_phone, &copy(&laptop), FIRST));
    let key = phone.key().clone();
    let file = std::fs::read(at_phone.file()).unwrap();
    let (store, mark) = (at_phone.stores()[0], phone.mark());
    add(&mut phone, "before the restore");
    laptop.receive(&copy(&phone)).unwrap();
    drop(phone);

    std::fs::write(at_phone.file(), file).unwrap();
    at_phone.anchor.put(&store, mark);
    let mut phone = ready(reopen(&at_phone, &key));
    assert_eq!(texts(&phone), ["bank"], "accepted, as it must be");
    add(&mut phone, "after the restore");
    laptop.receive(&copy(&phone)).unwrap();
    phone.receive(&copy(&laptop)).unwrap();
    for device in [&laptop, &phone] {
        let all = ["after the restore", "bank", "before the restore"];
        assert_eq!(texts(device), all);
    }
}

/// After a passphrase change the old secrets must not bring anything in, but
/// what another device saved in the meantime must not be lost either.
#[test]
fn a_new_passphrase_reaches_the_other_device_with_its_own_changes_kept() {
    let (at_laptop, at_phone) = (Scratch::new(), Scratch::new());
    let (mut laptop, bank) = laptop(&at_laptop);
    let mut phone = ready(join(&at_phone, &copy(&laptop), FIRST));
    let key = proposed(&laptop, SECOND, false).unwrap();
    laptop.change_key(key).unwrap();
    replace(&mut phone, bank, "changed on the phone");
    let from_phone = copy(&phone);
    assert_eq!(laptop.receive(&from_phone), refused(Refusal::EndedKey));
    let from_laptop = copy(&laptop);
    let old = join(&Scratch::new(), &from_laptop, FIRST).err();
    assert_eq!(old, Some(unreadable()));

    let answer = phone.receive(&from_laptop);
    assert_eq!(answer, Ok(Received::AskForNewPassphrase));
    let secret = passphrase(SECOND);
    assert_eq!(phone.move_to(&from_laptop, &secret), Ok(Moved::Done));
    assert_eq!(laptop.receive(&copy(&phone)), Ok(Received::Combined));
    assert_eq!(texts(&laptop), ["changed on the phone"]);
    assert_eq!(laptop.contents().to_change().count(), 0);
    assert!(laptop.contents() == phone.contents());

    // From now on only the new passphrase opens the phone's own file.
    drop(phone);
    let open = |text: &str| {
        let secret = passphrase(text);
        let unlock = Unlock::Passphrase(&secret);
        let anchor = at_phone.anchor.clone();
        LiveChamber::open(&at_phone.file(), &unlock, anchor, chamber()).err()
    };
    assert_eq!(open(FIRST), Some(unreadable()));
    assert_eq!(open(SECOND), None);
}

/// The question must outlive a restart, and must hold copies back even when it
/// cannot be saved. The server decides when a device sees what.
#[test]
fn an_open_question_holds_copies_back_whatever_happens() {
    let (at_laptop, at_phone) = (Scratch::new(), Scratch::new());
    let (mut laptop, _) = laptop(&at_laptop);
    let mut phone = ready(join(&at_phone, &copy(&laptop), FIRST));
    let (key, old) = (phone.key().clone(), copy(&laptop));
    let new = proposed(&laptop, SECOND, false).unwrap();
    laptop.change_key(new).unwrap();
    let news = copy(&laptop);

    at_phone.anchor.fault.set(Fault::Later);
    let later = Err(LiveError::Store(StoreError::TryLater));
    assert_eq!(phone.receive(&news), later);
    assert_eq!(phone.copy(), Ok(None), "asked, though not saved");
    at_phone.anchor.fault.set(Fault::None);
    // An ordinary save, or a copy without news, saves the question as well.
    assert_eq!(phone.receive(&old), Ok(Received::Combined));
    drop(phone);
    let mut phone = ready(reopen(&at_phone, &key));
    assert_eq!(phone.copy(), Ok(None), "after a restart");
    add(&mut phone, "phone");
    assert_eq!(phone.copy(), Ok(None), "after a change");
    let changes = at_phone.anchor.changes.get();
    let again = phone.receive(&news);
    assert_eq!(again, Ok(Received::AskForNewPassphrase));
    assert_eq!(at_phone.anchor.changes.get(), changes, "asked only once");

    phone.nobody_changed_it().unwrap();
    assert!(phone.copy().unwrap().is_some());
    at_phone.anchor.fault.set(Fault::Later);
    assert_eq!(phone.receive(&news), later);
    at_phone.anchor.fault.set(Fault::None);
    add(&mut phone, "more");
    drop(phone);
    let mut phone = ready(reopen(&at_phone, &key));
    assert_eq!(phone.copy(), Ok(None), "saved with the next change");
    let secret = passphrase(SECOND);
    assert_eq!(phone.move_to(&news, &secret), Ok(Moved::Done));
    laptop.receive(&copy(&phone)).unwrap();
    assert_eq!(texts(&laptop), ["bank", "more", "phone"]);
}

/// Copies from many devices arrive together. They cost one save, each has its
/// own answer, and one open question still holds this device's copy back.
#[test]
fn many_copies_are_taken_in_with_one_save() {
    let (at_laptop, at_phone, at_tablet) = (Scratch::new(), Scratch::new(), Scratch::new());
    let (mut laptop, _) = laptop(&at_laptop);
    let start = copy(&laptop);
    let mut phone = ready(join(&at_phone, &start, FIRST));
    let mut tablet = ready(join(&at_tablet, &start, FIRST));
    add(&mut phone, "phone");
    add(&mut tablet, "tablet");
    let mut damaged = copy(&phone);
    *damaged.last_mut().unwrap() ^= 1;
    let copies = [copy(&phone), damaged, copy(&tablet), start];
    let before = at_laptop.anchor.changes.get();

    at_laptop.anchor.fault.set(Fault::Later);
    let later = Err(LiveError::Store(StoreError::TryLater));
    assert_eq!(laptop.receive_all(&copies), later);
    assert_eq!(texts(&laptop), ["bank"], "nothing half");
    at_laptop.anchor.fault.set(Fault::None);
    let combined = Ok(Received::Combined);
    let answers = [combined, Err(Refusal::Unreadable), combined, combined];
    assert_eq!(laptop.receive_all(&copies), Ok(answers.to_vec()));
    assert_eq!(texts(&laptop), ["bank", "phone", "tablet"]);
    assert_eq!(at_laptop.anchor.changes.get(), before + 1);
    assert_eq!(laptop.receive_all(&copies), Ok(answers.to_vec()));
    assert_eq!(laptop.receive_all(&[]), Ok(Vec::new()));
    assert_eq!(at_laptop.anchor.changes.get(), before + 1, "no news");

    let key = proposed(&phone, SECOND, false).unwrap();
    phone.change_key(key).unwrap();
    add(&mut tablet, "more");
    let answers = laptop.receive_all(&[copy(&phone), copy(&tablet)]);
    let expected = [Ok(Received::AskForNewPassphrase), combined];
    assert_eq!(answers, Ok(expected.to_vec()));
    assert_eq!(laptop.copy(), Ok(None));
    assert_eq!(texts(&laptop), ["bank", "more", "phone", "tablet"]);

    // The question could not be saved. The next copies save it with them.
    laptop.nobody_changed_it().unwrap();
    at_laptop.anchor.fault.set(Fault::Later);
    assert_eq!(laptop.receive_all(&[copy(&phone)]), later);
    at_laptop.anchor.fault.set(Fault::None);
    add(&mut tablet, "last");
    let answers = laptop.receive_all(&[copy(&tablet)]);
    assert_eq!(answers, Ok(vec![combined]));
    assert_eq!(laptop.copy(), Ok(None));
}

/// The passphrase was changed on two devices at once. Until a third one ends
/// both, nothing leaves, not even after a restart: a lost device may have one.
#[test]
fn two_current_keys_are_remembered_until_a_third_ends_both() {
    let (at_laptop, at_phone) = (Scratch::new(), Scratch::new());
    let (mut laptop, _) = laptop(&at_laptop);
    let mut phone = ready(join(&at_phone, &copy(&laptop), FIRST));
    let key = proposed(&laptop, SECOND, true).unwrap();
    laptop.report_loss(key, None).unwrap();
    let key = proposed(&phone, THIRD, false).unwrap();
    phone.change_key(key.clone()).unwrap();
    let news = copy(&laptop);
    let secret = passphrase(SECOND);
    assert_eq!(phone.move_to(&news, &secret), Ok(Moved::ChooseAgain));
    drop(phone);
    let mut phone = ready(reopen(&at_phone, &key));
    assert_eq!(phone.copy(), Ok(None));
    assert_eq!(phone.receive(&news), Ok(Received::ChooseAgain));
    phone.nobody_changed_it().unwrap();
    assert_eq!(phone.copy(), Ok(None));
    for old in [FIRST, SECOND, THIRD] {
        let answer = proposed(&phone, old, false).err();
        assert_eq!(answer, Some(LiveError::Refused(Refusal::OldPassphrase)));
    }
    let last = "synthetic passphrase four";
    let key = proposed(&phone, last, false).unwrap();
    phone.change_key(key).unwrap();
    let secret = passphrase(last);
    assert_eq!(laptop.move_to(&copy(&phone), &secret), Ok(Moved::Done));
    assert_eq!(phone.receive(&copy(&laptop)), Ok(Received::Combined));
    assert!(laptop.contents() == phone.contents());
}

/// Not a success. A server that keeps new copies back is not noticed, and a
/// device that joins has nothing to compare an old copy with.
#[test]
fn limit_a_server_can_hold_back_what_is_new() {
    let (at_laptop, at_phone, at_tablet) = (Scratch::new(), Scratch::new(), Scratch::new());
    let (mut laptop, bank) = laptop(&at_laptop);
    let old = copy(&laptop);
    let mut phone = ready(join(&at_phone, &old, FIRST));
    laptop.change(|draft| draft.retire_record(bank)).unwrap();
    phone.receive(&old).unwrap();
    assert_eq!(texts(&phone), ["bank"], "removed on the laptop");
    let mut tablet = ready(join(&at_tablet, &old, FIRST));
    assert_eq!(texts(&tablet), ["bank"]);
    // Once a newer copy does arrive, it wins, whatever came before.
    for device in [&mut phone, &mut tablet] {
        device.receive(&copy(&laptop)).unwrap();
        assert!(device.contents() == laptop.contents());
        let now = device.contents().named("vault://home/bank");
        assert_eq!(now, Named::Retired);
    }
}

/// The thief has the phone's file, its key and the old passphrase, and can put
/// anything on the server. The rules are tested further inside the crate.
#[test]
fn a_stolen_phone_can_neither_open_nor_spoil_what_follows() {
    let (at_laptop, at_phone, at_tablet) = (Scratch::new(), Scratch::new(), Scratch::new());
    let (laptop, bank) = laptop(&at_laptop);
    let start = copy(&laptop);
    let backup = at_laptop.dir.join("backup.db");
    let old_key = laptop.key().clone();
    drop(laptop);
    std::fs::copy(at_laptop.file(), &backup).unwrap();
    let mut laptop = ready(reopen(&at_laptop, &old_key));
    let mut tablet = ready(join(&at_tablet, &start, FIRST));
    let mut thief = ready(join(&at_phone, &start, FIRST));

    // The thief removes the item before anyone notices.
    thief.change(|draft| draft.retire_record(bank)).unwrap();
    laptop.receive(&copy(&thief)).unwrap();
    assert_eq!(texts(&laptop), [""; 0]);
    let saved = review_backup(&backup, &Unlock::Key(&old_key), chamber());
    let saved: Contents = saved.unwrap()[0].contents().clone();
    let key = proposed(&laptop, SECOND, true).unwrap();
    laptop.report_loss(key, Some(&saved)).unwrap();
    add(&mut laptop, "made later");
    let shut_out = |thief: &mut Live, sent: &[u8]| {
        let joined = join(&Scratch::new(), sent, FIRST).err();
        assert_eq!(joined, Some(unreadable()));
        let answer = thief.receive(sent);
        assert_eq!(answer, Ok(Received::AskForNewPassphrase));
        thief.nobody_changed_it().unwrap();
    };
    shut_out(&mut thief, &copy(&laptop));

    // The laptop refuses the thief's change. The tablet does not know yet.
    let bait = add(&mut thief, "bait");
    thief
        .change(|draft| draft.add_reference("vault://home/mail", bait))
        .unwrap();
    let answer = laptop.receive(&copy(&thief));
    assert_eq!(answer, refused(Refusal::EndedKey));
    tablet.receive(&copy(&thief)).unwrap();
    assert_eq!(texts(&tablet), ["bait"]);

    // The owner types the new passphrase on the tablet.
    let secret = passphrase(SECOND);
    let moved = tablet.move_to(&copy(&laptop), &secret);
    assert_eq!(moved, Ok(Moved::Done));
    shut_out(&mut thief, &copy(&tablet));
    laptop.receive(&copy(&tablet)).unwrap();
    assert!(laptop.contents() == tablet.contents());
    assert_eq!(texts(&laptop), ["bait", "bank", "made later"]);
    let contents = laptop.contents();
    let mut left: Vec<_> = contents.to_change().collect();
    left.sort();
    let mut expected = [bank, bait];
    expected.sort();
    assert_eq!(left, expected);
    let now = |name: &str| contents.named(&format!("vault://home/{name}"));
    assert_eq!(now("bank"), Named::Item(bank));
    assert_eq!(now("mail"), Named::Unknown);

    // Once the password was changed at the bank, it leaves the list.
    let changed = b"changed at the bank".to_vec();
    laptop
        .change(|draft| draft.renew(bank, changed.into()))
        .unwrap();
    assert_eq!(laptop.contents().to_change().collect::<Vec<_>>(), [bait]);
}

fn identify(live: &mut Live, name: &str, clock: &Arc<AtomicU64>) {
    let clock = clock.clone();
    let name = DeviceName::new(name).unwrap();
    live.identify(name, Box::new(move || clock.load(Ordering::Relaxed)));
}

/// This device first, then by name: name, last save, and whether it has the key.
fn listed(live: &Live) -> Vec<(String, u64, bool)> {
    let mut seen = live.devices();
    seen.sort_by_key(|s| (!s.this, s.name.clone()));
    let shown = seen
        .into_iter()
        .map(|s| (s.name.as_str().to_owned(), s.at, s.has_key));
    shown.collect()
}

const DAY: u64 = 86_400;

/// Two devices, three weeks in which one of them is quiet, and a device that is
/// no longer used.
#[test]
fn each_device_shows_when_the_others_last_saved() {
    let (at_laptop, at_phone) = (Scratch::new(), Scratch::new());
    let clock = Arc::new(AtomicU64::new(1_000_000));
    let (mut laptop, bank) = laptop(&at_laptop);
    assert_eq!(listed(&laptop), [], "a device that never said its name");
    assert_eq!(laptop.sign_of_life(DAY), Ok(false));
    identify(&mut laptop, "laptop", &clock);
    assert_eq!(listed(&laptop), [], "nothing was saved yet");
    replace(&mut laptop, bank, "changed");
    let own = |name: &str, at: u64| (name.to_owned(), at, true);
    assert_eq!(listed(&laptop), [own("laptop", 1_000_000)]);

    let mut phone = ready(join(&at_phone, &copy(&laptop), FIRST));
    identify(&mut phone, "phone", &clock);
    clock.store(1_000_100, Ordering::Relaxed);
    assert_eq!(phone.sign_of_life(DAY), Ok(true));
    assert_eq!(phone.sign_of_life(DAY), Ok(false), "once a day is enough");
    laptop.receive(&copy(&phone)).unwrap();
    phone.receive(&copy(&laptop)).unwrap();
    assert_eq!(
        listed(&laptop),
        [own("laptop", 1_000_000), own("phone", 1_000_100)]
    );
    assert_eq!(
        listed(&phone),
        [own("phone", 1_000_100), own("laptop", 1_000_000)]
    );

    // Taking in a copy is no news for the other one. Otherwise two devices
    // would wear out their counters without anybody doing anything.
    let marks = (laptop.mark(), phone.mark());
    for _ in 0..3 {
        laptop.receive(&copy(&phone)).unwrap();
        phone.receive(&copy(&laptop)).unwrap();
    }
    assert_eq!((laptop.mark(), phone.mark()), marks);

    // Three weeks later only the laptop was used.
    let later = 1_000_000 + 21 * DAY;
    clock.store(later, Ordering::Relaxed);
    add(&mut laptop, "mail");
    assert_eq!(
        listed(&laptop),
        [own("laptop", later), own("phone", 1_000_100)]
    );

    // A day less one second is recent. A name, a clock that was ahead and a
    // whole day are each a reason to say something.
    clock.store(later + DAY - 1, Ordering::Relaxed);
    assert_eq!(laptop.sign_of_life(DAY), Ok(false));
    clock.store(later + DAY, Ordering::Relaxed);
    assert_eq!(laptop.sign_of_life(DAY), Ok(true));
    identify(&mut laptop, "old laptop", &clock);
    assert_eq!(laptop.sign_of_life(DAY), Ok(true));
    clock.store(later, Ordering::Relaxed);
    assert_eq!(laptop.sign_of_life(DAY), Ok(true));
    assert_eq!(listed(&laptop)[0], own("old laptop", later));

    // The phone is taken off, everywhere, until it saves again.
    let find = |live: &Live, this: bool| {
        let mut seen = live.devices().into_iter();
        seen.find(|s| s.this == this).unwrap().store
    };
    let unknown = Err(LiveError::Edit(EditError::UnknownDevice));
    let (itself, other) = (find(&laptop, true), find(&laptop, false));
    let before = laptop.mark();
    assert_eq!(laptop.forget_device(&itself), unknown);
    assert_eq!(laptop.forget_device(&[7; 16]), unknown);
    assert_eq!(laptop.mark(), before);
    laptop.forget_device(&other).unwrap();
    assert_eq!(laptop.forget_device(&other), unknown);
    laptop.receive(&copy(&phone)).unwrap();
    assert_eq!(listed(&laptop), [own("old laptop", later)]);
    phone.receive(&copy(&laptop)).unwrap();
    assert_eq!(listed(&phone), [own("old laptop", later)]);
    assert_eq!(phone.sign_of_life(DAY), Ok(true), "it is still in use");
    laptop.receive(&copy(&phone)).unwrap();
    assert_eq!(
        listed(&laptop),
        [own("old laptop", later), own("phone", later)]
    );

    // Taken off by mistake, minutes after it saved: it says so at once.
    laptop.forget_device(&other).unwrap();
    phone.receive(&copy(&laptop)).unwrap();
    assert_eq!(phone.sign_of_life(DAY), Ok(true));
    laptop.receive(&copy(&phone)).unwrap();
    assert_eq!(listed(&laptop).len(), 2);

    // All of it is stored.
    let key = laptop.key().clone();
    let shown = laptop.devices();
    drop(laptop);
    assert_eq!(ready(reopen(&at_laptop, &key)).devices(), shown);
}

/// After a loss the list shows where the new passphrase is still missing.
#[test]
fn a_new_passphrase_shows_which_devices_still_need_it() {
    let (at_laptop, at_phone) = (Scratch::new(), Scratch::new());
    let clock = Arc::new(AtomicU64::new(50));
    let (mut laptop, _) = laptop(&at_laptop);
    identify(&mut laptop, "laptop", &clock);
    let mut phone = ready(join(&at_phone, &copy(&laptop), FIRST));
    identify(&mut phone, "phone", &clock);
    phone.sign_of_life(DAY).unwrap();
    laptop.receive(&copy(&phone)).unwrap();
    clock.store(60, Ordering::Relaxed);
    let key = proposed(&laptop, SECOND, true).unwrap();
    laptop.report_loss(key, None).unwrap();
    let entry = |name: &str, at: u64, has_key| (name.to_owned(), at, has_key);
    let expected = [entry("laptop", 60, true), entry("phone", 50, false)];
    assert_eq!(listed(&laptop), expected);

    clock.store(70, Ordering::Relaxed);
    phone.move_to(&copy(&laptop), &passphrase(SECOND)).unwrap();
    let expected = [entry("phone", 70, true), entry("laptop", 60, true)];
    assert_eq!(listed(&phone), expected, "moving is a save of its own");
    laptop.receive(&copy(&phone)).unwrap();
    assert_eq!(listed(&laptop)[1], entry("phone", 70, true));

    let key = proposed(&laptop, THIRD, false).unwrap();
    laptop.change_key(key).unwrap();
    assert_eq!(listed(&laptop)[0], entry("laptop", 70, true));
    assert_eq!(listed(&laptop)[1], entry("phone", 70, false));

    // A program that changes the passphrase before it says which device this is
    // leaves the laptop's last word under the earlier key. It is said again.
    let present = laptop.key().clone();
    drop(laptop);
    let mut laptop = ready(reopen(&at_laptop, &present));
    let key = proposed(&laptop, "synthetic passphrase four", false).unwrap();
    laptop.change_key(key).unwrap();
    assert_eq!(listed(&laptop)[0], entry("laptop", 70, false));
    identify(&mut laptop, "laptop", &clock);
    assert_eq!(laptop.sign_of_life(DAY), Ok(true));
    assert_eq!(listed(&laptop)[0], entry("laptop", 70, true));
}

/// Writes a chamber for `qualification/storage/read_chamber.py`, a separate
/// reader made from the format document, with one of everything: a conflict, a
/// link, a retired name, an ended key, a second current key and two devices.
#[test]
#[ignore = "writes a file for the independent reader"]
fn write_sample() {
    let dir = PathBuf::from(std::env::var_os("VAULT_CHAMBER_SAMPLE_DIR").unwrap());
    let (at_laptop, at_phone) = (Scratch::new(), Scratch::new());
    let (mut laptop, bank) = laptop(&at_laptop);
    let mut phone = ready(join(&at_phone, &copy(&laptop), FIRST));
    let clock = Arc::new(AtomicU64::new(1_766_448_000));
    identify(&mut laptop, "laptop", &clock);
    identify(&mut phone, "phone", &clock);
    laptop
        .change(|draft| {
            let code = draft.add_record(RecordKind::Totp, b"code".to_vec().into())?;
            let note = draft.add_record(RecordKind::SecureNote, b"note".to_vec().into())?;
            draft.link(note, bank)?;
            draft.add_reference("vault://home/code", code)?;
            draft.replace_payload(bank, b"laptop".to_vec().into())?;
            draft.retire_record(code)
        })
        .unwrap();
    replace(&mut phone, bank, "phone");
    laptop.receive(&copy(&phone)).unwrap();
    let key = proposed(&phone, THIRD, false).unwrap();
    phone.change_key(key).unwrap();
    let proposal = laptop.propose(&passphrase(SECOND), true).unwrap();
    let recovery = proposal.recovery_text();
    let key = proposal.confirm(&recovery).unwrap();
    laptop.report_loss(key, None).unwrap();
    add(&mut laptop, "new");
    let moved = laptop.move_to(&copy(&phone), &passphrase(THIRD));
    assert_eq!(moved, Ok(Moved::ChooseAgain));
    drop(laptop);
    std::fs::write(dir.join("recovery.txt"), &*recovery).unwrap();
    std::fs::copy(at_laptop.file(), dir.join("chamber.db")).unwrap();
}
