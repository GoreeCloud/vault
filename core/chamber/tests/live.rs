// SPDX-License-Identifier: GPL-3.0-only
//! The live catalog and its storage must never disagree. Synthetic data only.

mod support;

use goreecloud_vault_catalog::reference_review::{BindingError, RecordRetirement, RetirementError};
use goreecloud_vault_catalog::{CatalogError, RecordId, RecordKind};
use goreecloud_vault_chamber::contents::{Contents, MAX_PAYLOAD};
use goreecloud_vault_chamber::live::{LiveChamber, LiveError, MAX_REFERENCES};
use goreecloud_vault_chamber::store::{ChamberStore, StoreError};
use support::{Fault, Scratch, TestAnchor, chamber, key};
use zeroize::Zeroizing;

type Live = LiveChamber<TestAnchor>;

fn create(scratch: &Scratch) -> Live {
    LiveChamber::create(&scratch.file(), key(), scratch.anchor.clone(), chamber()).unwrap()
}

fn open(scratch: &Scratch) -> Result<Live, LiveError> {
    LiveChamber::open(&scratch.file(), key(), scratch.anchor.clone(), chamber())
}

fn reopened(scratch: &Scratch) -> Live {
    open(scratch).map_err(|e| format!("{e:?}")).unwrap()
}

fn secret(text: &str) -> Zeroizing<Vec<u8>> {
    Zeroizing::new(text.as_bytes().to_vec())
}

fn id(n: u64) -> RecordId {
    RecordId::new(n).unwrap()
}

/// Two linked records; the first has two live names and one retired one.
fn sample(live: &mut Live) {
    live.change(|draft| {
        let login = draft.add_record(RecordKind::Password, secret("synthetic one"))?;
        let code = draft.add_record(RecordKind::Totp, secret("synthetic two"))?;
        draft.link(login, code)?;
        draft.add_reference("vault://example/login", login)?;
        draft.add_reference("vault://example/sign-in", login)?;
        draft.add_reference("vault://example/old", login)?;
        draft.add_reference("vault://example/code", code)?;
        draft.retire_reference("vault://example/old")
    })
    .unwrap();
}

fn names(contents: &Contents) -> Vec<(&str, u64, bool)> {
    contents
        .references
        .iter()
        .map(|r| (r.reference.as_str(), r.record.get(), r.retired))
        .collect()
}

#[test]
fn everything_survives_reopening() {
    let scratch = Scratch::new();
    let mut live = create(&scratch);
    sample(&mut live);
    let before = live.contents().clone();
    drop(live);
    let live = reopened(&scratch);
    assert!(*live.contents() == before);
    assert_eq!(live.mark().generation, 2, "many edits, one save");
    assert_eq!(*before.records[0].payload, b"synthetic one");
    assert_eq!(before.links, [(id(1), id(2))]);
}

#[test]
fn retiring_a_record_saves_every_consequence_together() {
    let scratch = Scratch::new();
    let mut live = create(&scratch);
    sample(&mut live);
    let retired = live.change(|draft| draft.retire_record(id(1))).unwrap();
    assert_eq!(
        retired,
        RecordRetirement {
            kind: RecordKind::Password,
            aliases_retired: 2,
        }
    );
    drop(live);
    let mut live = reopened(&scratch);
    let found = live.contents();
    assert_eq!(found.records.len(), 1);
    assert_eq!(found.issued, [id(1), id(2)], "the number stays used");
    assert!(found.links.is_empty());
    assert_eq!(
        names(found),
        [
            ("vault://example/code", 2, false),
            ("vault://example/login", 1, true),
            ("vault://example/old", 1, true),
            ("vault://example/sign-in", 1, true),
        ]
    );
    let next = live
        .change(|draft| draft.add_record(RecordKind::Pin, secret("3")))
        .unwrap();
    assert_eq!(next, id(3), "a used number is never given out again");
    let rebound = live.change(|draft| draft.add_reference("vault://example/login", next));
    assert_eq!(
        rebound,
        Err(LiveError::Reference(BindingError::RetiredAlias)),
        "a retired name never points at something new"
    );
}

/// The same retirement, cut short at every step of saving.
#[test]
fn an_interrupted_retirement_is_all_or_nothing() {
    for (fault, landed) in [
        (Fault::BeforePrepare, false),
        (Fault::AfterPrepare, false),
        (Fault::BeforeSettle, true),
        (Fault::AfterSettle, true),
    ] {
        let scratch = Scratch::new();
        let mut live = create(&scratch);
        sample(&mut live);
        let before = live.contents().clone();
        scratch.anchor.fault.set(fault);
        assert!(live.change(|draft| draft.retire_record(id(1))).is_err());
        assert!(*live.contents() == before, "memory does not run ahead");
        scratch.anchor.fault.set(Fault::None);
        assert_eq!(
            live.change(|draft| draft.retire_record(id(1))),
            Err(LiveError::Store(StoreError::Interrupted))
        );
        drop(live);

        let mut live = reopened(&scratch);
        if landed {
            assert_eq!(live.contents().records.len(), 1, "{fault:?}");
            let still_live = names(live.contents()).iter().filter(|n| !n.2).count();
            assert_eq!(still_live, 1, "{fault:?}");
        } else {
            assert!(*live.contents() == before, "{fault:?}");
            live.change(|draft| draft.retire_record(id(1))).unwrap();
        }
    }
}

