// SPDX-License-Identifier: GPL-3.0-only
//! The sealed value: a readable header followed by encrypted contents.
//!
//! The header holds the two locks through which a person reaches the key. All
//! of it is authenticated, so contents cannot be moved to another
//! store, chamber or generation. Encryption is XChaCha20-Poly1305 with a fresh
//! random nonce for each save; that nonce also identifies the save.

use crate::anchor::{Mark, StoreId};
use crate::contents::{Contents, MAX_BODY};
use crate::unlock::{ChamberKey, LOCKS, Locks, Unlock, UnlockError};
use chacha20poly1305::XNonce;
use chacha20poly1305::aead::{Aead, Payload};
use goreecloud_vault_catalog::ChamberId;
use zeroize::Zeroizing;

const FIXED: usize = 68;
pub const HEADER: usize = FIXED + LOCKS;
const MAGIC: [u8; 8] = *b"GCVCHMBR";
const VERSION: u16 = 2;
const SUITE: u16 = 1;
const TAG: usize = 16;
/// Contents are padded to this size, so small edits do not change the length.
const BLOCK: usize = 4096;
pub const MAX_SEALED: usize = HEADER + (MAX_BODY + 8).next_multiple_of(BLOCK) + TAG;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Header {
    pub store: StoreId,
    pub chamber: ChamberId,
    pub mark: Mark,
    pub locks: Locks,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EnvelopeError {
    /// Wrong key, damage or an unsupported format. Deliberately not separated.
    Unreadable,
    InvalidContents,
    NoRandomness,
    NoMemory,
}

impl Header {
    fn bytes(&self) -> [u8; HEADER] {
        let mut out = [0; HEADER];
        out[..8].copy_from_slice(&MAGIC);
        out[8..10].copy_from_slice(&VERSION.to_be_bytes());
        out[10..12].copy_from_slice(&SUITE.to_be_bytes());
        out[12..28].copy_from_slice(&self.store);
        out[28..36].copy_from_slice(&self.chamber.get().to_be_bytes());
        out[36..44].copy_from_slice(&self.mark.generation.to_be_bytes());
        out[44..FIXED].copy_from_slice(&self.mark.save);
        out[FIXED..].copy_from_slice(&self.locks.0);
        out
    }

    /// Read a header without a key. It proves nothing until [`open`] succeeds.
    pub fn parse(sealed: &[u8]) -> Option<Self> {
        let head: &[u8; HEADER] = sealed.first_chunk()?;
        let number = |at: usize| u64::from_be_bytes(head[at..at + 8].try_into().unwrap());
        let header = Self {
            store: head[12..28].try_into().unwrap(),
            chamber: ChamberId::new(number(28))?,
            mark: Mark {
                generation: number(36),
                save: head[44..FIXED].try_into().unwrap(),
            },
            locks: Locks(head[FIXED..].try_into().unwrap()),
        };
        // Rebuilding also checks the magic, version and suite.
        (header.mark.generation != 0 && header.bytes() == *head).then_some(header)
    }
}

/// Seal contents as a new save with a fresh random nonce.
pub fn seal(
    key: &ChamberKey,
    store: StoreId,
    chamber: ChamberId,
    generation: u64,
    contents: &Contents,
) -> Result<(Header, Vec<u8>), EnvelopeError> {
    let mut save = [0; 24];
    getrandom::fill(&mut save).map_err(|_| EnvelopeError::NoRandomness)?;
    let header = Header {
        store,
        chamber,
        mark: Mark { generation, save },
        locks: key.locks,
    };
    let body = contents
        .encode()
        .map_err(|_| EnvelopeError::InvalidContents)?;
    let mut padded = Zeroizing::new(vec![0; (body.len() + 8).next_multiple_of(BLOCK)]);
    padded[..8].copy_from_slice(&(body.len() as u64).to_be_bytes());
    padded[8..8 + body.len()].copy_from_slice(&body);
    let head = header.bytes();
    let payload = Payload {
        msg: &padded,
        aad: &head,
    };
    let encrypted = key
        .cipher()
        .encrypt(&XNonce::from(save), payload)
        .map_err(|_| EnvelopeError::InvalidContents)?;
    Ok((header, [&head[..], &encrypted].concat()))
}

/// Also returns the key, for saving again and for reopening.
pub fn open(
    unlock: &Unlock,
    sealed: &[u8],
) -> Result<(Header, ChamberKey, Contents), EnvelopeError> {
    let unreadable = EnvelopeError::Unreadable;
    let header = Header::parse(sealed).ok_or(unreadable)?;
    let (head, encrypted) = sealed.split_at(HEADER);
    let whole_blocks = encrypted
        .len()
        .checked_sub(TAG)
        .is_some_and(|n| n > 0 && n.is_multiple_of(BLOCK));
    if sealed.len() > MAX_SEALED || !whole_blocks {
        return Err(unreadable);
    }
    let key = unlock.open(header.locks).map_err(|error| match error {
        UnlockError::Wrong => unreadable,
        UnlockError::NoMemory => EnvelopeError::NoMemory,
        UnlockError::NoRandomness => EnvelopeError::NoRandomness,
    })?;
    let payload = Payload {
        msg: encrypted,
        aad: head,
    };
    let padded = key
        .cipher()
        .decrypt(&XNonce::from(header.mark.save), payload)
        .map(Zeroizing::new)
        .map_err(|_| unreadable)?;
    let (length, rest) = padded.split_first_chunk::<8>().ok_or(unreadable)?;
    let (body, padding) = usize::try_from(u64::from_be_bytes(*length))
        .ok()
        .and_then(|length| rest.split_at_checked(length))
        .ok_or(unreadable)?;
    if padding.len() >= BLOCK || padding.iter().any(|&byte| byte != 0) {
        return Err(unreadable);
    }
    let contents = Contents::decode(body).map_err(|_| unreadable)?;
    Ok((header, key, contents))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contents::StoredRecord;
    use goreecloud_vault_catalog::{RecordId, RecordKind};

    fn sample(size: usize) -> Contents {
        let id = RecordId::new(1).unwrap();
        Contents {
            records: vec![StoredRecord {
                id,
                kind: RecordKind::SecureNote,
                payload: Zeroizing::new(vec![b'x'; size]),
            }],
            issued: vec![id],
            ..Contents::default()
        }
    }

    fn sealed(size: usize) -> (Header, Vec<u8>) {
        let chamber = ChamberId::new(7).unwrap();
        seal(&key(1), [5; 16], chamber, 3, &sample(size)).unwrap()
    }

    fn key(byte: u8) -> ChamberKey {
        ChamberKey::for_test(byte)
    }

    fn open(key: &ChamberKey, sealed: &[u8]) -> Result<(Header, Contents), EnvelopeError> {
        super::open(&Unlock::Key(key), sealed).map(|(header, _, contents)| (header, contents))
    }

    #[test]
    fn opens_with_the_right_key_only() {
        let (header, value) = sealed(100);
        assert!(open(&key(1), &value) == Ok((header, sample(100))));
        assert!(open(&key(2), &value) == Err(EnvelopeError::Unreadable));
        assert_eq!(header.mark.generation, 3);
    }

    #[test]
    fn every_changed_byte_and_every_shorter_value_is_refused() {
        let (_, value) = sealed(100);
        for at in 0..value.len() {
            let mut changed = value.clone();
            changed[at] ^= 1;
            assert!(open(&key(1), &changed).is_err(), "byte {at}");
        }
        for length in (0..value.len()).step_by(7) {
            assert!(open(&key(1), &value[..length]).is_err());
        }
        assert!(open(&key(1), &[&value[..], &[0; BLOCK]].concat()).is_err());
    }

    #[test]
    fn small_edits_do_not_change_the_length() {
        let sizes = [0, 1, 100, 3000].map(|size| sealed(size).1.len());
        assert_eq!(sizes, [HEADER + BLOCK + TAG; 4]);
        assert_eq!(sealed(5000).1.len(), HEADER + 2 * BLOCK + TAG);
    }

    #[test]
    fn padding_boundary_round_trips() {
        for size in BLOCK - 80..BLOCK + 8 {
            let (_, value) = sealed(size);
            assert!(open(&key(1), &value).unwrap().1 == sample(size), "{size}");
        }
    }

    #[test]
    fn repeated_saves_never_share_a_save_label() {
        let labels: std::collections::BTreeSet<_> =
            (0..1000).map(|_| sealed(1).0.mark.save).collect();
        assert_eq!(labels.len(), 1000);
    }

    #[test]
    fn unknown_versions_suites_and_zero_numbers_are_refused() {
        let (_, value) = sealed(1);
        for (range, replacement) in [
            (8..10, vec![0, 1]),
            (8..10, vec![0, 3]),
            (10..12, vec![0, 2]),
            (28..36, vec![0; 8]),
            (36..44, vec![0; 8]),
        ] {
            let mut changed = value.clone();
            changed[range].copy_from_slice(&replacement);
            assert_eq!(Header::parse(&changed), None);
        }
    }

    /// Only a key holder can make these, but one meaning must have one form.
    #[test]
    fn padding_and_length_have_one_accepted_form() {
        let header = sealed(1).0;
        let body = sample(1).encode().unwrap();
        let wrap = |length: usize, size: usize, last: u8| {
            let mut text = vec![0; size];
            text[..8].copy_from_slice(&(length as u64).to_be_bytes());
            text[8..8 + body.len()].copy_from_slice(&body);
            text[size - 1] = last;
            let head = header.bytes();
            let payload = Payload {
                msg: &text,
                aad: &head,
            };
            let nonce = XNonce::from(header.mark.save);
            let encrypted = key(1).cipher().encrypt(&nonce, payload).unwrap();
            open(&key(1), &[&head[..], &encrypted].concat()).is_ok()
        };
        assert!(wrap(body.len(), BLOCK, 0));
        assert!(!wrap(body.len(), BLOCK, 1), "padding must be zero");
        assert!(!wrap(body.len(), 2 * BLOCK, 0), "padding must be shortest");
        assert!(!wrap(body.len() + 1, BLOCK, 0), "length must be exact");
        assert!(!wrap(usize::MAX, BLOCK, 0), "length must fit");
    }
}
