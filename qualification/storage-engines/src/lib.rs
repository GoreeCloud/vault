// SPDX-License-Identifier: GPL-3.0-only
//! Synthetic comparison of encrypted storage candidates for GoreeCloud Vault.
//!
//! Not a credential store. Keys here are test values held in ordinary memory;
//! key custody, unlock, authorization and recovery are out of scope. Formats
//! are disposable and carry no compatibility promise.
//!
//! Each candidate stores the same [`State`], so the same faults can be applied
//! to all three:
//! - [`page`]: SQLCipher encrypts every database page.
//! - [`row`]: plain SQLite, with each record payload sealed separately.
//! - [`whole`]: plain SQLite, with the complete state sealed as one value.

#![forbid(unsafe_code)]

pub mod page;
pub mod row;
pub mod whole;

use std::fmt;

pub type SecretKey = [u8; 32];

/// Fixed refusals. Deliberately carries no path, key, identifier or payload.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StoreError {
    /// Wrong key, damaged data or failed authentication. Not distinguished.
    Unreadable,
    /// The engine would have written unencrypted data.
    NotEncrypted,
    /// The stored generation is not the one the caller required.
    StaleGeneration,
    /// The change was refused and the previous state remains.
    Refused,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for StoreError {}

/// Synthetic state: active records, retained history and reference aliases.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct State {
    pub generation: u64,
    pub records: Vec<Record>,
    /// Every issued record and its original chamber, including removed ones.
    pub history: Vec<(u64, u64)>,
    pub aliases: Vec<Alias>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Record {
    pub id: u64,
    pub chamber: u64,
    pub payload: Vec<u8>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Alias {
    pub name: String,
    pub record: u64,
    pub retired: bool,
}

impl State {
    /// Remove one record and retire its aliases, keeping its history.
    pub fn retire(&mut self, id: u64) -> Result<(), StoreError> {
        let at = self
            .records
            .iter()
            .position(|record| record.id == id)
            .ok_or(StoreError::Refused)?;
        self.records.remove(at);
        for alias in self.aliases.iter_mut().filter(|alias| alias.record == id) {
            alias.retired = true;
        }
        Ok(())
    }
}

/// Common operations. `save` replaces the state only if the stored generation
/// is exactly one lower, so a concurrent or stale writer is refused.
pub trait Store: Sized {
    const NAME: &'static str;
    fn create(path: &std::path::Path, key: &SecretKey, state: &State) -> Result<Self, StoreError>;
    fn open(path: &std::path::Path, key: &SecretKey) -> Result<Self, StoreError>;
    fn load(&self) -> Result<State, StoreError>;
    fn save(&mut self, state: &State) -> Result<(), StoreError>;
    /// Test hook: stop the file growing so the next large write must fail.
    fn limit_growth(&self) -> Result<(), StoreError>;

    /// Load, requiring the generation a separate trusted store remembers.
    fn load_at(&self, trusted_generation: u64) -> Result<State, StoreError> {
        let state = self.load()?;
        if state.generation != trusted_generation {
            return Err(StoreError::StaleGeneration);
        }
        Ok(state)
    }
}

/// Shared SQLite settings. Full synchronisation is explicit, not assumed.
pub(crate) fn durable(db: &rusqlite::Connection) -> rusqlite::Result<()> {
    db.pragma_update(None, "journal_mode", "WAL")?;
    db.pragma_update(None, "synchronous", "FULL")?;
    db.pragma_update(None, "trusted_schema", "OFF")?;
    db.busy_timeout(std::time::Duration::ZERO)
}

pub(crate) fn no_growth(db: &rusqlite::Connection) -> rusqlite::Result<()> {
    let pages: i64 = db.pragma_query_value(None, "page_count", |row| row.get(0))?;
    db.pragma_update_and_check(None, "max_page_count", pages, |_| Ok(()))
}

/// Established AEAD only: XChaCha20-Poly1305 with a random 192-bit nonce.
pub(crate) mod seal {
    use super::{SecretKey, StoreError};
    use chacha20poly1305::aead::{Aead, Generate, KeyInit, Payload};
    use chacha20poly1305::{XChaCha20Poly1305, XNonce};

    const NONCE: usize = 24;

    pub fn seal(key: &SecretKey, context: &[u8], message: &[u8]) -> Result<Vec<u8>, StoreError> {
        let nonce = XNonce::generate();
        let payload = Payload {
            msg: message,
            aad: context,
        };
        let sealed = XChaCha20Poly1305::new(&(*key).into())
            .encrypt(&nonce, payload)
            .map_err(|_| StoreError::Refused)?;
        Ok([nonce.as_slice(), &sealed].concat())
    }

    pub fn open(key: &SecretKey, context: &[u8], stored: &[u8]) -> Result<Vec<u8>, StoreError> {
        let (nonce, sealed) = stored
            .split_first_chunk::<NONCE>()
            .ok_or(StoreError::Unreadable)?;
        let payload = Payload {
            msg: sealed,
            aad: context,
        };
        XChaCha20Poly1305::new(&(*key).into())
            .decrypt(&XNonce::from(*nonce), payload)
            .map_err(|_| StoreError::Unreadable)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn hex(text: &str) -> Vec<u8> {
            (0..text.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
                .collect()
        }

        /// Published XChaCha20-Poly1305 example (draft-irtf-cfrg-xchacha, A.3.1).
        #[test]
        fn opens_the_published_vector_and_refuses_any_changed_byte() {
            let key: SecretKey = std::array::from_fn(|i| 0x80 + i as u8);
            let context = hex("50515253c0c1c2c3c4c5c6c7");
            let mut stored: Vec<u8> = (0x40..0x58).collect();
            stored.extend(hex(concat!(
                "bd6d179d3e83d43b9576579493c0e939572a1700252bfaccbed2902c21396cbb",
                "731c7f1b0b4aa6440bf3a82f4eda7e39ae64c6708c54c216cb96b72e1213b452",
                "2f8c9ba40db5d945b11b69b982c1bb9e3f3fac2bc369488f76b2383565d3fff9",
                "21f9664c97637da9768812f615c68b13b52e",
                "c0875924c1c7987947deafd8780acf49"
            )));
            let opened = open(&key, &context, &stored).unwrap();
            assert!(opened.starts_with(b"Ladies and Gentlemen of the class of '99"));
            assert_eq!(opened.len(), 114);
            for at in 0..stored.len() {
                let mut changed = stored.clone();
                changed[at] ^= 1;
                assert_eq!(open(&key, &context, &changed), Err(StoreError::Unreadable));
            }
            assert_eq!(open(&key, b"", &stored), Err(StoreError::Unreadable));
            assert_eq!(open(&key, &context, &[]), Err(StoreError::Unreadable));
        }
    }
}
