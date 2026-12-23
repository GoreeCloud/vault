// SPDX-License-Identifier: GPL-3.0-only
//! How a person opens a chamber: with a passphrase or with a recovery key.
//!
//! Contents are encrypted under a random chamber key. Every save carries two
//! locks, each holding a copy of that key: one opens with the passphrase, the
//! other with the recovery key. Changing the passphrase makes a new chamber key
//! and a new recovery key too. Otherwise an old copy of the file and the old
//! passphrase would together open every later save.
//!
//! Both locks derive a wrapping key with Argon2id at one fixed cost and wrap
//! with XChaCha20-Poly1305. The cost belongs to the format's suite number, so a
//! file cannot ask for a weaker or an exhausting one.

use argon2::{Algorithm, Argon2, Block, Params, Version};
use blake2::{Blake2b512, Digest};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use std::collections::BTreeMap;
use unicode_normalization::{UnicodeNormalization, char::is_public_assigned};
use zeroize::{Zeroize, Zeroizing};

/// 256 MiB and three passes in one lane: libsodium's "moderate" setting.
#[cfg(not(test))]
const MEMORY_KIB: u32 = 256 * 1024;
/// Only for the tests inside this crate, which change keys thousands of times.
/// `tests/unlock.rs` checks the real cost from outside.
#[cfg(test)]
const MEMORY_KIB: u32 = 8;
const PASSES: u32 = 3;
const LANES: u32 = 1;

const SALT: usize = 16;
const NONCE: usize = 24;
const LOCK: usize = SALT + NONCE + 32 + 16;
pub const LOCKS: usize = 2 * LOCK;

pub const MIN_PASSPHRASE_CHARS: usize = 15;
pub const MAX_PASSPHRASE_BYTES: usize = 1024;

