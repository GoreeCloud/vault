// SPDX-License-Identifier: GPL-3.0-only
//! In-memory credential metadata catalog. Not an authentication or encryption boundary.
//! Deliberately contains no account data, secrets, persistence or network APIs.
//! The separate reference review module handles synthetic aliases only.

#![forbid(unsafe_code)]

pub mod admin_inventory;
pub mod reference_review;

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

    pub fn get(self) -> u64 {
        self.0.get()
    }
}

impl RecordId {
    pub fn new(value: u64) -> Option<Self> {
        NonZeroU64::new(value).map(Self)
    }

    pub fn get(self) -> u64 {
        self.0.get()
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
    Username,
    Pin,
    SshKey,
    ApiKey,
    AccessToken,
    OAuthCredential,
    WebhookSecret,
    DatabaseCredential,
    VpnCredential,
    ServiceAccount,
    SigningKey,
    EncryptionKey,
    Certificate,
    RecoveryKey,
    IdentityDocument,
    PaymentRecord,
    SoftwareLicense,
    CustomRecord,
}

impl RecordKind {
    /// Supported in-memory metadata kinds; not a stable storage or wire encoding.
    pub const ALL: [Self; 24] = [
        Self::Password,
        Self::Passkey,
        Self::Totp,
        Self::Hotp,
        Self::RecoveryCode,
        Self::SecureNote,
        Self::Username,
        Self::Pin,
        Self::SshKey,
        Self::ApiKey,
        Self::AccessToken,
        Self::OAuthCredential,
        Self::WebhookSecret,
        Self::DatabaseCredential,
        Self::VpnCredential,
        Self::ServiceAccount,
        Self::SigningKey,
        Self::EncryptionKey,
        Self::Certificate,
        Self::RecoveryKey,
        Self::IdentityDocument,
        Self::PaymentRecord,
        Self::SoftwareLicense,
        Self::CustomRecord,
    ];

    fn count_index(self) -> usize {
        match self {
            Self::Password => 0,
            Self::Passkey => 1,
            Self::Totp => 2,
            Self::Hotp => 3,
            Self::RecoveryCode => 4,
            Self::SecureNote => 5,
            Self::Username => 6,
            Self::Pin => 7,
            Self::SshKey => 8,
            Self::ApiKey => 9,
            Self::AccessToken => 10,
            Self::OAuthCredential => 11,
            Self::WebhookSecret => 12,
            Self::DatabaseCredential => 13,
            Self::VpnCredential => 14,
            Self::ServiceAccount => 15,
            Self::SigningKey => 16,
            Self::EncryptionKey => 17,
            Self::Certificate => 18,
            Self::RecoveryKey => 19,
            Self::IdentityDocument => 20,
            Self::PaymentRecord => 21,
            Self::SoftwareLicense => 22,
            Self::CustomRecord => 23,
        }
    }
}

/// Point-in-time counts for one chamber. These counts are sensitive metadata.
/// They grant no access and must not be exposed without separate authorization.
pub struct ChamberSummary {
    counts: [usize; RecordKind::ALL.len()],
}

impl ChamberSummary {
    pub fn count(&self, kind: RecordKind) -> usize {
        self.counts[kind.count_index()]
    }

