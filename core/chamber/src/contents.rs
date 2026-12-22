// SPDX-License-Identifier: GPL-3.0-only
//! What one chamber holds, and its only accepted byte encoding.
//!
//! This is a snapshot for storage. The catalog remains the authority for how
//! records, links and references may change.

use goreecloud_vault_catalog::reference_review::CredentialReference;
use goreecloud_vault_catalog::{RecordId, RecordKind};
use zeroize::Zeroizing;

pub const MAX_RECORDS: usize = 1 << 16;
pub const MAX_ITEMS: usize = 1 << 20;
pub const MAX_PAYLOAD: usize = 1 << 16;
pub const MAX_BODY: usize = 1 << 26;

/// No `Debug`: a payload would be printed.
#[derive(Clone, Eq, PartialEq)]
pub struct StoredRecord {
    pub id: RecordId,
    pub kind: RecordKind,
    pub payload: Zeroizing<Vec<u8>>,
}

#[derive(Clone, Eq, PartialEq)]
pub struct StoredReference {
    /// Canonical `vault://chamber/record` text.
    pub reference: String,
    pub record: RecordId,
    pub retired: bool,
}

/// Every list is strictly ascending, so equal contents have equal bytes.
#[derive(Clone, Default, Eq, PartialEq)]
pub struct Contents {
    pub records: Vec<StoredRecord>,
    /// Every record ever issued in this chamber, including removed ones.
    pub issued: Vec<RecordId>,
    pub links: Vec<(RecordId, RecordId)>,
    pub references: Vec<StoredReference>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidContents;

/// Storage codes. Never renumber or reuse one; add new kinds at the end.
fn code(kind: RecordKind) -> u64 {
    match kind {
        RecordKind::Password => 1,
        RecordKind::Passkey => 2,
        RecordKind::Totp => 3,
        RecordKind::Hotp => 4,
        RecordKind::RecoveryCode => 5,
        RecordKind::SecureNote => 6,
        RecordKind::Username => 7,
        RecordKind::Pin => 8,
        RecordKind::SshKey => 9,
        RecordKind::ApiKey => 10,
        RecordKind::AccessToken => 11,
        RecordKind::OAuthCredential => 12,
        RecordKind::WebhookSecret => 13,
        RecordKind::DatabaseCredential => 14,
        RecordKind::VpnCredential => 15,
        RecordKind::ServiceAccount => 16,
        RecordKind::SigningKey => 17,
        RecordKind::EncryptionKey => 18,
        RecordKind::Certificate => 19,
        RecordKind::RecoveryKey => 20,
        RecordKind::IdentityDocument => 21,
        RecordKind::PaymentRecord => 22,
        RecordKind::SoftwareLicense => 23,
        RecordKind::CustomRecord => 24,
    }
}

/// Everything before the last slash; the text is checked separately.
fn chamber_name(reference: &str) -> Option<&str> {
    reference.rsplit_once('/').map(|(chamber, _)| chamber)
}

fn ascending<T: Ord>(items: impl Iterator<Item = T>) -> bool {
    items.is_sorted_by(|a, b| a < b)
}

impl Contents {
    pub fn validate(&self) -> Result<(), InvalidContents> {
        let active = |id: &RecordId| self.records.binary_search_by_key(id, |r| r.id).is_ok();
        let issued = |id: &RecordId| self.issued.binary_search(id).is_ok();
        let sound = self.records.len() <= MAX_RECORDS
            && self.issued.len() <= MAX_ITEMS
            && self.links.len() <= MAX_ITEMS
            && self.references.len() <= MAX_ITEMS
            && ascending(self.records.iter().map(|r| r.id))
            && ascending(self.issued.iter())
            && ascending(self.links.iter())
            && ascending(self.references.iter().map(|r| &r.reference))
            && self
                .records
                .iter()
                .all(|r| r.payload.len() <= MAX_PAYLOAD && issued(&r.id))
            && self
                .links
                .iter()
                .all(|(a, b)| a < b && active(a) && active(b))
            && self.references.iter().all(|r| {
                CredentialReference::parse(&r.reference).is_ok()
                    && issued(&r.record)
                    && (r.retired || active(&r.record))
            })
            && self
                .references
                .windows(2)
                .all(|pair| chamber_name(&pair[0].reference) == chamber_name(&pair[1].reference));
        sound.then_some(()).ok_or(InvalidContents)
    }