/// Letters and digits that are hard to confuse (Crockford's Base32).
const SYMBOLS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnlockError {
    /// The secret does not open this lock, or the lock is damaged.
    Wrong,
    NoMemory,
    NoRandomness,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PassphraseError {
    TooShort,
    TooLong,
    /// Has a character that Unicode has not assigned, so that a later version
    /// could read it differently.
    UnsupportedCharacter,
}

/// A passphrase in one agreed form, however the keyboard produced it.
#[derive(Eq, PartialEq)]
pub struct Passphrase(Zeroizing<String>);

impl Passphrase {
    pub fn new(text: &str) -> Result<Self, PassphraseError> {
        if text.len() > MAX_PASSPHRASE_BYTES {
            return Err(PassphraseError::TooLong);
        }
        if !text.chars().all(is_public_assigned) {
            return Err(PassphraseError::UnsupportedCharacter);
        }
        // Room for the longest form, so that no partial copy is left behind.
        let mut normal = Zeroizing::new(String::with_capacity(text.len() * 3));
        normal.extend(text.nfc());
        if normal.chars().count() < MIN_PASSPHRASE_CHARS {
            return Err(PassphraseError::TooShort);
        }
        Ok(Self(normal))
    }
}

/// 128 random bits, written as eight groups of four with a built-in check.
#[derive(Clone, Eq, PartialEq)]
pub struct RecoveryKey(Zeroizing<[u8; 16]>);

impl RecoveryKey {
    fn generate() -> Result<Self, UnlockError> {
        random().map(Self)
    }

    /// Finds typing mistakes. It proves nothing about any chamber.
    fn check(&self) -> [u8; 4] {
        let hash = Blake2b512::new()
            .chain_update(b"GCVRECOV")
            .chain_update(*self.0)
            .finalize();
        [hash[0], hash[1], hash[2], hash[3]]
    }

    pub fn to_text(&self) -> Zeroizing<String> {
        let mut bits = Zeroizing::new([0; 20]);
        bits[..16].copy_from_slice(&*self.0);
        bits[16..].copy_from_slice(&self.check());
        let mut out = Zeroizing::new(String::with_capacity(39));
        for at in 0..32 {
            if at > 0 && at % 4 == 0 {
                out.push('-');
            }
            let value = (0..5).fold(0, |value, n| {
                let bit = at * 5 + n;
                value << 1 | (bits[bit / 8] >> (7 - bit % 8) & 1)
            });
            out.push(SYMBOLS[usize::from(value)].into());
        }
        out
    }

    /// Accepts small letters, spaces, any grouping, and O, I and L for 0 and 1.
    /// `None` means a typing mistake, not a wrong key.
    pub fn parse(text: &str) -> Option<Self> {
        let mut bits = Zeroizing::new([0_u8; 20]);
        let mut count = 0;
        for symbol in text.chars().filter(|c| !matches!(c, '-' | ' ')) {
            let symbol = match symbol.to_ascii_uppercase() {
                'O' => '0',
                'I' | 'L' => '1',
                other => other,
            };
            let value = SYMBOLS.iter().position(|&s| char::from(s) == symbol)?;
            for n in 0..5 {
                let bit = count * 5 + n;
                *bits.get_mut(bit / 8)? |= (value as u8 >> (4 - n) & 1) << (7 - bit % 8);
            }
            count += 1;
        }
        let mut key = Self(Zeroizing::new([0; 16]));
        key.0.copy_from_slice(&bits[..16]);
        (count == 32 && key.check() == bits[16..]).then_some(key)
    }
}

/// The two locks as stored in a save: the passphrase's, then the recovery key's.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Locks(pub [u8; LOCKS]);

impl Locks {
    pub(crate) fn passphrase(&self) -> Lock {
        let mut lock = [0; LOCK];
        lock.copy_from_slice(&self.0[..LOCK]);
        Lock(lock)
    }
}

/// The passphrase lock of one key.
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct Lock(pub(crate) [u8; LOCK]);

impl Lock {
    /// As slow as opening a chamber.
    pub(crate) fn opens_with(&self, passphrase: &Passphrase) -> Result<bool, UnlockError> {
        match open_lock(PASSPHRASE, passphrase.0.as_bytes(), &self.0) {
            Ok(_) => Ok(true),
            Err(UnlockError::Wrong) => Ok(false),
            Err(error) => Err(error),
        }
    }
}

/// Random, and readable on the outside of every save. It says which key a save
/// needs, and nothing else.
pub type KeyLabel = [u8; 16];

/// An earlier key of the same chamber.
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct EndedKey {
    /// Kept to recognize its passphrase if somebody uses it again.
    pub(crate) lock: Lock,
    /// A lost device had it.
    pub(crate) lost: bool,
}

pub type Ended = BTreeMap<KeyLabel, EndedKey>;

/// A chamber's key with the locks that hold it. Comes only from opening a
/// chamber or from a confirmed [`Proposal`]. Cleared on drop, but not protected
/// while in use.
///
/// Everything here is fixed when the key is made, so two copies under the same
/// key must agree about all of it.
#[derive(Clone)]
pub struct ChamberKey {
    pub(crate) label: KeyLabel,
    pub(crate) secret: Zeroizing<[u8; 32]>,
    pub(crate) locks: Locks,
    /// Every earlier key that this one ends.
    pub(crate) ended: Ended,
}

impl ChamberKey {
    pub(crate) fn cipher(&self) -> XChaCha20Poly1305 {
        XChaCha20Poly1305::new(&Key::from(*self.secret))
    }

    /// Whether both say the same about this key.
    pub(crate) fn agrees_with(&self, other: &Self) -> bool {
        self.label == other.label && self.locks == other.locks && self.ended == other.ended
    }

    #[cfg(test)]
    pub(crate) fn for_test(byte: u8) -> Self {
        Self {
            label: [byte; 16],
            secret: Zeroizing::new([byte; 32]),
            locks: Locks([byte; LOCKS]),
            ended: Ended::new(),
        }
    }
}

/// What someone presents to open a chamber.
#[derive(Clone, Copy)]
pub enum Unlock<'a> {
    Passphrase(&'a Passphrase),
    Recovery(&'a RecoveryKey),
    /// Already unlocked, for reopening after an uncertain save.
    Key(&'a ChamberKey),
}

impl Unlock<'_> {
    pub(crate) fn secret(&self, locks: &Locks) -> Result<Zeroizing<[u8; 32]>, UnlockError> {
        let (first, second) = locks.0.split_at(LOCK);
        match self {
            Self::Passphrase(passphrase) => open_lock(PASSPHRASE, passphrase.0.as_bytes(), first),
            Self::Recovery(recovery) => open_lock(RECOVERY, &*recovery.0, second),
            Self::Key(key) => Ok(key.secret.clone()),
        }
    }
}

/// New secrets that are not in use yet. The recovery key must be typed back
/// before they can be, so nobody depends on one that was never written down.
pub struct Proposal {
    recovery: RecoveryKey,
    key: ChamberKey,
}

impl Proposal {
    /// For a new chamber. For one that exists, see `LiveChamber::propose`.
    pub fn new(passphrase: &Passphrase) -> Result<Self, UnlockError> {
        Self::ending(passphrase, Ended::new())
    }

    pub(crate) fn ending(passphrase: &Passphrase, ended: Ended) -> Result<Self, UnlockError> {
        let recovery = RecoveryKey::generate()?;
        let secret = random()?;
        let mut locks = [0; LOCKS];
        let (first, second) = locks.split_at_mut(LOCK);
        make_lock(PASSPHRASE, passphrase.0.as_bytes(), &secret, first)?;
        make_lock(RECOVERY, &*recovery.0, &secret, second)?;
        let key = ChamberKey {
            label: *random()?,
            secret,
            locks: Locks(locks),
            ended,
        };
        Ok(Self { recovery, key })
    }

    /// Show this once, for the person to write down.
    pub fn recovery_text(&self) -> Zeroizing<String> {
        self.recovery.to_text()
    }

    /// The key to create or change a chamber with, once `typed` matches.
    pub fn confirm(&self, typed: &str) -> Option<ChamberKey> {
        (RecoveryKey::parse(typed)? == self.recovery).then(|| self.key.clone())
    }
}

/// Authenticated with each lock, so that one cannot stand in for the other.
const PASSPHRASE: &[u8; 8] = b"GCVLOCK1";
const RECOVERY: &[u8; 8] = b"GCVLOCK2";

fn random<const N: usize>() -> Result<Zeroizing<[u8; N]>, UnlockError> {
    let mut bytes = Zeroizing::new([0; N]);
    getrandom::fill(&mut *bytes).map_err(|_| UnlockError::NoRandomness)?;
    Ok(bytes)
}

fn wrapping_cipher(secret: &[u8], salt: &[u8]) -> Result<XChaCha20Poly1305, UnlockError> {
    // Reserved first, so that a shortage is an answer and not a crash.
    let mut memory: Vec<Block> = Vec::new();
    memory
        .try_reserve_exact(MEMORY_KIB as usize)
        .map_err(|_| UnlockError::NoMemory)?;
    memory.resize(MEMORY_KIB as usize, Block::new());
    let mut key = Zeroizing::new([0; 32]);
    let done = Params::new(MEMORY_KIB, PASSES, LANES, Some(key.len())).and_then(|params| {
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params).hash_password_into_with_memory(
            secret,
            salt,
            &mut *key,
            &mut memory,
        )
    });
    memory.iter_mut().for_each(Zeroize::zeroize);
    done.map_err(|_| UnlockError::Wrong)?;
    Ok(XChaCha20Poly1305::new(&Key::from(*key)))
}

fn make_lock(
    kind: &[u8; 8],
    secret: &[u8],
    key: &[u8; 32],
    out: &mut [u8],
) -> Result<(), UnlockError> {
    let (salt, nonce) = (random::<SALT>()?, random::<NONCE>()?);
    let payload = Payload {
        msg: key,
        aad: kind,
    };
    let wrapped = wrapping_cipher(secret, &*salt)?
        .encrypt(&XNonce::from(*nonce), payload)
        .map_err(|_| UnlockError::NoMemory)?;
    out[..SALT].copy_from_slice(&*salt);
    out[SALT..SALT + NONCE].copy_from_slice(&*nonce);
    out[SALT + NONCE..].copy_from_slice(&wrapped);
    Ok(())
}

fn open_lock(
    kind: &[u8; 8],
    secret: &[u8],
    lock: &[u8],
) -> Result<Zeroizing<[u8; 32]>, UnlockError> {
    let (salt, rest) = lock.split_at(SALT);
    let (nonce, wrapped) = rest.split_at(NONCE);
    let nonce: [u8; NONCE] = nonce.try_into().map_err(|_| UnlockError::Wrong)?;
    let payload = Payload {
        msg: wrapped,
        aad: kind,
    };
    let key = wrapping_cipher(secret, salt)?
        .decrypt(&XNonce::from(nonce), payload)
        .map(Zeroizing::new)
        .map_err(|_| UnlockError::Wrong)?;
    let mut out = Zeroizing::new([0; 32]);
    out.copy_from_slice(&key);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recovery(bytes: [u8; 16]) -> RecoveryKey {
        RecoveryKey(Zeroizing::new(bytes))
    }

    #[test]
    fn recovery_text_has_one_fixed_meaning() {
        let key = recovery(*b"\x00\x11\x22\x33\x44\x55\x66\x77\x88\x99\xaa\xbb\xcc\xdd\xee\xff");
        let text = key.to_text();
        assert_eq!(text.len(), 39);
        // Worked out separately, in Python.
        assert_eq!(*text, "008J-4CT4-ANK7-F24S-NAXW-SQFE-ZYYK-K2HS");
        assert!(RecoveryKey::parse(&text) == Some(key.clone()));
        let sloppy = text.to_lowercase().replace('-', " ").replace('0', "o");
        assert!(RecoveryKey::parse(&sloppy.replace('1', "l")) == Some(key));
    }

    #[test]
    fn every_single_typing_mistake_and_wrong_length_is_noticed() {
        let text = recovery([0x5a; 16]).to_text().replace('-', "");
        for at in 0..32 {
            for symbol in SYMBOLS.iter().map(|&s| char::from(s)) {
                let mut typed: Vec<char> = text.chars().collect();
                let same = typed[at] == symbol;
                typed[at] = symbol;
                let typed: String = typed.into_iter().collect();
                assert_eq!(RecoveryKey::parse(&typed).is_some(), same);
            }
            assert!(RecoveryKey::parse(&text[..at]).is_none());
        }
        for wrong in [format!("{text}0"), format!("{text}U"), format!("é{text}")] {
            assert!(RecoveryKey::parse(&wrong).is_none());
        }
        // A missing last symbol matters even when it was a zero.
        let zero = (0..=255).map(|n| recovery([n; 16]).to_text());
        let zero = zero.into_iter().find(|text| text.ends_with('0')).unwrap();
        assert!(RecoveryKey::parse(&zero).is_some());
        assert!(RecoveryKey::parse(&zero[..38]).is_none());
    }

    #[test]
    fn passphrases_have_one_form_and_sensible_limits() {
        let stored = |text: &str| Passphrase::new(text).map(|p| p.0.to_string());
        let composed = "synthetic caf\u{e9} only";
        assert_eq!(stored(composed), stored("synthetic cafe\u{301} only"));
        assert_ne!(stored(composed), stored("synthetic cafe only"));
        // Counted in characters after combining, not in bytes.
        assert!(stored("\u{e9}".repeat(15).as_str()).is_ok());
        let short = Err(PassphraseError::TooShort);
        assert_eq!(stored("e\u{301}".repeat(14).as_str()), short);
        assert_eq!(stored("fourteen chars"), short);
        assert!(stored("x".repeat(1024).as_str()).is_ok());
        let long = Err(PassphraseError::TooLong);
        assert_eq!(stored("x".repeat(1025).as_str()), long);
        let unknown = Err(PassphraseError::UnsupportedCharacter);
        assert_eq!(stored("synthetic passphrase \u{378}"), unknown);
        assert_ne!(stored(" spaces are kept "), stored("spaces are kept"));
    }

    #[test]
    fn each_lock_opens_with_its_own_secret_only() {
        let secret = Passphrase::new("synthetic passphrase").unwrap();
        let other = Passphrase::new("synthetic passphrasE").unwrap();
        let proposal = Proposal::new(&secret).unwrap();
        let ChamberKey {
            secret: key, locks, ..
        } = &proposal.key;
        let opens = |unlock: Unlock, locks: Locks| match unlock.secret(&locks) {
            Ok(found) => {
                assert!(found == *key);
                true
            }
            Err(error) => {
                assert_eq!(error, UnlockError::Wrong);
                false
            }
        };
        assert!(opens(Unlock::Passphrase(&secret), *locks));
        assert!(opens(Unlock::Recovery(&proposal.recovery), *locks));
        assert!(!opens(Unlock::Passphrase(&other), *locks));
        assert!(!opens(Unlock::Recovery(&recovery([1; 16])), *locks));
        // The passphrase's lock in the recovery key's place, and the reverse.
        let mut swapped = locks.0;
        swapped.rotate_left(LOCK);
        assert!(!opens(Unlock::Passphrase(&secret), Locks(swapped)));
        assert!(open_lock(RECOVERY, secret.0.as_bytes(), &locks.0[..LOCK]).is_err());
        for at in [0, SALT, SALT + NONCE, LOCK - 1] {
            let mut damaged = *locks;
            damaged.0[at] ^= 1;
            assert!(!opens(Unlock::Passphrase(&secret), damaged), "byte {at}");
        }
    }

    #[test]
    fn proposals_share_nothing_and_need_the_recovery_key_typed_back() {
        let secret = Passphrase::new("synthetic passphrase").unwrap();
        let a = Proposal::new(&secret).unwrap();
        let b = Proposal::new(&secret).unwrap();
        assert!(a.key.secret != b.key.secret && a.recovery != b.recovery);
        assert_ne!(a.key.label, b.key.label);
        for range in [0..SALT, SALT..SALT + NONCE] {
            let mut seen: Vec<_> = [&a, &b]
                .iter()
                .flat_map(|p| p.key.locks.0.chunks(LOCK))
                .map(|lock| &lock[range.clone()])
                .collect();
            seen.sort();
            seen.dedup();
            assert_eq!(seen.len(), 4);
        }
        assert!(a.confirm("").is_none());
        assert!(a.confirm(&b.recovery_text()).is_none());
        let confirmed = a.confirm(&a.recovery_text()).unwrap();
        assert!(confirmed.secret == a.key.secret && confirmed.agrees_with(&a.key));
    }
}
