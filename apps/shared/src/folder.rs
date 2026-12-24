// SPDX-License-Identifier: GPL-3.0-only
//! The files of one preview vault.
//!
//! The counter is an ordinary file in the same folder, so putting back the whole
//! folder is not noticed. That is why this is a preview and nothing more.

use goreecloud_vault_chamber::anchor::Anchor;
use goreecloud_vault_trial::counter::FileCounter;
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const MARKER_FILE: &str = "PREVIEW-ONLY.txt";
const MARKER: &str = "Made by a preview of GoreeCloud Vault, for made-up data.\n\
    Nothing here is protected from someone who can change these files.\n\
    Do not keep real passwords here.\n";
/// Changes that the test counter allows. A security chip lasts for thousands.
pub const CHANGES: u64 = 5_000;

/// Held for as long as the app runs.
pub struct Folder {
    path: PathBuf,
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
        let failed = |what: &str, error: io::Error| format!("{what} ({}): {error}", path.display());
        if path.symlink_metadata().is_err() {
            Self::make(path).map_err(|error| failed("The folder could not be made", error))?;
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
                _lock: lock,
            }),
            Err(TryLockError::WouldBlock) => Err("Vault is already open in another window.".into()),
            Err(TryLockError::Error(error)) => Err(failed("The folder could not be locked", error)),
        }
    }

    fn make(path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut builder = std::fs::DirBuilder::new();
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(path)?;
        builder.create(path.join("backups"))?;
        FileCounter::create_with(&path.join("counter.txt"), CHANGES)?;
        // Last: a folder without this file is never touched again.
        let mut marker = new_file(&path.join(MARKER_FILE))?;
        marker.write_all(MARKER.as_bytes())?;
        marker.sync_all()
    }

    pub fn counter(&self) -> FileCounter {
        FileCounter::at(&self.path.join("counter.txt"))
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

    /// What opening with a fingerprint needs. It never goes into a backup.
    pub fn finger(&self) -> PathBuf {
        self.path.join("finger")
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
        let fresh = |wear: Option<_>| {
            wear.is_some_and(|w: goreecloud_vault_chamber::anchor::Wear| w.left == CHANGES)
        };
        !self.counter().wear().is_ok_and(fresh)
            || self.chamber().symlink_metadata().is_ok()
            || !self.backups().is_empty()
    }

    fn backup(&self, number: u32) -> PathBuf {
        self.path.join(format!("backups/backup-{number}.db"))
    }

    /// A backup from somewhere else, until it has been opened.
    pub fn brought(&self) -> PathBuf {
        self.path.join("brought.db")
    }

    pub fn bring(&self, from: &Path) -> io::Result<()> {
        self.forget_brought();
        let mut from = File::open(from)?;
        io::copy(&mut from, &mut new_file(&self.brought())?).map(drop)
    }

    pub fn forget_brought(&self) {
        let _ = std::fs::remove_file(self.brought());
    }

    /// It opened, so it becomes the latest of the backups.
    pub fn keep_brought(&self) -> io::Result<(u32, PathBuf)> {
        let number = self.backups().first().map_or(1, |(n, _)| n + 1);
        let to = self.backup(number);
        File::open(self.brought())?.sync_all()?;
        std::fs::rename(self.brought(), &to)?;
        sync(&self.path.join("backups"))?;
        Ok((number, to))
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

    /// Copy the chamber's file. Only while nothing has it open: closing a second
    /// handle to it would give up the lock of the first.
    pub fn back_up(&self) -> io::Result<()> {
        let number = self.backups().first().map_or(1, |(n, _)| n + 1);
        let to = self.backup(number);
        let copy = || {
            let mut out = new_file(&to)?;
            io::copy(&mut File::open(self.chamber())?, &mut out)?;
            out.sync_all()?;
            sync(&self.path.join("backups"))
        };
        copy().inspect_err(|_| {
            let _ = std::fs::remove_file(&to); // half a backup is worse than none
        })
    }

    /// Put the restored chamber in the place of the present one, which is kept
    /// beside it. At every moment one of the two is in place.
    pub fn put_restored_in_place(&self) -> io::Result<()> {
        let old = self.chamber();
        if old.symlink_metadata().is_ok() {
            let kept = |n: u32| self.path.join(format!("replaced-{n}.db"));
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
        std::fs::rename(self.restored(), &old)?;
        sync(&self.path)
    }
}
