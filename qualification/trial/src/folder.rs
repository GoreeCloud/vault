// SPDX-License-Identifier: GPL-3.0-only
//! One trial folder: a chamber, its test counter and its backups.

use crate::counter::FileCounter;
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const MARKER_FILE: &str = "TEST-ONLY.txt";
const MARKER: &str = "Made by vault-trial, for trying Vault with made-up data.\n\
    Nothing here is protected from someone who can change these files.\n\
    Do not keep real passwords here.\n";

/// Held for as long as the folder is in use.
pub struct Folder {
    path: PathBuf,
    _lock: File,
}

fn failed(what: &str, error: &io::Error) -> String {
    format!("{what}: {error}")
}

/// Create a file that must not exist yet, readable by its owner only.
fn new_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

/// Copy to a new file. Only for files that nothing has open.
pub fn copy_new(from: &Path, to: &Path) -> io::Result<()> {
    let mut out = new_file(to)?;
    io::copy(&mut File::open(from)?, &mut out)?;
    out.sync_all()
}

impl Folder {
    /// Make a new folder. Refused if anything is already there.
    pub fn create(path: &Path) -> Result<Self, String> {
        let make = || -> io::Result<()> {
            let mut builder = std::fs::DirBuilder::new();
            #[cfg(unix)]
            std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
            builder.create(path)?;
            builder.create(path.join("backups"))?;
            FileCounter::create(&path.join("counter.txt"))?;
            // Last: a folder without this file is never touched again.
            new_file(&path.join(MARKER_FILE))?.write_all(MARKER.as_bytes())
        };
        make().map_err(|error| failed("The folder could not be made", &error))?;
        Self::open(path)
    }

    /// Use a folder made by this tool, and no other.
    pub fn open(path: &Path) -> Result<Self, String> {
        if !std::fs::read(path.join(MARKER_FILE)).is_ok_and(|found| found == MARKER.as_bytes()) {
            return Err("That is not a folder made by this tool. Nothing was touched.".into());
        }
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(path.join("lock"))
            .map_err(|error| failed("The folder could not be opened", &error))?;
        match lock.try_lock() {
            Ok(()) => Ok(Self {
                path: path.to_owned(),
                _lock: lock,
            }),
            Err(TryLockError::WouldBlock) => {
                Err("Another vault-trial is using that folder.".into())
            }
            Err(TryLockError::Error(error)) => {
                Err(failed("The folder could not be locked", &error))
            }
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn chamber(&self) -> PathBuf {
        self.path.join("chamber.db")
    }

    pub fn counter(&self) -> PathBuf {
        self.path.join("counter.txt")
    }

    pub fn backup(&self, number: u32) -> PathBuf {
        self.path
            .join("backups")
            .join(format!("backup-{number}.db"))
    }

    /// Numbers of the backups, oldest first.
    pub fn backups(&self) -> Vec<u32> {
        (1..).take_while(|&n| self.backup(n).exists()).collect()
    }

    /// The first unused `<folder>-restored-<number>` beside this one.
    pub fn beside(&self) -> PathBuf {
        let name = self.path.file_name().unwrap_or_default().to_string_lossy();
        (1..)
            .map(|n| self.path.with_file_name(format!("{name}-restored-{n}")))
            .find(|path| path.symlink_metadata().is_err())
            .expect("some number is unused")
    }
}
