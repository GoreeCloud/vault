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

use crate::anchor::{Anchor, Mark, StoreId, Wear};
use crate::body::Body;
use crate::contents::{Contents, Draft, EditError};
use crate::device::Device;
pub use crate::device::{Moved, Received, Refusal};
use crate::envelope;
use crate::roster::{DeviceName, Seen};
use crate::store::{ChamberStore, Next, StoreError};
use crate::unlock::{ChamberKey, Passphrase, Proposal, RecoveryKey, Unlock};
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

/// Seconds since 1970, as far as this device knows.
pub type Clock = Box<dyn Fn() -> u64 + Send>;

/// A change of the key that is written and does not count yet.
pub struct NextKey {
    next: Device,
    saved: Next,
}

/// One open chamber. `contents` is always exactly what was last saved.
pub struct LiveChamber<A: Anchor> {
    store: ChamberStore<A>,
    chamber: ChamberId,
    saved: Device,
    /// Something must be asked before a copy may leave. Set even if saving that
    /// fact fails, so that nothing is sent in the meantime.
    held: bool,
    me: Option<(DeviceName, Clock)>,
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
            me: None,
        })
    }

    pub fn open(
        path: &Path,
        unlock: &Unlock,
        anchor: A,
        chamber: ChamberId,
    ) -> Result<Self, LiveError> {
        Self::open_as(path, unlock, anchor, chamber, false)
    }

    /// Open a chamber whose secrets change together with those of another one,
    /// which changes first: see [`Self::prepare_key`]. If this device stopped
    /// between the two, `unlock` opens the other one already, but here only the
    /// key that was prepared. Then this makes it the current one, as if nothing
    /// had come in between. A secret that opens the current save changes nothing.
    pub fn open_and_finish(
        path: &Path,
        unlock: &Unlock,
        anchor: A,
        chamber: ChamberId,
    ) -> Result<Self, LiveError> {
        Self::open_as(path, unlock, anchor, chamber, true)
    }

    fn open_as(
        path: &Path,
        unlock: &Unlock,
        anchor: A,
        chamber: ChamberId,
        finish: bool,
    ) -> Result<Self, LiveError> {
        let (store, body) = ChamberStore::open_as(path, unlock, anchor, chamber, finish)?;
        let key = store.key().clone();
        Ok(Self {
            store,
            chamber,
            saved: Device { key, body },
            held: false,
            me: None,
        })
    }

    /// Say which device this is, right after creating, joining or opening. From
    /// then on its own saves tell the other devices its name and when they were
    /// made. Without it this device is missing from the list. Saves nothing yet.
    pub fn identify(&mut self, name: DeviceName, clock: Clock) {
        self.me = Some((name, clock));
    }

    /// The next state as a save of this device's own.
    fn signed(&self, mut next: Device) -> Device {
        if let Some((name, clock)) = &self.me {
            next.sign(self.store.store_id(), name.clone(), clock());
        }
        next
    }

    /// Tell the others that this device is still in use, if its last word is
    /// older than `after` seconds. Call it before sending a copy: a device that
    /// only reads would otherwise look as if its copies did not arrive.
    ///
    /// Costs one change of the counter, here and on every device that takes it
    /// in. Once a day is enough. Returns whether it saved.
    pub fn sign_of_life(&mut self, after: u64) -> Result<bool, LiveError> {
        let Some((name, clock)) = &self.me else {
            return Ok(false);
        };
        let (now, key) = (clock(), self.saved.key.label);
        let entry = self.saved.body.devices.0.get(&self.store.store_id());
        // A time in the future was written while the clock was wrong.
        let recent = entry.is_some_and(|e| {
            let age = now.checked_sub(e.at);
            !e.gone && e.name == *name && e.key == key && age.is_some_and(|age| age < after)
        });
        if !recent {
            self.commit(self.signed(self.present()))?;
        }
        Ok(!recent)
    }

    /// Every device that shares this chamber, as far as is known here.
    pub fn devices(&self) -> Vec<Seen> {
        let Device { key, body } = &self.saved;
        body.devices.seen(&self.store.store_id(), &key.label)
    }

    /// Take a device off the list, for one that is no longer used. This does not
    /// shut it out: it returns when it saves again.
    pub fn forget_device(&mut self, store: &StoreId) -> Result<(), LiveError> {
        let mut next = self.present();
        if *store == self.store.store_id() || !next.body.devices.forget(store) {
            return Err(EditError::UnknownDevice.into());
        }
        self.commit(self.signed(next))
    }

    /// Say that this chamber was restored and takes the place of `store`, which
    /// no counter knows any more. Otherwise the devices would list this one
    /// twice. Call it after [`Self::identify`]; without a name it does nothing.
    pub fn take_place_of(&mut self, store: StoreId) -> Result<(), LiveError> {
        if store == self.store.store_id() {
            return Err(EditError::UnknownDevice.into());
        }
        let Some((name, _)) = &self.me else {
            return Ok(());
        };
        let mut next = self.present();
        let key = next.key.label;
        next.body.devices.replace(store, name.clone(), key);
        self.commit(self.signed(next))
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
        self.commit(self.signed(next))?;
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
        self.commit(self.signed(next))?;
        Ok(moved)
    }

    /// Prepare a new passphrase and recovery key, for [`Self::change_key`] or,
    /// with `loss`, for [`Self::report_loss`]. No earlier passphrase of this
    /// chamber is accepted. Checking that takes longer with every one there was.
    pub fn propose(&self, passphrase: &Passphrase, loss: bool) -> Result<Proposal, LiveError> {
        Ok(self.saved.propose(passphrase, loss)?)
    }

    /// The same for a chamber that keeps the secrets of another one. `other` is
    /// what was proposed for that one, with this passphrase.
    pub fn propose_beside(
        &self,
        passphrase: &Passphrase,
        other: &Proposal,
    ) -> Result<Proposal, LiveError> {
        Ok(self.saved.propose_beside(passphrase, other)?)
    }

    /// A key for a new chamber beside this one, with the secrets that this one
    /// has. `None` unless both of them open it. Slow: four times as slow as
    /// opening it.
    pub fn key_beside(
        &self,
        passphrase: &Passphrase,
        recovery: &RecoveryKey,
    ) -> Result<Option<ChamberKey>, LiveError> {
        let key = self.store.key().beside(passphrase, recovery);
        Ok(key.map_err(Refusal::from)?)
    }

    /// Write a change of the key without letting it count yet. To change two
    /// chambers together: prepare here, change the other one, then
    /// [`Self::finish_key`]. If the device stops in between, opening with
    /// [`Self::open_and_finish`] does the rest. Any other change here makes the
    /// prepared one worthless.
    pub fn prepare_key(&mut self, key: ChamberKey) -> Result<NextKey, LiveError> {
        let next = self.signed(self.saved.change_key(key)?);
        let saved = self.store.prepare(&next.body, next.key.clone())?;
        Ok(NextKey { next, saved })
    }

    pub fn finish_key(&mut self, NextKey { next, saved }: NextKey) -> Result<(), LiveError> {
        self.store.switch(saved)?;
        self.held = false;
        self.saved = next;
        Ok(())
    }

    /// The other one did not change, so this one does not either.
    pub fn forget_key(&mut self, _: NextKey) {
        self.store.forget_next();
    }

    /// Change the passphrase and the recovery key together. The earlier ones stop
    /// opening this chamber, but still open copies and backups made before.
    pub fn change_key(&mut self, key: ChamberKey) -> Result<(), LiveError> {
        self.commit(self.signed(self.saved.change_key(key)?))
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
        self.commit(self.signed(self.saved.report_loss(key, backup)?))
    }

    /// Whether this is the passphrase of the open chamber, to ask a person once
    /// more who they are. As slow as opening it.
    pub fn opens_with(&self, passphrase: &Passphrase) -> Result<bool, LiveError> {
        let lock = self.store.key().locks.passphrase();
        Ok(lock.opens_with(passphrase).map_err(Refusal::from)?)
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
    pub fn wear(&self) -> Result<Option<Wear>, LiveError> {
        Ok(self.store.wear()?)
    }
}
