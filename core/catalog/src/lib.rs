// SPDX-License-Identifier: GPL-3.0-only
//! In-memory credential metadata catalog. Not an authentication or encryption boundary.
//! Deliberately contains no names, account data, secrets, persistence or network APIs.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU64;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct ChamberId(NonZeroU64);

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct RecordId(NonZeroU64);

impl ChamberId {
    pub fn new(value: u64) -> Option<Self> {
        NonZeroU64::new(value).map(Self)
    }
}

impl RecordId {
    pub fn new(value: u64) -> Option<Self> {
        NonZeroU64::new(value).map(Self)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecordKind {
    Password,
    Passkey,
    Totp,
    Hotp,
    RecoveryCode,
    SecureNote,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CatalogError {
    DuplicateChamber,
    UnknownChamber,
    DuplicateRecord,
    UnknownRecord,
    ChamberNotEmpty,
    CapacityExceeded,
}

/// An in-memory catalog with explicit chamber selection and bounded cardinality.
/// Callers must separately authenticate and authorize every operation. Chamber
/// selection is a consistency constraint, not proof of access permission.
/// IDs are supplied by the caller; this crate does not allocate identities.
pub struct Catalog {
    chambers: BTreeSet<ChamberId>,
    records: BTreeMap<ChamberId, BTreeMap<RecordId, RecordKind>>,
    ids: BTreeSet<RecordId>,
    max_chambers: usize,
    max_records: usize,
}

impl Catalog {
    pub fn new(max_chambers: usize, max_records: usize) -> Self {
        Self {
            chambers: BTreeSet::new(),
            records: BTreeMap::new(),
            ids: BTreeSet::new(),
            max_chambers,
            max_records,
        }
    }

    pub fn add_chamber(&mut self, chamber: ChamberId) -> Result<(), CatalogError> {
        if self.chambers.contains(&chamber) {
            return Err(CatalogError::DuplicateChamber);
        }
        if self.chambers.len() >= self.max_chambers {
            return Err(CatalogError::CapacityExceeded);
        }
        self.chambers.insert(chamber);
        self.records.insert(chamber, BTreeMap::new());
        Ok(())
    }

    pub fn add_record(
        &mut self,
        chamber: ChamberId,
        id: RecordId,
        kind: RecordKind,
    ) -> Result<(), CatalogError> {
        let records = self
            .records
            .get_mut(&chamber)
            .ok_or(CatalogError::UnknownChamber)?;
        if self.ids.contains(&id) {
            return Err(CatalogError::DuplicateRecord);
        }
        if self.ids.len() >= self.max_records {
            return Err(CatalogError::CapacityExceeded);
        }
        records.insert(id, kind);
        self.ids.insert(id);
        Ok(())
    }

    pub fn record(&self, chamber: ChamberId, id: RecordId) -> Result<RecordKind, CatalogError> {
        self.records
            .get(&chamber)
            .ok_or(CatalogError::UnknownChamber)?
            .get(&id)
            .copied()
            .ok_or(CatalogError::UnknownRecord)
    }

    pub fn records(
        &self,
        chamber: ChamberId,
    ) -> Result<impl Iterator<Item = (RecordId, RecordKind)> + '_, CatalogError> {
        Ok(self
            .records
            .get(&chamber)
            .ok_or(CatalogError::UnknownChamber)?
            .iter()
            .map(|(&id, &kind)| (id, kind)))
    }

    pub fn remove_record(
        &mut self,
        chamber: ChamberId,
        id: RecordId,
    ) -> Result<RecordKind, CatalogError> {
        let kind = self
            .records
            .get_mut(&chamber)
            .ok_or(CatalogError::UnknownChamber)?
            .remove(&id)
            .ok_or(CatalogError::UnknownRecord)?;
        self.ids.remove(&id);
        Ok(kind)
    }

    pub fn remove_empty_chamber(&mut self, chamber: ChamberId) -> Result<(), CatalogError> {
        let records = self
            .records
            .get(&chamber)
            .ok_or(CatalogError::UnknownChamber)?;
        if !records.is_empty() {
            return Err(CatalogError::ChamberNotEmpty);
        }
        self.records.remove(&chamber);
        self.chambers.remove(&chamber);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn chamber(n: u64) -> ChamberId {
        ChamberId::new(n).unwrap()
    }
    fn record(n: u64) -> RecordId {
        RecordId::new(n).unwrap()
    }
    fn fixture() -> Catalog {
        let mut c = Catalog::new(2, 3);
        c.add_chamber(chamber(1)).unwrap();
        c.add_chamber(chamber(2)).unwrap();
        c
    }

    #[test]
    fn rejects_zero_ids() {
        assert_eq!(ChamberId::new(0), None);
        assert_eq!(RecordId::new(0), None);
    }

    #[test]
    fn stores_typed_metadata() {
        let mut c = fixture();
        c.add_record(chamber(1), record(1), RecordKind::Password)
            .unwrap();
        assert_eq!(c.record(chamber(1), record(1)), Ok(RecordKind::Password));
    }

    #[test]
    fn unknown_chamber_rejects_insert() {
        let mut c = fixture();
        assert_eq!(
            c.add_record(chamber(3), record(1), RecordKind::Totp),
            Err(CatalogError::UnknownChamber)
        );
        c.add_record(chamber(1), record(1), RecordKind::Totp)
            .unwrap();
    }

    #[test]
    fn wrong_chamber_does_not_resolve_record() {
        let mut c = fixture();
        c.add_record(chamber(1), record(1), RecordKind::Totp)
            .unwrap();
        assert_eq!(
            c.record(chamber(2), record(1)),
            Err(CatalogError::UnknownRecord)
        );
        assert_eq!(c.records(chamber(2)).unwrap().count(), 0);
    }

    #[test]
    fn wrong_chamber_removal_preserves_record() {
        let mut c = fixture();
        c.add_record(chamber(1), record(1), RecordKind::Passkey)
            .unwrap();
        assert_eq!(
            c.remove_record(chamber(2), record(1)),
            Err(CatalogError::UnknownRecord)
        );
        assert_eq!(c.record(chamber(1), record(1)), Ok(RecordKind::Passkey));
    }

    #[test]
    fn duplicate_does_not_overwrite() {
        let mut c = fixture();
        c.add_record(chamber(1), record(1), RecordKind::Password)
            .unwrap();
        for id in [chamber(1), chamber(2)] {
            assert_eq!(
                c.add_record(id, record(1), RecordKind::Totp),
                Err(CatalogError::DuplicateRecord)
            );
        }
        assert_eq!(c.record(chamber(1), record(1)), Ok(RecordKind::Password));
    }

    #[test]
    fn duplicate_chamber_does_not_clear_records() {
        let mut c = fixture();
        c.add_record(chamber(1), record(1), RecordKind::SecureNote)
            .unwrap();
        assert_eq!(
            c.add_chamber(chamber(1)),
            Err(CatalogError::DuplicateChamber)
        );
        assert_eq!(c.record(chamber(1), record(1)), Ok(RecordKind::SecureNote));
    }

    #[test]
    fn capacity_is_bounded() {
        let mut c = fixture();
        assert_eq!(
            c.add_chamber(chamber(3)),
            Err(CatalogError::CapacityExceeded)
        );
        for i in 1..=3 {
            c.add_record(chamber(1), record(i), RecordKind::Totp)
                .unwrap();
        }
        assert_eq!(
            c.add_record(chamber(2), record(4), RecordKind::Totp),
            Err(CatalogError::CapacityExceeded)
        );
        c.remove_record(chamber(1), record(1)).unwrap();
        c.add_record(chamber(2), record(4), RecordKind::Totp)
            .unwrap();
    }

    #[test]
    fn nonempty_chamber_cannot_be_removed() {
        let mut c = fixture();
        c.add_record(chamber(1), record(1), RecordKind::Hotp)
            .unwrap();
        assert_eq!(
            c.remove_empty_chamber(chamber(1)),
            Err(CatalogError::ChamberNotEmpty)
        );
        assert_eq!(c.record(chamber(1), record(1)), Ok(RecordKind::Hotp));
        c.remove_record(chamber(1), record(1)).unwrap();
        c.remove_empty_chamber(chamber(1)).unwrap();
        assert_eq!(
            c.record(chamber(1), record(1)),
            Err(CatalogError::UnknownChamber)
        );
    }

    #[test]
    fn enumeration_is_chamber_scoped_and_ordered() {
        let mut c = fixture();
        c.add_record(chamber(1), record(3), RecordKind::RecoveryCode)
            .unwrap();
        c.add_record(chamber(1), record(1), RecordKind::Password)
            .unwrap();
        c.add_record(chamber(2), record(2), RecordKind::Totp)
            .unwrap();
        assert_eq!(
            c.records(chamber(1)).unwrap().collect::<Vec<_>>(),
            vec![
                (record(1), RecordKind::Password),
                (record(3), RecordKind::RecoveryCode)
            ]
        );
        assert_eq!(
            c.records(chamber(2)).unwrap().collect::<Vec<_>>(),
            vec![(record(2), RecordKind::Totp)]
        );
    }

    #[test]
    fn zero_capacity_fails_closed() {
        let mut c = Catalog::new(0, 0);
        assert_eq!(
            c.add_chamber(chamber(1)),
            Err(CatalogError::CapacityExceeded)
        );
        let mut c = Catalog::new(1, 0);
        c.add_chamber(chamber(1)).unwrap();
        assert_eq!(
            c.add_record(chamber(1), record(1), RecordKind::Totp),
            Err(CatalogError::CapacityExceeded)
        );
    }

    #[test]
    fn removal_releases_capacity_but_not_other_records() {
        let mut c = fixture();
        c.add_record(chamber(1), record(1), RecordKind::Password)
            .unwrap();
        c.add_record(chamber(2), record(2), RecordKind::Passkey)
            .unwrap();
        assert_eq!(
            c.remove_record(chamber(1), record(1)),
            Ok(RecordKind::Password)
        );
        assert_eq!(
            c.remove_record(chamber(1), record(1)),
            Err(CatalogError::UnknownRecord)
        );
        assert_eq!(c.record(chamber(2), record(2)), Ok(RecordKind::Passkey));
    }
}
