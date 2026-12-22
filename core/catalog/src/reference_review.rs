// SPDX-License-Identifier: GPL-3.0-only
//! Credential-reference syntax and offline policy-review model.
//! No secret resolver, runtime authorization, lease issuance or operations.

/// Non-authorizing metadata. The reference is not a capability or network URL.
/// The aliases are sensitive metadata; deliberately no Debug implementation.
#[derive(Clone, Eq, Ord, PartialEq, PartialOrd)]
pub struct CredentialReference {
    chamber: String,
    record: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReferenceError {
    InvalidSyntax,
}

fn valid_alias(value: &str) -> bool {
    let bytes = value.as_bytes();
    (1..=48).contains(&bytes.len())
        && bytes[0].is_ascii_lowercase()
        && bytes[bytes.len() - 1].is_ascii_alphanumeric()
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
        && !value.contains("--")
}

impl CredentialReference {
    /// Accept only a canonical pair of ASCII aliases. Never decode or normalize.
    pub fn parse(value: &str) -> Result<Self, ReferenceError> {
        if value.len() > 105 {
            return Err(ReferenceError::InvalidSyntax);
        }
        let (chamber, record) = value
            .strip_prefix("vault://")
            .and_then(|tail| tail.split_once('/'))
            .ok_or(ReferenceError::InvalidSyntax)?;
        if !valid_alias(chamber) || !valid_alias(record) {
            return Err(ReferenceError::InvalidSyntax);
        }
        Ok(Self {
            chamber: chamber.to_owned(),
            record: record.to_owned(),
        })
    }

    /// Canonical text, for sealed storage. The text is sensitive metadata:
    /// do not log it. [`Self::parse`] returns an equal reference.
    pub fn to_text(&self) -> String {
        format!("vault://{}/{}", self.chamber, self.record)
    }

    /// The chamber's name. Every reference in one chamber shares it.
    pub fn chamber_name(&self) -> &str {
        &self.chamber
    }
}

/// Distinct actions for reviewing a proposed policy. None implies another.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Use,
    Reveal,
    Copy,
    Export,
    Modify,
    Delegate,
}

/// Offline review fixture. These numeric labels do not establish identity,
/// endpoint identity, authentication, consent, or actual time.
pub struct ReviewRequest<'a> {
    pub reference: &'a CredentialReference,
    pub principal: u64,
    pub workload: u64,
    pub destination: u64,
    pub action: Action,
    pub review_time: u64,
}

/// A single synthetic policy row. No runtime grant, token or permission store.
pub struct ReviewRule<'a> {
    pub reference: &'a CredentialReference,
    pub principal: u64,
    pub workload: u64,
    pub destination: u64,
    pub action: Action,
    pub starts: u64,
    pub expires: u64,
    pub revoked: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReviewFinding {
    NoMatchingRule,
    AmbiguousRules,
    MatchesForReviewOnly,
}

/// An offline matching check, never a grant. Any subsequent execution must
/// use independently qualified authoritative policy enforcement. Inputs,
/// including time and identities, are synthetic labels, not trusted claims.
pub fn review(request: &ReviewRequest<'_>, rules: &[ReviewRule<'_>]) -> ReviewFinding {
    if rules.len() > 256
        || request.principal == 0
        || request.workload == 0
        || request.destination == 0
    {
        return ReviewFinding::NoMatchingRule;
    }
    let mut matching = rules.iter().filter(|rule| {
        rule.reference == request.reference
            && rule.principal == request.principal
            && rule.workload == request.workload
            && rule.destination == request.destination
            && rule.action == request.action
    });
    let Some(rule) = matching.next() else {
        return ReviewFinding::NoMatchingRule;
    };
    if matching.next().is_some() {
        return ReviewFinding::AmbiguousRules;
    }
    if rule.revoked
        || rule.starts >= rule.expires
        || request.review_time < rule.starts
        || request.review_time >= rule.expires
    {
        return ReviewFinding::NoMatchingRule;
    }
    ReviewFinding::MatchesForReviewOnly
}

mod binding;
pub use binding::{
    BindingCheckpoint, BindingError, BindingFinding, BindingReview, CatalogFinding,
    ContinuityFinding, RecordRetirement, RetirementError, ReviewTarget,
};

#[cfg(test)]
mod tests {
    use super::*;

    fn reference() -> CredentialReference {
        CredentialReference::parse("vault://example-chamber/sample-record").unwrap()
    }

