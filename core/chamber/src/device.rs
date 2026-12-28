// SPDX-License-Identifier: GPL-3.0-only
//! What a device does with copies from other devices, and how a chamber's key is
//! changed on all of them, also to shut out one that was lost.
//!
//! These are the rules only. Every function returns the next state, which
//! counts once it was saved. See `docs/SHARED-CHAMBERS.md`.

use crate::anchor::StoreId;
use crate::body::{Body, Other};
use crate::contents::{Contents, Contradiction, NoRandomness};
use crate::envelope::{self, EnvelopeError, Header};
use crate::roster::DeviceName;
use crate::unlock::{
    ChamberKey, Ended, EndedKey, KeyLabel, Lock, Passphrase, Proposal, Unlock, UnlockError,
};
use goreecloud_vault_catalog::ChamberId;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Received {
    Combined,
    /// Sealed under a key this device does not know. Ask whether the passphrase
    /// was changed. Nothing is sent until that is settled.
    AskForNewPassphrase,
    /// Sealed under the other of two current keys. A new passphrase must still
    /// be chosen, and this copy was not taken in.
    ChooseAgain,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Moved {
    Done,
    /// The passphrase was changed on two devices at once. Everything was
    /// combined, but a new passphrase must be chosen before anything is sent.
    ChooseAgain,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    /// Damaged, or not made with the key that it names.
    Unreadable,
    WrongChamber,
    /// Sealed under a key that was replaced. A lost device can still make these.
    EndedKey,
    /// The passphrase does not open it.
    WrongPassphrase,
    /// It belongs to a present or an ended key of this chamber. Whoever found a
    /// lost device may know it, so it proves nothing.
    OldPassphrase,
    /// It claims something else about this key than what is already known, or it
    /// was never meant to be sent.
    Altered,
    /// It disagrees about what one save wrote.
    Contradiction,
    /// The new key was made before something changed here. Make another.
    Outdated,
    NoMemory,
    NoRandomness,
}

impl From<EnvelopeError> for Refusal {
    fn from(error: EnvelopeError) -> Self {
        match error {
            EnvelopeError::Unreadable | EnvelopeError::InvalidBody => Self::Unreadable,
            EnvelopeError::NoMemory => Self::NoMemory,
            EnvelopeError::NoRandomness => Self::NoRandomness,
        }
    }
}

impl From<UnlockError> for Refusal {
    fn from(error: UnlockError) -> Self {
        match error {
            UnlockError::Wrong => Self::Unreadable,
            UnlockError::NoMemory => Self::NoMemory,
            UnlockError::NoRandomness => Self::NoRandomness,
        }
    }
}

impl From<Contradiction> for Refusal {
    fn from(Contradiction: Contradiction) -> Self {
        Self::Contradiction
    }
}

impl From<NoRandomness> for Refusal {
    fn from(NoRandomness: NoRandomness) -> Self {
        Self::NoRandomness
    }
}

fn lost(ended: &Ended) -> BTreeSet<&KeyLabel> {
    let lost = ended.iter().filter(|(_, key)| key.lost);
    lost.map(|(label, _)| label).collect()
}

/// The key and everything it seals, on one device.
#[derive(Clone)]
pub(crate) struct Device {
    pub key: ChamberKey,
    pub body: Body,
}

impl Device {
    /// Every current key that is known here, with what it ends.
    fn current(&self) -> impl Iterator<Item = (KeyLabel, Lock, &Ended)> {
        let others = self.body.others.iter();
        let others = others.map(|(label, other)| (*label, other.lock, &other.ended));
        others.chain([(self.key.label, self.key.locks.passphrase(), &self.key.ended)])
    }

    fn ends(&self, label: &KeyLabel) -> bool {
        self.current()
            .any(|(_, _, ended)| ended.contains_key(label))
    }

    /// Tries the lock of every key this chamber had, so it takes a while.
    fn is_old(&self, passphrase: &Passphrase) -> Result<bool, UnlockError> {
        for (_, lock, ended) in self.current() {
            for lock in ended.values().map(|key| key.lock).chain([lock]) {
                if lock.opens_with(passphrase)? {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Take in a copy that another device made.
    pub fn receive(&self, copy: &[u8], chamber: ChamberId) -> Result<(Self, Received), Refusal> {
        let header = header(copy, chamber)?;
        let mut next = self.clone();
        if self.ends(&header.key) {
            return Err(Refusal::EndedKey);
        }
        if self.body.others.contains_key(&header.key) {
            return Ok((next, Received::ChooseAgain));
        }
        if header.key != self.key.label {
            next.body.asking = true;
            return Ok((next, Received::AskForNewPassphrase));
        }
        let (_, key, theirs) = envelope::open(&Unlock::Key(&self.key), copy)?;
        if !key.agrees_with(&self.key) || !theirs.is_settled() {
            return Err(Refusal::Altered);
        }
        next.body.contents = self.body.contents.combine(&theirs.contents)?;
        next.body.devices = self.body.devices.combine(&theirs.devices);
        Ok((next, Received::Combined))
    }

    /// The person says that nobody changed the passphrase.
    pub fn nobody_changed_it(&self) -> Self {
        let mut next = self.clone();
        next.body.asking = false;
        next
    }

    /// Move to a key made on another device, with its passphrase. Changes that
    /// were waiting here come along.
    pub fn move_to(
        &self,
        copy: &[u8],
        chamber: ChamberId,
        passphrase: &Passphrase,
    ) -> Result<(Self, Moved), Refusal> {
        let header = header(copy, chamber)?;
        if header.key == self.key.label || self.ends(&header.key) {
            return Err(Refusal::EndedKey);
        }
        if self.is_old(passphrase)? {
            return Err(Refusal::OldPassphrase);
        }
        let opened = envelope::open(&Unlock::Passphrase(passphrase), copy);
        let (_, key, theirs) = opened.map_err(|error| match error {
            EnvelopeError::Unreadable => Refusal::WrongPassphrase,
            other => other.into(),
        })?;
        if !theirs.is_settled() {
            return Err(Refusal::Altered);
        }
        let (here, there) = (&self.body.devices, &theirs.devices);
        let (mine, theirs) = (&self.body.contents, &theirs.contents);
        let (my_lost, their_lost) = (lost(&self.key.ended), lost(&key.ended));
        let follows = key.ended.contains_key(&self.key.label);
        let (contents, devices) = if !follows && !my_lost.is_empty() && !their_lost.is_empty() {
            // Both sides reported a loss without knowing of each other. The
            // thief may have changed either one before its report.
            (mine.keep_both(theirs)?, here.combine(there))
        // The side that knows of a loss is trusted, and the other only adds.
        } else if !their_lost.is_subset(&my_lost) {
            (theirs.add_only(mine)?, there.add_only(here))
        } else if !my_lost.is_subset(&their_lost) {
            (mine.add_only(theirs)?, here.add_only(there))
        } else {
            (mine.combine(theirs)?, here.combine(there))
        };
        let mut others = self.body.others.clone();
        others.retain(|label, _| !key.ended.contains_key(label));
        let next = if follows {
            key
        } else {
            let lock = key.locks.passphrase();
            let ended = key.ended;
            others.insert(key.label, Other { lock, ended });
            self.key.clone()
        };
        let moved = match others.is_empty() {
            true => Moved::Done,
            false => Moved::ChooseAgain,
        };
        let body = Body {
            contents,
            devices,
            asking: false,
            others,
        };
        Ok((Self { key: next, body }, moved))
    }

    /// Say that this device saved something of its own.
    pub fn sign(&mut self, store: StoreId, name: DeviceName, at: u64) {
        self.body.devices.sign(store, name, at, self.key.label);
    }

    /// What the next key must end.
    fn next_ended(&self, loss: bool) -> Ended {
        let mut next = Ended::new();
        let mut reports = 0;
        for (label, lock, ended) in self.current() {
            reports += usize::from(ended.values().any(|key| key.lost));
            for (label, key) in ended {
                next.entry(*label).or_insert(*key).lost |= key.lost;
            }
            next.insert(label, EndedKey { lock, lost: false });
        }
        if loss || reports > 1 {
            // After two reports made apart, no device that still has one of
            // those keys may remove what was just put together.
            next.values_mut().for_each(|key| key.lost = true);
        }
        next
    }

    pub fn propose(&self, passphrase: &Passphrase, loss: bool) -> Result<Proposal, Refusal> {
        if self.is_old(passphrase)? {
            return Err(Refusal::OldPassphrase);
        }
        Ok(Proposal::ending(passphrase, self.next_ended(loss))?)
    }

    /// With the recovery key of `other`, so that both chambers keep the same one.
    pub fn propose_beside(
        &self,
        passphrase: &Passphrase,
        other: &Proposal,
    ) -> Result<Proposal, Refusal> {
        if self.is_old(passphrase)? {
            return Err(Refusal::OldPassphrase);
        }
        Ok(other.beside_ending(passphrase, self.next_ended(false))?)
    }

    fn change(&self, key: ChamberKey, loss: bool, contents: Contents) -> Result<Self, Refusal> {
        if key.ended != self.next_ended(loss) {
            return Err(Refusal::Outdated);
        }
        let mut devices = self.body.devices.clone();
        if loss {
            devices.doubt_all();
        }
        let body = Body {
            devices,
            ..contents.into()
        };
        Ok(Self { key, body })
    }

    pub fn change_key(&self, key: ChamberKey) -> Result<Self, Refusal> {
        self.change(key, false, self.body.contents.clone())
    }

    /// `backup` is used here, before the new key counts: later, other devices
    /// would take the returned values for removed ones.
    pub fn report_loss(&self, key: ChamberKey, backup: Option<&Contents>) -> Result<Self, Refusal> {
        let mut contents = match backup {
            Some(backup) => self.body.contents.keep_both(backup)?,
            None => self.body.contents.clone(),
        };
        contents.mark_exposed();
        self.change(key, true, contents)
    }
}

/// What the outside of a copy claims.
fn header(copy: &[u8], chamber: ChamberId) -> Result<Header, Refusal> {
    let header = Header::parse(copy).ok_or(Refusal::Unreadable)?;
    match header.chamber == chamber {
        true => Ok(header),
        false => Err(Refusal::WrongChamber),
    }
}

#[cfg(test)]
mod tests;