    pub fn total(&self) -> usize {
        self.counts.iter().sum()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CatalogError {
    DuplicateChamber,
    UnknownChamber,
    DuplicateRecord,
    UnknownRecord,
    ChamberNotEmpty,
    CapacityExceeded,
    RetiredChamber,
    RetiredRecord,
    IdentityBudgetExceeded,
    SelfLink,
    DuplicateLink,
    UnknownLink,
    LinkCapacityExceeded,
    InconsistentState,
    InvalidPageLimit,
}

/// Caller-selected bounds for reconstructing an in-memory checkpoint.
#[derive(Clone, Copy)]
pub struct CatalogLimits {
    pub chambers: usize,
    pub records: usize,
    pub issued_chambers: usize,
    pub issued_records: usize,
    pub links: usize,
}

/// Opaque typed metadata checkpoint for synthetic in-memory reconstruction.
/// No byte encoding, file format, authentication, Debug or Clone implementation.
/// Contains sensitive metadata; protect its lifetime and prevent stale restore
/// separately. A checkpoint cannot prove freshness or authorize disclosure.
pub struct CatalogCheckpoint {
    chambers: Vec<ChamberId>,
    records: Vec<(ChamberId, RecordId, RecordKind)>,
    issued_chambers: Vec<ChamberId>,
    issued_records: Vec<(RecordId, ChamberId)>,
    links: Vec<(ChamberId, RecordId, RecordId)>,
}

impl CatalogCheckpoint {
    /// Assemble one chamber from separately stored parts. Nothing is checked
    /// here; [`Catalog::from_checkpoint`] refuses any inconsistency. The caller
    /// must already have authenticated the parts and their freshness.
    pub fn single_chamber(
        chamber: ChamberId,
        records: impl IntoIterator<Item = (RecordId, RecordKind)>,
        issued: impl IntoIterator<Item = RecordId>,
        links: impl IntoIterator<Item = (RecordId, RecordId)>,
    ) -> Self {
        Self {
            chambers: vec![chamber],
            records: records
                .into_iter()
                .map(|(id, kind)| (chamber, id, kind))
                .collect(),
            issued_chambers: vec![chamber],
            issued_records: issued.into_iter().map(|id| (id, chamber)).collect(),
            links: links.into_iter().map(|(a, b)| (chamber, a, b)).collect(),
        }
    }
}

/// An in-memory catalog with explicit chamber selection and bounded cardinality.
/// Callers must separately authenticate and authorize every operation. Chamber
/// selection is a consistency constraint, not proof of access permission.
/// IDs are supplied by the caller. Issued IDs are retained for the lifetime
/// of this catalog, even after removal. Explicit lifetime budgets bound the
/// retained identity sets; removal never consumes additional budget.
/// Each issued record ID permanently retains the chamber that first held it,
/// so a removed record can never be attributed to a different chamber.
/// A validated in-memory checkpoint can carry this history to reconstruction.
/// No durable, freshness or cross-device guarantee is provided.
pub struct Catalog {
    chambers: BTreeSet<ChamberId>,
    records: BTreeMap<ChamberId, BTreeMap<RecordId, RecordKind>>,
    ids: BTreeSet<RecordId>,
    max_chambers: usize,
    max_records: usize,
    issued_chambers: BTreeSet<ChamberId>,
    issued_records: BTreeMap<RecordId, ChamberId>,
    max_issued_chambers: usize,
    max_issued_records: usize,
    links: BTreeSet<(ChamberId, RecordId, RecordId)>,
    max_links: usize,
}

impl Catalog {
    pub fn new(
        max_chambers: usize,
        max_records: usize,
        max_issued_chambers: usize,
        max_issued_records: usize,
        max_links: usize,
    ) -> Self {
        Self {
            chambers: BTreeSet::new(),
            records: BTreeMap::new(),
            ids: BTreeSet::new(),
            max_chambers,
            max_records,
            issued_chambers: BTreeSet::new(),
            issued_records: BTreeMap::new(),
            max_issued_chambers,
            max_issued_records,
            links: BTreeSet::new(),
            max_links,
        }
    }

    /// Capture only the validated in-memory metadata model.
    /// Does not create a persistent backup or an authenticated snapshot.
    pub fn checkpoint(&self) -> Result<CatalogCheckpoint, CatalogError> {
        self.validate()?;
        Ok(CatalogCheckpoint {
            chambers: self.chambers.iter().copied().collect(),
            records: self
                .records
                .iter()
                .flat_map(|(&chamber, records)| {
                    records.iter().map(move |(&id, &kind)| (chamber, id, kind))
                })
                .collect(),
            issued_chambers: self.issued_chambers.iter().copied().collect(),
            issued_records: self
                .issued_records
                .iter()
                .map(|(&id, &chamber)| (id, chamber))
                .collect(),
            links: self.links.iter().copied().collect(),
        })
    }

    /// Consume a trusted typed checkpoint, rebuilding indexes without accepting
    /// bounds from the checkpoint. Failure returns no partially restored catalog.
    /// This is not an untrusted-input parser or a security boundary.
    pub fn from_checkpoint(
        checkpoint: CatalogCheckpoint,
        limits: CatalogLimits,
    ) -> Result<Self, CatalogError> {
        if checkpoint.chambers.len() > limits.chambers || checkpoint.records.len() > limits.records
        {
            return Err(CatalogError::CapacityExceeded);
        }
        if checkpoint.issued_chambers.len() > limits.issued_chambers
            || checkpoint.issued_records.len() > limits.issued_records
        {
            return Err(CatalogError::IdentityBudgetExceeded);
        }
        if checkpoint.links.len() > limits.links {
            return Err(CatalogError::LinkCapacityExceeded);
        }

        let mut catalog = Self::new(
            limits.chambers,
            limits.records,
            limits.issued_chambers,
            limits.issued_records,
            limits.links,
        );
        let invalid = CatalogError::InconsistentState;
        for chamber in checkpoint.chambers {
            catalog.add_chamber(chamber).map_err(|_| invalid)?;
        }
        for (chamber, id, kind) in checkpoint.records {
            catalog.add_record(chamber, id, kind).map_err(|_| invalid)?;
        }
        let mut issued_chambers = BTreeSet::new();
        for chamber in checkpoint.issued_chambers {
            if !issued_chambers.insert(chamber) {
                return Err(invalid);
            }
        }
        let mut issued_records = BTreeMap::new();
        for (id, chamber) in checkpoint.issued_records {
            if issued_records.insert(id, chamber).is_some() {
                return Err(invalid);
            }
        }
        catalog.issued_chambers = issued_chambers;
        catalog.issued_records = issued_records;
        for (chamber, first, second) in checkpoint.links {
            if first >= second {
                return Err(invalid);
            }
            catalog
                .link_records(chamber, first, second)
                .map_err(|_| invalid)?;
        }
        catalog.validate()?;
        Ok(catalog)
    }

    /// Validate internal metadata consistency before future persistence handoff.
    /// This checks structure only, not trust, access, authenticity or freshness.
    pub fn validate(&self) -> Result<(), CatalogError> {
        let invalid = CatalogError::InconsistentState;
        if self.chambers.len() > self.max_chambers
            || self.ids.len() > self.max_records
            || self.issued_chambers.len() > self.max_issued_chambers
            || self.issued_records.len() > self.max_issued_records
            || self.links.len() > self.max_links
            || self.chambers.len() != self.records.len()
            || !self.chambers.is_subset(&self.issued_chambers)
        {
            return Err(invalid);
        }
        // Retired records may name a retired chamber, never one not issued here.
        if !self
            .issued_records
            .values()
            .all(|chamber| self.issued_chambers.contains(chamber))
        {
            return Err(invalid);
        }

        let mut observed = BTreeSet::new();
        for (chamber, records) in &self.records {
            if !self.chambers.contains(chamber) {
                return Err(invalid);
            }
            for id in records.keys() {
                if !self.ids.contains(id)
                    || !observed.insert(*id)
                    || self.issued_records.get(id) != Some(chamber)
                {
                    return Err(invalid);
                }
            }
        }
        if observed != self.ids {
            return Err(invalid);
        }

        for &(chamber, first, second) in &self.links {
            if first >= second || self.link_key(chamber, first, second).is_err() {
                return Err(invalid);
            }
        }
        Ok(())
    }

    pub fn add_chamber(&mut self, chamber: ChamberId) -> Result<(), CatalogError> {
        if self.chambers.contains(&chamber) {
            return Err(CatalogError::DuplicateChamber);
        }
        if self.chambers.len() >= self.max_chambers {
            return Err(CatalogError::CapacityExceeded);
        }
        if self.issued_chambers.contains(&chamber) {
            return Err(CatalogError::RetiredChamber);
        }
        if self.issued_chambers.len() >= self.max_issued_chambers {
            return Err(CatalogError::IdentityBudgetExceeded);
        }
        self.issued_chambers.insert(chamber);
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
        if self.issued_records.contains_key(&id) {
            return Err(CatalogError::RetiredRecord);
        }
        if self.issued_records.len() >= self.max_issued_records {
            return Err(CatalogError::IdentityBudgetExceeded);
        }
        self.issued_records.insert(id, chamber);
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

    /// Every record ever issued in an existing chamber, ascending, including
    /// removed ones. Work is bounded by all issued records in the catalog.
    pub fn issued_in(
        &self,
        chamber: ChamberId,
    ) -> Result<impl Iterator<Item = RecordId> + '_, CatalogError> {
        if !self.chambers.contains(&chamber) {
            return Err(CatalogError::UnknownChamber);
        }
        Ok(self
            .issued_records
            .iter()
            .filter(move |&(_, &original)| original == chamber)
            .map(|(&id, _)| id))
    }

    /// Every link in an existing chamber, ascending, lower record first.
    pub fn links_in(
        &self,
        chamber: ChamberId,
    ) -> Result<impl Iterator<Item = (RecordId, RecordId)> + '_, CatalogError> {
        if !self.chambers.contains(&chamber) {
            return Err(CatalogError::UnknownChamber);
        }
        let (min, max) = (RecordId(NonZeroU64::MIN), RecordId(NonZeroU64::MAX));
        Ok(self
            .links
            .range((chamber, min, min)..=(chamber, max, max))
            .map(|&(_, a, b)| (a, b)))
    }

    /// Count record kinds in an explicitly selected chamber in one pass.
    /// Work is bounded by active records in that chamber; extra storage is fixed.
    /// The returned summary is not updated by later catalog mutations.
    pub fn chamber_summary(&self, chamber: ChamberId) -> Result<ChamberSummary, CatalogError> {
        let records = self
            .records
            .get(&chamber)
            .ok_or(CatalogError::UnknownChamber)?;
        let mut counts = [0; RecordKind::ALL.len()];
        for kind in records.values() {
            counts[kind.count_index()] += 1;
        }
        Ok(ChamberSummary { counts })
    }

    /// Maximum number of metadata entries in a single bounded page.
    pub const MAX_PAGE_SIZE: usize = 256;

    /// Borrow a bounded, ascending page after an exclusive record-ID cursor.
    /// A missing or retired cursor is a position, not a record lookup.
    /// Callers must independently authorize the chamber and every disclosure.
    /// Pages do not provide a stable snapshot across intervening mutations.
    pub fn records_after(
        &self,
        chamber: ChamberId,
        after: Option<RecordId>,
        limit: usize,
    ) -> Result<impl Iterator<Item = (RecordId, RecordKind)> + '_, CatalogError> {
        use std::ops::Bound::{Excluded, Unbounded};
        let records = self
            .records
            .get(&chamber)
            .ok_or(CatalogError::UnknownChamber)?;
        if !(1..=Self::MAX_PAGE_SIZE).contains(&limit) {
            return Err(CatalogError::InvalidPageLimit);
        }
        let lower = after.map_or(Unbounded, Excluded);
        Ok(records
            .range((lower, Unbounded))
            .take(limit)
            .map(|(&id, &kind)| (id, kind)))
    }

