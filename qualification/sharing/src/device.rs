// SPDX-License-Identifier: GPL-3.0-only
//! Model of changing a chamber's key on every device, and of shutting out one
//! that was lost.
//!
//! Encryption is only imitated: a sealed copy hides its contents behind private
//! fields and gives them to whoever has the key or the passphrase. A thief in
//! the tests may build any copy that these rules allow, with every key and
//! passphrase from before the change.

use crate::{Contradiction, Edit, EditError, Label, Shared};
use std::collections::BTreeSet;

/// One chamber key. All of it is fixed when the key is made, so two copies
/// under the same key must agree about everything here.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Key {
    /// Public: it is written on the outside of every copy.
    pub label: Label,
    pub secret: Label,
    pub passphrase: String,
    /// Every earlier key that this one ends.
    pub replaces: BTreeSet<Label>,
    /// Their passphrases. A real chamber would keep the earlier locks instead,
    /// which is enough to recognize an old passphrase.
    pub ended_passphrases: BTreeSet<String>,
    /// Ended keys that a lost device had.
    pub lost_keys: BTreeSet<Label>,
}

impl Key {
    pub fn first(label: Label, secret: Label, passphrase: &str) -> Self {
        Self {
            label,
            secret,
            passphrase: passphrase.into(),
            replaces: BTreeSet::new(),
            ended_passphrases: BTreeSet::new(),
            lost_keys: BTreeSet::new(),
        }
    }
}

/// What the server stores.
#[derive(Clone, Debug)]
pub struct Sealed {
    key: Key,
    shared: Shared,
}

impl Sealed {
    pub fn seal(key: Key, shared: Shared) -> Self {
        Self { key, shared }
    }

    pub fn label(&self) -> Label {
        self.key.label
    }

    pub fn open(&self, secret: &Label) -> Option<(&Key, &Shared)> {
        (self.key.secret == *secret).then_some((&self.key, &self.shared))
    }

