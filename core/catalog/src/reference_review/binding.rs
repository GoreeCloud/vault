// SPDX-License-Identifier: GPL-3.0-only
//! Synthetic alias lifetime review. No resolver, secret or authorization.

use super::CredentialReference;
use crate::{Catalog, CatalogError, ChamberId, RecordId, RecordKind};
use std::collections::BTreeMap;

/// A pair of synthetic metadata identities, not a locator or capability.
/// No Debug implementation: identities may be sensitive.
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct ReviewTarget {
    pub chamber: ChamberId,
    pub record: RecordId,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BindingError {
    InvalidCapacity,
    CapacityExceeded,
    AlreadyBound,
    RetiredAlias,
    ChamberConflict,
    RecordConflict,
    UnknownAlias,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BindingFinding {
    Missing,
    Retired,
    DifferentTarget,
    MatchesForReviewOnly,
}

/// Relative history comparison, not an authenticated freshness assertion.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContinuityFinding {
    MissingHistory,
    ReassignedIdentity,
    ReopenedRetirement,
    ConsistentForReviewOnly,
}

/// Structural comparison of synthetic metadata only. No target is returned
/// and no finding authorizes a credential operation or establishes freshness.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CatalogFinding {
    InvalidCatalog,
    MissingIssuedIdentity,
    InconsistentTarget,
    ConsistentForReviewOnly,
}

/// Refusal of a coordinated retirement. Neither input was changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RetirementError {
    /// The catalog and registry already disagreed before the request.
    NotConsistent(CatalogFinding),
    /// The catalog refused the removal, such as an unknown record or chamber.
    Refused(CatalogError),
}

/// Outcome of a coordinated synthetic retirement. Names no identity.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RecordRetirement {
    pub kind: RecordKind,
    pub aliases_retired: usize,
}

struct Entry {
    target: ReviewTarget,
    retired: bool,
}

/// Opaque typed handoff for synthetic reconstruction. Contains sensitive
/// metadata, including retired entries. Not a serialized or authenticated
/// format, proof of history completeness, or freshness detector.
pub struct BindingCheckpoint {
    entries: Vec<(CredentialReference, ReviewTarget, bool)>,
}

impl BindingCheckpoint {
    /// Every reference with its target and whether it is retired, for sealed
    /// storage only. This names targets, so it must not answer lookups.
    pub fn entries(&self) -> impl Iterator<Item = (&CredentialReference, ReviewTarget, bool)> {
        self.entries
            .iter()
            .map(|(name, target, retired)| (name, *target, *retired))
    }
}

/// Bounded in-memory review fixture. All ever-admitted aliases are retained
/// for this instance, including retired ones. No persistence or authoritative
/// identity resolution; caller labels and target IDs are synthetic.
pub struct BindingReview {
    entries: BTreeMap<CredentialReference, Entry>,
    lifetime_limit: usize,
}

impl BindingReview {
    pub fn new(lifetime_limit: usize) -> Result<Self, BindingError> {
        if !(1..=256).contains(&lifetime_limit) {
            return Err(BindingError::InvalidCapacity);
        }
        Ok(Self {
            entries: BTreeMap::new(),
            lifetime_limit,
        })
    }

    /// Capture all admitted identities, including retired aliases.
    pub fn checkpoint(&self) -> BindingCheckpoint {
        BindingCheckpoint {
            entries: self
                .entries
                .iter()
                .map(|(reference, entry)| (reference.clone(), entry.target, entry.retired))
                .collect(),
        }
    }

    /// Rebuild a synthetic review fixture using caller-selected bounds.
    /// Duplicate and conflicting histories are refused, and no partial
    /// registry is returned. A trusted source and freshness checks are
    /// separate requirements before any durable storage integration.
    pub fn from_checkpoint(
        checkpoint: BindingCheckpoint,
        lifetime_limit: usize,
    ) -> Result<Self, BindingError> {
        let mut restored = Self::new(lifetime_limit)?;
        if checkpoint.entries.len() > lifetime_limit {
            return Err(BindingError::CapacityExceeded);
        }
        for (reference, target, retired) in checkpoint.entries {
            restored.bind(reference.clone(), target)?;
            if retired {
                restored.retire(&reference)?;
            }
        }
        Ok(restored)
    }

