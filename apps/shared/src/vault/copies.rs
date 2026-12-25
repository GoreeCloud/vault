// SPDX-License-Identifier: GPL-3.0-only
//! What to do when the file is not the latest one: compare the copies, and
//! restore the one that a person chooses.

use super::words::{bad, count, explain, good, plain};
use super::{Copy, Line, Place, Vault, chamber};
use crate::places::Places;
use crate::when;
use goreecloud_vault_chamber::anchor::StoreId;
use goreecloud_vault_chamber::live::LiveError;
use goreecloud_vault_chamber::review::{Compared, Replaced};
use goreecloud_vault_chamber::store::{StoreError, restore_backup, retire, review_backup};
use goreecloud_vault_chamber::unlock::{ChamberKey, Unlock};
use std::collections::BTreeSet;
use std::path::Path;

/// The name of a copy inside a sentence.
fn called(copy: &Copy) -> String {
    copy.name.replace("This ", "this ")
}

impl Vault {
    pub(super) fn look_at_copies(&mut self, unlock: &Unlock) {
        let own = (self.device.name().to_owned(), self.folder.chamber());
        let backups = self.folder.backups().into_iter();
        let backups = backups.map(|(number, path)| (format!("Backup {number}"), path));
        let mut found: Vec<Copy> = Vec::new();
        let (mut left_out, mut wrong) = (0, false);
        for (name, path) in [own].into_iter().chain(backups) {
            if !path.exists() {
                continue;
            }
            // Checking a passphrase is slow on purpose, so use what it gave.
            let known = found.iter().find_map(|copy| {
                let known = Unlock::Key(copy.save.key());
                review_backup(&path, &known, chamber()).ok()
            });
            match known.map_or_else(|| review_backup(&path, unlock, chamber()), Ok) {
                Ok(saves) => found.extend(saves.into_iter().map(|save| Copy {
                    name: name.clone(),
                    path: path.clone(),
                    save,
                })),
                Err(error) => {
                    left_out += 1;
                    wrong |= error == StoreError::Unreadable;
                }
            }
        }
        if found.is_empty() {
            self.view.note = bad(match (left_out, wrong) {
                (0, _) => "The vault's file is gone, and there is no backup of it.",
                (_, true) => {
                    "This file is not your latest save, and that opens none of the copies."
                }
                (_, false) => "This file is not your latest save, and no copy could be opened.",
            });
            return;
        }
        // Start with one that nothing here is newer than.
        let newest = |at: &usize| {
            let save = &found[*at].save;
            !found
                .iter()
                .any(|other| other.save.compared_with(save) == Compared::Newer)
        };
        self.view.picked_copy = (0..found.len()).find(newest).unwrap_or(0);
        self.view.copies = (0..found.len())
            .map(|at| self.describe(&found, at))
            .collect();
        if left_out > 0 {
            self.view.note =
                plain("Another copy needs a different passphrase, and it may be newer.");
        }
        self.copies = found;
        self.view.place = Place::OldFile;
    }

    /// A new phone has no vault yet, but the person has a backup of one.
    pub(super) fn bring(&mut self, from: &Path) {
        if self.folder.bring(from).is_err() {
            self.view.note = bad("The file could not be read. Nothing was changed.");
            return;
        }
        self.view.step = 0;
        self.view.place = Place::Locked;
        self.view.brought = true;
    }

    pub(super) fn forget_brought(&mut self) {
        self.folder.forget_brought();
        self.view.place = Place::SettingUp;
        self.view.step = 1;
        self.view.brought = false;
    }