    fn request(reference: &CredentialReference) -> ReviewRequest<'_> {
        ReviewRequest {
            reference,
            principal: 1,
            workload: 2,
            destination: 3,
            action: Action::Use,
            review_time: 20,
        }
    }

    fn rule(reference: &CredentialReference) -> ReviewRule<'_> {
        ReviewRule {
            reference,
            principal: 1,
            workload: 2,
            destination: 3,
            action: Action::Use,
            starts: 10,
            expires: 30,
            revoked: false,
        }
    }

    #[test]
    fn canonical_reference_is_exact() {
        let a = reference();
        let b = reference();
        let c = CredentialReference::parse("vault://example-chamber/another-record").unwrap();
        assert!(a == b);
        assert!(a != c);
    }

    #[test]
    fn rejects_ambiguous_reference_syntax() {
        for invalid in [
            "",
            "https://example/chamber",
            "VAULT://example/record",
            "vault://example/",
            "vault:///record",
            "vault://example/record/other",
            "vault://example/../record",
            "vault://example/%72ecord",
            "vault://example/record?query",
            "vault://example/record#fragment",
            "vault://example:80/record",
            "vault://user@example/record",
            "vault://example/Record",
            "vault://example/record ",
            "vault://example/é",
            "vault://example/a--b",
            "vault://example/a-",
            "vault://example/a_b",
            "vault://example/record\n",
        ] {
            assert!(CredentialReference::parse(invalid).is_err());
        }
    }

    #[test]
    fn reference_length_bounds() {
        let a = "a".repeat(48);
        assert!(CredentialReference::parse(&format!("vault://{a}/{a}")).is_ok());
        let b = "b".repeat(49);
        assert!(CredentialReference::parse(&format!("vault://{b}/a")).is_err());
    }

    #[test]
    fn matching_use_only_reports_review_match() {
        let reference = reference();
        assert_eq!(
            review(&request(&reference), &[rule(&reference)]),
            ReviewFinding::MatchesForReviewOnly
        );
    }

    #[test]
    fn use_does_not_imply_disclosure_or_management() {
        let reference = reference();
        for action in [
            Action::Reveal,
            Action::Copy,
            Action::Export,
            Action::Modify,
            Action::Delegate,
        ] {
            let mut request = request(&reference);
            request.action = action;
            assert_eq!(
                review(&request, &[rule(&reference)]),
                ReviewFinding::NoMatchingRule
            );
        }
    }

    #[test]
    fn review_scope_matches_exactly() {
        let reference = reference();
        let mut r = request(&reference);
        r.principal = 4;
        assert_eq!(
            review(&r, &[rule(&reference)]),
            ReviewFinding::NoMatchingRule
        );
        r.principal = 1;
        r.workload = 4;
        assert_eq!(
            review(&r, &[rule(&reference)]),
            ReviewFinding::NoMatchingRule
        );
        r.workload = 2;
        r.destination = 4;
        assert_eq!(
            review(&r, &[rule(&reference)]),
            ReviewFinding::NoMatchingRule
        );
        let other = CredentialReference::parse("vault://another-chamber/sample-record").unwrap();
        assert_eq!(
            review(&request(&other), &[rule(&reference)]),
            ReviewFinding::NoMatchingRule
        );
    }

    #[test]
    fn expiry_is_exclusive_and_start_inclusive() {
        let reference = reference();
        for (time, expected) in [
            (9, ReviewFinding::NoMatchingRule),
            (10, ReviewFinding::MatchesForReviewOnly),
            (29, ReviewFinding::MatchesForReviewOnly),
            (30, ReviewFinding::NoMatchingRule),
        ] {
            let mut r = request(&reference);
            r.review_time = time;
            assert_eq!(review(&r, &[rule(&reference)]), expected);
        }
    }

    #[test]
    fn revoked_invalid_and_duplicate_rules_do_not_match() {
        let reference = reference();
        let mut r = rule(&reference);
        r.revoked = true;
        assert_eq!(
            review(&request(&reference), &[r]),
            ReviewFinding::NoMatchingRule
        );
        let mut r = rule(&reference);
        r.starts = 30;
        assert_eq!(
            review(&request(&reference), &[r]),
            ReviewFinding::NoMatchingRule
        );
        assert_eq!(
            review(&request(&reference), &[rule(&reference), rule(&reference)]),
            ReviewFinding::AmbiguousRules
        );
    }

    #[test]
    fn missing_invalid_and_oversized_scope_is_refused() {
        let reference = reference();
        assert_eq!(
            review(&request(&reference), &[]),
            ReviewFinding::NoMatchingRule
        );
        let mut r = request(&reference);
        r.principal = 0;
        assert_eq!(
            review(&r, &[rule(&reference)]),
            ReviewFinding::NoMatchingRule
        );
        let rows: Vec<_> = (0..257).map(|_| rule(&reference)).collect();
        assert_eq!(
            review(&request(&reference), &rows),
            ReviewFinding::NoMatchingRule
        );
    }

    #[test]
    fn canonical_text_round_trips() {
        let text = "vault://example-chamber/sample-record";
        let parsed = CredentialReference::parse(text).unwrap();
        assert_eq!(parsed.to_text(), text);
        assert_eq!(parsed.chamber_name(), "example-chamber");
    }
}