    pub fn encode(&self) -> Result<Zeroizing<Vec<u8>>, InvalidContents> {
        self.validate()?;
        // Sized first: a growing buffer would leave plaintext copies behind.
        let size = 32
            + self
                .records
                .iter()
                .map(|r| 24 + r.payload.len())
                .sum::<usize>()
            + self.issued.len() * 8
            + self.links.len() * 16
            + self
                .references
                .iter()
                .map(|r| 24 + r.reference.len())
                .sum::<usize>();
        if size > MAX_BODY {
            return Err(InvalidContents);
        }
        let mut out = Zeroizing::new(Vec::with_capacity(size));
        let number = |out: &mut Vec<u8>, n: u64| out.extend_from_slice(&n.to_be_bytes());
        number(&mut out, self.records.len() as u64);
        for r in &self.records {
            number(&mut out, r.id.get());
            number(&mut out, code(r.kind));
            number(&mut out, r.payload.len() as u64);
            out.extend_from_slice(&r.payload);
        }
        number(&mut out, self.issued.len() as u64);
        for id in &self.issued {
            number(&mut out, id.get());
        }
        number(&mut out, self.links.len() as u64);
        for (a, b) in &self.links {
            number(&mut out, a.get());
            number(&mut out, b.get());
        }
        number(&mut out, self.references.len() as u64);
        for r in &self.references {
            number(&mut out, r.reference.len() as u64);
            out.extend_from_slice(r.reference.as_bytes());
            number(&mut out, r.record.get());
            number(&mut out, r.retired.into());
        }
        debug_assert_eq!(out.len(), size);
        Ok(out)
    }

