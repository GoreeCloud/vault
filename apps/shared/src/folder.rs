// SPDX-License-Identifier: GPL-3.0-only
//! The files of one preview vault.
//!
//! On a computer the counter is an ordinary file in the same folder, so putting
//! back the whole folder is not noticed. That is why this is a preview and nothing
//! more. A phone has a better place for it.

use crate::bundle::{self, Part};
use crate::names::{NameCounter, Names};
use goreecloud_vault_chamber::anchor::{Anchor, AnchorError, Mark, StoreId, Wear};
use goreecloud_vault_trial::counter::FileCounter;
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const MARKER_FILE: &str = "PREVIEW-ONLY.txt";
const MARKER: &str = "Made by a preview of GoreeCloud Vault, for made-up data.\n\
    Nothing here is protected from someone who can change these files.\n\
    Do not keep real passwords here.\n";
/// Changes that the test counter allows. A security chip lasts for thousands.
pub const CHANGES: u64 = 5_000;

/// What says which save is the newest.
pub enum Counter {
    /// In the vault's own folder. It protects nothing.
    File(FileCounter),
    /// In a place that is not in the folder.
    Names(NameCounter),
}

impl Counter {
    fn inner(&self) -> &dyn Anchor {
        match self {
            Self::File(counter) => counter,
            Self::Names(counter) => counter,
        }
    }

    fn inner_mut(&mut self) -> &mut dyn Anchor {
        match self {
            Self::File(counter) => counter,
            Self::Names(counter) => counter,
        }
    }

    /// Whether it certainly never knew a vault.
    fn is_fresh(&self) -> bool {
        match self {
            Self::File(counter) => {
                let wear = counter.wear().ok().flatten();
                wear.is_some_and(|wear| wear.left == CHANGES)
            }
            Self::Names(counter) => counter.is_empty(),
        }
    }
}

impl Anchor for Counter {
    fn read(&self, store: &StoreId) -> Result<Option<Mark>, AnchorError> {
        self.inner().read(store)
    }

    fn register(&mut self, store: &StoreId, first: Mark) -> Result<(), AnchorError> {
        self.inner_mut().register(store, first)
    }

    fn advance(&mut self, store: &StoreId, current: Mark, next: Mark) -> Result<(), AnchorError> {
        self.inner_mut().advance(store, current, next)
    }

    fn wear(&self) -> Result<Option<Wear>, AnchorError> {
        self.inner().wear()
    }
}

/// Held for as long as the app runs.
pub struct Folder {
    path: PathBuf,
    names: Option<Arc<dyn Names>>,
    _lock: File,
}

/// Create a file that must not exist yet, readable by its owner only.
fn new_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

fn sync(folder: &Path) -> io::Result<()> {
    File::open(folder)?.sync_all()
}

impl Folder {
    /// Use a folder that this app made, or make a new one. Nothing else is ever
    /// touched.
    pub fn open(path: &Path) -> Result<Self, String> {
        Self::open_with(path, None)
    }

    /// The same with a counter outside of the folder.
    pub fn open_with(path: &Path, names: Option<Arc<dyn Names>>) -> Result<Self, String> {
        let failed = |what: &str, error: io::Error| format!("{what} ({}): {error}", path.display());
        if path.symlink_metadata().is_err() {
            Self::make(path, names.is_none())
                .map_err(|error| failed("The folder could not be made", error))?;
        }
        if !std::fs::read(path.join(MARKER_FILE)).is_ok_and(|found| found == MARKER.as_bytes()) {
            let path = path.display();
            return Err(format!(
                "{path} was not made by this preview. Nothing was touched."
            ));
        }
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(path.join("lock"))
            .map_err(|error| failed("The folder could not be opened", error))?;
        match lock.try_lock() {
            Ok(()) => Ok(Self {
                path: path.to_owned(),
                names,
                _lock: lock,
            }),
            Err(TryLockError::WouldBlock) => Err("Vault is already open in another window.".into()),
            Err(TryLockError::Error(error)) => Err(failed("The folder could not be locked", error)),
        }
    }