    /// Compare independently reconstructed synthetic histories. The caller must
    /// establish which baseline is trusted and current; this is not a grant.
    pub fn review_continuity(&self, baseline: &Self) -> ContinuityFinding {
        for (reference, old) in &baseline.entries {
            let Some(new) = self.entries.get(reference) else {
                return ContinuityFinding::MissingHistory;
            };
            if old.target != new.target {
                return ContinuityFinding::ReassignedIdentity;
            }
            if old.retired && !new.retired {
                return ContinuityFinding::ReopenedRetirement;
            }
        }
        ContinuityFinding::ConsistentForReviewOnly
    }

    /// Compare this detached registry with a synthetic catalog. The catalog
    /// retains the original chamber of every issued record, including removed
    /// ones, so a retired alias is checked against that history rather than
    /// inferred from two issued IDs. Agreement is structural only: it does not
    /// show that either history is authentic, complete or current.
    pub fn review_catalog(&self, catalog: &Catalog) -> CatalogFinding {
        if catalog.validate().is_err() {
            return CatalogFinding::InvalidCatalog;
        }
        for entry in self.entries.values() {
            let target = entry.target;
            let Some(&original) = catalog.issued_records.get(&target.record) else {
                return CatalogFinding::MissingIssuedIdentity;
            };
            if !catalog.issued_chambers.contains(&target.chamber) {
                return CatalogFinding::MissingIssuedIdentity;
            }
            let active = catalog.ids.contains(&target.record);
            if original != target.chamber || (!active && !entry.retired) {
                return CatalogFinding::InconsistentTarget;
            }
        }
        CatalogFinding::ConsistentForReviewOnly
    }

    /// Remove one active catalog record and retire every alias bound to it as a
    /// single in-memory step. Every check runs before the first change, so a
    /// refusal leaves both inputs untouched and success leaves them consistent.
    /// Not durable: a crash between separate persisted writes is out of scope.
    /// Callers must independently authorize removal; this grants nothing.
    pub fn retire_record(
        &mut self,
        catalog: &mut Catalog,
        target: ReviewTarget,
    ) -> Result<RecordRetirement, RetirementError> {
        let finding = self.review_catalog(catalog);
        if finding != CatalogFinding::ConsistentForReviewOnly {
            return Err(RetirementError::NotConsistent(finding));
        }
        // The only fallible change; it refuses before mutating the catalog.
        let kind = catalog
            .remove_record(target.chamber, target.record)
            .map_err(RetirementError::Refused)?;
        let mut aliases_retired = 0;
        for entry in self.entries.values_mut() {
            if entry.target == target && !entry.retired {
                entry.retired = true;
                aliases_retired += 1;
            }
        }
        Ok(RecordRetirement {
            kind,
            aliases_retired,
        })
    }

    /// An alias can never be reassigned within this review instance. A chamber
    /// alias and chamber ID must remain paired, including retired entries.
    /// Each synthetic record ID must remain associated with one chamber.
    pub fn bind(
        &mut self,
        reference: CredentialReference,
        target: ReviewTarget,
    ) -> Result<(), BindingError> {
        if let Some(entry) = self.entries.get(&reference) {
            return Err(if entry.retired {
                BindingError::RetiredAlias
            } else {
                BindingError::AlreadyBound
            });
        }
        if self.entries.len() >= self.lifetime_limit {
            return Err(BindingError::CapacityExceeded);
        }
        for (existing, entry) in &self.entries {
            if (existing.chamber == reference.chamber) != (entry.target.chamber == target.chamber) {
                return Err(BindingError::ChamberConflict);
            }
            if entry.target.record == target.record && entry.target.chamber != target.chamber {
                return Err(BindingError::RecordConflict);
            }
        }
        self.entries.insert(
            reference,
            Entry {
                target,
                retired: false,
            },
        );
        Ok(())
    }

