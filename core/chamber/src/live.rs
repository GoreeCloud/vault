// SPDX-License-Identifier: GPL-3.0-only
//! A chamber in use on one device.
//!
//! A change is made on a draft. Only when the whole draft has been saved does
//! it become the live state, so removing a record and retiring its names either
//! both happen or neither does. The same holds for taking in a copy from
//! another device and for changing the key.
//!
//! Nothing here authorizes a caller; that must happen before a chamber is
//! opened. Nothing here sends anything either.

use crate::anchor::{Anchor, Mark, Wear};
use crate::body::Body;
use crate::contents::{Contents, Draft, EditError};
use crate::device::Device;
pub use crate::device::{Moved, Received, Refusal};
use crate::envelope;
use crate::store::{ChamberStore, StoreError};
use crate::unlock::{ChamberKey, Passphrase, Proposal, Unlock};
use goreecloud_vault_catalog::ChamberId;
use std::path::Path;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LiveError {
    Store(StoreError),
    Edit(EditError),
    /// A copy, a passphrase or a new key was not accepted.
    Refused(Refusal),
}

impl From<StoreError> for LiveError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<EditError> for LiveError {
    fn from(error: EditError) -> Self {
        Self::Edit(error)
    }
}

impl From<Refusal> for LiveError {
    fn from(error: Refusal) -> Self {
        match error {
            Refusal::NoMemory => Self::Store(StoreError::NoMemory),
            Refusal::NoRandomness => Self::Store(StoreError::Refused),
            error => Self::Refused(error),
        }
    }
}

/// One open chamber. `contents` is always exactly what was last saved.
pub struct LiveChamber<A: Anchor> {
    store: ChamberStore<A>,
    chamber: ChamberId,
    saved: Device,
    /// Something must be asked before a copy may leave. Set even if saving that
    /// fact fails, so that nothing is sent in the meantime.
    held: bool,
}

impl<A: Anchor> LiveChamber<A> {
    /// Create an empty chamber in a new file.
    pub fn create(
        path: &Path,
        key: ChamberKey,
        anchor: A,
        chamber: ChamberId,
    ) -> Result<Self, LiveError> {
        Self::start(path, key, anchor, chamber, Body::default())
    }

    /// Start on a new device, from a copy that another one made.
    ///
    /// This proves only that whoever made the copy had its key. Whether it is
    /// recent, and whether this device should have it, are for others to check.
    pub fn join(
        path: &Path,
        copy: &[u8],
        unlock: &Unlock,
        anchor: A,
        chamber: ChamberId,
    ) -> Result<Self, LiveError> {
        let (header, key, body) = envelope::open(unlock, copy).map_err(StoreError::from)?;
        if header.chamber != chamber {
            return Err(Refusal::WrongChamber.into());
        }
        if !body.is_settled() {
            return Err(Refusal::Altered.into());
        }
        Self::start(path, key, anchor, chamber, body)
    }

    fn start(
        path: &Path,
        key: ChamberKey,
        anchor: A,
        chamber: ChamberId,
        body: Body,
    ) -> Result<Self, LiveError> {
        let store = ChamberStore::create(path, key.clone(), anchor, chamber, &body)?;
        let saved = Device { key, body };
        Ok(Self {
            store,
            chamber,
            saved,
            held: false,
        })
    }

    pub fn open(
        path: &Path,
        unlock: &Unlock,
        anchor: A,
        chamber: ChamberId,
    ) -> Result<Self, LiveError> {
        let (store, body) = ChamberStore::open(path, unlock, anchor, chamber)?;
        let key = store.key().clone();
        Ok(Self {
            store,
            chamber,
            saved: Device { key, body },
            held: false,
        })
    }

    /// The saved state, with a question that could not be saved so far.
    fn present(&self) -> Device {
        let mut present = self.saved.clone();
        present.body.asking |= self.held;
        present
    }

    /// Save the next state, unless it is the present one: a copy without news
    /// must not wear out the counter.
    fn commit(&mut self, next: Device) -> Result<(), LiveError> {
        self.held |= !next.body.is_settled();
        if next.key.label != self.saved.key.label || next.body != self.saved.body {
            self.store.save_with_key(&next.body, next.key.clone())?;
        }
        self.held = false;
        self.saved = next;
        Ok(())
    }