    pub(super) fn open_brought(&mut self, secret: &str, recovery: bool) {
        self.with_secret(secret, recovery, |vault, unlock, wrong| {
            let saves = match review_backup(&vault.folder.brought(), unlock, chamber()) {
                Ok(saves) => saves,
                Err(StoreError::Unreadable) => {
                    vault.view.note = bad(format!("{wrong} It may also not be a backup of Vault."));
                    return;
                }
                Err(error) => {
                    vault.view.note = bad(explain(LiveError::Store(error)));
                    return;
                }
            };
            let Ok((number, path)) = vault.folder.keep_brought() else {
                vault.view.note = bad("The file could not be kept. Nothing was changed.");
                return;
            };
            // From here on it is one of the backups, and restored like any other.
            vault.view.brought = false;
            let copies = saves.into_iter().map(|save| Copy {
                name: format!("Backup {number}"),
                path: path.clone(),
                save,
            });
            vault.copies = copies.collect(); // the newest is the first
            vault.view.copies = (0..vault.copies.len())
                .map(|at| vault.describe(&vault.copies, at))
                .collect();
            vault.view.picked_copy = 0;
            vault.view.place = Place::OldFile;
            vault.restore();
            if vault.view.place == Place::Open {
                vault.view.note = good("Your vault is back.");
            }
        });
    }

    pub(super) fn describe(&self, copies: &[Copy], at: usize) -> Line {
        let Copy { name, save, .. } = &copies[at];
        let now = (self.clock)();
        let saved = match save.last_saved() {
            Some(seen) => format!("Last saved {}.", when::minute(seen.at, now)),
            None => "It does not say when it was saved.".into(),
        };
        let mut text = format!(
            "{saved} {}.",
            count(Places::read(save.contents()).seen(save.contents()))
        );
        let others = || copies.iter().enumerate().filter(|(other, _)| *other != at);
        let lost =
            |(_, other): (_, &Copy)| save.replaced_in(&other.save) == Some(Replaced::LostDevice);
        if others().any(lost) {
            text += " From before you reported a lost device: that device can open it.";
        }
        let how = |want| {
            let mut found =
                others().filter(move |(_, other)| save.compared_with(&other.save) == want);
            found.next().map(|(_, other)| other)
        };
        if let Some(other) = how(Compared::Older) {
            text += &format!(" {} has all of it, and more.", other.name);
        } else if let Some(other) = how(Compared::Each) {
            text += &format!(
                " {} differs: each has something that the other lacks.",
                other.name
            );
        } else if let Some(other) = how(Compared::Newer) {
            text += &format!(" Has everything from {}, and more.", called(other));
        } else if let Some(other) = how(Compared::Same) {
            text += &format!(" The same as {}.", called(other));
        }
        Line {
            title: name.clone(),
            text,
        }
    }

    pub(super) fn restore(&mut self) {
        let at = self.view.picked_copy;
        let Some(Copy { path, save, .. }) = self.copies.get(at) else {
            return;
        };
        let (new, counter) = (self.folder.restored(), self.folder.counter());
        let key: ChamberKey = save.key().clone();
        let _ = std::fs::remove_file(&new); // an earlier try that was interrupted
        let unlock = Unlock::Key(&key);
        let made = restore_backup(path, &new, &unlock, counter, chamber(), save.mark());
        // The restored vault takes the place of all that these copies are from.
        // Before it does, make sure that none of their files opens again. If
        // that is interrupted, the person is asked again, and nothing is lost.
        let earlier: BTreeSet<StoreId> = self.copies.iter().map(|copy| copy.save.store()).collect();
        let mut counter = self.folder.counter();
        let ready = made.map(drop).and_then(|()| {
            let mut stores = earlier.iter();
            stores.try_for_each(|store| retire(&mut counter, store))
        });
        if let Err(error) = ready {
            let _ = std::fs::remove_file(&new); // not in use yet
            self.view.note = bad(explain(LiveError::Store(error)));
            return;
        }
        if self.folder.put_restored_in_place().is_err() {
            self.view.note = bad(
                "The restored vault could not be put in its place. Your copies are as they were.",
            );
            return;
        }
        match self.open(&unlock) {
            Ok(()) => {
                // Otherwise this device would be on the list of devices twice.
                let named = self.live.as_mut().map_or(Ok(()), |live| {
                    let mut stores = earlier.into_iter();
                    stores.try_for_each(|store| live.take_place_of(store))
                });
                match named {
                    Ok(()) => {
                        self.view.note = good("Restored. The earlier file is kept beside it.")
                    }
                    Err(error) => self.failed(error),
                }
            }
            Err(error) => {
                self.lock();
                self.view.note = bad(explain(error));
            }
        }
    }
}
