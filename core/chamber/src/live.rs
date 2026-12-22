// SPDX-License-Identifier: GPL-3.0-only
//! A chamber in use: the live catalog and its references, saved as one unit.
//!
//! A change is made on a draft. Only when the whole draft has been saved does
//! it become the live state, so removing a record, keeping its history and
//! retiring its references either all happen or none do.
//!
//! The catalog and reference rules stay in the catalog crate. Nothing here
//! authorizes a caller; that must happen before a chamber is opened.

use crate::anchor::{Anchor, Mark, Wear};
use crate::contents::{
    Contents, InvalidContents, MAX_ITEMS, MAX_PAYLOAD, MAX_RECORDS, StoredRecord, StoredReference,
};
use crate::store::{ChamberStore, StoreError};
use crate::unlock::{ChamberKey, Unlock};
use goreecloud_vault_catalog::reference_review::{
    BindingError, BindingReview, CatalogFinding, CredentialReference, RecordRetirement,
    RetirementError, ReviewTarget,
};
use goreecloud_vault_catalog::{
    Catalog, CatalogCheckpoint, CatalogError, CatalogLimits, ChamberId, RecordId, RecordKind,
};
use std::collections::BTreeMap;
use std::path::Path;
use zeroize::Zeroizing;

/// References one chamber can ever have, counting retired ones. This is the
/// current limit of the catalog's reference registry, not of the file format.
pub const MAX_REFERENCES: usize = 256;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LiveError {
    Store(StoreError),
    Catalog(CatalogError),
    Reference(BindingError),
    Retirement(RetirementError),
    MalformedReference,
    PayloadTooLarge,
    /// Authentic contents that this version cannot work with.
    Unsupported,
}

impl From<StoreError> for LiveError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<CatalogError> for LiveError {
    fn from(error: CatalogError) -> Self {
        Self::Catalog(error)
    }
}

impl From<BindingError> for LiveError {
    fn from(error: BindingError) -> Self {
        Self::Reference(error)
    }
}

/// A proposed next state. Dropping it changes nothing.
pub struct Draft {
    chamber: ChamberId,
    catalog: Catalog,
    references: BindingReview,
    payloads: BTreeMap<RecordId, Zeroizing<Vec<u8>>>,
}

impl Draft {
    fn new(chamber: ChamberId, contents: &Contents) -> Result<Self, LiveError> {
        let parts = CatalogCheckpoint::single_chamber(
            chamber,
            contents.records.iter().map(|r| (r.id, r.kind)),
            contents.issued.iter().copied(),
            contents.links.iter().copied(),
        );
        let limits = CatalogLimits {
            chambers: 1,
            records: MAX_RECORDS,
            issued_chambers: 1,
            issued_records: MAX_ITEMS,
            links: MAX_ITEMS,
        };
        let catalog =
            Catalog::from_checkpoint(parts, limits).map_err(|_| LiveError::Unsupported)?;
        let mut references =
            BindingReview::new(MAX_REFERENCES).map_err(|_| LiveError::Unsupported)?;
        for stored in &contents.references {
            let name = CredentialReference::parse(&stored.reference)
                .map_err(|_| LiveError::Unsupported)?;
            let target = ReviewTarget {
                chamber,
                record: stored.record,
            };
            references
                .bind(name.clone(), target)
                .and_then(|()| match stored.retired {
                    true => references.retire(&name),
                    false => Ok(()),
                })
                .map_err(|_| LiveError::Unsupported)?;
        }
        if references.review_catalog(&catalog) != CatalogFinding::ConsistentForReviewOnly {
            return Err(LiveError::Unsupported);
        }
        Ok(Self {
            chamber,
            catalog,
            references,
            payloads: contents
                .records
                .iter()
                .map(|r| (r.id, r.payload.clone()))
                .collect(),
        })
    }

    fn contents(mut self) -> Result<Contents, LiveError> {
        let mut records = Vec::with_capacity(self.payloads.len());
        for (id, kind) in self.catalog.records(self.chamber)? {
            // A record without a payload would be a defect here, not user error.
            let payload = self.payloads.remove(&id).ok_or(LiveError::Unsupported)?;
            records.push(StoredRecord { id, kind, payload });
        }
        if !self.payloads.is_empty() {
            return Err(LiveError::Unsupported); // a payload outlived its record
        }
        // Ordered by the registry; `validate` below refuses any other order.
        let references: Vec<_> = self
            .references
            .checkpoint()
            .entries()
            .map(|(name, target, retired)| StoredReference {
                reference: name.to_text(),
                record: target.record,
                retired,
            })
            .collect();
        let contents = Contents {
            records,
            issued: self.catalog.issued_in(self.chamber)?.collect(),
            links: self.catalog.links_in(self.chamber)?.collect(),
            references,
        };
        contents
            .validate()
            .map_err(|InvalidContents| LiveError::Unsupported)?;
        Ok(contents)
    }