    /// Accept only bytes that [`Contents::encode`] could have produced.
    pub fn decode(bytes: &[u8]) -> Result<Self, InvalidContents> {
        let mut reader = Reader(bytes);
        let contents = reader.contents().ok_or(InvalidContents)?;
        if !reader.0.is_empty() {
            return Err(InvalidContents);
        }
        contents.validate()?;
        Ok(contents)
    }
}

/// Reads authenticated bytes, and still trusts no count or length in them.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn number(&mut self) -> Option<u64> {
        let (head, rest) = self.0.split_first_chunk()?;
        self.0 = rest;
        Some(u64::from_be_bytes(*head))
    }

    fn bytes(&mut self, max: usize) -> Option<&'a [u8]> {
        let length = usize::try_from(self.number()?).ok()?;
        let (head, rest) = self.0.split_at_checked(length).filter(|_| length <= max)?;
        self.0 = rest;
        Some(head)
    }

    fn id(&mut self) -> Option<RecordId> {
        RecordId::new(self.number()?)
    }

    /// The count is checked against the bytes left before anything is stored.
    fn list<T>(
        &mut self,
        smallest: usize,
        mut item: impl FnMut(&mut Self) -> Option<T>,
    ) -> Option<Vec<T>> {
        let count = usize::try_from(self.number()?).ok()?;
        if count > self.0.len() / smallest {
            return None;
        }
        (0..count).map(|_| item(self)).collect()
    }

    fn contents(&mut self) -> Option<Contents> {
        Some(Contents {
            records: self.list(24, |r| {
                let id = r.id()?;
                let wanted = r.number()?;
                Some(StoredRecord {
                    id,
                    kind: RecordKind::ALL.into_iter().find(|&k| code(k) == wanted)?,
                    payload: Zeroizing::new(r.bytes(MAX_PAYLOAD)?.to_vec()),
                })
            })?,
            issued: self.list(8, Self::id)?,
            links: self.list(16, |r| Some((r.id()?, r.id()?)))?,
            references: self.list(24, |r| {
                Some(StoredReference {
                    reference: str::from_utf8(r.bytes(MAX_PAYLOAD)?).ok()?.to_owned(),
                    record: r.id()?,
                    retired: match r.number()? {
                        0 => false,
                        1 => true,
                        _ => return None,
                    },
                })
            })?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u64) -> RecordId {
        RecordId::new(n).unwrap()
    }

    fn sample() -> Contents {
        Contents {
            records: vec![
                StoredRecord {
                    id: id(1),
                    kind: RecordKind::Password,
                    payload: Zeroizing::new(b"synthetic".to_vec()),
                },
                StoredRecord {
                    id: id(3),
                    kind: RecordKind::CustomRecord,
                    payload: Zeroizing::new(Vec::new()),
                },
            ],
            issued: vec![id(1), id(2), id(3)],
            links: vec![(id(1), id(3))],
            references: vec![
                StoredReference {
                    reference: "vault://example/first".into(),
                    record: id(1),
                    retired: false,
                },
                StoredReference {
                    reference: "vault://example/removed".into(),
                    record: id(2),
                    retired: true,
                },
            ],
        }
    }

    /// Fixed bytes. A failure here means stored chambers would stop opening.
    #[test]
    fn encoding_is_stable() {
        let mut expected = Vec::new();
        let mut add = |parts: &[&[u8]]| parts.iter().for_each(|p| expected.extend_from_slice(p));
        let n = |value: u8| [0, 0, 0, 0, 0, 0, 0, value];
        add(&[
            &n(2),
            &n(1),
            &n(1),
            &n(9),
            b"synthetic",
            &n(3),
            &n(24),
            &n(0),
        ]);
        add(&[&n(3), &n(1), &n(2), &n(3), &n(1), &n(1), &n(3), &n(2)]);
        add(&[&n(21), b"vault://example/first", &n(1), &n(0)]);
        add(&[&n(23), b"vault://example/removed", &n(2), &n(1)]);
        assert!(*sample().encode().unwrap() == expected);
        assert!(Contents::decode(&expected) == Ok(sample()));
    }

    #[test]
    fn kind_codes_are_one_to_twenty_four_in_order() {
        let codes: Vec<u64> = RecordKind::ALL.into_iter().map(code).collect();
        assert_eq!(codes, (1..=24).collect::<Vec<_>>());
    }

    #[test]
    fn inconsistent_contents_are_refused() {
        type Change = fn(&mut Contents);
        let changes: [(&str, Change); 17] = [
            ("records out of order", |c| c.records.reverse()),
            ("duplicate record", |c| c.records[1] = c.records[0].clone()),
            ("record never issued", |c| c.issued.retain(|&i| i != id(1))),
            ("issued out of order", |c| c.issued.reverse()),
            ("duplicate issue", |c| c.issued[1] = id(1)),
            // These two leave every lookup working, so only order is wrong.
            ("later issues out of order", |c| {
                c.issued.extend([id(9), id(8)])
            }),
            ("later issue repeated", |c| c.issued.extend([id(9), id(9)])),
            ("link to removed record", |c| c.links[0].1 = id(2)),
            ("link reversed", |c| c.links[0] = (id(3), id(1))),
            ("link to itself", |c| c.links[0] = (id(1), id(1))),
            ("duplicate link", |c| c.links.push((id(1), id(3)))),
            ("references out of order", |c| c.references.reverse()),
            ("malformed reference", |c| {
                c.references[0].reference = "vault://Example/first".into()
            }),
            ("two chamber names", |c| {
                c.references[1].reference = "vault://other/removed".into()
            }),
            ("reference never issued", |c| c.references[1].record = id(9)),
            ("live reference to removed record", |c| {
                c.references[1].retired = false
            }),
            ("oversized payload", |c| {
                c.records[0].payload = Zeroizing::new(vec![0; MAX_PAYLOAD + 1])
            }),
        ];
        assert!(sample().validate().is_ok());
        for (name, change) in changes {
            let mut contents = sample();
            change(&mut contents);
            assert!(contents.encode().is_err(), "{name}");
        }
    }

    #[test]
    fn truncated_extended_and_oversized_bytes_are_refused() {
        let good = sample().encode().unwrap();
        for length in 0..good.len() {
            assert!(Contents::decode(&good[..length]).is_err());
        }
        assert!(Contents::decode(&[&good[..], &[0]].concat()).is_err());
        assert!(Contents::decode(&[0xff; 64]).is_err());
    }

    /// Changed bytes either fail or mean exactly what they say: no panic, and
    /// no second encoding of the same contents.
    #[test]
    fn changed_bytes_never_panic_or_alias_another_encoding() {
        let good = sample().encode().unwrap();
        let mut random = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next = move || {
            random ^= random << 13;
            random ^= random >> 7;
            random ^= random << 17;
            random as usize
        };
        let mut accepted = 0;
        for _ in 0..200_000 {
            let mut bytes = good.to_vec();
            for _ in 0..1 + next() % 4 {
                let at = next() % bytes.len();
                match next() % 4 {
                    0 => bytes[at] = next() as u8,
                    1 => bytes[at] ^= 1 << (next() % 8),
                    2 => bytes.truncate(at + 1),
                    _ => bytes.insert(at, next() as u8),
                }
            }
            if let Ok(contents) = Contents::decode(&bytes) {
                accepted += 1;
                assert!(*contents.encode().unwrap() == bytes);
            }
        }
        assert!(
            accepted > 0,
            "some changes stay valid, such as payload bytes"
        );
    }
}