    /// Make any number of edits and save them together.
    ///
    /// If an edit is refused, nothing is saved. If saving is refused, the live
    /// state stays as it was; after an uncertain save, reopen the chamber to
    /// learn whether the change landed.
    pub fn change<T>(
        &mut self,
        edit: impl FnOnce(&mut Draft) -> Result<T, EditError>,
    ) -> Result<T, LiveError> {
        let mut next = self.present();
        let (contents, outcome) = next.body.contents.edit(edit)?;
        next.body.contents = contents;
        self.commit(next)?;
        Ok(outcome)
    }

    /// The copy for other devices: the current save as it is stored. `None`
    /// while a newer key may exist, because a lost device could read it.
    pub fn copy(&self) -> Result<Option<Vec<u8>>, LiveError> {
        match self.saved.body.is_settled() && !self.held {
            true => Ok(Some(self.store.sealed()?)),
            false => Ok(None),
        }
    }

    /// Take in a copy that another device made. A refusal changes nothing.
    pub fn receive(&mut self, copy: &[u8]) -> Result<Received, LiveError> {
        let (next, received) = self.present().receive(copy, self.chamber)?;
        self.commit(next)?;
        Ok(received)
    }

    /// Take in many copies with a single save, so that a counter that wears out
    /// is not worn by the number of devices. Each copy has its own answer, and a
    /// refused one changes nothing.
    pub fn receive_all(
        &mut self,
        copies: &[Vec<u8>],
    ) -> Result<Vec<Result<Received, Refusal>>, LiveError> {
        let mut next = self.present();
        let mut answers = Vec::with_capacity(copies.len());
        for copy in copies {
            answers.push(match next.receive(copy, self.chamber) {
                Ok((state, received)) => {
                    next = state;
                    Ok(received)
                }
                Err(refusal) => Err(refusal),
            });
        }
        self.commit(next)?;
        Ok(answers)
    }

    /// The person says that nobody changed the passphrase.
    pub fn nobody_changed_it(&mut self) -> Result<(), LiveError> {
        self.commit(self.saved.nobody_changed_it())
    }

    /// Move to a key made on another device, with its passphrase. Changes that
    /// were waiting here come along. A refusal changes nothing.
    pub fn move_to(&mut self, copy: &[u8], passphrase: &Passphrase) -> Result<Moved, LiveError> {
        let (next, moved) = self.saved.move_to(copy, self.chamber, passphrase)?;
        self.commit(next)?;
        Ok(moved)
    }

    /// Prepare a new passphrase and recovery key, for [`Self::change_key`] or,
    /// with `loss`, for [`Self::report_loss`]. No earlier passphrase of this
    /// chamber is accepted. Checking that takes longer with every one there was.
    pub fn propose(&self, passphrase: &Passphrase, loss: bool) -> Result<Proposal, LiveError> {
        Ok(self.saved.propose(passphrase, loss)?)
    }

    /// Change the passphrase and the recovery key together. The earlier ones stop
    /// opening this chamber, but still open copies and backups made before.
    pub fn change_key(&mut self, key: ChamberKey) -> Result<(), LiveError> {
        self.commit(self.saved.change_key(key)?)
    }

    /// Shut out a lost device: change the key, mark everything it may have, and
    /// believe nothing more that was made with the earlier keys. The thief may
    /// already have removed or replaced things. `backup` is an earlier state of
    /// this chamber, and everything in it comes back.
    pub fn report_loss(
        &mut self,
        key: ChamberKey,
        backup: Option<&Contents>,
    ) -> Result<(), LiveError> {
        self.commit(self.saved.report_loss(key, backup)?)
    }

    /// Keep a copy to reopen the chamber without asking for the passphrase.
    pub fn key(&self) -> &ChamberKey {
        self.store.key()
    }

    pub fn contents(&self) -> &Contents {
        &self.saved.body.contents
    }

    pub fn mark(&self) -> Mark {
        self.store.mark()
    }

    /// How much use the counter has left, or `None` if it does not wear out.
    /// Check it after opening and after each change, and tell the person.
    pub fn wear(&self) -> Option<Wear> {
        self.store.wear()
    }
}