    /// Add a record under the next number never used in this chamber.
    pub fn add_record(
        &mut self,
        kind: RecordKind,
        payload: Zeroizing<Vec<u8>>,
    ) -> Result<RecordId, LiveError> {
        if payload.len() > MAX_PAYLOAD {
            return Err(LiveError::PayloadTooLarge);
        }
        let last = self.catalog.issued_in(self.chamber)?.last();
        let id = last
            .map_or(Some(1), |id| id.get().checked_add(1))
            .and_then(RecordId::new)
            .ok_or(CatalogError::IdentityBudgetExceeded)?;
        self.catalog.add_record(self.chamber, id, kind)?;
        self.payloads.insert(id, payload);
        Ok(id)
    }

    /// Replace the payload of an active record. Its number and kind stay.
    pub fn replace_payload(
        &mut self,
        id: RecordId,
        payload: Zeroizing<Vec<u8>>,
    ) -> Result<(), LiveError> {
        self.catalog.record(self.chamber, id)?;
        if payload.len() > MAX_PAYLOAD {
            return Err(LiveError::PayloadTooLarge);
        }
        self.payloads.insert(id, payload);
        Ok(())
    }

    pub fn link(&mut self, a: RecordId, b: RecordId) -> Result<(), LiveError> {
        Ok(self.catalog.link_records(self.chamber, a, b)?)
    }

    pub fn unlink(&mut self, a: RecordId, b: RecordId) -> Result<(), LiveError> {
        Ok(self.catalog.unlink_records(self.chamber, a, b)?)
    }

    /// Give an active record a new `vault://chamber/record` name.
    pub fn add_reference(&mut self, text: &str, record: RecordId) -> Result<(), LiveError> {
        let name = CredentialReference::parse(text).map_err(|_| LiveError::MalformedReference)?;
        self.catalog.record(self.chamber, record)?;
        let target = ReviewTarget {
            chamber: self.chamber,
            record,
        };
        Ok(self.references.bind(name, target)?)
    }

    pub fn retire_reference(&mut self, text: &str) -> Result<(), LiveError> {
        let name = CredentialReference::parse(text).map_err(|_| LiveError::MalformedReference)?;
        Ok(self.references.retire(&name)?)
    }

    /// Remove a record with its payload and links, retire all its references,
    /// and keep its number in the history.
    pub fn retire_record(&mut self, record: RecordId) -> Result<RecordRetirement, LiveError> {
        let target = ReviewTarget {
            chamber: self.chamber,
            record,
        };
        let retired = self
            .references
            .retire_record(&mut self.catalog, target)
            .map_err(LiveError::Retirement)?;
        self.payloads.remove(&record);
        Ok(retired)
    }
}

/// One open chamber. `contents` is always exactly what was last saved.
pub struct LiveChamber<A: Anchor> {
    store: ChamberStore<A>,
    chamber: ChamberId,
    saved: Contents,
}

impl<A: Anchor> LiveChamber<A> {
    /// Create an empty chamber in a new file.
    pub fn create(
        path: &Path,
        key: ChamberKey,
        anchor: A,
        chamber: ChamberId,
    ) -> Result<Self, LiveError> {
        let saved = Contents::default();
        let store = ChamberStore::create(path, key, anchor, chamber, &saved)?;
        Ok(Self {
            store,
            chamber,
            saved,
        })
    }

    pub fn open(
        path: &Path,
        unlock: &Unlock,
        anchor: A,
        chamber: ChamberId,
    ) -> Result<Self, LiveError> {
        let (store, saved) = ChamberStore::open(path, unlock, anchor, chamber)?;
        Draft::new(chamber, &saved)?;
        Ok(Self {
            store,
            chamber,
            saved,
        })
    }

    /// Make any number of edits and save them together.
    ///
    /// If an edit is refused, nothing is saved. If saving is refused, the live
    /// state stays as it was; after an uncertain save, reopen the chamber to
    /// learn whether the change landed.
    pub fn change<T>(
        &mut self,
        edit: impl FnOnce(&mut Draft) -> Result<T, LiveError>,
    ) -> Result<T, LiveError> {
        let mut draft = Draft::new(self.chamber, &self.saved)?;
        let outcome = edit(&mut draft)?;
        let next = draft.contents()?;
        self.store.save(&next)?;
        self.saved = next;
        Ok(outcome)
    }

    /// Change the passphrase and the recovery key together. The earlier ones stop
    /// opening this chamber, but still open copies and backups made before.
    pub fn change_key(&mut self, key: ChamberKey) -> Result<(), LiveError> {
        Ok(self.store.save_with_key(&self.saved, key)?)
    }

    /// Keep a copy to reopen the chamber without asking for the passphrase.
    pub fn key(&self) -> &ChamberKey {
        self.store.key()
    }

    pub fn contents(&self) -> &Contents {
        &self.saved
    }

    pub fn mark(&self) -> Mark {
        self.store.mark()
    }

    /// How much use the counter has left, or `None` if it does not wear out.
    /// Check it after opening and after each change, and tell the person.
    pub fn wear(&self) -> Option<Wear> {
        self.store.wear()
    }
}