    pub fn unlock(&self, passphrase: &str) -> Option<(&Key, &Shared)> {
        (self.key.passphrase == passphrase).then_some((&self.key, &self.shared))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Received {
    Combined,
    /// Sealed under a key this device does not know. Ask whether the passphrase
    /// was changed. Nothing is sent until that is settled.
    AskForNewPassphrase,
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
    /// Sealed under a key that was replaced. A lost device can still make these.
    EndedKey,
    /// The passphrase does not open it.
    WrongPassphrase,
    /// It opens, but it belongs to this device's present key or an ended one.
    /// Whoever found a lost device may know it, so it proves nothing.
    OldPassphrase,
    /// It claims something else about this key than what is already known.
    Altered,
    Contradiction,
}

impl From<Contradiction> for Refusal {
    fn from(Contradiction: Contradiction) -> Self {
        Self::Contradiction
    }
}

/// One device that has the chamber open.
#[derive(Clone, Debug)]
pub struct Device {
    key: Key,
    shared: Shared,
    asking: bool,
    /// Other current keys that the next change must end as well.
    also: Vec<Key>,
}

impl Device {
    pub fn new(key: Key, shared: Shared) -> Self {
        Self {
            key,
            shared,
            asking: false,
            also: Vec::new(),
        }
    }

    pub fn key(&self) -> &Key {
        &self.key
    }

    pub fn shared(&self) -> &Shared {
        &self.shared
    }

    /// Saving on the device itself is always possible.
    pub fn save(&mut self, label: Label, edits: &[Edit]) -> Result<(), EditError> {
        self.shared = self.shared.save(label, edits)?;
        Ok(())
    }

    /// The copy for the server, or `None` while a newer key may exist: a lost
    /// device could read it.
    pub fn send(&self) -> Option<Sealed> {
        let settled = !self.asking && self.also.is_empty();
        settled.then(|| Sealed::seal(self.key.clone(), self.shared.clone()))
    }

    /// Take a copy from the server. A refusal changes nothing.
    pub fn receive(&mut self, copy: &Sealed) -> Result<Received, Refusal> {
        if self.key.replaces.contains(&copy.label()) {
            return Err(Refusal::EndedKey);
        }
        if copy.label() != self.key.label {
            self.asking = true;
            return Ok(Received::AskForNewPassphrase);
        }
        let (key, shared) = copy.open(&self.key.secret).ok_or(Refusal::Altered)?;
        if *key != self.key {
            return Err(Refusal::Altered);
        }
        self.shared = self.shared.combine(shared)?;
        Ok(Received::Combined)
    }

    /// The person says that nobody changed the passphrase.
    pub fn nobody_changed_it(&mut self) {
        self.asking = false;
    }

    /// Move to a key made on another device, with its passphrase. Changes that
    /// were waiting here come along. A refusal changes nothing.
    pub fn move_to(&mut self, copy: &Sealed, passphrase: &str) -> Result<Moved, Refusal> {
        if self.key.replaces.contains(&copy.label()) || copy.label() == self.key.label {
            return Err(Refusal::EndedKey);
        }
        if self.is_old(passphrase) {
            return Err(Refusal::OldPassphrase);
        }
        let (key, theirs) = copy.unlock(passphrase).ok_or(Refusal::WrongPassphrase)?;
        let mine = &self.key.lost_keys;
        let apart = !key.replaces.contains(&self.key.label);
        self.shared = if apart && !mine.is_empty() && !key.lost_keys.is_empty() {
            // Both sides reported a loss without knowing of each other. The
            // thief may have changed either one before its report.
            self.shared.keep_both(theirs)?
        // The side that knows of a loss is trusted, and the other only adds.
        } else if !key.lost_keys.is_subset(mine) {
            theirs.add_only(&self.shared)
        } else if !mine.is_subset(&key.lost_keys) {
            self.shared.add_only(theirs)
        } else {
            self.shared.combine(theirs)?
        };
        self.asking = false;
        self.also.retain(|k| !key.replaces.contains(&k.label));
        if key.replaces.contains(&self.key.label) {
            self.key = key.clone();
        } else {
            self.also.push(key.clone());
        }
        Ok(match self.also.is_empty() {
            true => Moved::Done,
            false => Moved::ChooseAgain,
        })
    }

    fn is_old(&self, passphrase: &str) -> bool {
        let old =
            |key: &Key| key.passphrase == passphrase || key.ended_passphrases.contains(passphrase);
        old(&self.key) || self.also.iter().any(old)
    }

    /// Report a lost device. A thief may already have removed or replaced things
    /// that this device then accepted. `backup` is an earlier copy of the
    /// chamber, and everything in it comes back. It must be used here, before
    /// the new key is made: later, other devices would take the returned values
    /// for removed ones.
    pub fn report_loss(
        &mut self,
        label: Label,
        secret: Label,
        passphrase: &str,
        backup: Option<&Shared>,
    ) -> Result<(), Refusal> {
        if self.is_old(passphrase) {
            return Err(Refusal::OldPassphrase);
        }
        if let Some(backup) = backup {
            self.shared = self.shared.keep_both(backup)?;
        }
        self.change_key(label, secret, passphrase, true)
    }

    /// Choose a new passphrase. With `lost`, every value that the lost device
    /// may have is marked, so that the person knows which passwords to change.
    pub fn change_key(
        &mut self,
        label: Label,
        secret: Label,
        passphrase: &str,
        lost: bool,
    ) -> Result<(), Refusal> {
        if self.is_old(passphrase) {
            return Err(Refusal::OldPassphrase);
        }
        let mut next = Key::first(label, secret, passphrase);
        let told = |key: &&Key| !key.lost_keys.is_empty();
        let reports = self.also.iter().chain([&self.key]).filter(told).count();
        for key in self.also.drain(..).chain([self.key.clone()]) {
            next.replaces.extend(key.replaces);
            next.replaces.insert(key.label);
            next.ended_passphrases.extend(key.ended_passphrases);
            next.ended_passphrases.insert(key.passphrase);
            next.lost_keys.extend(key.lost_keys);
        }
        if lost || reports > 1 {
            // After two reports made apart, no device that still has one of
            // those keys may remove what was just put together.
            next.lost_keys = next.replaces.clone();
        }
        if lost {
            self.shared.mark_exposed();
        }
        self.key = next;
        self.asking = false;
        Ok(())
    }
}