#[test]
fn one_refused_edit_discards_the_whole_change() {
    let scratch = Scratch::new();
    let mut live = create(&scratch);
    sample(&mut live);
    let (before, mark) = (live.contents().clone(), live.mark());
    let refused = live.change(|draft| {
        draft.add_record(RecordKind::Pin, secret("never saved"))?;
        draft.retire_record(id(2))?;
        draft.retire_record(id(9))
    });
    let unknown = RetirementError::Refused(CatalogError::UnknownRecord);
    assert_eq!(refused, Err(LiveError::Retirement(unknown)));
    assert!(*live.contents() == before);
    assert_eq!(live.mark(), mark, "nothing was written");
    drop(live);
    assert!(*reopened(&scratch).contents() == before);
}

#[test]
fn each_unsuitable_edit_is_refused() {
    let scratch = Scratch::new();
    let mut live = create(&scratch);
    sample(&mut live);
    let mut refuse =
        |edit: fn(&mut goreecloud_vault_chamber::live::Draft) -> Result<(), LiveError>| {
            live.change(edit).unwrap_err()
        };
    assert_eq!(
        refuse(|d| d.replace_payload(id(1), Zeroizing::new(vec![0; MAX_PAYLOAD + 1]))),
        LiveError::PayloadTooLarge
    );
    assert_eq!(
        refuse(|d| d.replace_payload(id(9), secret("x"))),
        LiveError::Catalog(CatalogError::UnknownRecord)
    );
    assert_eq!(
        refuse(|d| d.add_reference("vault://example/new", id(9))),
        LiveError::Catalog(CatalogError::UnknownRecord)
    );
    assert_eq!(
        refuse(|d| d.add_reference("vault://Example/new", id(1))),
        LiveError::MalformedReference
    );
    assert_eq!(
        refuse(|d| d.add_reference("vault://other/new", id(1))),
        LiveError::Reference(BindingError::ChamberConflict)
    );
    assert_eq!(
        refuse(|d| d.link(id(1), id(1))),
        LiveError::Catalog(CatalogError::SelfLink)
    );
    assert_eq!(
        refuse(|d| d.unlink(id(1), id(9))),
        LiveError::Catalog(CatalogError::UnknownRecord)
    );
}

#[test]
fn the_reference_limit_is_refused_before_it_can_lock_anyone_out() {
    let scratch = Scratch::new();
    let mut live = create(&scratch);
    live.change(|draft| {
        let record = draft.add_record(RecordKind::ApiKey, secret("synthetic"))?;
        for n in 0..MAX_REFERENCES {
            draft.add_reference(&format!("vault://example/name-{n}"), record)?;
        }
        Ok(())
    })
    .unwrap();
    let full = live.change(|draft| draft.add_reference("vault://example/one-more", id(1)));
    assert_eq!(
        full,
        Err(LiveError::Reference(BindingError::CapacityExceeded))
    );
    drop(live);
    assert_eq!(
        reopened(&scratch).contents().references.len(),
        MAX_REFERENCES
    );
}

/// Contents may be valid for storage but beyond this version. Say so, and
/// leave the chamber exactly as it was.
#[test]
fn contents_beyond_this_version_are_not_damaged() {
    let scratch = Scratch::new();
    let mut contents = {
        let mut live = create(&scratch);
        sample(&mut live);
        live.contents().clone()
    };
    let template = contents.references[0].clone();
    for n in 0..MAX_REFERENCES {
        let mut more = template.clone();
        more.reference = format!("vault://example/z{n:04}");
        contents.references.push(more);
    }
    let anchor = scratch.anchor.clone();
    let (mut store, _) = ChamberStore::open(&scratch.file(), key(), anchor, chamber()).unwrap();
    store.save(&contents).unwrap();
    drop(store);
    let bytes = std::fs::read(scratch.file()).unwrap();
    assert_eq!(open(&scratch).err(), Some(LiveError::Unsupported));
    assert!(std::fs::read(scratch.file()).unwrap() == bytes);
}

