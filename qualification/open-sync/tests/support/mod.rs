// SPDX-License-Identifier: GPL-3.0-only
//! A family of devices with real chamber files, and an Open Sync server that
//! can be made to fail, forget and lie. Made-up data only.
#![allow(dead_code, reason = "each test file uses a different part")]

use goreecloud_vault_catalog::{ChamberId, RecordKind};
use goreecloud_vault_chamber::anchor::{
    Anchor, AnchorError, Mark, StoreId, Wear, advanced, registered,
};
use goreecloud_vault_chamber::contents::ItemId;
use goreecloud_vault_chamber::live::LiveChamber;
use goreecloud_vault_chamber::unlock::{ChamberKey, Passphrase, Proposal, Unlock};
use goreecloud_vault_exchange::{Report, Trouble, collection, exchange, nobody_changed_it};
use open_sync_core::auth::{Access, AuthError, AuthenticatedGateway, Authenticator, Caller};
use open_sync_core::gateway::{Gateway, StorageBackend};
use open_sync_core::{Collection, Engine, Error, Event, Mutation, Page, Principal, Receipt};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

pub const FIRST: &str = "synthetic passphrase one";
pub const SECOND: &str = "synthetic passphrase two";
pub const NAMES: [&str; 4] = ["laptop", "phone", "tablet", "desk"];
pub const INSTANCE: &str = "fixture-instance";

pub fn chamber() -> ChamberId {
    ChamberId::new(7).unwrap()
}

pub fn phrase(text: &str) -> Passphrase {
    Passphrase::new(text).unwrap()
}

/// A device's own counter. In memory, for tests only.
#[derive(Clone, Default)]
pub struct Counter(pub Rc<RefCell<(BTreeMap<StoreId, Mark>, u32)>>);

impl Counter {
    fn set(&self, store: &StoreId, mark: Mark) {
        let mut state = self.0.borrow_mut();
        state.0.insert(*store, mark);
        state.1 += 1;
    }

