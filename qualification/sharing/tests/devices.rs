// SPDX-License-Identifier: GPL-3.0-only
//! The sharing rule through real sealed chamber files. Each device has its own
//! file and its own counter. The server is a folder that anyone may change.
//! Synthetic secrets and data only.

use goreecloud_vault_catalog::{ChamberId, RecordId, RecordKind};
use goreecloud_vault_chamber::anchor::{
    Anchor, AnchorError, Mark, StoreId, Wear, advanced, registered,
};
use goreecloud_vault_chamber::contents::{Contents, StoredRecord};
use goreecloud_vault_chamber::store::{ChamberStore, StoreError, restore_backup, review_backup};
use goreecloud_vault_chamber::unlock::{ChamberKey, Passphrase, Proposal, Unlock};
use goreecloud_vault_sharing::{Edit, ItemId, Label, Named, Shared};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

const FIRST: &str = "synthetic passphrase one";
const SECOND: &str = "synthetic passphrase two";

/// A device's own counter. In memory, for tests only.
#[derive(Clone, Default)]
struct Counter(Rc<RefCell<(BTreeMap<StoreId, Mark>, u32)>>);

impl Counter {
    fn set(&self, store: &StoreId, mark: Mark) {
        let mut state = self.0.borrow_mut();
        state.0.insert(*store, mark);
        state.1 += 1;
    }

    fn changes(&self) -> u32 {
        self.0.borrow().1
    }

    /// What a full backup of the whole device would bring back.
    fn copy(&self) -> Self {
        Self(Rc::new(RefCell::new(self.0.borrow().clone())))
    }
}

impl Anchor for Counter {
    fn read(&self, store: &StoreId) -> Result<Option<Mark>, AnchorError> {
        Ok(self.0.borrow().0.get(store).copied())
    }
    fn register(&mut self, store: &StoreId, first: Mark) -> Result<(), AnchorError> {
        let next = registered(self.read(store)?, first)?;
        self.set(store, next);
        Ok(())
    }
    fn advance(&mut self, store: &StoreId, now: Mark, next: Mark) -> Result<(), AnchorError> {
        let next = advanced(self.read(store)?, now, next)?;
        self.set(store, next);
        Ok(())
    }
    fn wear(&self) -> Option<Wear> {
        None
    }
}

fn chamber() -> ChamberId {
    ChamberId::new(1).unwrap()
}

/// The whole shared state travels in one record. See `bytes.rs`.
fn pack(state: &Shared) -> Contents {
    let id = RecordId::new(1).unwrap();
    Contents {
        records: vec![StoredRecord {
            id,
            kind: RecordKind::SecureNote,
            payload: state.to_bytes().into(),
        }],
        issued: vec![id],
        ..Contents::default()
    }
}

fn unpack(contents: &Contents) -> Shared {
    Shared::from_bytes(&contents.records[0].payload).unwrap()
}