/// Many random edits with random interruptions, checked after every step
/// against a simple independent model of what should be stored.
#[test]
fn random_edits_and_interruptions_match_a_simple_model() {
    #[derive(Clone, Default, PartialEq)]
    struct Model {
        issued: u64,
        records: Vec<(u64, Vec<u8>)>,
        links: Vec<(u64, u64)>,
        names: Vec<(String, u64, bool)>,
    }

    fn seen(contents: &Contents) -> Model {
        let records = contents.records.iter();
        let names = contents.references.iter();
        assert!(
            contents
                .issued
                .iter()
                .map(|i| i.get())
                .eq(1..=contents.issued.len() as u64)
        );
        Model {
            issued: contents.issued.len() as u64,
            records: records.map(|r| (r.id.get(), r.payload.to_vec())).collect(),
            links: contents
                .links
                .iter()
                .map(|(a, b)| (a.get(), b.get()))
                .collect(),
            names: names
                .map(|r| (r.reference.clone(), r.record.get(), r.retired))
                .collect(),
        }
    }

    let mut random = 0x2545_f491_4f6c_dd1d_u64;
    let mut roll = move |sides: u64| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        random % sides
    };
    let scratch = Scratch::new();
    let mut live = create(&scratch);
    let mut model = Model::default();
    let (mut kept, mut lost, mut refused, mut retired) = (0, 0, 0, 0);
    for step in 0..700_u64 {
        let mut next = model.clone();
        let pick = 1 + roll(next.issued + 1);
        let other = 1 + roll(next.issued + 1);
        let active = |model: &Model, n: u64| model.records.iter().position(|r| r.0 == n);
        let name = format!("vault://example/n{}", roll(200));
        let payload = format!("synthetic {step}").into_bytes();
        let operation = roll(8);
        // Work out the expected result first, without using the real code.
        let allowed = match operation {
            0 | 1 => {
                next.issued += 1;
                next.records.push((next.issued, payload.clone()));
                true
            }
            2 => active(&next, pick).is_some_and(|at| {
                next.records[at].1 = payload.clone();
                true
            }),
            3 | 4 => {
                let free = !next.names.iter().any(|n| n.0 == name);
                let fine = free && active(&next, pick).is_some();
                if fine {
                    next.names.push((name.clone(), pick, false));
                    next.names.sort();
                }
                fine
            }
            5 => {
                let pair = (pick.min(other), pick.max(other));
                let fine = pick != other
                    && active(&next, pick).is_some()
                    && active(&next, other).is_some()
                    && !next.links.contains(&pair);
                if fine {
                    next.links.push(pair);
                    next.links.sort_unstable();
                }
                fine
            }
            6 => next.names.iter_mut().any(|n| {
                let hit = n.0 == name && !n.2;
                n.2 |= hit;
                hit
            }),
            _ => active(&next, pick).is_some_and(|at| {
                next.records.remove(at);
                next.links.retain(|l| l.0 != pick && l.1 != pick);
                for n in next.names.iter_mut().filter(|n| n.1 == pick) {
                    n.2 = true;
                }
                true
            }),
        };
        let fault = match roll(12) {
            0 => Fault::BeforePrepare,
            1 => Fault::AfterPrepare,
            2 => Fault::BeforeSettle,
            3 => Fault::AfterSettle,
            _ => Fault::None,
        };
        scratch.anchor.fault.set(fault);
        let result = live.change(|draft| match operation {
            0 | 1 => draft
                .add_record(RecordKind::SecureNote, Zeroizing::new(payload.clone()))
                .map(|made| assert_eq!(made.get(), next.issued)),
            2 => draft.replace_payload(id(pick), Zeroizing::new(payload.clone())),
            3 | 4 => draft.add_reference(&name, id(pick)),
            5 => draft.link(id(pick), id(other)),
            6 => draft.retire_reference(&name),
            _ => draft.retire_record(id(pick)).map(|_| retired += 1),
        });
        scratch.anchor.fault.set(Fault::None);

        if !allowed {
            assert!(result.is_err(), "step {step}");
            assert!(!matches!(result, Err(LiveError::Store(_))), "step {step}");
            refused += 1;
        } else if fault == Fault::None {
            assert_eq!(result, Ok(()), "step {step}");
            model = next;
        } else {
            assert!(matches!(result, Err(LiveError::Store(_))), "step {step}");
            assert!(
                seen(live.contents()) == model,
                "step {step}: memory ran ahead"
            );
            drop(live);
            live = reopened(&scratch);
            if matches!(fault, Fault::BeforeSettle | Fault::AfterSettle) {
                model = next;
                kept += 1;
            } else {
                lost += 1;
            }
        }
        assert!(seen(live.contents()) == model, "step {step}");
        if roll(10) == 0 {
            drop(live);
            live = reopened(&scratch);
            assert!(seen(live.contents()) == model, "step {step}: reopened");
        }
    }
    println!("kept {kept}, abandoned {lost}, refused {refused}, retired {retired}");
    assert!(kept > 20 && lost > 20 && refused > 50 && retired > 20);
}

#[test]
fn a_counter_that_never_answers_blocks_opening() {
    let scratch = Scratch::new();
    drop(create(&scratch));
    scratch.anchor.fault.set(Fault::Read);
    let refused = open(&scratch).err();
    assert_eq!(
        refused,
        Some(LiveError::Store(StoreError::AnchorUnavailable))
    );
}
