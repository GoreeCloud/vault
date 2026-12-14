// SPDX-License-Identifier: GPL-3.0-only
//! Synthetic alias lifetime review. No resolver, secret or authorization.

use super::CredentialReference;
use crate::{ChamberId, RecordId};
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

struct Entry {
    target: ReviewTarget,
    retired: bool,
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
}
