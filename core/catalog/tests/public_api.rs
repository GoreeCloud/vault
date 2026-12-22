// SPDX-License-Identifier: GPL-3.0-only
//! Uses only exported names, so an unexported result type fails to compile.
use goreecloud_vault_catalog::reference_review::{
    BindingReview, CredentialReference, RecordRetirement, RetirementError, ReviewTarget,
};
use goreecloud_vault_catalog::{Catalog, CatalogError, ChamberId, RecordId, RecordKind};

#[test]
fn external_callers_can_name_every_retirement_outcome() {
    let target = ReviewTarget {
        chamber: ChamberId::new(1).unwrap(),
        record: RecordId::new(1).unwrap(),
    };
    let mut catalog = Catalog::new(1, 1, 1, 1, 0);
    catalog.add_chamber(target.chamber).unwrap();
    catalog
        .add_record(target.chamber, target.record, RecordKind::Password)
        .unwrap();
    let mut registry = BindingReview::new(1).unwrap();
    let alias = CredentialReference::parse("vault://example/first").unwrap();
    registry.bind(alias, target).unwrap();

    let done: Result<RecordRetirement, RetirementError> =
        registry.retire_record(&mut catalog, target);
    assert_eq!(
        done,
        Ok(RecordRetirement {
            kind: RecordKind::Password,
            aliases_retired: 1,
        })
    );
    assert_eq!(
        registry.retire_record(&mut catalog, target),
        Err(RetirementError::Refused(CatalogError::UnknownRecord))
    );
}
