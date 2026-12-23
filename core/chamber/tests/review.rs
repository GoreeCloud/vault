// SPDX-License-Identifier: GPL-3.0-only
//! Comparing copies, and going on after the counter was lost. Real sealed files
//! with real locks; synthetic secrets and data only.

mod support;

use goreecloud_vault_catalog::RecordKind;
use goreecloud_vault_chamber::anchor::{Anchor, StoreId};
use goreecloud_vault_chamber::contents::{EditError, ItemId};
use goreecloud_vault_chamber::live::{LiveChamber, LiveError, Received};
use goreecloud_vault_chamber::review::{Compared, Replaced, Reviewed};
use goreecloud_vault_chamber::roster::DeviceName;
use goreecloud_vault_chamber::store::{StoreError, check, restore_backup, retire, review_backup};
use goreecloud_vault_chamber::unlock::{ChamberKey, Unlock};
use std::path::{Path, PathBuf};
use support::{Fault, Scratch, TestAnchor, chamber, passphrase, secrets};

const DAY: u64 = 24 * 3600;

type Live = LiveChamber<TestAnchor>;

/// A device with a name and a clock that stands still.
struct Device {
    at: Scratch,
    name: &'static str,
    live: Option<Live>,
}

impl Device {
    fn first(name: &'static str) -> Self {
        let at = Scratch::new();
        let (key, _) = secrets("synthetic passphrase 0");
        let live = LiveChamber::create(&at.file(), key, at.anchor.clone(), chamber());
        let live = Some(live.map_err(|e| format!("{e:?}")).unwrap());
        Self { at, name, live }
    }

    fn joined(name: &'static str, from: &mut Self) -> Self {
        let at = Scratch::new();
        let copy = from.live().copy().unwrap().unwrap();
        let key = from.live().key().clone();
        let anchor = at.anchor.clone();
        let live = LiveChamber::join(&at.file(), &copy, &Unlock::Key(&key), anchor, chamber());
        let live = Some(live.map_err(|e| format!("{e:?}")).unwrap());
        Self { at, name, live }
    }

    fn live(&mut self) -> &mut Live {
        self.live.as_mut().unwrap()
    }

    fn clock(&mut self, now: u64) -> &mut Live {
        let name = DeviceName::new(self.name).unwrap();
        self.live().identify(name, Box::new(move || now));
        self.live()
    }

    /// A copy of the file as it is now. A chamber is closed while it is copied.
    fn keep(&mut self, name: &str) -> PathBuf {
        let key = self.live().key().clone();
        self.live = None;
        let path = self.at.dir.join(name);
        std::fs::copy(self.at.file(), &path).unwrap();
        let anchor = self.at.anchor.clone();
        let live = LiveChamber::open(&self.at.file(), &Unlock::Key(&key), anchor, chamber());
        self.live = Some(live.map_err(|e| format!("{e:?}")).unwrap());
        path
    }

    fn reviewed(&mut self, name: &str) -> Reviewed {
        let key = self.live().key().clone();
        review(&self.keep(name), &key)
    }

    /// Change the passphrase, or report a loss.
    fn renew(&mut self, text: &str, loss: bool) {
        let proposal = self.live().propose(&passphrase(text), loss).unwrap();
        let key = proposal.confirm(&proposal.recovery_text()).unwrap();
        match loss {
            true => self.live().report_loss(key, None).unwrap(),
            false => self.live().change_key(key).unwrap(),
        }
    }
}

fn review(path: &Path, key: &ChamberKey) -> Reviewed {
    let mut found = review_backup(path, &Unlock::Key(key), chamber()).unwrap();
    assert_eq!(found.len(), 1);
    found.remove(0)
}