    /// Link two existing metadata records in the same chamber. Links are
    /// undirected, bounded, and confer no access to either record.
    pub fn link_records(
        &mut self,
        chamber: ChamberId,
        first: RecordId,
        second: RecordId,
    ) -> Result<(), CatalogError> {
        let key = self.link_key(chamber, first, second)?;
        if self.links.contains(&key) {
            return Err(CatalogError::DuplicateLink);
        }
        if self.links.len() >= self.max_links {
            return Err(CatalogError::LinkCapacityExceeded);
        }
        self.links.insert(key);
        Ok(())
    }

    pub fn unlink_records(
        &mut self,
        chamber: ChamberId,
        first: RecordId,
        second: RecordId,
    ) -> Result<(), CatalogError> {
        let key = self.link_key(chamber, first, second)?;
        if !self.links.remove(&key) {
            return Err(CatalogError::UnknownLink);
        }
        Ok(())
    }

    pub fn linked_records(
        &self,
        chamber: ChamberId,
        id: RecordId,
    ) -> Result<impl Iterator<Item = RecordId> + '_, CatalogError> {
        self.record(chamber, id)?;
        let min = RecordId(NonZeroU64::MIN);
        let max = RecordId(NonZeroU64::MAX);
        Ok(self
            .links
            .range((chamber, min, min)..=(chamber, max, max))
            .filter_map(move |&(_, a, b)| {
                if a == id {
                    Some(b)
                } else if b == id {
                    Some(a)
                } else {
                    None
                }
            }))
    }

    fn link_key(
        &self,
        chamber: ChamberId,
        first: RecordId,
        second: RecordId,
    ) -> Result<(ChamberId, RecordId, RecordId), CatalogError> {
        self.record(chamber, first)?;
        self.record(chamber, second)?;
        if first == second {
            return Err(CatalogError::SelfLink);
        }
        Ok((chamber, first.min(second), first.max(second)))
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
        self.links
            .retain(|&(owner, a, b)| owner != chamber || (a != id && b != id));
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
        let mut c = Catalog::new(2, 3, 8, 16, 8);
        c.add_chamber(chamber(1)).unwrap();
        c.add_chamber(chamber(2)).unwrap();
        c
    }

    #[test]
    fn chamber_summary_counts_all_kinds_and_excludes_other_chambers() {
        let count = RecordKind::ALL.len();
        let mut c = Catalog::new(2, count + 2, 2, count + 2, 0);
        c.add_chamber(chamber(1)).unwrap();
        c.add_chamber(chamber(2)).unwrap();
        for (i, kind) in RecordKind::ALL.into_iter().enumerate() {
            c.add_record(chamber(1), record(i as u64 + 1), kind)
                .unwrap();
        }
        c.add_record(chamber(1), record(count as u64 + 1), RecordKind::Password)
            .unwrap();
        c.add_record(chamber(2), record(count as u64 + 2), RecordKind::Passkey)
            .unwrap();
        let first = c.chamber_summary(chamber(1)).unwrap();
        assert_eq!(first.total(), count + 1);
        for kind in RecordKind::ALL {
            assert_eq!(
                first.count(kind),
                if kind == RecordKind::Password { 2 } else { 1 }
            );
        }
        let second = c.chamber_summary(chamber(2)).unwrap();
        assert_eq!(second.total(), 1);
        assert_eq!(second.count(RecordKind::Passkey), 1);
        assert_eq!(second.count(RecordKind::Password), 0);
    }

    #[test]
    fn chamber_summary_reflects_removal_and_keeps_previous_snapshot() {
        let mut c = fixture();
        let empty = c.chamber_summary(chamber(1)).unwrap();
        assert_eq!(empty.total(), 0);
        c.add_record(chamber(1), record(1), RecordKind::Totp)
            .unwrap();
        let before = c.chamber_summary(chamber(1)).unwrap();
        c.remove_record(chamber(1), record(1)).unwrap();
        assert_eq!(before.total(), 1);
        assert_eq!(before.count(RecordKind::Totp), 1);
        let after = c.chamber_summary(chamber(1)).unwrap();
        assert_eq!(after.total(), 0);
        assert_eq!(after.count(RecordKind::Totp), 0);
    }

    #[test]
    fn chamber_summary_rejects_unknown_and_retired_chambers() {
        let mut c = fixture();
        assert!(matches!(
            c.chamber_summary(chamber(3)),
            Err(CatalogError::UnknownChamber)
        ));
        c.remove_empty_chamber(chamber(1)).unwrap();
        assert!(matches!(
            c.chamber_summary(chamber(1)),
            Err(CatalogError::UnknownChamber)
        ));
        assert_eq!(c.chamber_summary(chamber(2)).unwrap().total(), 0);
    }