    pub fn changes(&self) -> u32 {
        self.0.borrow().1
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
    fn wear(&self) -> Result<Option<Wear>, AnchorError> {
        Ok(None)
    }
}

/// Stands in for GoreeCloud Identity: a device signs in with its name.
#[derive(Default)]
pub struct Names {
    pub offline: bool,
}

impl Authenticator for Names {
    type Credentials = &'static str;
    fn authenticate(&mut self, name: &&'static str, _: Access) -> Result<Caller, AuthError> {
        match (self.offline, NAMES.contains(name)) {
            (true, _) => Err(AuthError::Unavailable),
            (_, false) => Err(AuthError::Rejected),
            _ => Ok(Caller {
                account: "family".into(),
                device: (*name).into(),
            }),
        }
    }
}

pub fn principal(name: &str) -> Principal {
    Principal::synthetic("family", name, vec![collection(chamber())]).unwrap()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Fault {
    /// Nothing was stored, and the caller cannot know that.
    LostRequest,
    /// All was stored, and the caller cannot know that.
    LostAnswer,
    /// The database gave up cleanly.
    RolledBack,
}

type Change = Box<dyn Fn(&mut Event)>;

/// Open Sync's own storage model, with what a bad day adds to it.
#[derive(Default)]
pub struct Storage {
    engine: Engine,
    /// Everything that was accepted, in order.
    pub accepted: Vec<(Principal, Collection, Vec<Mutation>)>,
    /// Fail the push after this many good ones.
    pub fault: Option<(usize, Fault)>,
    /// What the server says instead of the truth.
    pub lie: Option<Change>,
    /// Stored by somebody else as soon as a reading has another page to come.
    pub meanwhile: Option<(Principal, Collection, Vec<Mutation>)>,
}

impl Storage {
    /// Go back to an earlier state, as after restoring a backup.
    pub fn roll_back(&mut self, keep: usize) {
        self.accepted.truncate(keep);
        self.engine = Engine::default();
        for (principal, collection, batch) in &self.accepted {
            self.engine.push(principal, collection, batch).unwrap();
        }
    }
}

#[derive(Clone, Default)]
pub struct Shared(pub Rc<RefCell<Storage>>);

impl StorageBackend for Shared {
    fn bind_epoch(&mut self, instance: &str, epoch: u64) -> Result<(), Error> {
        self.0.borrow_mut().engine.bind_epoch(instance, epoch)
    }

    fn push(
        &mut self,
        p: &Principal,
        c: &Collection,
        batch: &[Mutation],
    ) -> Result<Vec<Receipt>, Error> {
        let mut storage = self.0.borrow_mut();
        let fault = match storage.fault {
            Some((0, fault)) => {
                storage.fault = None;
                Some(fault)
            }
            Some((left, fault)) => {
                storage.fault = Some((left - 1, fault));
                None
            }
            None => None,
        };
        match fault {
            Some(Fault::LostRequest) => return Err(Error::BackendUncertain),
            Some(Fault::RolledBack) => return Err(Error::RetryTransaction),
            _ => {}
        }
        let receipts = storage.engine.push(p, c, batch)?;
        storage
            .accepted
            .push((p.clone(), c.clone(), batch.to_vec()));
        match fault {
            Some(_) => Err(Error::BackendUncertain),
            None => Ok(receipts),
        }
    }

    fn pull(
        &mut self,
        p: &Principal,
        c: &Collection,
        after: u64,
        limit: usize,
    ) -> Result<Page, Error> {
        let mut storage = self.0.borrow_mut();
        let mut page = storage.engine.pull(p, c, after, limit)?;
        if page.has_more
            && let Some((p, c, batch)) = storage.meanwhile.take()
        {
            storage.engine.push(&p, &c, &batch)?;
        }
        if let Some(lie) = &storage.lie {
            page.events.iter_mut().for_each(lie);
        }
        Ok(page)
    }
}

pub struct Server<B: StorageBackend> {
    pub gateway: AuthenticatedGateway<B, Names>,
    pub epoch: u64,
}

impl<B: StorageBackend> Server<B> {
    pub fn new(backend: B, epoch: u64) -> Self {
        let gateway = Gateway::new(backend, INSTANCE, epoch - 1).unwrap();
        let mut gateway = AuthenticatedGateway::new(gateway, Names::default());
        let everybody = NAMES.map(principal).to_vec();
        gateway.reconcile(epoch, everybody).unwrap();
        Self { gateway, epoch }
    }

    /// Close, and open again for everybody at a newer epoch.
    pub fn recover(&mut self) {
        self.epoch += 1;
        self.gateway.begin_recovery();
        let everybody = NAMES.map(principal).to_vec();
        self.gateway.reconcile(self.epoch, everybody).unwrap();
    }
}

/// Open Sync as it is, on its own memory.
pub fn server() -> (Server<Shared>, Shared) {
    let shared = Shared::default();
    (Server::new(shared.clone(), 1), shared)
}

pub struct Device {
    pub name: &'static str,
    pub dir: PathBuf,
    pub counter: Counter,
    /// Closed only while its file is exchanged.
    pub live: Option<LiveChamber<Counter>>,
}

impl Drop for Device {
    fn drop(&mut self) {
        self.live = None;
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Device {
    fn at(name: &'static str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = format!("vault-exchange-test-{}-{number}", std::process::id());
        let dir = std::env::temp_dir().join(dir);
        std::fs::create_dir(&dir).unwrap();
        Self {
            name,
            dir,
            counter: Counter::default(),
            live: None,
        }
    }

    pub fn file(&self) -> PathBuf {
        self.dir.join("chamber.db")
    }

    pub fn live(&mut self) -> &mut LiveChamber<Counter> {
        self.live.as_mut().unwrap()
    }

    pub fn open(&mut self, key: &ChamberKey) {
        let counter = self.counter.clone();
        let live = LiveChamber::open(&self.file(), &Unlock::Key(key), counter, chamber());
        self.live = Some(live.map_err(|e| format!("{e:?}")).unwrap());
    }

    pub fn exchange<B: StorageBackend>(
        &mut self,
        server: &mut Server<B>,
    ) -> Result<Report, Trouble> {
        let name = self.name;
        let place = collection(chamber());
        exchange(self.live(), &mut server.gateway, &name, &place)
    }

    pub fn nobody_changed_it<B: StorageBackend>(
        &mut self,
        server: &mut Server<B>,
        unknown: &[Vec<u8>],
    ) -> Result<(), Trouble> {
        let name = self.name;
        let place = collection(chamber());
        nobody_changed_it(self.live(), &mut server.gateway, &name, &place, unknown)
    }

    /// An exchange in which nothing was left out.
    pub fn sync<B: StorageBackend>(&mut self, server: &mut Server<B>) {
        let clean = Report {
            sent: true,
            ..Report::default()
        };
        assert_eq!(self.exchange(server), Ok(clean), "{}", self.name);
    }

    pub fn add(&mut self, text: &str) -> ItemId {
        let payload = text.as_bytes().to_vec().into();
        let live = self.live();
        live.change(|draft| draft.add_record(RecordKind::Password, payload))
            .unwrap()
    }

    pub fn replace(&mut self, item: ItemId, text: &str) {
        let payload = text.as_bytes().to_vec().into();
        let live = self.live();
        live.change(|draft| draft.replace_payload(item, payload))
            .unwrap();
    }

    pub fn remove(&mut self, item: ItemId) {
        self.live()
            .change(|draft| draft.retire_record(item))
            .unwrap();
    }

    pub fn texts(&mut self) -> Vec<String> {
        let contents = self.live().contents();
        let values = contents.items().flat_map(|item| contents.values(item));
        let mut texts: Vec<_> = values
            .map(|v| String::from_utf8(v.payload.to_vec()).unwrap())
            .collect();
        texts.sort();
        texts
    }

    pub fn report_loss(&mut self, text: &str) {
        let proposal = self.live().propose(&phrase(text), true).unwrap();
        let key = proposal.confirm(&proposal.recovery_text()).unwrap();
        self.live().report_loss(key, None).unwrap();
    }
}

/// Devices with one chamber that has one item, "bank". Nothing is on a server.
pub fn family<const N: usize>() -> ([Device; N], ItemId) {
    // One key for each test program. Making it is slow on purpose.
    static KEY: OnceLock<ChamberKey> = OnceLock::new();
    let key = KEY.get_or_init(|| {
        let proposal = Proposal::new(&phrase(FIRST)).unwrap();
        proposal.confirm(&proposal.recovery_text()).unwrap()
    });
    let mut first = Device::at(NAMES[0]);
    let counter = first.counter.clone();
    let live = LiveChamber::create(&first.file(), key.clone(), counter, chamber());
    first.live = Some(live.map_err(|e| format!("{e:?}")).unwrap());
    let bank = first.add("bank");
    let copy = first.live().copy().unwrap().unwrap();
    let mut first = Some(first);
    let devices = std::array::from_fn(|at| {
        if at == 0 {
            return first.take().unwrap();
        }
        let mut device = Device::at(NAMES[at]);
        let counter = device.counter.clone();
        let unlock = Unlock::Key(key);
        let live = LiveChamber::join(&device.file(), &copy, &unlock, counter, chamber());
        device.live = Some(live.map_err(|e| format!("{e:?}")).unwrap());
        device
    });
    (devices, bank)
}

/// Exchange until nobody has news. Everybody must then have the same.
pub fn settle<B: StorageBackend>(devices: &mut [Device], server: &mut Server<B>) {
    for _ in 0..2 {
        devices.iter_mut().for_each(|device| device.sync(server));
    }
    let expected = devices[0].live().contents().clone();
    for device in devices {
        assert!(*device.live().contents() == expected, "{}", device.name);
    }
}

/// Small repeatable random numbers, so that a failure can be run again.
pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, end: usize) -> usize {
        (self.next() % end as u64) as usize
    }
}
