// SPDX-License-Identifier: GPL-3.0-only
//! Bounded synthetic administrative metadata only.
//! No live service identity, authorization, secret data, persistence or transport.

pub const MAX_FIXTURES: usize = 256;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServiceClass {
    Identity,
    Application,
    Infrastructure,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Readiness {
    NotEnrolled,
    ContractUnverified,
    SyntheticOnly,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Health {
    Unknown,
    ReviewDue,
    Reviewed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InventoryError {
    InvalidFixtureId,
    UnverifiedHealth,
    DuplicateFixture,
    CapacityExceeded,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub struct SyntheticEntry {
    id: u16,
    class: ServiceClass,
    readiness: Readiness,
    health: Health,
}

impl SyntheticEntry {
    pub fn new(
        id: u16,
        class: ServiceClass,
        readiness: Readiness,
        health: Health,
    ) -> Result<Self, InventoryError> {
        if id == 0 || usize::from(id) > MAX_FIXTURES {
            return Err(InventoryError::InvalidFixtureId);
        }
        if readiness != Readiness::SyntheticOnly && health != Health::Unknown {
            return Err(InventoryError::UnverifiedHealth);
        }
        Ok(Self {
            id,
            class,
            readiness,
            health,
        })
    }
}

/// Counts alone are not authorization or evidence of actual service health.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Summary {
    pub total: usize,
    pub identity: usize,
    pub application: usize,
    pub infrastructure: usize,
    pub not_enrolled: usize,
    pub contract_unverified: usize,
    pub synthetic_only: usize,
    pub unknown: usize,
    pub review_due: usize,
    pub reviewed: usize,
}

pub fn summarize(entries: &[SyntheticEntry]) -> Result<Summary, InventoryError> {
    if entries.len() > MAX_FIXTURES {
        return Err(InventoryError::CapacityExceeded);
    }
    let mut seen = [false; MAX_FIXTURES];
    let mut summary = Summary::default();
    for entry in entries {
        let slot = &mut seen[usize::from(entry.id) - 1];
        if *slot {
            return Err(InventoryError::DuplicateFixture);
        }
        *slot = true;
        summary.total += 1;
        match entry.class {
            ServiceClass::Identity => summary.identity += 1,
            ServiceClass::Application => summary.application += 1,
            ServiceClass::Infrastructure => summary.infrastructure += 1,
        }
        match entry.readiness {
            Readiness::NotEnrolled => summary.not_enrolled += 1,
            Readiness::ContractUnverified => summary.contract_unverified += 1,
            Readiness::SyntheticOnly => summary.synthetic_only += 1,
        }
        match entry.health {
            Health::Unknown => summary.unknown += 1,
            Health::ReviewDue => summary.review_due += 1,
            Health::Reviewed => summary.reviewed += 1,
        }
    }
    Ok(summary)
}

/// Render a fixed-label synthetic report. Invalid input returns no report.
/// No arbitrary labels, fixture identifiers, or live service claims are emitted.
pub fn render_preview(entries: &[SyntheticEntry]) -> Result<String, InventoryError> {
    let s = summarize(entries)?;
    Ok(format!(
        "Vault Admin - synthetic inventory only\n\
         Live credential operations unavailable.\n\
         Total fixtures: {}\n\
         Service classes: identity {}, application {}, infrastructure {}\n\
         Readiness: not enrolled {}, contract unverified {}, synthetic only {}\n\
         Fixture health: unknown {}, review due {}, reviewed {}\n",
        s.total,
        s.identity,
        s.application,
        s.infrastructure,
        s.not_enrolled,
        s.contract_unverified,
        s.synthetic_only,
        s.unknown,
        s.review_due,
        s.reviewed,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: u16) -> SyntheticEntry {
        SyntheticEntry::new(
            id,
            ServiceClass::Application,
            Readiness::SyntheticOnly,
            Health::Reviewed,
        )
        .unwrap()
    }

    #[test]
    fn empty() {
        assert_eq!(summarize(&[]), Ok(Summary::default()));
    }

    #[test]
    fn invalid_ids() {
        for id in [0, 257, u16::MAX] {
            assert!(matches!(
                SyntheticEntry::new(
                    id,
                    ServiceClass::Identity,
                    Readiness::SyntheticOnly,
                    Health::Unknown,
                ),
                Err(InventoryError::InvalidFixtureId)
            ));
        }
    }

    #[test]
    fn unverified_health() {
        for readiness in [Readiness::NotEnrolled, Readiness::ContractUnverified] {
            for health in [Health::ReviewDue, Health::Reviewed] {
                assert!(matches!(
                    SyntheticEntry::new(1, ServiceClass::Identity, readiness, health),
                    Err(InventoryError::UnverifiedHealth)
                ));
            }
        }
    }

    #[test]
    fn duplicate() {
        assert_eq!(
            summarize(&[entry(1), entry(1)]),
            Err(InventoryError::DuplicateFixture)
        );
    }

    #[test]
    fn capacity() {
        let rows: Vec<_> = (1..=256).map(entry).collect();
        assert_eq!(summarize(&rows).unwrap().total, MAX_FIXTURES);
        assert_eq!(
            summarize(&[entry(1); MAX_FIXTURES + 1]),
            Err(InventoryError::CapacityExceeded)
        );
    }

    #[test]
    fn partitions_and_order() {
        let mut rows = [
            entry(1),
            SyntheticEntry::new(
                2,
                ServiceClass::Identity,
                Readiness::NotEnrolled,
                Health::Unknown,
            )
            .unwrap(),
            SyntheticEntry::new(
                3,
                ServiceClass::Infrastructure,
                Readiness::ContractUnverified,
                Health::Unknown,
            )
            .unwrap(),
            SyntheticEntry::new(
                4,
                ServiceClass::Infrastructure,
                Readiness::SyntheticOnly,
                Health::ReviewDue,
            )
            .unwrap(),
        ];
        let result = summarize(&rows).unwrap();
        assert_eq!(
            result,
            Summary {
                total: 4,
                identity: 1,
                application: 1,
                infrastructure: 2,
                not_enrolled: 1,
                contract_unverified: 1,
                synthetic_only: 2,
                unknown: 2,
                review_due: 1,
                reviewed: 1,
            }
        );
        rows.reverse();
        assert_eq!(summarize(&rows), Ok(result));
    }

    #[test]
    fn summary_does_not_depend_on_fixture_id() {
        assert_eq!(summarize(&[entry(197)]), summarize(&[entry(241)]));
    }
    #[test]
    fn empty_preview_has_no_live_claim() {
        assert_eq!(
            render_preview(&[]).unwrap(),
            "Vault Admin - synthetic inventory only\n\
             Live credential operations unavailable.\n\
             Total fixtures: 0\n\
             Service classes: identity 0, application 0, infrastructure 0\n\
             Readiness: not enrolled 0, contract unverified 0, synthetic only 0\n\
             Fixture health: unknown 0, review due 0, reviewed 0\n"
        );
    }

    #[test]
    fn preview_is_aggregate_only_and_order_independent() {
        let rows = [entry(197), entry(241)];
        let output = render_preview(&rows).unwrap();
        assert!(!output.contains("197"));
        assert!(!output.contains("241"));
        assert!(output.contains("Fixture health: unknown 0, review due 0, reviewed 2"));
        assert_eq!(render_preview(&[rows[1], rows[0]]).unwrap(), output);
    }

    #[test]
    fn preview_rejects_invalid_inventory_without_output() {
        assert_eq!(
            render_preview(&[entry(1), entry(1)]),
            Err(InventoryError::DuplicateFixture)
        );
        assert_eq!(
            render_preview(&[entry(1); MAX_FIXTURES + 1]),
            Err(InventoryError::CapacityExceeded)
        );
    }
}