    #[test]
    fn chamber_summary_is_reconstructed_from_checkpoint() {
        let mut c = fixture();
        c.add_record(chamber(1), record(1), RecordKind::SecureNote)
            .unwrap();
        c.add_record(chamber(2), record(2), RecordKind::Password)
            .unwrap();
        c.remove_record(chamber(2), record(2)).unwrap();
        let restored = Catalog::from_checkpoint(
            c.checkpoint().unwrap(),
            CatalogLimits {
                chambers: 2,
                records: 3,
                issued_chambers: 8,
                issued_records: 16,
                links: 8,
            },
        )
        .unwrap();
        let summary = restored.chamber_summary(chamber(1)).unwrap();
        assert_eq!(summary.total(), 1);
        assert_eq!(summary.count(RecordKind::SecureNote), 1);
        assert_eq!(restored.chamber_summary(chamber(2)).unwrap().total(), 0);
    }

    #[test]
    fn record_kind_indices_are_unique_and_complete() {
        let indices: BTreeSet<_> = RecordKind::ALL
            .iter()
            .map(|kind| kind.count_index())
            .collect();
        assert_eq!(indices, (0..RecordKind::ALL.len()).collect());
    }

    #[test]
    fn every_kind_survives_checkpoint_and_lookup() {
        let count = RecordKind::ALL.len();
        let mut c = Catalog::new(2, count, 2, count, 0);
        c.add_chamber(chamber(1)).unwrap();
        c.add_chamber(chamber(2)).unwrap();
        for (i, kind) in RecordKind::ALL.into_iter().enumerate() {
            c.add_record(chamber(1), record(i as u64 + 1), kind)
                .unwrap();
        }
        let restored = Catalog::from_checkpoint(
            c.checkpoint().unwrap(),
            CatalogLimits {
                chambers: 2,
                records: count,
                issued_chambers: 2,
                issued_records: count,
                links: 0,
            },
        )
        .unwrap();
        for (i, kind) in RecordKind::ALL.into_iter().enumerate() {
            let id = record(i as u64 + 1);
            assert_eq!(restored.record(chamber(1), id), Ok(kind));
            assert_eq!(
                restored.record(chamber(2), id),
                Err(CatalogError::UnknownRecord)
            );
            assert_eq!(restored.chamber_summary(chamber(1)).unwrap().count(kind), 1);
            assert_eq!(restored.chamber_summary(chamber(2)).unwrap().count(kind), 0);
        }
    }

