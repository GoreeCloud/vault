// SPDX-License-Identifier: GPL-3.0-only
//! Opening with a fingerprint. The device checks the finger and keeps a secret
//! that only a finger gets out. This decides whether it may be used at all.

use super::words::{bad, explain, good, plain};
use super::{Effect, Finger, Page, Vault};
use goreecloud_vault_chamber::live::LiveError;
use goreecloud_vault_chamber::quick::{DeviceSecret, QUICK_LOCK, QuickLock};
use goreecloud_vault_chamber::store::StoreError;
use goreecloud_vault_chamber::unlock::{Passphrase, Unlock, UnlockError};
use std::sync::Arc;

/// So that nobody forgets the passphrase.
const PASSPHRASE_EVERY: u64 = 3 * 24 * 60 * 60;
/// This long after a vault was made, its passphrase is not asked for once more.
const JUST_NOW: u64 = 5 * 60;
const MAGIC: &[u8; 5] = b"GCVF\x01";
/// What a device makes of 32 bytes is far smaller.
const MAX_SEALED: usize = 256;

/// Time that a person cannot set, unlike the clock.
#[derive(Clone)]
pub struct Boot {
    /// How many times the device was started.
    pub count: u64,
    /// Seconds since it was started last, also while it sleeps.
    pub up: Arc<dyn Fn() -> u64 + Send + Sync>,
}

/// What is kept in a file beside the vault.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Stored {
    /// When the passphrase was used last.
    count: u64,
    up: u64,
    pub(super) lock: QuickLock,
    /// The secret of the lock. Only the device can open this, after a finger.
    sealed: Vec<u8>,
}

impl Stored {
    fn to_bytes(&self) -> Vec<u8> {
        let (count, up) = (self.count.to_le_bytes(), self.up.to_le_bytes());
        [&MAGIC[..], &count, &up, &self.lock.0, &self.sealed].concat()
    }

    fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let rest = bytes.strip_prefix(MAGIC)?;
        let (count, rest) = rest.split_first_chunk::<8>()?;
        let (up, rest) = rest.split_first_chunk::<8>()?;
        let (lock, sealed) = rest.split_first_chunk::<QUICK_LOCK>()?;
        (1..=MAX_SEALED).contains(&sealed.len()).then(|| Self {
            count: u64::from_le_bytes(*count),
            up: u64::from_le_bytes(*up),
            lock: QuickLock(*lock),
            sealed: sealed.to_vec(),
        })
    }
}

impl Vault {
    /// This device can check a finger.
    #[must_use]
    pub fn with_finger(mut self, boot: Boot) -> Self {
        let bytes = std::fs::read(self.folder.finger()).unwrap_or_default();
        self.finger = Stored::from_bytes(&bytes);
        self.boot = Some(boot);
        self.view.finger = self.finger_now();
        self
    }

    pub(super) fn finger_now(&self) -> Finger {
        let (Some(boot), Some(stored)) = (&self.boot, &self.finger) else {
            return Finger::Off;
        };
        let since = (boot.up)().checked_sub(stored.up);
        let soon = since.is_some_and(|since| since < PASSPHRASE_EVERY);
        match boot.count == stored.count && soon {
            true => Finger::Ready(stored.sealed.clone()),
            false => Finger::PassphraseFirst,
        }
    }

    pub(super) fn finger_on(&mut self, phrase: &str) -> Effect {
        let Some(live) = self.live.as_ref().filter(|_| self.boot.is_some()) else {
            return Effect::None;
        };
        let known = Passphrase::new(phrase).map_or(Ok(false), |p| live.key().opens_with(&p));
        let made = match known {
            Ok(true) => QuickLock::new(live.key()),
            Ok(false) => {
                self.view.note = bad("That passphrase does not open the vault.");
                return Effect::None;
            }
            Err(error) => Err(error),
        };
        self.hand_out(made)
    }

    /// Whoever picks up an open vault must not be able to add a finger of their
    /// own, so this is only for the first minutes of a new vault, until it locks.
    pub(super) fn just_made(&self) -> bool {
        let (Some(boot), Some(made)) = (&self.boot, self.made) else {
            return false;
        };
        let since = (boot.up)().checked_sub(made);
        self.live.is_some() && since.is_some_and(|since| since < JUST_NOW)
    }

