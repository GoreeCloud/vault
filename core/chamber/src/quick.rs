// SPDX-License-Identifier: GPL-3.0-only
//! A third lock, for one device only.
//!
//! The device keeps a random secret where only its owner gets it out, such as
//! behind a fingerprint. That secret opens this lock, and the lock holds a copy
//! of the chamber key. It is never part of a chamber, so it does not travel with
//! copies and backups, and throwing it away ends it.

use crate::unlock::{ChamberKey, Locks, Passphrase, UnlockError, random};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use zeroize::Zeroizing;

const NONCE: usize = 24;
pub const QUICK_LOCK: usize = NONCE + 32 + 16;
/// Authenticated together with the other two locks. They are made anew with
/// every chamber key, so this one fits only the key that it was made for.
const KIND: &[u8; 8] = b"GCVLOCK3";

/// Random, so it needs no slow derivation. No `Debug`: it opens a chamber.
#[derive(Clone, Eq, PartialEq)]
pub struct DeviceSecret(Zeroizing<[u8; 32]>);

impl DeviceSecret {
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let mut secret = Zeroizing::new([0; 32]);
        (bytes.len() == secret.len()).then(|| secret.copy_from_slice(bytes))?;
        Some(Self(secret))
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct QuickLock(pub [u8; QUICK_LOCK]);

fn bound_to(locks: &Locks) -> Vec<u8> {
    [&KIND[..], &locks.0].concat()
}

impl QuickLock {
    /// Every lock has a secret of its own, which is not stored here.
    pub fn new(key: &ChamberKey) -> Result<(Self, DeviceSecret), UnlockError> {
        let (secret, nonce) = (random::<32>()?, random::<NONCE>()?);
        let payload = Payload {
            msg: &*key.secret,
            aad: &bound_to(&key.locks),
        };
        let wrapped = XChaCha20Poly1305::new(&Key::from(*secret))
            .encrypt(&XNonce::from(*nonce), payload)
            .map_err(|_| UnlockError::NoMemory)?;
        let mut lock = [0; QUICK_LOCK];
        lock[..NONCE].copy_from_slice(&*nonce);
        lock[NONCE..].copy_from_slice(&wrapped);
        Ok((Self(lock), DeviceSecret(secret)))
    }

    pub(crate) fn open(
        &self,
        secret: &DeviceSecret,
        locks: &Locks,
    ) -> Result<Zeroizing<[u8; 32]>, UnlockError> {
        let (nonce, wrapped) = self.0.split_at(NONCE);
        let nonce: [u8; NONCE] = nonce.try_into().map_err(|_| UnlockError::Wrong)?;
        let payload = Payload {
            msg: wrapped,
            aad: &bound_to(locks),
        };
        let key = XChaCha20Poly1305::new(&Key::from(*secret.0))
            .decrypt(&XNonce::from(nonce), payload)
            .map(Zeroizing::new)
            .map_err(|_| UnlockError::Wrong)?;
        let mut out = Zeroizing::new([0; 32]);
        out.copy_from_slice(&key);
        Ok(out)
    }
}

impl ChamberKey {
    /// Whether this passphrase belongs to this key. As slow as opening a chamber.
    pub fn opens_with(&self, passphrase: &Passphrase) -> Result<bool, UnlockError> {
        self.locks.passphrase().opens_with(passphrase)
    }

    /// Whether this lock and its secret belong to this key.
    pub fn opens_with_device(&self, lock: &QuickLock, secret: &DeviceSecret) -> bool {
        let opened = lock.open(secret, &self.locks);
        opened.is_ok_and(|key| key == self.secret)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unlock::{LOCKS, Proposal, Unlock};

    #[test]
    fn a_quick_lock_opens_with_its_own_secret_and_for_its_own_key_only() {
        let key = ChamberKey::for_test(7);
        let (lock, secret) = QuickLock::new(&key).unwrap();
        fn open(
            lock: &QuickLock,
            secret: &DeviceSecret,
            locks: &Locks,
        ) -> Result<Zeroizing<[u8; 32]>, UnlockError> {
            Unlock::Device(lock, secret).secret(locks)
        }
        assert!(open(&lock, &secret, &key.locks).unwrap() == key.secret);
        // It works after it was stored, too.
        let again = DeviceSecret::from_bytes(secret.as_bytes()).unwrap();
        assert!(open(&QuickLock(lock.0), &again, &key.locks).is_ok());

        let (other, stranger) = QuickLock::new(&key).unwrap();
        assert!(other != lock && stranger != secret);
        let wrong = Err(UnlockError::Wrong);
        assert!(open(&lock, &stranger, &key.locks) == wrong);
        assert!(open(&other, &secret, &key.locks) == wrong);
        assert!(open(&lock, &secret, &Locks([8; LOCKS])) == wrong);
        assert!(key.opens_with_device(&lock, &secret));
        assert!(!key.opens_with_device(&lock, &stranger));
        assert!(!ChamberKey::for_test(8).opens_with_device(&lock, &secret));
        for at in 0..QUICK_LOCK {
            let mut damaged = lock;
            damaged.0[at] ^= 1;
            assert!(open(&damaged, &secret, &key.locks) == wrong, "byte {at}");
        }
        for length in [0, 31, 33] {
            assert!(DeviceSecret::from_bytes(&vec![0; length]).is_none());
        }
    }

    #[test]
    fn the_lock_does_not_hold_what_it_locks() {
        let key = ChamberKey::for_test(7);
        let (lock, secret) = QuickLock::new(&key).unwrap();
        for hidden in [&*key.secret, secret.as_bytes()] {
            assert!(!lock.0.windows(8).any(|part| part == &hidden[..8]));
        }
    }

    #[test]
    fn a_key_knows_its_passphrase() {
        let phrase = Passphrase::new("synthetic passphrase").unwrap();
        let other = Passphrase::new("synthetic passphrasE").unwrap();
        let proposal = Proposal::new(&phrase).unwrap();
        let key = proposal.confirm(&proposal.recovery_text()).unwrap();
        assert_eq!(key.opens_with(&phrase), Ok(true));
        assert_eq!(key.opens_with(&other), Ok(false));
    }
}