    #[test]
    fn ssh_and_api_kinds_keep_distinct_lifecycle_and_relationships() {
        let mut c = fixture();
        c.add_record(chamber(1), record(1), RecordKind::SshKey)
            .unwrap();
        c.add_record(chamber(1), record(2), RecordKind::ApiKey)
            .unwrap();
        c.link_records(chamber(1), record(1), record(2)).unwrap();
        assert_eq!(c.record(chamber(1), record(1)), Ok(RecordKind::SshKey));
        assert_eq!(c.record(chamber(1), record(2)), Ok(RecordKind::ApiKey));
        assert_eq!(
            c.remove_record(chamber(1), record(1)),
            Ok(RecordKind::SshKey)
        );
        assert_eq!(c.linked_records(chamber(1), record(2)).unwrap().count(), 0);
        assert_eq!(
            c.add_record(chamber(2), record(1), RecordKind::ApiKey),
            Err(CatalogError::RetiredRecord)
        );
        let summary = c.chamber_summary(chamber(1)).unwrap();
        assert_eq!(summary.count(RecordKind::SshKey), 0);
        assert_eq!(summary.count(RecordKind::ApiKey), 1);
        assert_eq!(summary.total(), 1);
        c.validate().unwrap();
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
        let mut c = Catalog::new(0, 0, 8, 16, 8);
        assert_eq!(
            c.add_chamber(chamber(1)),
            Err(CatalogError::CapacityExceeded)
        );
        let mut c = Catalog::new(1, 0, 8, 16, 8);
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

    #[test]
    fn retired_record_cannot_be_reassigned_to_either_chamber() {
        let mut c = fixture();
        c.add_record(chamber(1), record(1), RecordKind::Password)
            .unwrap();
        c.remove_record(chamber(1), record(1)).unwrap();
        for id in [chamber(1), chamber(2)] {
            assert_eq!(
                c.add_record(id, record(1), RecordKind::Totp),
                Err(CatalogError::RetiredRecord)
            );
            assert_eq!(c.record(id, record(1)), Err(CatalogError::UnknownRecord));
        }
    }

    #[test]
    fn retired_chamber_cannot_be_recreated() {
        let mut c = fixture();
        c.remove_empty_chamber(chamber(1)).unwrap();
        assert_eq!(c.add_chamber(chamber(1)), Err(CatalogError::RetiredChamber));
        c.add_chamber(chamber(3)).unwrap();
        assert_eq!(
            c.records(chamber(1)).err(),
            Some(CatalogError::UnknownChamber)
        );
    }

    #[test]
    fn lifetime_budget_bounds_chamber_churn() {
        let mut c = Catalog::new(1, 1, 2, 2, 8);
        for n in 1..=2 {
            c.add_chamber(chamber(n)).unwrap();
            c.remove_empty_chamber(chamber(n)).unwrap();
        }
        assert_eq!(
            c.add_chamber(chamber(3)),
            Err(CatalogError::IdentityBudgetExceeded)
        );
    }

    #[test]
    fn lifetime_budget_bounds_record_churn_and_removal_still_works() {
        let mut c = Catalog::new(1, 1, 1, 2, 8);
        c.add_chamber(chamber(1)).unwrap();
        for n in 1..=2 {
            c.add_record(chamber(1), record(n), RecordKind::Totp)
                .unwrap();
            c.remove_record(chamber(1), record(n)).unwrap();
        }
        assert_eq!(
            c.add_record(chamber(1), record(3), RecordKind::Totp),
            Err(CatalogError::IdentityBudgetExceeded)
        );
        c.remove_empty_chamber(chamber(1)).unwrap();
    }

    #[test]
    fn failed_insert_does_not_consume_identity_budget() {
        let mut c = Catalog::new(1, 1, 1, 1, 8);
        assert_eq!(
            c.add_record(chamber(1), record(1), RecordKind::Totp),
            Err(CatalogError::UnknownChamber)
        );
        c.add_chamber(chamber(1)).unwrap();
        assert_eq!(
            c.add_chamber(chamber(2)),
            Err(CatalogError::CapacityExceeded)
        );
        c.add_record(chamber(1), record(1), RecordKind::Totp)
            .unwrap();
        assert_eq!(
            c.add_record(chamber(1), record(2), RecordKind::Password),
            Err(CatalogError::CapacityExceeded)
        );
        assert_eq!(c.record(chamber(1), record(1)), Ok(RecordKind::Totp));
    }

    #[test]
    fn zero_lifetime_budgets_refuse_new_identities() {
        let mut c = Catalog::new(1, 1, 0, 1, 8);
        assert_eq!(
            c.add_chamber(chamber(1)),
            Err(CatalogError::IdentityBudgetExceeded)
        );
        let mut c = Catalog::new(1, 1, 1, 0, 8);
        c.add_chamber(chamber(1)).unwrap();
        assert_eq!(
            c.add_record(chamber(1), record(1), RecordKind::Totp),
            Err(CatalogError::IdentityBudgetExceeded)
        );
    }

    #[test]
    fn nexus_links_are_symmetric_and_duplicates_rejected() {
        let mut c = fixture();
        c.add_record(chamber(1), record(1), RecordKind::Password)
            .unwrap();
        c.add_record(chamber(1), record(2), RecordKind::SecureNote)
            .unwrap();
        c.link_records(chamber(1), record(1), record(2)).unwrap();
        assert_eq!(
            c.linked_records(chamber(1), record(1))
                .unwrap()
                .collect::<Vec<_>>(),
            vec![record(2)]
        );
        assert_eq!(
            c.linked_records(chamber(1), record(2))
                .unwrap()
                .collect::<Vec<_>>(),
            vec![record(1)]
        );
        assert_eq!(
            c.link_records(chamber(1), record(2), record(1)),
            Err(CatalogError::DuplicateLink)
        );
        c.unlink_records(chamber(1), record(2), record(1)).unwrap();
        assert_eq!(c.linked_records(chamber(1), record(1)).unwrap().count(), 0);
        assert_eq!(
            c.unlink_records(chamber(1), record(1), record(2)),
            Err(CatalogError::UnknownLink)
        );
    }

    #[test]
    fn nexus_rejects_cross_chamber_missing_and_self_links() {
        let mut c = fixture();
        c.add_record(chamber(1), record(1), RecordKind::Password)
            .unwrap();
        c.add_record(chamber(2), record(2), RecordKind::Totp)
            .unwrap();
        assert_eq!(
            c.link_records(chamber(1), record(1), record(2)),
            Err(CatalogError::UnknownRecord)
        );
        assert_eq!(
            c.link_records(chamber(2), record(1), record(2)),
            Err(CatalogError::UnknownRecord)
        );
        assert_eq!(
            c.link_records(chamber(1), record(1), record(1)),
            Err(CatalogError::SelfLink)
        );
        assert_eq!(c.linked_records(chamber(1), record(1)).unwrap().count(), 0);
        assert_eq!(
            c.linked_records(chamber(2), record(1)).err(),
            Some(CatalogError::UnknownRecord)
        );
    }

    #[test]
    fn nexus_capacity_is_bounded_and_removal_reclaims_edges() {
        let mut c = Catalog::new(1, 3, 1, 4, 1);
        c.add_chamber(chamber(1)).unwrap();
        for n in 1..=3 {
            c.add_record(chamber(1), record(n), RecordKind::SecureNote)
                .unwrap();
        }
        c.link_records(chamber(1), record(1), record(2)).unwrap();
        assert_eq!(
            c.link_records(chamber(1), record(2), record(3)),
            Err(CatalogError::LinkCapacityExceeded)
        );
        c.remove_record(chamber(1), record(1)).unwrap();
        assert_eq!(c.linked_records(chamber(1), record(2)).unwrap().count(), 0);
        c.link_records(chamber(1), record(2), record(3)).unwrap();
        assert_eq!(
            c.linked_records(chamber(1), record(2))
                .unwrap()
                .collect::<Vec<_>>(),
            vec![record(3)]
        );
        assert_eq!(
            c.link_records(chamber(1), record(1), record(3)),
            Err(CatalogError::UnknownRecord)
        );
    }

    #[test]
    fn nexus_zero_capacity_refuses_links_without_changing_records() {
        let mut c = Catalog::new(1, 2, 1, 2, 0);
        c.add_chamber(chamber(1)).unwrap();
        c.add_record(chamber(1), record(1), RecordKind::Password)
            .unwrap();
        c.add_record(chamber(1), record(2), RecordKind::SecureNote)
            .unwrap();
        assert_eq!(
            c.link_records(chamber(1), record(1), record(2)),
            Err(CatalogError::LinkCapacityExceeded)
        );
        assert_eq!(c.record(chamber(1), record(2)), Ok(RecordKind::SecureNote));
    }

    #[test]
    fn rejected_capacity_operations_do_not_retire_unused_ids() {
        let mut c = Catalog::new(1, 1, 2, 2, 0);
        c.add_chamber(chamber(1)).unwrap();
        assert_eq!(
            c.add_chamber(chamber(2)),
            Err(CatalogError::CapacityExceeded)
        );
        c.add_record(chamber(1), record(1), RecordKind::Totp)
            .unwrap();
        assert_eq!(
            c.add_record(chamber(1), record(2), RecordKind::SecureNote),
            Err(CatalogError::CapacityExceeded)
        );
        c.remove_record(chamber(1), record(1)).unwrap();
        c.remove_empty_chamber(chamber(1)).unwrap();
        c.add_chamber(chamber(2)).unwrap();
        c.add_record(chamber(2), record(2), RecordKind::SecureNote)
            .unwrap();
    }

    #[test]
    fn validator_accepts_valid_lifecycle_and_relationships() {
        let mut c = fixture();
        assert_eq!(c.validate(), Ok(()));
        c.add_record(chamber(1), record(1), RecordKind::Password)
            .unwrap();
        c.add_record(chamber(1), record(2), RecordKind::SecureNote)
            .unwrap();
        c.link_records(chamber(1), record(1), record(2)).unwrap();
        assert_eq!(c.validate(), Ok(()));
        c.remove_record(chamber(1), record(1)).unwrap();
        c.remove_record(chamber(1), record(2)).unwrap();
        c.remove_empty_chamber(chamber(1)).unwrap();
        assert_eq!(c.validate(), Ok(()));
    }

    #[test]
    fn validator_rejects_missing_issued_history() {
        let mut c = fixture();
        c.add_record(chamber(1), record(1), RecordKind::Password)
            .unwrap();
        c.issued_records.clear();
        assert_eq!(c.validate(), Err(CatalogError::InconsistentState));
        let mut c = fixture();
        c.issued_chambers.clear();
        assert_eq!(c.validate(), Err(CatalogError::InconsistentState));
    }

    #[test]
    fn validator_rejects_orphan_or_duplicate_record_index() {
        let mut c = fixture();
        c.add_record(chamber(1), record(1), RecordKind::Password)
            .unwrap();
        c.records.get_mut(&chamber(1)).unwrap().clear();
        assert_eq!(c.validate(), Err(CatalogError::InconsistentState));
        let mut c = fixture();
        c.add_record(chamber(1), record(1), RecordKind::Password)
            .unwrap();
        c.records
            .get_mut(&chamber(2))
            .unwrap()
            .insert(record(1), RecordKind::Totp);
        assert_eq!(c.validate(), Err(CatalogError::InconsistentState));
    }

    #[test]
    fn validator_rejects_invalid_relationships() {
        let mut c = fixture();
        c.add_record(chamber(1), record(1), RecordKind::Password)
            .unwrap();
        c.add_record(chamber(2), record(2), RecordKind::Totp)
            .unwrap();
        c.links.insert((chamber(1), record(1), record(2)));
        assert_eq!(c.validate(), Err(CatalogError::InconsistentState));
        c.links.clear();
        c.links.insert((chamber(1), record(1), record(1)));
        assert_eq!(c.validate(), Err(CatalogError::InconsistentState));
    }

    #[test]
    fn validator_rejects_capacity_and_chamber_index_inconsistency() {
        let mut c = fixture();
        c.max_chambers = 0;
        assert_eq!(c.validate(), Err(CatalogError::InconsistentState));
        let mut c = fixture();
        c.records.remove(&chamber(1));
        assert_eq!(c.validate(), Err(CatalogError::InconsistentState));
    }

    #[test]
    fn repeated_chamber_lifecycle_preserves_consistency_and_retired_ids() {
        let mut c = Catalog::new(2, 4, 33, 66, 2);
        let fixed = chamber(1);
        c.add_chamber(fixed).unwrap();
        c.add_record(fixed, record(1), RecordKind::SecureNote)
            .unwrap();
        c.add_record(fixed, record(2), RecordKind::Password)
            .unwrap();
        c.link_records(fixed, record(1), record(2)).unwrap();

        for n in 2..=33 {
            let transient = chamber(n);
            let a = record(2 * n - 1);
            let b = record(2 * n);
            c.add_chamber(transient).unwrap();
            c.add_record(transient, a, RecordKind::Totp).unwrap();
            c.add_record(transient, b, RecordKind::Passkey).unwrap();
            c.link_records(transient, a, b).unwrap();
            assert_eq!(c.validate(), Ok(()));
            assert_eq!(c.remove_record(fixed, a), Err(CatalogError::UnknownRecord));
            assert_eq!(
                c.remove_empty_chamber(transient),
                Err(CatalogError::ChamberNotEmpty)
            );
            c.remove_record(transient, a).unwrap();
            assert_eq!(c.linked_records(transient, b).unwrap().count(), 0);
            c.remove_record(transient, b).unwrap();
            c.remove_empty_chamber(transient).unwrap();
            assert_eq!(c.add_chamber(transient), Err(CatalogError::RetiredChamber));
            assert_eq!(
                c.add_record(fixed, a, RecordKind::Password),
                Err(CatalogError::RetiredRecord)
            );
            assert_eq!(
                c.linked_records(fixed, record(1))
                    .unwrap()
                    .collect::<Vec<_>>(),
                vec![record(2)]
            );
            assert_eq!(c.validate(), Ok(()));
        }
        assert_eq!(
            c.add_chamber(chamber(34)),
            Err(CatalogError::IdentityBudgetExceeded)
        );
        assert_eq!(
            c.add_record(fixed, record(67), RecordKind::SecureNote),
            Err(CatalogError::IdentityBudgetExceeded)
        );
        assert_eq!(c.validate(), Ok(()));
    }

    #[test]
    fn bounded_pages_are_ordered_and_chamber_scoped() {
        let mut c = Catalog::new(2, 10, 2, 10, 2);
        c.add_chamber(chamber(1)).unwrap();
        c.add_chamber(chamber(2)).unwrap();
        for n in [8, 2, 5] {
            c.add_record(chamber(1), record(n), RecordKind::Password)
                .unwrap();
        }
        c.add_record(chamber(2), record(3), RecordKind::Totp)
            .unwrap();
        let first = c
            .records_after(chamber(1), None, 2)
            .unwrap()
            .map(|(id, _)| id)
            .collect::<Vec<_>>();
        assert_eq!(first, vec![record(2), record(5)]);
        let second = c
            .records_after(chamber(1), first.last().copied(), 2)
            .unwrap()
            .map(|(id, _)| id)
            .collect::<Vec<_>>();
        assert_eq!(second, vec![record(8)]);
        assert_eq!(
            c.records_after(chamber(1), Some(record(8)), 2)
                .unwrap()
                .count(),
            0
        );
    }

    #[test]
    fn bounded_pages_reject_invalid_limits_and_unknown_chambers() {
        let c = fixture();
        for limit in [0, Catalog::MAX_PAGE_SIZE + 1, usize::MAX] {
            assert!(matches!(
                c.records_after(chamber(1), None, limit),
                Err(CatalogError::InvalidPageLimit)
            ));
        }
        assert!(matches!(
            c.records_after(chamber(99), None, 1),
            Err(CatalogError::UnknownChamber)
        ));
        assert_eq!(
            c.records_after(chamber(1), Some(record(u64::MAX)), 1)
                .unwrap()
                .count(),
            0
        );
    }

    #[test]
    fn retired_cursor_remains_an_exclusive_position() {
        let mut c = Catalog::new(1, 4, 1, 4, 0);
        c.add_chamber(chamber(1)).unwrap();
        for n in [1, 2, 3] {
            c.add_record(chamber(1), record(n), RecordKind::SecureNote)
                .unwrap();
        }
        c.remove_record(chamber(1), record(2)).unwrap();
        assert_eq!(
            c.records_after(chamber(1), Some(record(2)), 1)
                .unwrap()
                .collect::<Vec<_>>(),
            vec![(record(3), RecordKind::SecureNote)]
        );
        assert_eq!(c.validate(), Ok(()));
    }

    #[test]
    fn nexus_range_preserves_chamber_and_identifier_extremes() {
        let mut c = Catalog::new(2, 4, 2, 4, 2);
        c.add_chamber(chamber(1)).unwrap();
        c.add_chamber(chamber(u64::MAX)).unwrap();
        for (ch, n) in [(1, 1), (1, 2), (u64::MAX, 3), (u64::MAX, u64::MAX)] {
            c.add_record(chamber(ch), record(n), RecordKind::SecureNote)
                .unwrap();
        }
        c.link_records(chamber(1), record(1), record(2)).unwrap();
        c.link_records(chamber(u64::MAX), record(3), record(u64::MAX))
            .unwrap();
        assert_eq!(
            c.linked_records(chamber(1), record(1))
                .unwrap()
                .collect::<Vec<_>>(),
            vec![record(2)]
        );
        assert_eq!(
            c.linked_records(chamber(u64::MAX), record(u64::MAX))
                .unwrap()
                .collect::<Vec<_>>(),
            vec![record(3)]
        );
        assert_eq!(c.validate(), Ok(()));
    }

    fn checkpoint_limits() -> CatalogLimits {
        CatalogLimits {
            chambers: 2,
            records: 4,
            issued_chambers: 3,
            issued_records: 5,
            links: 2,
        }
    }

    fn checkpoint_fixture() -> Catalog {
        let mut c = Catalog::new(2, 4, 3, 5, 2);
        c.add_chamber(chamber(1)).unwrap();
        c.add_chamber(chamber(2)).unwrap();
        c.add_record(chamber(2), record(3), RecordKind::Totp)
            .unwrap();
        c.remove_record(chamber(2), record(3)).unwrap();
        c.remove_empty_chamber(chamber(2)).unwrap();
        c.add_chamber(chamber(3)).unwrap();
        c.add_record(chamber(1), record(1), RecordKind::Password)
            .unwrap();
        c.add_record(chamber(1), record(2), RecordKind::SecureNote)
            .unwrap();
        c.link_records(chamber(1), record(1), record(2)).unwrap();
        c
    }

    #[test]
    fn checkpoint_reconstructs_active_metadata_and_retired_history() {
        let c = checkpoint_fixture();
        let mut restored =
            Catalog::from_checkpoint(c.checkpoint().unwrap(), checkpoint_limits()).unwrap();
        assert_eq!(restored.validate(), Ok(()));
        assert_eq!(
            restored.records(chamber(1)).unwrap().collect::<Vec<_>>(),
            c.records(chamber(1)).unwrap().collect::<Vec<_>>()
        );
        assert_eq!(restored.records(chamber(3)).unwrap().count(), 0);
        assert_eq!(
            restored
                .linked_records(chamber(1), record(2))
                .unwrap()
                .collect::<Vec<_>>(),
            vec![record(1)]
        );
        restored.remove_empty_chamber(chamber(3)).unwrap();
        assert_eq!(
            restored.add_chamber(chamber(2)),
            Err(CatalogError::RetiredChamber)
        );
        assert_eq!(
            restored.add_record(chamber(1), record(3), RecordKind::Password),
            Err(CatalogError::RetiredRecord)
        );
        assert_eq!(
            restored.add_chamber(chamber(4)),
            Err(CatalogError::IdentityBudgetExceeded)
        );
        assert_eq!(restored.validate(), Ok(()));
        assert_eq!(c.records(chamber(3)).unwrap().count(), 0);
    }

    #[test]
    fn checkpoint_reconstruction_enforces_all_caller_bounds() {
        let c = checkpoint_fixture();
        let bounds = checkpoint_limits();
        for limit in [
            CatalogLimits {
                chambers: 1,
                ..bounds
            },
            CatalogLimits {
                records: 1,
                ..bounds
            },
        ] {
            assert!(matches!(
                Catalog::from_checkpoint(c.checkpoint().unwrap(), limit),
                Err(CatalogError::CapacityExceeded)
            ));
        }
        for limit in [
            CatalogLimits {
                issued_chambers: 2,
                ..bounds
            },
            CatalogLimits {
                issued_records: 2,
                ..bounds
            },
        ] {
            assert!(matches!(
                Catalog::from_checkpoint(c.checkpoint().unwrap(), limit),
                Err(CatalogError::IdentityBudgetExceeded)
            ));
        }
        assert!(matches!(
            Catalog::from_checkpoint(
                c.checkpoint().unwrap(),
                CatalogLimits { links: 0, ..bounds }
            ),
            Err(CatalogError::LinkCapacityExceeded)
        ));
    }

    #[test]
    fn checkpoint_rejects_duplicate_and_orphan_records() {
        let c = checkpoint_fixture();
        let mut malformed = c.checkpoint().unwrap();
        malformed
            .records
            .push((chamber(3), record(1), RecordKind::Totp));
        assert!(matches!(
            Catalog::from_checkpoint(malformed, checkpoint_limits()),
            Err(CatalogError::InconsistentState)
        ));
        let mut malformed = c.checkpoint().unwrap();
        malformed.records[0].0 = chamber(99);
        assert!(matches!(
            Catalog::from_checkpoint(malformed, checkpoint_limits()),
            Err(CatalogError::InconsistentState)
        ));
    }

    #[test]
    fn checkpoint_rejects_duplicate_chambers_and_missing_active_history() {
        let c = checkpoint_fixture();
        let mut malformed = c.checkpoint().unwrap();
        malformed.chambers[1] = malformed.chambers[0];
        assert!(matches!(
            Catalog::from_checkpoint(malformed, checkpoint_limits()),
            Err(CatalogError::InconsistentState)
        ));
        let mut malformed = c.checkpoint().unwrap();
        malformed.issued_records.retain(|&(id, _)| id != record(1));
        assert!(matches!(
            Catalog::from_checkpoint(malformed, checkpoint_limits()),
            Err(CatalogError::InconsistentState)
        ));
        let mut malformed = c.checkpoint().unwrap();
        malformed.issued_chambers[1] = malformed.issued_chambers[0];
        assert!(matches!(
            Catalog::from_checkpoint(malformed, checkpoint_limits()),
            Err(CatalogError::InconsistentState)
        ));
    }

    #[test]
    fn checkpoint_rejects_noncanonical_duplicate_and_missing_endpoint_links() {
        let c = checkpoint_fixture();
        let mut malformed = c.checkpoint().unwrap();
        malformed.links[0] = (chamber(1), record(2), record(1));
        assert!(matches!(
            Catalog::from_checkpoint(malformed, checkpoint_limits()),
            Err(CatalogError::InconsistentState)
        ));
        let mut malformed = c.checkpoint().unwrap();
        malformed.links.push(malformed.links[0]);
        assert!(matches!(
            Catalog::from_checkpoint(malformed, checkpoint_limits()),
            Err(CatalogError::InconsistentState)
        ));
        let mut malformed = c.checkpoint().unwrap();
        malformed.links[0] = (chamber(1), record(1), record(3));
        assert!(matches!(
            Catalog::from_checkpoint(malformed, checkpoint_limits()),
            Err(CatalogError::InconsistentState)
        ));
    }

    #[test]
    fn checkpoint_refuses_inconsistent_source() {
        let mut c = checkpoint_fixture();
        c.ids.clear();
        assert!(matches!(
            c.checkpoint(),
            Err(CatalogError::InconsistentState)
        ));
    }

    #[test]
    fn removed_record_retains_original_chamber() {
        let mut c = fixture();
        c.add_record(chamber(1), record(1), RecordKind::Password)
            .unwrap();
        c.add_record(chamber(2), record(2), RecordKind::Totp)
            .unwrap();
        c.remove_record(chamber(1), record(1)).unwrap();
        c.remove_empty_chamber(chamber(1)).unwrap();
        assert_eq!(c.issued_records.get(&record(1)), Some(&chamber(1)));
        assert_eq!(c.issued_records.get(&record(2)), Some(&chamber(2)));
        assert_eq!(
            c.add_record(chamber(2), record(1), RecordKind::Password),
            Err(CatalogError::RetiredRecord)
        );
        assert_eq!(c.issued_records.get(&record(1)), Some(&chamber(1)));
        c.validate().unwrap();
    }

    #[test]
    fn rejected_insert_records_no_chamber_history() {
        let mut c = fixture();
        assert_eq!(
            c.add_record(chamber(3), record(1), RecordKind::Totp),
            Err(CatalogError::UnknownChamber)
        );
        assert!(c.issued_records.is_empty());
        c.add_record(chamber(2), record(1), RecordKind::Totp)
            .unwrap();
        assert_eq!(
            c.add_record(chamber(1), record(1), RecordKind::Totp),
            Err(CatalogError::DuplicateRecord)
        );
        assert_eq!(c.issued_records.get(&record(1)), Some(&chamber(2)));
    }

    #[test]
    fn checkpoint_preserves_chamber_history_of_removed_records() {
        let mut c = fixture();
        c.add_record(chamber(1), record(1), RecordKind::Password)
            .unwrap();
        c.remove_record(chamber(1), record(1)).unwrap();
        c.remove_empty_chamber(chamber(1)).unwrap();
        let limits = || CatalogLimits {
            chambers: 2,
            records: 3,
            issued_chambers: 8,
            issued_records: 16,
            links: 8,
        };
        for _ in 0..8 {
            c = Catalog::from_checkpoint(c.checkpoint().unwrap(), limits()).unwrap();
        }
        assert_eq!(c.issued_records.get(&record(1)), Some(&chamber(1)));
    }

    #[test]
    fn checkpoint_rejects_reattributed_or_unissued_chamber_history() {
        let limits = || CatalogLimits {
            chambers: 2,
            records: 3,
            issued_chambers: 8,
            issued_records: 16,
            links: 8,
        };
        let mut c = fixture();
        c.add_record(chamber(1), record(1), RecordKind::Password)
            .unwrap();
        // Active record attributed to a chamber that does not hold it.
        let mut malformed = c.checkpoint().unwrap();
        malformed.issued_records[0].1 = chamber(2);
        assert!(matches!(
            Catalog::from_checkpoint(malformed, limits()),
            Err(CatalogError::InconsistentState)
        ));
        // Removed record attributed to a chamber never issued here.
        c.remove_record(chamber(1), record(1)).unwrap();
        let mut malformed = c.checkpoint().unwrap();
        malformed.issued_records[0].1 = chamber(9);
        assert!(matches!(
            Catalog::from_checkpoint(malformed, limits()),
            Err(CatalogError::InconsistentState)
        ));
        // One removed record with two histories, identical or conflicting.
        for other in [chamber(1), chamber(2)] {
            let mut malformed = c.checkpoint().unwrap();
            malformed.issued_records.push((record(1), other));
            assert!(matches!(
                Catalog::from_checkpoint(malformed, limits()),
                Err(CatalogError::InconsistentState)
            ));
        }
    }

    #[test]
    fn structural_check_cannot_detect_plausible_history_rewrite() {
        // Documents a limit: a removed record reattributed to another issued
        // chamber is structurally valid. Detecting it needs authentication.
        let mut c = fixture();
        c.add_record(chamber(1), record(1), RecordKind::Password)
            .unwrap();
        c.remove_record(chamber(1), record(1)).unwrap();
        let mut rewritten = c.checkpoint().unwrap();
        rewritten.issued_records[0].1 = chamber(2);
        let restored = Catalog::from_checkpoint(
            rewritten,
            CatalogLimits {
                chambers: 2,
                records: 3,
                issued_chambers: 8,
                issued_records: 16,
                links: 8,
            },
        )
        .unwrap();
        assert_eq!(restored.issued_records.get(&record(1)), Some(&chamber(2)));
    }

    #[test]
    fn one_chamber_can_be_taken_apart_and_reassembled() {
        let mut c = Catalog::new(2, 8, 8, 16, 8);
        c.add_chamber(chamber(1)).unwrap();
        c.add_chamber(chamber(2)).unwrap();
        for n in [2, 4, 6] {
            c.add_record(chamber(1), record(n), RecordKind::Password)
                .unwrap();
            c.add_record(chamber(2), record(n + 1), RecordKind::Totp)
                .unwrap();
        }
        c.link_records(chamber(1), record(6), record(4)).unwrap();
        c.link_records(chamber(2), record(3), record(5)).unwrap();
        c.remove_record(chamber(1), record(2)).unwrap();

        let issued: Vec<_> = c.issued_in(chamber(1)).unwrap().collect();
        assert_eq!(issued, [record(2), record(4), record(6)]);
        let links: Vec<_> = c.links_in(chamber(1)).unwrap().collect();
        assert_eq!(links, [(record(4), record(6))]);
        assert!(c.issued_in(chamber(3)).is_err() && c.links_in(chamber(3)).is_err());

        let parts = |issued: &[RecordId]| {
            CatalogCheckpoint::single_chamber(
                chamber(1),
                c.records(chamber(1)).unwrap(),
                issued.iter().copied(),
                links.iter().copied(),
            )
        };
        let limits = || CatalogLimits {
            chambers: 1,
            records: 8,
            issued_chambers: 1,
            issued_records: 16,
            links: 8,
        };
        let mut alone = Catalog::from_checkpoint(parts(&issued), limits()).unwrap();
        assert!(
            alone
                .records(chamber(1))
                .unwrap()
                .eq(c.records(chamber(1)).unwrap())
        );
        assert!(alone.issued_in(chamber(1)).unwrap().eq(issued.clone()));
        assert!(alone.links_in(chamber(1)).unwrap().eq(links.clone()));
        assert_eq!(
            alone.add_record(chamber(1), record(2), RecordKind::Password),
            Err(CatalogError::RetiredRecord)
        );
        assert!(matches!(
            Catalog::from_checkpoint(parts(&issued[..2]), limits()),
            Err(CatalogError::InconsistentState)
        ));
    }
}