    fn make(path: &Path, counter: bool) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut builder = std::fs::DirBuilder::new();
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(path)?;
        builder.create(path.join("backups"))?;
        if counter {
            FileCounter::create_with(&path.join("counter.txt"), CHANGES)?;
        }
        // Last: a folder without this file is never touched again.
        let mut marker = new_file(&path.join(MARKER_FILE))?;
        marker.write_all(MARKER.as_bytes())?;
        marker.sync_all()
    }

    pub fn counter(&self) -> Counter {
        match &self.names {
            Some(names) => Counter::Names(NameCounter::new(names.clone())),
            None => Counter::File(FileCounter::at(&self.path.join("counter.txt"))),
        }
    }

    pub fn chamber(&self) -> PathBuf {
        self.path.join("chamber.db")
    }

    /// Where a restored chamber is made before it takes its place.
    pub fn restored(&self) -> PathBuf {
        self.path.join("restored.db")
    }

    pub fn settings(&self) -> PathBuf {
        self.path.join("settings.txt")
    }

    /// The chamber of the one-time codes.
    pub fn codes(&self) -> PathBuf {
        self.path.join("codes.db")
    }

    pub fn restored_codes(&self) -> PathBuf {
        self.path.join("restored-codes.db")
    }

    /// What opening with a fingerprint needs, for the vault or with `true` for the
    /// codes. It never goes into a backup.
    pub fn finger(&self, codes: bool) -> PathBuf {
        self.path.join(match codes {
            true => "finger-codes",
            false => "finger",
        })
    }

    /// Replace a whole file. If this is interrupted, the earlier one is still there.
    pub fn store(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let new = path.with_extension("new");
        let _ = std::fs::remove_file(&new); // left by an interruption
        let mut out = new_file(&new)?;
        out.write_all(bytes)?;
        out.sync_all()?;
        std::fs::rename(new, path)?;
        sync(&self.path)
    }

    /// Whether there was ever a chamber here. If so, a missing file is a problem
    /// to tell a person about, and not a reason to start over.
    pub fn used(&self) -> bool {
        !self.counter().is_fresh()
            || self.chamber().symlink_metadata().is_ok()
            || !self.backups().is_empty()
    }

    fn backup(&self, number: u32) -> PathBuf {
        self.path.join(format!("backups/backup-{number}.db"))
    }

    /// The codes that belong to a backup. One from before there were any has none.
    pub fn codes_of(&self, number: u32) -> Option<PathBuf> {
        Some(self.codes_backup(number)).filter(|path| path.symlink_metadata().is_ok())
    }

    fn codes_backup(&self, number: u32) -> PathBuf {
        self.path.join(format!("backups/codes-{number}.db"))
    }

    /// Whether there are codes here, or in a backup.
    pub fn has_codes(&self) -> bool {
        let mut backups = self.backups().into_iter();
        self.codes().symlink_metadata().is_ok()
            || backups.any(|(number, _)| self.codes_of(number).is_some())
    }

    /// Whether the codes are byte for byte as in the latest backup.
    pub fn codes_are_backed_up(&self) -> bool {
        let latest = self.backups().first().map(|(number, _)| *number);
        let kept = latest.and_then(|number| std::fs::read(self.codes_backup(number)).ok());
        match (std::fs::read(self.codes()), kept) {
            (Ok(now), Some(kept)) => now == kept,
            (Err(error), None) => error.kind() == io::ErrorKind::NotFound,
            _ => false,
        }
    }

    /// A backup from somewhere else, until it has been opened.
    pub fn brought(&self) -> PathBuf {
        self.path.join("brought.db")
    }

    fn brought_codes(&self) -> PathBuf {
        self.path.join("brought-codes.db")
    }

    /// One file with everything in it, or one from before there were codes.
    pub fn bring(&self, from: &Path) -> io::Result<()> {
        self.forget_brought();
        let from = File::open(from)?;
        bundle::open(from, |part| {
            new_file(&match part {
                Part::Vault => self.brought(),
                Part::Codes => self.brought_codes(),
            })
        })
        .inspect_err(|_| self.forget_brought())
    }

    pub fn forget_brought(&self) {
        let _ = std::fs::remove_file(self.brought());
        let _ = std::fs::remove_file(self.brought_codes());
    }

    /// The number for the next backup. Codes without their vault were left by an
    /// interruption.
    fn next_backup(&self) -> u32 {
        let number = self.backups().first().map_or(1, |(n, _)| n + 1);
        let _ = std::fs::remove_file(self.codes_backup(number));
        number
    }

    /// It opened, so it becomes the latest of the backups.
    pub fn keep_brought(&self) -> io::Result<(u32, PathBuf)> {
        let number = self.next_backup();
        let to = self.backup(number);
        // The vault comes last: only with it, it is a backup.
        if let Ok(codes) = File::open(self.brought_codes()) {
            codes.sync_all()?;
            std::fs::rename(self.brought_codes(), self.codes_backup(number))?;
        }
        File::open(self.brought())?.sync_all()?;
        std::fs::rename(self.brought(), &to)?;
        sync(&self.path.join("backups"))?;
        Ok((number, to))
    }

    /// The latest backup as one file, to keep it somewhere else.
    pub fn pack(&self, to: &Path) -> io::Result<()> {
        let _ = std::fs::remove_file(to); // left by an interruption
        let (number, vault) = self
            .backups()
            .into_iter()
            .next()
            .ok_or(io::ErrorKind::NotFound)?;
        let mut parts = vec![(Part::Vault, File::open(vault)?)];
        if let Some(codes) = self.codes_of(number) {
            parts.push((Part::Codes, File::open(codes)?));
        }
        bundle::make(parts, &mut new_file(to)?).inspect_err(|_| {
            let _ = std::fs::remove_file(to);
        })
    }

    /// The backups, newest first.
    pub fn backups(&self) -> Vec<(u32, PathBuf)> {
        let there = |n: &u32| self.backup(*n).symlink_metadata().is_ok();
        let mut found: Vec<_> = (1..)
            .take_while(there)
            .map(|n| (n, self.backup(n)))
            .collect();
        found.reverse();
        found
    }

    /// Copy the files of both chambers. Only while nothing has them open: closing a
    /// second handle to one would give up the lock of the first.
    pub fn back_up(&self) -> io::Result<()> {
        let number = self.next_backup();
        let (to, codes) = (self.backup(number), self.codes_backup(number));
        let copy = |from: File, to: &Path| {
            let (mut from, mut out) = (from, new_file(to)?);
            io::copy(&mut from, &mut out)?;
            out.sync_all()
        };
        let both = || {
            // The vault comes last: only with it, it is a backup.
            match File::open(self.codes()) {
                Ok(from) => copy(from, &codes)?,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
            copy(File::open(self.chamber())?, &to)?;
            sync(&self.path.join("backups"))
        };
        both().inspect_err(|_| {
            // Half a backup is worse than none.
            let _ = std::fs::remove_file(&to);
            let _ = std::fs::remove_file(&codes);
        })
    }

    /// Put the restored chamber in the place of the present one, which is kept
    /// beside it. At every moment one of the two is in place. With `codes`, it is
    /// the chamber of the codes.
    pub fn put_restored_in_place(&self, codes: bool) -> io::Result<()> {
        let (old, new, name) = match codes {
            true => (self.codes(), self.restored_codes(), "replaced-codes"),
            false => (self.chamber(), self.restored(), "replaced"),
        };
        if old.symlink_metadata().is_ok() {
            let kept = |n: u32| self.path.join(format!("{name}-{n}.db"));
            let free = (1..)
                .map(kept)
                .find(|path| path.symlink_metadata().is_err());
            let kept = free.expect("some number is unused");
            // Android allows no second name for a file, so make a copy there.
            if std::fs::hard_link(&old, &kept).is_err() {
                let mut out = new_file(&kept)?;
                io::copy(&mut File::open(&old)?, &mut out)?;
                out.sync_all()?;
            }
        }
        std::fs::rename(new, &old)?;
        sync(&self.path)
    }
}
