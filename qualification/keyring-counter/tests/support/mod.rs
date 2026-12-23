// SPDX-License-Identifier: GPL-3.0-only
//! A place for a chamber, and what both test files do with it.
#![allow(dead_code, reason = "each test file uses a different part")]

use goreecloud_vault_catalog::{ChamberId, RecordKind};
use goreecloud_vault_chamber::live::{LiveChamber, LiveError};
use goreecloud_vault_chamber::store::StoreError;
use goreecloud_vault_chamber::unlock::{ChamberKey, Passphrase, Proposal, Unlock};
use goreecloud_vault_keyring_counter::KeyringCounter;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

pub type Live = LiveChamber<KeyringCounter>;
pub type Outcome<T> = Result<T, LiveError>;

pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("vault-keyring-{}-{number}", std::process::id());
        let scratch = Self(std::env::temp_dir().join(name));
        scratch.folder("");
        scratch
    }

    /// Only this user may write to it. The service insists on that.
    pub fn folder(&self, name: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .unwrap();
        path
    }

    pub fn file(&self) -> PathBuf {
        self.0.join("chamber.db")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn me() -> u32 {
    std::fs::metadata("/proc/self").unwrap().uid()
}

pub fn chamber() -> ChamberId {
    ChamberId::new(7).unwrap()
}

/// One key for each test program. Making it is slow on purpose.
pub fn key() -> &'static ChamberKey {
    static KEY: OnceLock<ChamberKey> = OnceLock::new();
    KEY.get_or_init(|| {
        let passphrase = Passphrase::new("synthetic passphrase only").unwrap();
        let proposal = Proposal::new(&passphrase).unwrap();
        proposal.confirm(&proposal.recovery_text()).unwrap()
    })
}

pub fn create(file: &Path, counter: KeyringCounter) -> Outcome<Live> {
    LiveChamber::create(file, key().clone(), counter, chamber())
}

pub fn open(file: &Path, counter: KeyringCounter) -> Outcome<Live> {
    LiveChamber::open(file, &Unlock::Key(key()), counter, chamber())
}

pub fn ready(outcome: Outcome<Live>) -> Live {
    outcome.map_err(|error| format!("{error:?}")).unwrap()
}

pub fn why(outcome: Outcome<Live>) -> StoreError {
    match outcome.err().expect("it was refused") {
        LiveError::Store(error) => error,
        other => panic!("{other:?}"),
    }
}

/// `None` if it was saved.
pub fn add(live: &mut Live, text: &str) -> Option<StoreError> {
    let payload = text.as_bytes().to_vec().into();
    match live.change(|draft| draft.add_record(RecordKind::Password, payload)) {
        Ok(_) => None,
        Err(LiveError::Store(error)) => Some(error),
        Err(other) => panic!("{other:?}"),
    }
}

pub fn texts(live: &Live) -> Vec<String> {
    let contents = live.contents();
    let values = contents.items().flat_map(|item| contents.values(item));
    let mut texts: Vec<_> = values
        .map(|v| String::from_utf8(v.payload.to_vec()).unwrap())
        .collect();
    texts.sort();
    texts
}
