// SPDX-License-Identifier: GPL-3.0-only
//! Folders, favorites and hidden items.

use super::words::{bad, explain, good, record_problem};
use super::{Finger, Vault};
use goreecloud_vault_catalog::RecordKind;
use goreecloud_vault_chamber::contents::{Draft, EditError, ItemId};
use goreecloud_vault_chamber::live::LiveError;
use goreecloud_vault_chamber::quick::DeviceSecret;
use goreecloud_vault_chamber::store::StoreError;
use goreecloud_vault_chamber::unlock::{Passphrase, UnlockError};
use goreecloud_vault_records::places::Place;

/// Another device may have done the same already. Then that is what was wanted.
pub(super) fn unless(same: EditError, done: Result<(), EditError>) -> Result<(), EditError> {
    match done {
        Err(error) if error == same => Ok(()),
        done => done,
    }
}

impl Vault {
    pub(super) fn sort<T>(
        &mut self,
        edit: impl FnOnce(&mut Draft) -> Result<T, EditError>,
    ) -> bool {
        let Some(live) = &mut self.live else {
            return false;
        };
        match live.change(edit) {
            Ok(_) => {
                self.backed_up = false;
                self.list();
                true
            }
            Err(error) => {
                self.failed(error);
                false
            }
        }
    }

    pub(super) fn put(&mut self, item: ItemId, place: Place, on: bool) -> bool {
        self.put_all(&[item], place, on)
    }

    /// Into the one place of this kind, or out of all of them. This is one change,
    /// because a counter allows only so many.
    pub(super) fn put_all(&mut self, items: &[ItemId], place: Place, on: bool) -> bool {
        if items.is_empty() {
            return true;
        }
        let there: Vec<_> = self.places.all(place).iter().map(|(id, _)| *id).collect();
        let Ok(new) = place.record(place.name(), (self.clock)()) else {
            return false;
        };
        self.sort(|draft| {
            if on {
                let place = match there.first() {
                    Some(&place) => place,
                    None => draft.add_record(RecordKind::CustomRecord, new.to_bytes())?,
                };
                let mut items = items.iter();
                return items.try_for_each(|&item| {
                    unless(EditError::AlreadyLinked, draft.link(place, item))
                });
            }
            let mut links = there
                .iter()
                .flat_map(|&place| items.iter().map(move |&item| (place, item)));
            links.try_for_each(|(place, item)| {
                unless(EditError::NotLinked, draft.unlink(place, item))
            })
        })
    }

    pub(super) fn favorite(&mut self, on: bool) {
        let Some(item) = self.picked_item() else {
            return;
        };
        if self.put(item, Place::Favorites, on) {
            self.view.note = good(match on {
                true => "It is a favorite now.",
                false => "It is no favorite any more.",
            });
            self.warn();
        }
    }

    pub(super) fn hide(&mut self, on: bool) {
        let Some(item) = self.picked_item() else {
            return;
        };
        if self.put(item, Place::Hidden, on) {
            self.view.password = None;
            self.view.part = None;
            self.view.note = good(match on {
                true => "Hidden. You find it only under Hidden Items.",
                false => "It is back on the lists.",
            });
            self.warn();
        }
    }

    fn folder(&self, id: u32) -> Option<ItemId> {
        let known = self.view.folders.iter().any(|(folder, _)| *folder == id);
        self.numbers.get(id as usize).copied().filter(|_| known)
    }

    pub(super) fn put_into(&mut self, folder: u32, on: bool) {
        let (Some(item), Some(folder)) = (self.picked_item(), self.folder(folder)) else {
            return;
        };
        let done = self.sort(|draft| match on {
            true => unless(EditError::AlreadyLinked, draft.link(folder, item)),
            false => unless(EditError::NotLinked, draft.unlink(folder, item)),
        });
        if done {
            self.warn();
        }
    }

    /// The bytes of a folder with this name, or a note that says what is wrong.
    fn folder_bytes(
        &mut self,
        name: &str,
        but: Option<ItemId>,
    ) -> Option<zeroize::Zeroizing<Vec<u8>>> {
        let name = name.trim();
        let same = |(id, other): &(ItemId, &str)| {
            Some(*id) != but && other.to_lowercase() == name.to_lowercase()
        };
        if self.places.all(Place::Folder).iter().any(same) {
            self.view.note = bad("There is a folder with that name already.");
            return None;
        }
        match Place::Folder.record(name, (self.clock)()) {
            Ok(folder) => Some(folder.to_bytes()),
            Err(why) => {
                self.view.note = bad(record_problem(&why, str::to_owned));
                None
            }
        }
    }

    pub(super) fn new_folder(&mut self, name: &str) {
        let Some(bytes) = self.folder_bytes(name, None) else {
            return;
        };
        if self.sort(|draft| draft.add_record(RecordKind::CustomRecord, bytes)) {
            self.view.note = good("The folder is made.");
            self.warn();
        }
    }

    pub(super) fn rename_folder(&mut self, folder: u32, name: &str) {
        let Some(folder) = self.folder(folder) else {
            return;
        };
        let Some(bytes) = self.folder_bytes(name, Some(folder)) else {
            return;
        };
        if self.sort(|draft| draft.replace_payload(folder, bytes)) {
            self.view.note = good("Saved.");
            self.warn();
        }
    }

    pub(super) fn remove_folder(&mut self, folder: u32) {
        let Some(folder) = self.folder(folder) else {
            return;
        };
        if self.sort(|draft| draft.retire_record(folder)) {
            self.view.note = good("The folder is gone. What was in it is still there.");
            self.warn();
        }
    }

    // The hidden ones.

    pub(super) fn cover(&mut self) {
        if std::mem::take(&mut self.revealed) {
            self.view.password = None;
            self.view.part = None;
            self.list();
        }
    }

    /// Whoever holds an open vault is not always its owner.
    pub(super) fn reveal(&mut self, phrase: &str) {
        let Some(live) = &self.live else {
            return;
        };
        let known = Passphrase::new(phrase).map_or(Ok(false), |p| live.key().opens_with(&p));
        match known {
            Ok(true) => {
                self.revealed = true;
                self.list();
            }
            Ok(false) => self.view.note = bad("That passphrase does not open the vault."),
            Err(error) => {
                self.view.note = bad(explain(LiveError::Store(match error {
                    UnlockError::NoMemory => StoreError::NoMemory,
                    _ => StoreError::Refused,
                })));
            }
        }
    }

    pub(super) fn reveal_with_finger(&mut self, secret: &[u8]) {
        let (Some(live), Some(stored)) = (&self.live, &self.finger) else {
            return;
        };
        let ready = matches!(self.finger_now(), Finger::Ready(_));
        let secret = DeviceSecret::from_bytes(secret).filter(|_| ready);
        let fits = secret.is_some_and(|s| live.key().opens_with_device(&stored.lock, &s));
        if fits {
            self.revealed = true;
            self.list();
        } else {
            self.view.note = bad("This time Vault needs the passphrase.");
        }
    }
}
