// SPDX-License-Identifier: GPL-3.0-only
//! Who has a vault on this computer. Each user is a folder with a vault of its
//! own, its own passphrase and its own recovery key.

use crate::Done;
use goreecloud_vault_records::is_label;
use std::path::{Path, PathBuf};

/// The user of this computer. This is the vault that the Linux app opens too.
pub const ME: &str = "me";

/// Where the folders of all users are.
#[derive(Clone)]
pub struct Users(PathBuf);

impl Users {
    pub fn at(data: &Path) -> Self {
        Self(data.to_owned())
    }

    pub fn here() -> Done<Self> {
        let folder = |name| {
            let path = std::env::var_os(name).map(PathBuf::from);
            path.filter(|path| path.is_absolute())
        };
        let data = folder("XDG_DATA_HOME").or_else(|| Some(folder("HOME")?.join(".local/share")));
        data.map(Self).ok_or("There is no home folder.".into())
    }

    fn others(&self) -> PathBuf {
        self.0.join("goreecloud-vault-preview-users")
    }

    pub fn folder(&self, user: &str) -> Done<PathBuf> {
        if !is_label(user) {
            return Err(
                "The name of a user has small letters, digits and single dashes, such as anna."
                    .into(),
            );
        }
        Ok(match user {
            ME => self.0.join("goreecloud-vault-preview"),
            user => self.others().join(user),
        })
    }

    pub fn list(&self) -> Vec<String> {
        let there = |path: PathBuf| path.join("chamber.db").symlink_metadata().is_ok();
        let entries = std::fs::read_dir(self.others()).into_iter().flatten();
        let names = entries.filter_map(|entry| entry.ok()?.file_name().into_string().ok());
        let mut found: Vec<_> = [ME.to_owned()]
            .into_iter()
            .chain(names)
            .filter(|name| self.folder(name).is_ok_and(there))
            .collect();
        found.sort_by_key(|name| (name != ME, name.clone()));
        found
    }

    /// Whether this is a user that can be removed. Ask before anything is done.
    pub fn can_go(&self, user: &str) -> Done<()> {
        match user {
            ME => Err("That is your own vault. It cannot be removed here.".into()),
            _ if self.list().iter().any(|name| name == user) => Ok(()),
            _ => Err(format!("There is no user called {user}.")),
        }
    }

    /// Take a user off the list. The vault is moved aside and never deleted.
    pub fn remove(&self, user: &str, now: u64) -> Done<PathBuf> {
        self.can_go(user)?;
        let from = self.folder(user)?;
        // With a name that no user can have.
        let aside = self.others().join("Removed");
        let to = aside.join(format!("{user}-{now}"));
        let moved = std::fs::create_dir_all(&aside).and_then(|()| match to.exists() {
            true => Err(std::io::ErrorKind::AlreadyExists.into()),
            false => std::fs::rename(from, &to),
        });
        match moved {
            Ok(()) => Ok(to),
            Err(error) => Err(format!("{user} was not removed: {error}.")),
        }
    }
}