    pub(super) fn finger_first(&mut self) -> Effect {
        match self.live.as_ref().filter(|_| self.just_made()) {
            Some(live) => {
                let made = QuickLock::new(live.key());
                self.hand_out(made)
            }
            None => {
                self.view.note = bad("Vault needs your passphrase for this.");
                Effect::None
            }
        }
    }

    fn hand_out(&mut self, made: Result<(QuickLock, DeviceSecret), UnlockError>) -> Effect {
        match made {
            Ok((lock, secret)) => {
                self.unsealed = Some(lock);
                Effect::Seal(secret)
            }
            Err(error) => {
                self.view.note = bad(explain(LiveError::Store(match error {
                    UnlockError::NoMemory => StoreError::NoMemory,
                    _ => StoreError::Refused,
                })));
                Effect::None
            }
        }
    }

    pub(super) fn finger_sealed(&mut self, sealed: Vec<u8>) {
        let (Some(lock), Some(boot)) = (self.unsealed.take(), &self.boot) else {
            return;
        };
        if !(1..=MAX_SEALED).contains(&sealed.len()) {
            return;
        }
        // The passphrase was checked just before this.
        self.finger = Some(Stored {
            count: boot.count,
            up: (boot.up)(),
            lock,
            sealed,
        });
        self.view.page = Page::Settings;
        self.view.note = match self.store_finger() {
            true => good(
                "Your fingerprint opens Vault now. After a restart, and at least every three \
                 days, Vault asks for the passphrase.",
            ),
            false => bad("That could not be stored, so your fingerprint does not open Vault."),
        };
    }

    pub(super) fn finger_off(&mut self, changed: bool) {
        self.forget_finger();
        self.view.note = plain(match changed {
            true => {
                "The fingerprints on this phone changed, so none opens Vault any more. Use the \
                 passphrase, and then turn it on again in the settings."
            }
            false => "Your fingerprint no longer opens Vault.",
        });
    }

    pub(super) fn open_with_finger(&mut self, secret: &[u8]) {
        let (Some(stored), Finger::Ready(_)) = (&self.finger, self.finger_now()) else {
            self.view.note = bad("This time Vault needs the passphrase.");
            return;
        };
        let lock = stored.lock;
        let secret = DeviceSecret::from_bytes(secret);
        let opened = match &secret {
            Some(secret) => self.open(&Unlock::Device(&lock, secret)),
            None => Err(LiveError::Store(StoreError::Unreadable)),
        };
        match (opened, &secret) {
            (Ok(()), _) => {}
            (Err(LiveError::Store(StoreError::Stale | StoreError::Unanchored)), Some(secret)) => {
                self.look_at_copies(&Unlock::Device(&lock, secret));
            }
            (Err(LiveError::Store(StoreError::Unreadable)), _) => {
                self.forget_finger();
                self.view.note =
                    bad("Your fingerprint does not fit this vault. Use the passphrase.");
            }
            (Err(error), _) => self.view.note = bad(explain(error)),
        }
    }

    pub(super) fn passphrase_was_used(&mut self) {
        let (Some(stored), Some(boot)) = (&mut self.finger, &self.boot) else {
            return;
        };
        (stored.count, stored.up) = (boot.count, (boot.up)());
        self.store_finger();
    }

    /// Without its file it ends with this run, so it has to end at once.
    fn store_finger(&mut self) -> bool {
        let bytes = self.finger.as_ref().map(Stored::to_bytes);
        let path = self.folder.finger();
        let done = bytes.is_some_and(|bytes| self.folder.store(&path, &bytes).is_ok());
        if !done {
            self.forget_finger();
        }
        done
    }

    pub(super) fn forget_finger(&mut self) {
        self.finger = None;
        self.unsealed = None;
        let _ = std::fs::remove_file(self.folder.finger());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_has_one_form() {
        let stored = Stored {
            count: 3,
            up: 4,
            lock: QuickLock([5; QUICK_LOCK]),
            sealed: vec![6; 60],
        };
        let bytes = stored.to_bytes();
        assert_eq!(bytes.len(), 5 + 16 + 72 + 60);
        assert_eq!(Stored::from_bytes(&bytes), Some(stored));
        assert_eq!(Stored::from_bytes(&bytes[..93]), None);
        assert_eq!(Stored::from_bytes(&bytes[..40]), None);
        assert_eq!(Stored::from_bytes(b""), None);
        assert_eq!(Stored::from_bytes(&[&bytes[..], &[0; 200]].concat()), None);
        let mut newer = bytes;
        newer[4] = 2;
        assert_eq!(Stored::from_bytes(&newer), None);
    }
}