    /// Retiring an alias retains its identity history. No credential is changed.
    pub fn retire(&mut self, reference: &CredentialReference) -> Result<(), BindingError> {
        let entry = self
            .entries
            .get_mut(reference)
            .ok_or(BindingError::UnknownAlias)?;
        if entry.retired {
            return Err(BindingError::RetiredAlias);
        }
        entry.retired = true;
        Ok(())
    }

    /// Compare an expected synthetic binding, never return a target or grant.
    pub fn compare(
        &self,
        reference: &CredentialReference,
        expected: ReviewTarget,
    ) -> BindingFinding {
        match self.entries.get(reference) {
            None => BindingFinding::Missing,
            Some(entry) if entry.retired => BindingFinding::Retired,
            Some(entry) if entry.target != expected => BindingFinding::DifferentTarget,
            Some(_) => BindingFinding::MatchesForReviewOnly,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn alias(chamber: &str, record: &str) -> CredentialReference {
        CredentialReference::parse(&format!("vault://{chamber}/{record}")).unwrap()
    }
    fn target(chamber: u64, record: u64) -> ReviewTarget {
        ReviewTarget {
            chamber: ChamberId::new(chamber).unwrap(),
            record: RecordId::new(record).unwrap(),
        }
    }
    #[test]
    fn binding_matches_only_exact_target() {
        let mut r = BindingReview::new(4).unwrap();
        let a = alias("example", "first");
        assert_eq!(r.compare(&a, target(1, 1)), BindingFinding::Missing);
        r.bind(a.clone(), target(1, 1)).unwrap();
        assert_eq!(
            r.compare(&a, target(1, 1)),
            BindingFinding::MatchesForReviewOnly
        );
        assert_eq!(r.compare(&a, target(1, 2)), BindingFinding::DifferentTarget);
        assert_eq!(r.compare(&a, target(2, 1)), BindingFinding::DifferentTarget);
    }
    #[test]
    fn duplicate_never_overwrites_binding() {
        let mut r = BindingReview::new(4).unwrap();
        let a = alias("example", "first");
        r.bind(a.clone(), target(1, 1)).unwrap();
        assert_eq!(
            r.bind(a.clone(), target(1, 1)),
            Err(BindingError::AlreadyBound)
        );
        assert_eq!(
            r.bind(a.clone(), target(1, 2)),
            Err(BindingError::AlreadyBound)
        );
        assert_eq!(
            r.compare(&a, target(1, 1)),
            BindingFinding::MatchesForReviewOnly
        );
    }
    #[test]
    fn retired_alias_cannot_be_rebound() {
        let mut r = BindingReview::new(4).unwrap();
        let a = alias("example", "first");
        r.bind(a.clone(), target(1, 1)).unwrap();
        r.retire(&a).unwrap();
        assert_eq!(r.compare(&a, target(1, 1)), BindingFinding::Retired);
        assert_eq!(
            r.bind(a.clone(), target(1, 1)),
            Err(BindingError::RetiredAlias)
        );
        assert_eq!(
            r.bind(a.clone(), target(1, 2)),
            Err(BindingError::RetiredAlias)
        );
        assert_eq!(r.retire(&a), Err(BindingError::RetiredAlias));
    }
    #[test]
    fn chamber_identity_pairing_survives_retirement() {
        let mut r = BindingReview::new(4).unwrap();
        let a = alias("example", "first");
        r.bind(a.clone(), target(1, 1)).unwrap();
        r.retire(&a).unwrap();
        assert_eq!(
            r.bind(alias("example", "second"), target(2, 2)),
            Err(BindingError::ChamberConflict)
        );
        assert_eq!(
            r.bind(alias("other", "second"), target(1, 2)),
            Err(BindingError::ChamberConflict)
        );
        r.bind(alias("example", "second"), target(1, 2)).unwrap();
    }
    #[test]
    fn record_identity_cannot_move_between_chambers() {
        let mut r = BindingReview::new(4).unwrap();
        let a = alias("example", "first");
        r.bind(a.clone(), target(1, 1)).unwrap();
        r.retire(&a).unwrap();
        assert_eq!(
            r.bind(alias("other", "first"), target(2, 1)),
            Err(BindingError::RecordConflict)
        );
        r.bind(alias("other", "first"), target(2, 2)).unwrap();
    }
    #[test]
    fn lifetime_capacity_does_not_reopen_on_retirement() {
        assert!(matches!(
            BindingReview::new(0),
            Err(BindingError::InvalidCapacity)
        ));
        assert!(matches!(
            BindingReview::new(257),
            Err(BindingError::InvalidCapacity)
        ));
        let mut r = BindingReview::new(1).unwrap();
        let a = alias("example", "first");
        r.bind(a.clone(), target(1, 1)).unwrap();
        r.retire(&a).unwrap();
        assert_eq!(
            r.bind(alias("example", "second"), target(1, 2)),
            Err(BindingError::CapacityExceeded)
        );
    }
    #[test]
    fn refusal_does_not_consume_capacity_or_create_alias() {
        let mut r = BindingReview::new(2).unwrap();
        let a = alias("example", "first");
        let b = alias("example", "second");
        r.bind(a, target(1, 1)).unwrap();
        assert_eq!(
            r.bind(b.clone(), target(2, 2)),
            Err(BindingError::ChamberConflict)
        );
        assert_eq!(r.compare(&b, target(2, 2)), BindingFinding::Missing);
        assert_eq!(r.retire(&b), Err(BindingError::UnknownAlias));
        r.bind(b.clone(), target(1, 2)).unwrap();
        assert_eq!(
            r.compare(&b, target(1, 2)),
            BindingFinding::MatchesForReviewOnly
        );
    }

    #[test]
    fn checkpoint_preserves_active_and_retired_bindings() {
        let mut r = BindingReview::new(4).unwrap();
        let a = alias("example", "first");
        let b = alias("example", "second");
        r.bind(a.clone(), target(1, 1)).unwrap();
        r.bind(b.clone(), target(1, 2)).unwrap();
        r.retire(&a).unwrap();
        let mut restored = BindingReview::from_checkpoint(r.checkpoint(), 4).unwrap();
        assert_eq!(restored.compare(&a, target(1, 1)), BindingFinding::Retired);
        assert_eq!(
            restored.compare(&b, target(1, 2)),
            BindingFinding::MatchesForReviewOnly
        );
        assert_eq!(
            restored.bind(a.clone(), target(1, 3)),
            Err(BindingError::RetiredAlias)
        );
        assert_eq!(
            restored.bind(alias("other", "first"), target(2, 1)),
            Err(BindingError::RecordConflict)
        );
    }

    #[test]
    fn checkpoint_counts_retired_history_against_new_bounds() {
        let mut r = BindingReview::new(4).unwrap();
        let a = alias("example", "first");
        r.bind(a.clone(), target(1, 1)).unwrap();
        r.retire(&a).unwrap();
        r.bind(alias("example", "second"), target(1, 2)).unwrap();
        assert!(matches!(
            BindingReview::from_checkpoint(r.checkpoint(), 1),
            Err(BindingError::CapacityExceeded)
        ));
        assert!(matches!(
            BindingReview::from_checkpoint(r.checkpoint(), 0),
            Err(BindingError::InvalidCapacity)
        ));
        let mut restored = BindingReview::from_checkpoint(r.checkpoint(), 2).unwrap();
        assert_eq!(
            restored.bind(alias("example", "third"), target(1, 3)),
            Err(BindingError::CapacityExceeded)
        );
    }

    #[test]
    fn checkpoint_rejects_duplicate_entries_even_if_identical() {
        let a = alias("example", "first");
        let cp = BindingCheckpoint {
            entries: vec![(a.clone(), target(1, 1), false), (a, target(1, 1), false)],
        };
        assert!(matches!(
            BindingReview::from_checkpoint(cp, 4),
            Err(BindingError::AlreadyBound)
        ));
        let a = alias("example", "first");
        let cp = BindingCheckpoint {
            entries: vec![(a.clone(), target(1, 1), true), (a, target(1, 2), false)],
        };
        assert!(matches!(
            BindingReview::from_checkpoint(cp, 4),
            Err(BindingError::RetiredAlias)
        ));
    }

    #[test]
    fn checkpoint_rejects_conflicting_chamber_and_record_history() {
        let cp = BindingCheckpoint {
            entries: vec![
                (alias("example", "first"), target(1, 1), true),
                (alias("example", "second"), target(2, 2), false),
            ],
        };
        assert!(matches!(
            BindingReview::from_checkpoint(cp, 4),
            Err(BindingError::ChamberConflict)
        ));
        let cp = BindingCheckpoint {
            entries: vec![
                (alias("example", "first"), target(1, 1), true),
                (alias("other", "second"), target(2, 1), false),
            ],
        };
        assert!(matches!(
            BindingReview::from_checkpoint(cp, 4),
            Err(BindingError::RecordConflict)
        ));
    }

    #[test]
    fn checkpoint_is_detached_not_a_live_view_or_freshness_proof() {
        let mut r = BindingReview::new(2).unwrap();
        let a = alias("example", "first");
        r.bind(a.clone(), target(1, 1)).unwrap();
        let earlier = r.checkpoint();
        r.retire(&a).unwrap();
        let old = BindingReview::from_checkpoint(earlier, 2).unwrap();
        assert_eq!(
            old.compare(&a, target(1, 1)),
            BindingFinding::MatchesForReviewOnly
        );
        assert_eq!(r.compare(&a, target(1, 1)), BindingFinding::Retired);
    }

    #[test]
    fn repeated_reconstruction_preserves_retirement_and_capacity() {
        let mut r = BindingReview::new(32).unwrap();
        for n in 1..=32 {
            let a = alias("example", &format!("record-{n}"));
            r.bind(a.clone(), target(1, n)).unwrap();
            r.retire(&a).unwrap();
            r = BindingReview::from_checkpoint(r.checkpoint(), 32).unwrap();
            assert_eq!(r.compare(&a, target(1, n)), BindingFinding::Retired);
        }
        for n in 1..=32 {
            let a = alias("example", &format!("record-{n}"));
            assert_eq!(r.bind(a, target(1, n)), Err(BindingError::RetiredAlias));
        }
        assert_eq!(
            r.bind(alias("example", "overflow"), target(1, 33)),
            Err(BindingError::CapacityExceeded)
        );
    }

    #[test]
    fn continuity_accepts_additions_and_retirement() {
        let a = alias("example", "first");
        let mut baseline = BindingReview::new(4).unwrap();
        baseline.bind(a.clone(), target(1, 1)).unwrap();
        let mut later = BindingReview::from_checkpoint(baseline.checkpoint(), 4).unwrap();
        later.retire(&a).unwrap();
        later
            .bind(alias("example", "second"), target(1, 2))
            .unwrap();
        assert_eq!(
            later.review_continuity(&baseline),
            ContinuityFinding::ConsistentForReviewOnly
        );
        assert_eq!(
            later.review_continuity(&later),
            ContinuityFinding::ConsistentForReviewOnly
        );
    }

    #[test]
    fn continuity_refuses_missing_history() {
        let mut baseline = BindingReview::new(4).unwrap();
        let a = alias("example", "first");
        baseline.bind(a.clone(), target(1, 1)).unwrap();
        baseline.retire(&a).unwrap();
        let empty = BindingReview::new(4).unwrap();
        assert_eq!(
            empty.review_continuity(&baseline),
            ContinuityFinding::MissingHistory
        );
    }

    #[test]
    fn continuity_refuses_reassigned_identity() {
        let a = alias("example", "first");
        let mut baseline = BindingReview::new(4).unwrap();
        baseline.bind(a.clone(), target(1, 1)).unwrap();
        let mut conflicting = BindingReview::new(4).unwrap();
        conflicting.bind(a, target(1, 2)).unwrap();
        assert_eq!(
            conflicting.review_continuity(&baseline),
            ContinuityFinding::ReassignedIdentity
        );
    }

    #[test]
    fn continuity_detects_reopened_retirement_against_later_baseline() {
        let a = alias("example", "first");
        let mut current = BindingReview::new(4).unwrap();
        current.bind(a.clone(), target(1, 1)).unwrap();
        let earlier = BindingReview::from_checkpoint(current.checkpoint(), 4).unwrap();
        current.retire(&a).unwrap();
        assert_eq!(
            earlier.review_continuity(&current),
            ContinuityFinding::ReopenedRetirement
        );
        assert_eq!(
            current.review_continuity(&earlier),
            ContinuityFinding::ConsistentForReviewOnly
        );
    }

    fn catalog_fixture() -> Catalog {
        let mut c = Catalog::new(4, 8, 8, 16, 8);
        c.add_chamber(target(1, 1).chamber).unwrap();
        c.add_chamber(target(2, 2).chamber).unwrap();
        c.add_record(
            target(1, 1).chamber,
            target(1, 1).record,
            crate::RecordKind::Password,
        )
        .unwrap();
        c
    }

    #[test]
    fn catalog_review_matches_live_synthetic_pair() {
        let c = catalog_fixture();
        let mut r = BindingReview::new(4).unwrap();
        let a = alias("example", "first");
        r.bind(a.clone(), target(1, 1)).unwrap();
        assert_eq!(
            r.review_catalog(&c),
            CatalogFinding::ConsistentForReviewOnly
        );
        r.retire(&a).unwrap();
        assert_eq!(
            r.review_catalog(&c),
            CatalogFinding::ConsistentForReviewOnly
        );
    }

    #[test]
    fn catalog_review_refuses_unissued_identity() {
        let c = catalog_fixture();
        let mut r = BindingReview::new(4).unwrap();
        r.bind(alias("example", "first"), target(1, 9)).unwrap();
        assert_eq!(r.review_catalog(&c), CatalogFinding::MissingIssuedIdentity);
    }

    #[test]
    fn catalog_review_refuses_wrong_chamber_even_if_alias_retired() {
        let c = catalog_fixture();
        let mut r = BindingReview::new(4).unwrap();
        let a = alias("other", "first");
        r.bind(a.clone(), target(2, 1)).unwrap();
        assert_eq!(r.review_catalog(&c), CatalogFinding::InconsistentTarget);
        r.retire(&a).unwrap();
        assert_eq!(r.review_catalog(&c), CatalogFinding::InconsistentTarget);
    }

    #[test]
    fn catalog_review_detects_record_removed_before_alias_retirement() {
        let mut c = catalog_fixture();
        let mut r = BindingReview::new(4).unwrap();
        let a = alias("example", "first");
        r.bind(a.clone(), target(1, 1)).unwrap();
        c.remove_record(target(1, 1).chamber, target(1, 1).record)
            .unwrap();
        assert_eq!(r.review_catalog(&c), CatalogFinding::InconsistentTarget);
        r.retire(&a).unwrap();
        assert_eq!(
            r.review_catalog(&c),
            CatalogFinding::ConsistentForReviewOnly
        );
    }

    #[test]
    fn catalog_review_refuses_wrong_chamber_for_removed_record() {
        let mut c = catalog_fixture();
        let mut r = BindingReview::new(4).unwrap();
        let a = alias("other", "first");
        c.remove_record(target(1, 1).chamber, target(1, 1).record)
            .unwrap();
        r.bind(a.clone(), target(2, 1)).unwrap();
        r.retire(&a).unwrap();
        assert_eq!(r.review_catalog(&c), CatalogFinding::InconsistentTarget);
    }

    #[test]
    fn catalog_review_reports_invalid_catalog() {
        let mut c = catalog_fixture();
        let r = BindingReview::new(4).unwrap();
        c.issued_records.clear();
        assert_eq!(r.review_catalog(&c), CatalogFinding::InvalidCatalog);
    }

    #[test]
    fn catalog_review_uses_history_after_chamber_removal_and_reconstruction() {
        let mut c = catalog_fixture();
        let mut r = BindingReview::new(4).unwrap();
        let a = alias("example", "first");
        r.bind(a, target(1, 1)).unwrap();
        r.retire_record(&mut c, target(1, 1)).unwrap();
        c.remove_empty_chamber(target(1, 1).chamber).unwrap();
        let limits = crate::CatalogLimits {
            chambers: 4,
            records: 8,
            issued_chambers: 8,
            issued_records: 16,
            links: 8,
        };
        let c = Catalog::from_checkpoint(c.checkpoint().unwrap(), limits).unwrap();
        let r = BindingReview::from_checkpoint(r.checkpoint(), 4).unwrap();
        assert_eq!(
            r.review_catalog(&c),
            CatalogFinding::ConsistentForReviewOnly
        );
    }

    #[test]
    fn coordinated_retirement_covers_every_alias_of_only_that_record() {
        let mut c = catalog_fixture();
        c.add_record(target(1, 3).chamber, target(1, 3).record, RecordKind::Totp)
            .unwrap();
        let mut r = BindingReview::new(8).unwrap();
        let (a, b, done, other) = (
            alias("example", "first"),
            alias("example", "second"),
            alias("example", "earlier"),
            alias("example", "other"),
        );
        for reference in [&a, &b, &done] {
            r.bind(reference.clone(), target(1, 1)).unwrap();
        }
        r.retire(&done).unwrap();
        r.bind(other.clone(), target(1, 3)).unwrap();
        assert_eq!(
            r.retire_record(&mut c, target(1, 1)),
            Ok(RecordRetirement {
                kind: RecordKind::Password,
                aliases_retired: 2,
            })
        );
        for reference in [&a, &b, &done] {
            assert_eq!(r.compare(reference, target(1, 1)), BindingFinding::Retired);
        }
        assert_eq!(
            r.compare(&other, target(1, 3)),
            BindingFinding::MatchesForReviewOnly
        );
        assert_eq!(
            c.record(target(1, 1).chamber, target(1, 1).record),
            Err(CatalogError::UnknownRecord)
        );
        assert_eq!(
            r.review_catalog(&c),
            CatalogFinding::ConsistentForReviewOnly
        );
    }

    #[test]
    fn coordinated_retirement_of_unaliased_record_reports_zero() {
        let mut c = catalog_fixture();
        let mut r = BindingReview::new(4).unwrap();
        assert_eq!(
            r.retire_record(&mut c, target(1, 1))
                .unwrap()
                .aliases_retired,
            0
        );
        assert_eq!(
            r.retire_record(&mut c, target(1, 1)),
            Err(RetirementError::Refused(CatalogError::UnknownRecord))
        );
    }

    #[test]
    fn refused_retirement_changes_neither_catalog_nor_aliases() {
        let mut c = catalog_fixture();
        let mut r = BindingReview::new(4).unwrap();
        let a = alias("example", "first");
        r.bind(a.clone(), target(1, 1)).unwrap();
        for (wrong, error) in [
            (target(2, 1), CatalogError::UnknownRecord),
            (target(1, 9), CatalogError::UnknownRecord),
            (target(3, 1), CatalogError::UnknownChamber),
        ] {
            assert_eq!(
                r.retire_record(&mut c, wrong),
                Err(RetirementError::Refused(error))
            );
        }
        assert_eq!(
            r.compare(&a, target(1, 1)),
            BindingFinding::MatchesForReviewOnly
        );
        assert!(c.record(target(1, 1).chamber, target(1, 1).record).is_ok());

        // A disagreement elsewhere blocks an otherwise valid retirement.
        let stray = alias("other", "stray");
        r.bind(stray, target(2, 9)).unwrap();
        assert_eq!(
            r.retire_record(&mut c, target(1, 1)),
            Err(RetirementError::NotConsistent(
                CatalogFinding::MissingIssuedIdentity
            ))
        );
        assert_eq!(
            r.compare(&a, target(1, 1)),
            BindingFinding::MatchesForReviewOnly
        );
        assert!(c.record(target(1, 1).chamber, target(1, 1).record).is_ok());
    }
}
