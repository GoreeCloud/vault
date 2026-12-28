// SPDX-License-Identifier: GPL-3.0-only
//! What to do when the file is not the latest one: compare the copies, and
//! restore the one that a person chooses.

use super::words::{bad, count, explain, good, plain};
use super::codes::{codes_in, which};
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

/// One that nothing here is newer than.
pub(super) fn newest(copies: &[Copy]) -> usize {
    let is_newest = |at: &usize| {
        let save = &copies[*at].save;
        let mut others = copies.iter();
        !others.any(|other| other.save.compared_with(save) == Compared::Newer)
    };
    (0..copies.len()).find(is_newest).unwrap_or(0)
}

impl Vault {
    /// Every copy that this opens, how many others there are, and whether one of
    /// them needs another secret. With `true` they are copies of the codes.
    pub(super) fn copies_for(&self, unlock: &Unlock, codes: bool) -> (Vec<Copy>, usize, bool) {
        let own = match codes {
            true => self.folder.codes(),
            false => self.folder.chamber(),
        };
        let own = (self.device.name().to_owned(), own);
        let chamber = || which(codes);
        let backups = self.folder.backups().into_iter();
        let backups = backups.filter_map(|(number, path)| {
            let path = match codes {
                true => self.folder.codes_of(number)?,
                false => path,
            };
            Some((format!("Backup {number}"), path))
        });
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
        (found, left_out, wrong)
    }

    pub(super) fn look_at_copies(&mut self, unlock: &Unlock) {
        let (found, left_out, wrong) = self.copies_for(unlock, false);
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
        self.view.picked_copy = newest(&found);
        self.view.copies = (0..found.len())
            .map(|at| self.describe(&found, at, false))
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
                .map(|at| vault.describe(&vault.copies, at, false))
                .collect();
            vault.view.picked_copy = 0;
            vault.view.place = Place::OldFile;
            vault.restore();
            if vault.view.place == Place::Open {
                vault.bring_codes(number, unlock, recovery);
            }
        });
    }

    pub(super) fn describe(&self, copies: &[Copy], at: usize, codes: bool) -> Line {
        let Copy { name, save, .. } = &copies[at];
        let now = (self.clock)();
        let saved = match save.last_saved() {
            Some(seen) => format!("Last saved {}.", when::minute(seen.at, now)),
            None => "It does not say when it was saved.".into(),
        };
        let holds = match codes {
            true => codes_in(save.contents()),
            false => count(Places::read(save.contents()).seen(save.contents())),
        };
        let mut text = format!("{saved} {holds}.");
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

    /// Restore one of these copies, and put it in its place. Says which key opens
    /// it, and which stores it replaces.
    pub(super) fn put_back(
        &self,
        copies: &[Copy],
        at: usize,
        codes: bool,
    ) -> Result<(ChamberKey, BTreeSet<StoreId>), &'static str> {
        let Copy { path, save, .. } = &copies[at];
        let new = match codes {
            true => self.folder.restored_codes(),
            false => self.folder.restored(),
        };
        let (counter, chamber) = (self.folder.counter(), || which(codes));
        let key: ChamberKey = save.key().clone();
        let _ = std::fs::remove_file(&new); // an earlier try that was interrupted
        let unlock = Unlock::Key(&key);
        let made = restore_backup(path, &new, &unlock, counter, chamber(), save.mark());
        // What is restored takes the place of all that these copies are from.
        // Before it does, make sure that none of their files opens again. If
        // that is interrupted, the person is asked again, and nothing is lost.
        let earlier: BTreeSet<StoreId> = copies.iter().map(|copy| copy.save.store()).collect();
        let mut counter = self.folder.counter();
        let ready = made.map(drop).and_then(|()| {
            let mut stores = earlier.iter();
            stores.try_for_each(|store| retire(&mut counter, store))
        });
        if let Err(error) = ready {
            let _ = std::fs::remove_file(&new); // not in use yet
            return Err(explain(LiveError::Store(error)));
        }
        match self.folder.put_restored_in_place(codes) {
            Ok(()) => Ok((key, earlier)),
            Err(_) => Err(
                "What was restored could not be put in its place. Your copies are as they were.",
            ),
        }
    }

    pub(super) fn restore(&mut self) {
        let at = self.view.picked_copy;
        if at >= self.copies.len() {
            return;
        }
        let (key, earlier) = match self.put_back(&self.copies, at, false) {
            Ok(done) => done,
            Err(why) => {
                self.view.note = bad(why);
                return;
            }
        };
        match self.open(&Unlock::Key(&key)) {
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