fn secrets(text: &str) -> ChamberKey {
    let proposal = Proposal::new(&Passphrase::new(text).unwrap()).unwrap();
    proposal.confirm(&proposal.recovery_text()).unwrap()
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("vault-sharing-test-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A device keeps its chamber closed between visits.
struct Device {
    file: PathBuf,
    counter: Counter,
    key: ChamberKey,
}

impl Device {
    fn new(file: PathBuf, key: ChamberKey) -> Self {
        let counter = Counter::default();
        let contents = pack(&Shared::default());
        let store = ChamberStore::create(&file, key.clone(), counter.clone(), chamber(), &contents);
        drop(store.unwrap());
        Self { file, counter, key }
    }

    /// Join with a copy from the server and the passphrase typed by a person.
    fn join(file: PathBuf, copy: &Path, passphrase: &str) -> Result<Self, StoreError> {
        let secret = Passphrase::new(passphrase).unwrap();
        let unlock = Unlock::Passphrase(&secret);
        let accepted = review_backup(copy, &unlock, chamber())?[0].0;
        let counter = Counter::default();
        let store = restore_backup(copy, &file, &unlock, counter.clone(), chamber(), accepted)?;
        let key = store.key().clone();
        Ok(Self { file, counter, key })
    }

    fn open(&self) -> Result<(ChamberStore<Counter>, Shared), StoreError> {
        let unlock = Unlock::Key(&self.key);
        let opened = ChamberStore::open(&self.file, &unlock, self.counter.clone(), chamber());
        opened.map(|(store, contents)| (store, unpack(&contents)))
    }

    fn state(&self) -> Shared {
        self.open().unwrap().1
    }

    fn edit(&self, label: u8, edit: Edit) {
        let (mut store, state) = self.open().unwrap();
        let next = state.save([label; 16], &[edit]).unwrap();
        store.save(&pack(&next)).unwrap();
    }

    fn send(&self, copy: &Path) {
        std::fs::copy(&self.file, copy).unwrap();
    }

    /// Take in a copy. Nothing is saved if it holds nothing new.
    fn receive(&self, copy: &Path) -> Result<(), StoreError> {
        let found = review_backup(copy, &Unlock::Key(&self.key), chamber())?;
        let (mut store, state) = self.open()?;
        let next = state.combine(&unpack(&found[0].1)).unwrap();
        if next == state {
            return Ok(());
        }
        store.save(&pack(&next))
    }

    /// The person typed the new passphrase. Take the new key from the copy, and
    /// keep what this device saved in the meantime.
    fn follow(&mut self, scratch: PathBuf, copy: &Path, passphrase: &str) {
        let other = Self::join(scratch, copy, passphrase).unwrap();
        let (mut store, state) = self.open().unwrap();
        let next = state.combine(&other.state()).unwrap();
        store
            .save_with_key(&pack(&next), other.key.clone())
            .unwrap();
        self.key = other.key;
    }
}

fn add(text: &str) -> Edit {
    Edit::Add {
        payload: text.into(),
    }
}

fn item(label: u8) -> ItemId {
    let save: Label = [label; 16];
    ItemId { save, index: 0 }
}

fn texts(state: &Shared) -> Vec<String> {
    let values = state.items().flat_map(|item| state.values(item));
    let mut texts: Vec<_> = values
        .map(|v| String::from_utf8(v.payload).unwrap())
        .collect();
    texts.sort();
    texts
}

/// A laptop with one item, and a phone that joined from the server's copy.
fn family(scratch: &Scratch) -> (Device, Device) {
    let laptop = Device::new(scratch.at("laptop.db"), secrets(FIRST));
    laptop.edit(1, add("bank"));
    laptop.send(&scratch.at("server-laptop.db"));
    let copy = scratch.at("server-laptop.db");
    let phone = Device::join(scratch.at("phone.db"), &copy, FIRST).unwrap();
    assert_eq!(texts(&phone.state()), ["bank"]);
    (laptop, phone)
}

#[test]
fn a_save_on_one_device_is_accepted_on_the_other_and_an_older_file_is_refused() {
    let scratch = Scratch::new();
    let (laptop, phone) = family(&scratch);
    let (from_laptop, from_phone) = (
        scratch.at("server-laptop.db"),
        scratch.at("server-phone.db"),
    );
    let old = scratch.at("old.db");
    std::fs::copy(&from_laptop, &old).unwrap();
    let old_phone = std::fs::read(&phone.file).unwrap();

    // Both save while apart, then exchange copies.
    laptop.edit(2, add("mail"));
    phone.edit(3, add("shop"));
    laptop.send(&from_laptop);
    phone.send(&from_phone);
    laptop.receive(&from_phone).unwrap();
    phone.receive(&from_laptop).unwrap();
    for device in [&laptop, &phone] {
        assert_eq!(texts(&device.state()), ["bank", "mail", "shop"]);
    }
    assert_eq!(laptop.state(), phone.state());

    // The server hands out its old copy again: nothing changes, not even the
    // counter, so a misbehaving server cannot wear it out.
    let before = phone.counter.changes();
    phone.receive(&old).unwrap();
    phone.receive(&from_laptop).unwrap();
    assert_eq!(texts(&phone.state()), ["bank", "mail", "shop"]);
    assert_eq!(phone.counter.changes(), before);

    // An older file in the device's own place is refused by its own counter,
    // and so is the other device's file.
    let good = std::fs::read(&phone.file).unwrap();
    std::fs::write(&phone.file, old_phone).unwrap();
    assert_eq!(phone.open().err(), Some(StoreError::Stale));
    std::fs::copy(&laptop.file, &phone.file).unwrap();
    assert_eq!(phone.open().err(), Some(StoreError::Unanchored));
    std::fs::write(&phone.file, good).unwrap();
    assert_eq!(texts(&phone.state()), ["bank", "mail", "shop"]);
}

#[test]
fn a_changed_or_foreign_copy_is_refused_and_changes_nothing() {
    let scratch = Scratch::new();
    let (laptop, phone) = family(&scratch);
    laptop.edit(2, add("mail"));
    let copy = scratch.at("server-laptop.db");
    laptop.send(&copy);
    let good = std::fs::read(&copy).unwrap();
    let sealed = good.windows(8).position(|w| w == b"GCVCHMBR").unwrap();
    // The header, a lock and the contents.
    for at in [sealed + 45, sealed + 100, sealed + 1000] {
        let mut bad = good.clone();
        bad[at] ^= 1;
        std::fs::write(&copy, bad).unwrap();
        let refused = phone.receive(&copy);
        assert_eq!(refused, Err(StoreError::Unreadable), "byte {at}");
    }
    // A stranger's chamber with the very same passphrase.
    let stranger = Device::new(scratch.at("stranger.db"), secrets(FIRST));
    stranger.send(&copy);
    assert_eq!(phone.receive(&copy), Err(StoreError::Unreadable));
    assert_eq!(texts(&phone.state()), ["bank"]);
}

/// The whole phone is restored, its counter too, which no counter can notice.
/// It gets its own later work back from the laptop, and keeps its new work.
#[test]
fn a_restored_device_loses_nothing_that_another_device_has() {
    let scratch = Scratch::new();
    let (laptop, mut phone) = family(&scratch);
    let (from_laptop, from_phone) = (
        scratch.at("server-laptop.db"),
        scratch.at("server-phone.db"),
    );
    let (file, counter) = (std::fs::read(&phone.file).unwrap(), phone.counter.copy());
    phone.edit(2, add("before the restore"));
    phone.send(&from_phone);
    laptop.receive(&from_phone).unwrap();

    std::fs::write(&phone.file, file).unwrap();
    phone.counter = counter;
    assert_eq!(texts(&phone.state()), ["bank"], "accepted, as it must be");
    phone.edit(3, add("after the restore"));
    phone.send(&from_phone);
    laptop.receive(&from_phone).unwrap();
    laptop.send(&from_laptop);
    phone.receive(&from_laptop).unwrap();
    for device in [&laptop, &phone] {
        let all = ["after the restore", "bank", "before the restore"];
        assert_eq!(texts(&device.state()), all);
    }
}

/// After a passphrase change the old secrets must not bring anything in, but
/// what another device saved in the meantime must not be lost either.
#[test]
fn a_new_passphrase_reaches_the_other_device_with_its_own_changes_kept() {
    let scratch = Scratch::new();
    let (mut laptop, mut phone) = family(&scratch);
    let (from_laptop, from_phone) = (
        scratch.at("server-laptop.db"),
        scratch.at("server-phone.db"),
    );
    let new_key = secrets(SECOND);
    let (mut store, state) = laptop.open().unwrap();
    store.save_with_key(&pack(&state), new_key.clone()).unwrap();
    drop(store);
    laptop.key = new_key;
    laptop.send(&from_laptop);
    phone.edit(2, add("shop"));
    phone.send(&from_phone);

    let refused = Err(StoreError::Unreadable);
    assert_eq!(
        laptop.receive(&from_phone),
        refused,
        "sealed with the old key"
    );
    assert_eq!(
        phone.receive(&from_laptop),
        refused,
        "sealed with the new key"
    );
    let old = Device::join(scratch.at("wrong.db"), &from_laptop, FIRST);
    assert_eq!(old.err(), Some(StoreError::Unreadable));

    phone.follow(scratch.at("follow.db"), &from_laptop, SECOND);
    phone.send(&from_phone);
    laptop.receive(&from_phone).unwrap();
    assert_eq!(texts(&laptop.state()), ["bank", "shop"]);
    assert_eq!(laptop.state(), phone.state());
}

/// Not a success. A server that keeps new copies back is not noticed, and a
/// device that joins has nothing to compare an old copy with.
#[test]
fn limit_a_server_can_hold_back_what_is_new() {
    let scratch = Scratch::new();
    let (laptop, phone) = family(&scratch);
    let old = scratch.at("server-laptop.db");
    let name = Edit::Name {
        item: item(1),
        name: "bank".into(),
    };
    laptop.edit(2, name);
    laptop.edit(3, Edit::Remove { item: item(1) });
    phone.receive(&old).unwrap();
    assert_eq!(texts(&phone.state()), ["bank"], "removed on the laptop");
    let tablet = Device::join(scratch.at("tablet.db"), &old, FIRST).unwrap();
    assert_eq!(texts(&tablet.state()), ["bank"]);
    // Once a newer copy does arrive, it wins, whatever came before.
    laptop.send(&old);
    for device in [&phone, &tablet] {
        device.receive(&old).unwrap();
        assert_eq!(device.state(), laptop.state());
        assert_eq!(device.state().named("bank"), Named::Retired);
    }
}

/// The thief has the phone's file, its key and the old passphrase, and can put
/// anything on the server. The rules are tested further in `theft.rs`.
#[test]
fn a_stolen_phone_can_neither_open_nor_spoil_what_follows() {
    let scratch = Scratch::new();
    let (mut laptop, thief) = family(&scratch);
    let (server, from_thief) = (scratch.at("server-laptop.db"), scratch.at("thief.db"));
    let mut tablet = Device::join(scratch.at("tablet.db"), &server, FIRST).unwrap();

    let new_key = secrets(SECOND);
    let (mut store, mut state) = laptop.open().unwrap();
    state.mark_exposed();
    store.save_with_key(&pack(&state), new_key.clone()).unwrap();
    drop(store);
    laptop.key = new_key;
    laptop.edit(5, add("made later"));
    laptop.send(&server);
    let shut_out = |copy: &Path, name: &str| {
        let joined = Device::join(scratch.at(name), copy, FIRST);
        assert_eq!(joined.err(), Some(StoreError::Unreadable));
        assert_eq!(thief.receive(copy), Err(StoreError::Unreadable));
    };
    shut_out(&server, "try-1.db");

    // The laptop refuses the thief's change. The tablet does not know yet.
    let spoil = Edit::Replace {
        item: item(1),
        payload: "thief".into(),
    };
    thief.edit(8, spoil);
    thief.send(&from_thief);
    assert_eq!(laptop.receive(&from_thief), Err(StoreError::Unreadable));
    tablet.receive(&from_thief).unwrap();
    assert_eq!(texts(&tablet.state()), ["thief"]);

    // The owner types the new passphrase on the tablet.
    let other = Device::join(scratch.at("follow.db"), &server, SECOND).unwrap();
    let (mut store, state) = tablet.open().unwrap();
    let next = other.state().add_only(&state);
    store
        .save_with_key(&pack(&next), other.key.clone())
        .unwrap();
    drop(store);
    tablet.key = other.key;
    tablet.send(&server);
    shut_out(&server, "try-2.db");
    laptop.receive(&server).unwrap();
    assert_eq!(laptop.state(), tablet.state());
    assert_eq!(texts(&laptop.state()), ["bank", "made later", "thief"]);
    assert_eq!(laptop.state().to_change().collect::<Vec<_>>(), [item(1)]);
}