fn add(live: &mut Live, text: &str) -> ItemId {
    live.change(|draft| draft.add_record(RecordKind::Password, text.as_bytes().to_vec().into()))
        .unwrap()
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

/// Its own label, which the list shows once it has saved.
fn live_store(live: &Live) -> StoreId {
    let copy = live.copy().unwrap().unwrap();
    copy[12..28].try_into().unwrap()
}

fn names(live: &Live) -> Vec<(String, bool)> {
    let devices = live.devices().into_iter();
    let mut names: Vec<_> = devices
        .map(|d| (d.name.as_str().to_owned(), d.this))
        .collect();
    names.sort();
    names
}

fn assert_compared(one: &Reviewed, other: &Reviewed, expected: Compared) {
    let turned = match expected {
        Compared::Newer => Compared::Older,
        Compared::Older => Compared::Newer,
        same => same,
    };
    assert_eq!(one.compared_with(other), expected);
    assert_eq!(other.compared_with(one), turned);
}

#[test]
fn copies_are_compared_by_their_changes_and_never_by_their_times() {
    let mut laptop = Device::first("laptop");
    let empty = laptop.reviewed("0");
    assert!(empty.last_saved().is_none() && empty.devices().is_empty());
    let bank = add(laptop.clock(1_000 * DAY), "bank");
    let first = laptop.reviewed("1");
    // The clock was put back, so the later save has the earlier time.
    add(laptop.clock(10 * DAY), "mail");
    let second = laptop.reviewed("2");
    assert_compared(&first, &first, Compared::Same);
    assert_compared(&first, &empty, Compared::Newer);
    assert_compared(&second, &first, Compared::Newer);
    let times = [&first, &second].map(|copy| copy.last_saved().unwrap().at);
    assert_eq!(times, [1_000 * DAY, 10 * DAY]);
    assert_eq!(second.mark().generation, first.mark().generation + 1);
    assert_eq!(second.store(), first.store());

    // The phone only says that it is there. That is no change.
    let mut phone = Device::joined("phone", &mut laptop);
    assert!(phone.clock(2_000 * DAY).sign_of_life(DAY).unwrap());
    let at_phone = phone.reviewed("1");
    assert_compared(&at_phone, &second, Compared::Same);
    assert_ne!(at_phone.store(), second.store());
    let last = at_phone.last_saved().unwrap();
    assert_eq!((last.name.as_str(), last.this), ("phone", true));
    assert_eq!(at_phone.devices().len(), 2);

    // Both go on by themselves. A removal is a change like any other.
    add(phone.clock(2_001 * DAY), "shop");
    laptop
        .clock(11 * DAY)
        .change(|draft| draft.retire_record(bank))
        .unwrap();
    let (third, shop) = (laptop.reviewed("3"), phone.reviewed("2"));
    assert_eq!(third.contents().items().len(), 1);
    assert_compared(&third, &second, Compared::Newer);
    assert_compared(&third, &shop, Compared::Each);
    assert_compared(&shop, &second, Compared::Newer);

    // Another chamber has nothing to do with it.
    let mut other = Device::first("laptop");
    let other = other.reviewed("0");
    assert_compared(&other, &empty, Compared::Each);
    assert_eq!(other.replaced_in(&empty), None);
}

#[test]
fn a_copy_from_before_a_new_passphrase_or_a_loss_is_recognized() {
    let mut laptop = Device::first("laptop");
    add(laptop.clock(100 * DAY), "bank");
    let mut phone = Device::joined("phone", &mut laptop);
    add(phone.clock(900 * DAY), "shop");
    let shop = phone.live().copy().unwrap().unwrap();
    let one = laptop.reviewed("1");

    // Nothing but the passphrase changed.
    laptop.clock(101 * DAY);
    laptop.renew("synthetic passphrase 1", false);
    let two = laptop.reviewed("2");
    assert_compared(&two, &one, Compared::Newer);
    assert_eq!(one.replaced_in(&two), Some(Replaced::Changed));
    assert_eq!(two.replaced_in(&one), None);
    assert_eq!(one.replaced_in(&one), None);
    // What only the phone has is under the earlier key.
    let at_phone = phone.reviewed("1");
    assert_compared(&at_phone, &two, Compared::Each);
    assert_eq!(at_phone.replaced_in(&two), Some(Replaced::Changed));

    // The loss makes every earlier key one that a lost device has.
    laptop.clock(102 * DAY);
    laptop.renew("synthetic passphrase 2", true);
    let three = laptop.reviewed("3");
    laptop.clock(103 * DAY);
    laptop.renew("synthetic passphrase 3", false);
    let four = laptop.reviewed("4");
    for later in [&three, &four] {
        for earlier in [&one, &two, &at_phone] {
            assert_eq!(earlier.replaced_in(later), Some(Replaced::LostDevice));
        }
        assert_compared(later, &one, Compared::Newer);
    }
    assert_eq!(three.replaced_in(&four), Some(Replaced::Changed));

    // A lost device can claim any time. It does not make a copy look recent.
    let mut laptop = Device::joined("laptop", &mut phone);
    laptop.clock(100 * DAY).sign_of_life(DAY).unwrap();
    laptop.live().receive(&shop).unwrap();
    assert_eq!(laptop.reviewed("5").last_saved().unwrap().at, 900 * DAY);
    laptop.clock(101 * DAY);
    laptop.renew("synthetic passphrase 1", true);
    let after = laptop.reviewed("6");
    let last = after.last_saved().unwrap();
    assert_eq!((last.name.as_str(), last.at), ("laptop", 101 * DAY));
    assert!(after.devices().iter().any(|d| d.name.as_str() == "phone"));
}

/// The worst choice: the person picks an old copy, and the phone has the rest.
#[test]
fn after_a_lost_counter_an_old_copy_and_another_device_bring_everything_back() {
    let mut laptop = Device::first("laptop");
    let bank = add(laptop.clock(100 * DAY), "bank");
    let old = laptop.keep("old.db");
    laptop
        .clock(101 * DAY)
        .change(|draft| draft.retire_record(bank))
        .unwrap();
    add(laptop.live(), "mail");
    let mut phone = Device::joined("phone", &mut laptop);
    add(phone.clock(102 * DAY), "shop");
    let key = laptop.live().key().clone();
    laptop.live = None;

    // What the counters say needs no secret.
    let (file, known) = (laptop.at.file(), &laptop.at.anchor);
    let empty = TestAnchor::at(&laptop.at.dir.join("new-counter.db"));
    assert_eq!(check(&file, known, chamber()), Ok(()));
    assert_eq!(check(&old, known, chamber()), Err(StoreError::Stale));
    assert_eq!(check(&file, &empty, chamber()), Err(StoreError::Unanchored));
    known.fault.set(Fault::Read);
    let silent = Err(StoreError::AnchorUnavailable);
    assert_eq!(check(&file, known, chamber()), silent);
    let junk = laptop.at.dir.join("junk.db");
    std::fs::write(&junk, "junk").unwrap();
    let unreadable = Err(StoreError::Unreadable);
    assert_eq!(check(&junk, &empty, chamber()), unreadable);
    let unlock = Unlock::Key(&key);
    let refused = LiveChamber::open(&file, &unlock, empty.clone(), chamber()).err();
    assert_eq!(refused, Some(LiveError::Store(StoreError::Unanchored)));

    let files = || [&file, &old].map(|path| std::fs::read(path).unwrap());
    let before = files();
    let chosen = review(&old, &key);
    let new = laptop.at.dir.join("new.db");
    let mark = chosen.mark();
    drop(restore_backup(&old, &new, &unlock, empty.clone(), chamber(), mark).unwrap());
    let open = || LiveChamber::open(&new, &unlock, empty.clone(), chamber());
    let mut live = open().map_err(|e| format!("{e:?}")).unwrap();
    live.identify(DeviceName::new("laptop").unwrap(), Box::new(|| 103 * DAY));
    assert_eq!(names(&live), [("laptop".into(), false)]);
    let own = live.take_place_of(live_store(&live)).err();
    assert_eq!(own, Some(LiveError::Edit(EditError::UnknownDevice)));
    live.take_place_of(chosen.store()).unwrap();
    assert_eq!(names(&live), [("laptop".into(), true)]);
    assert_eq!(texts(&live), ["bank"]);

    // One exchange brings back the rest, the removal included.
    let from_phone = phone.live().copy().unwrap().unwrap();
    assert_eq!(live.receive(&from_phone), Ok(Received::Combined));
    phone
        .live()
        .receive(&live.copy().unwrap().unwrap())
        .unwrap();
    for (device, this) in [(&live, "laptop"), (&*phone.live(), "phone")] {
        assert_eq!(texts(device), ["mail", "shop"]);
        let expected = ["laptop", "phone"].map(|name| (name.to_owned(), name == this));
        assert_eq!(names(device), expected, "one laptop, not two");
    }
    drop(live);
    assert!(open().is_ok());
    assert!(files() == before, "no copy was changed");
}

/// Copies are often kept where nothing can be written.
#[cfg(unix)]
#[test]
fn a_copy_that_cannot_be_written_to_can_be_used() {
    use std::os::unix::fs::PermissionsExt;
    let mut laptop = Device::first("laptop");
    add(laptop.live(), "bank");
    let copy = laptop.keep("copy.db");
    std::fs::set_permissions(&copy, std::fs::Permissions::from_mode(0o400)).unwrap();
    let key = laptop.live().key().clone();
    let anchor = laptop.at.anchor.clone();
    assert_eq!(check(&copy, &anchor, chamber()), Ok(()));
    let mark = review(&copy, &key).mark();
    let (new, unlock) = (laptop.at.dir.join("new.db"), Unlock::Key(&key));
    assert!(restore_backup(&copy, &new, &unlock, anchor, chamber(), mark).is_ok());
}

/// A chamber with three files: an old one, its very last one, and its label.
fn with_history() -> (Device, [PathBuf; 2], StoreId) {
    let mut laptop = Device::first("laptop");
    add(laptop.clock(1_000), "one");
    let old = laptop.keep("old.db");
    add(laptop.live(), "two");
    let last = laptop.keep("last.db");
    let store = live_store(laptop.live());
    (laptop, [old, last], store)
}

/// What the counter says about a file in the place of the chamber.
fn put_back(at: &Scratch, from: &Path) -> Result<(), StoreError> {
    let place = at.dir.join("put-back.db");
    std::fs::copy(from, &place).unwrap();
    check(&place, &at.anchor, chamber())
}

#[test]
fn no_file_of_a_retired_store_opens_again() {
    let (mut laptop, [old, last], store) = with_history();
    let key = laptop.live().key().clone();
    let mark = review(&old, &key).mark();
    laptop.live = None;
    let at = &laptop.at;
    let mut anchor = at.anchor.clone();
    let new = at.dir.join("restored.db");
    let unlock = Unlock::Key(&key);
    drop(restore_backup(&old, &new, &unlock, anchor.clone(), chamber(), mark).unwrap());
    // This is why it is needed: a restore alone ends nothing.
    assert_eq!(put_back(at, &last), Ok(()));

    let changes = at.anchor.changes.get();
    assert_eq!(retire(&mut anchor, &store), Ok(()));
    assert_eq!(
        at.anchor.changes.get(),
        changes + 1,
        "one change of the counter"
    );
    for file in [&old, &last, &at.file()] {
        assert_eq!(put_back(at, file), Err(StoreError::Stale));
    }
    // Never twice the same, and never one that a file could have.
    let first = anchor.read(&store).unwrap().unwrap();
    assert_eq!(retire(&mut anchor, &store), Ok(()));
    let second = anchor.read(&store).unwrap().unwrap();
    assert_eq!(second.generation, first.generation + 1);
    assert!(first.save != second.save && first.save != [0; 24]);
    assert_eq!(put_back(at, &last), Err(StoreError::Stale));

    // The restored one is not affected, and copies can still be restored.
    let opened = LiveChamber::open(&new, &unlock, anchor.clone(), chamber());
    let mut live = opened.map_err(|e| format!("{e:?}")).unwrap();
    assert_eq!(texts(&live), ["one"]);
    add(&mut live, "three");
    let again = at.dir.join("again.db");
    let mark = review(&last, &key).mark();
    drop(restore_backup(&last, &again, &unlock, anchor, chamber(), mark).unwrap());
    assert_eq!(check(&again, &at.anchor, chamber()), Ok(()));
}

#[test]
fn an_unknown_store_needs_no_retiring() {
    let at = Scratch::new();
    let mut anchor = at.anchor.clone();
    assert_eq!(retire(&mut anchor, &[9; 16]), Ok(()));
    assert_eq!((anchor.changes.get(), at.stores().len()), (0, 0));
}

/// A program that still has the old chamber open cannot bring it back.
#[test]
fn a_retired_chamber_that_is_still_open_saves_nothing() {
    let (mut laptop, _, store) = with_history();
    let mut anchor = laptop.at.anchor.clone();
    retire(&mut anchor, &store).unwrap();
    let saved = laptop
        .live()
        .change(|draft| draft.add_record(RecordKind::Password, b"late".to_vec().into()));
    assert_eq!(saved.err(), Some(LiveError::Store(StoreError::Stale)));
    laptop.live = None;
    let at = &laptop.at;
    assert_eq!(
        check(&at.file(), &at.anchor, chamber()),
        Err(StoreError::Stale)
    );
}

#[test]
fn retiring_is_never_called_done_unless_it_is() {
    let cases = [
        (Fault::Read, Err(StoreError::AnchorUnavailable), false),
        (
            Fault::BeforeAdvance,
            Err(StoreError::AnchorUnavailable),
            false,
        ),
        // The reply was lost, but the counter confirms the change when asked.
        (Fault::AfterAdvance, Ok(()), true),
        (Fault::Later, Err(StoreError::TryLater), false),
        (
            Fault::LaterThenSilent,
            Err(StoreError::AnchorUnavailable),
            false,
        ),
        (
            Fault::LimitThenSilent,
            Err(StoreError::AnchorUnavailable),
            false,
        ),
        // Wrong answers of a counter that breaks its contract.
        (Fault::FalseLater, Ok(()), true),
        (Fault::FalseLimit, Ok(()), true),
    ];
    for (fault, expected, happened) in cases {
        let (mut laptop, [_, last], store) = with_history();
        laptop.live = None;
        let at = &laptop.at;
        let mut anchor = at.anchor.clone();
        anchor.fault.set(fault);
        assert_eq!(retire(&mut anchor, &store), expected, "{fault:?}");
        anchor.fault.set(Fault::None);
        let ended = put_back(at, &last) == Err(StoreError::Stale);
        assert_eq!(ended, happened, "{fault:?}");
        retire(&mut anchor, &store).unwrap(); // trying again always helps
        assert_eq!(put_back(at, &last), Err(StoreError::Stale));
    }
}

#[test]
fn a_worn_counter_retires_nothing() {
    let (mut laptop, [_, last], store) = with_history();
    laptop.live = None;
    let at = &laptop.at;
    let mut anchor = at.anchor.clone();
    anchor.limit.set(Some(anchor.changes.get()));
    assert_eq!(retire(&mut anchor, &store), Err(StoreError::LimitReached));
    assert_eq!(put_back(at, &last), Ok(()));
}
