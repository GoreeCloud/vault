// SPDX-License-Identifier: GPL-3.0-only
//! The live state and its storage must never disagree. Synthetic data only.

mod support;

use goreecloud_vault_catalog::RecordKind;
use goreecloud_vault_chamber::contents::{Contents, Draft, EditError, ItemId, Named};
use goreecloud_vault_chamber::live::{LiveChamber, LiveError};
use goreecloud_vault_chamber::store::StoreError;
use support::{Fault, Scratch, TestAnchor, chamber, key, unlock};
use zeroize::Zeroizing;

type Live = LiveChamber<TestAnchor>;

fn create(scratch: &Scratch) -> Live {
    LiveChamber::create(&scratch.file(), key(), scratch.anchor.clone(), chamber()).unwrap()
}

fn open(scratch: &Scratch) -> Result<Live, LiveError> {
    LiveChamber::open(
        &scratch.file(),
        &unlock(),
        scratch.anchor.clone(),
        chamber(),
    )
}

fn reopened(scratch: &Scratch) -> Live {
    open(scratch).map_err(|e| format!("{e:?}")).unwrap()
}

fn payload(text: &str) -> Zeroizing<Vec<u8>> {
    Zeroizing::new(text.as_bytes().to_vec())
}

fn text(contents: &Contents, item: ItemId) -> String {
    let mut values = contents.values(item);
    let value = values.next().unwrap();
    assert!(values.next().is_none(), "no conflict on one device");
    String::from_utf8(value.payload.to_vec()).unwrap()
}

/// Two linked records; the first has two live names and one retired one.
fn sample(live: &mut Live) -> (ItemId, ItemId) {
    live.change(|draft| {
        let login = draft.add_record(RecordKind::Password, payload("synthetic one"))?;
        let code = draft.add_record(RecordKind::Totp, payload("synthetic two"))?;
        draft.link(login, code)?;
        draft.add_reference("vault://example/login", login)?;
        draft.add_reference("vault://example/sign-in", login)?;
        draft.add_reference("vault://example/old", login)?;
        draft.add_reference("vault://example/code", code)?;
        draft.retire_reference("vault://example/old")?;
        Ok((login, code))
    })
    .unwrap()
}

#[test]
fn everything_survives_reopening() {
    let scratch = Scratch::new();
    let mut live = create(&scratch);
    let (login, code) = sample(&mut live);
    let before = live.contents().clone();
    drop(live);
    let live = reopened(&scratch);
    assert!(*live.contents() == before);
    assert_eq!(live.mark().generation, 2, "many edits, one save");
    assert_eq!(text(&before, login), "synthetic one");
    assert_eq!(text(&before, code), "synthetic two");
    assert_eq!(before.links().collect::<Vec<_>>(), [(login, code)]);
    let kinds = [login, code].map(|item| before.values(item).next().unwrap().kind);
    assert_eq!(kinds, [RecordKind::Password, RecordKind::Totp]);
}

#[test]
fn retiring_a_record_saves_every_consequence_together() {
    let scratch = Scratch::new();
    let mut live = create(&scratch);
    let (login, code) = sample(&mut live);
    live.change(|draft| draft.retire_record(login)).unwrap();
    drop(live);
    let mut live = reopened(&scratch);
    let found = live.contents();
    assert_eq!(found.items().collect::<Vec<_>>(), [code]);
    assert_eq!(found.links().count(), 0);
    let expected = [
        ("vault://example/code", Named::Item(code)),
        ("vault://example/login", Named::Retired),
        ("vault://example/old", Named::Retired),
        ("vault://example/sign-in", Named::Retired),
    ];
    assert_eq!(found.names().collect::<Vec<_>>(), expected);
    let next = live
        .change(|draft| draft.add_record(RecordKind::Pin, payload("3")))
        .unwrap();
    assert!(next != login && next != code, "an item is never reused");
    let rebound = live.change(|draft| draft.add_reference("vault://example/login", next));
    assert_eq!(
        rebound,
        Err(LiveError::Edit(EditError::NameUsed)),
        "a retired name never points at something new"
    );
}

/// The same retirement, cut short at every step of saving.
#[test]
fn an_interrupted_retirement_is_all_or_nothing() {
    for (fault, landed) in [(Fault::BeforeAdvance, false), (Fault::AfterAdvance, true)] {
        let scratch = Scratch::new();
        let mut live = create(&scratch);
        let (login, _) = sample(&mut live);
        let before = live.contents().clone();
        scratch.anchor.fault.set(fault);
        assert!(live.change(|draft| draft.retire_record(login)).is_err());
        assert!(*live.contents() == before, "memory does not run ahead");
        scratch.anchor.fault.set(Fault::None);
        let unclear = Err(LiveError::Store(StoreError::Interrupted));
        assert_eq!(live.change(|draft| draft.retire_record(login)), unclear);
        assert_eq!(live.copy().err(), unclear.err(), "nor is a copy sent");
        drop(live);

        let mut live = reopened(&scratch);
        if landed {
            assert_eq!(live.contents().items().len(), 1, "{fault:?}");
            let names = live.contents().names();
            let still_live = names.filter(|(_, now)| *now != Named::Retired).count();
            assert_eq!(still_live, 1, "{fault:?}");
        } else {
            assert!(*live.contents() == before, "{fault:?}");
            live.change(|draft| draft.retire_record(login)).unwrap();
        }
    }
}

#[test]
fn one_refused_edit_discards_the_whole_change() {
    let scratch = Scratch::new();
    let mut live = create(&scratch);
    let (login, code) = sample(&mut live);
    let (before, mark) = (live.contents().clone(), live.mark());
    let refused = live.change(|draft| {
        draft.add_record(RecordKind::Pin, payload("never saved"))?;
        draft.retire_record(code)?;
        assert_eq!(draft.contents().items().len(), 2);
        draft.link(login, code)
    });
    assert_eq!(refused, Err(LiveError::Edit(EditError::UnknownItem)));
    assert!(*live.contents() == before);
    assert_eq!(live.mark(), mark, "nothing was written");
    drop(live);
    assert!(*reopened(&scratch).contents() == before);
}

/// Version 2 stopped at 256 names. There is no such limit any more.
#[test]
fn a_chamber_can_have_thousands_of_names() {
    let scratch = Scratch::new();
    let mut live = create(&scratch);
    let item = live
        .change(|draft| {
            let item = draft.add_record(RecordKind::ApiKey, payload("synthetic"))?;
            for n in 0..5_000 {
                draft.add_reference(&format!("vault://example/name-{n}"), item)?;
            }
            Ok(item)
        })
        .unwrap();
    drop(live);
    let live = reopened(&scratch);
    let mut names = live.contents().names();
    assert_eq!(names.len(), 5_000);
    assert!(names.all(|(_, now)| now == Named::Item(item)));
}

/// Many random edits with random interruptions, checked after every step
/// against a simple independent model of what should be stored.
#[test]
fn random_edits_and_interruptions_match_a_simple_model() {
    /// Items by the order in which they were made.
    #[derive(Clone, Debug, Default, PartialEq)]
    struct Model {
        items: Vec<Option<String>>,
        links: Vec<(usize, usize)>,
        names: Vec<(String, usize, bool)>,
    }

    fn seen(contents: &Contents, made: &[ItemId]) -> Model {
        let place = |item| made.iter().position(|&m| m == item).unwrap();
        assert!(contents.items().all(|item| made.contains(&item)));
        let present = |item: &ItemId| contents.items().any(|i| i == *item);
        let items = made.iter();
        let items = items.map(|item| present(item).then(|| text(contents, *item)));
        let pair = |(a, b)| (place(a).min(place(b)), place(a).max(place(b)));
        let mut links: Vec<_> = contents.links().map(pair).collect();
        links.sort_unstable();
        let names = contents.names().map(|(name, now)| match now {
            Named::Item(item) => (name.to_owned(), place(item), false),
            Named::Retired => (name.to_owned(), 0, true),
            other => panic!("{other:?}"),
        });
        Model {
            items: items.collect(),
            links,
            names: names.collect(),
        }
    }

    let mut random = 0x2545_f491_4f6c_dd1d_u64;
    let mut roll = move |sides: usize| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        (random % sides as u64) as usize
    };
    let scratch = Scratch::new();
    let mut live = create(&scratch);
    let (mut model, mut made) = (Model::default(), Vec::new());
    let (mut kept, mut lost, mut refused, mut retired) = (0, 0, 0, 0);
    // An item that is known, was known, or never existed anywhere.
    let stray = {
        let other = Scratch::new();
        sample(&mut create(&other)).0
    };
    for step in 0..700 {
        let mut next = model.clone();
        let count = model.items.len();
        let (pick, other) = (roll(count + 1), roll(count + 1));
        let active = |at: usize| model.items.get(at).is_some_and(Option::is_some);
        let id = |at: usize| made.get(at).copied().unwrap_or(stray);
        let name = format!("vault://example/n{}", roll(200));
        let new = format!("synthetic {step}");
        let operation = roll(8);
        // Work out the expected result first, without using the real code.
        let allowed = match operation {
            0 | 1 => {
                next.items.push(Some(new.clone()));
                true
            }
            2 if active(pick) => {
                next.items[pick] = Some(new.clone());
                true
            }
            3 | 4 if active(pick) && !next.names.iter().any(|n| n.0 == name) => {
                next.names.push((name.clone(), pick, false));
                next.names.sort();
                true
            }
            5 => {
                let pair = (pick.min(other), pick.max(other));
                let fine =
                    pick != other && active(pick) && active(other) && !next.links.contains(&pair);
                if fine {
                    next.links.push(pair);
                    next.links.sort_unstable();
                }
                fine
            }
            6 => {
                let found = next.names.iter_mut().find(|n| n.0 == name && !n.2);
                found.is_some_and(|n| {
                    (n.1, n.2) = (0, true);
                    true
                })
            }
            7 if active(pick) => {
                next.items[pick] = None;
                next.links.retain(|l| l.0 != pick && l.1 != pick);
                for n in next.names.iter_mut().filter(|n| n.1 == pick && !n.2) {
                    (n.1, n.2) = (0, true);
                }
                true
            }
            _ => false,
        };
        let fault = match roll(12) {
            0 | 1 => Fault::BeforeAdvance,
            2 | 3 => Fault::AfterAdvance,
            _ => Fault::None,
        };
        scratch.anchor.fault.set(fault);
        let mut added = None;
        let result = live.change(|draft: &mut Draft| match operation {
            0 | 1 => draft
                .add_record(RecordKind::SecureNote, payload(&new))
                .map(|item| added = Some(item)),
            2 => draft.replace_payload(id(pick), payload(&new)),
            3 | 4 => draft.add_reference(&name, id(pick)),
            5 => draft.link(id(pick), id(other)),
            6 => draft.retire_reference(&name),
            _ => draft.retire_record(id(pick)).map(|()| retired += 1),
        });
        scratch.anchor.fault.set(Fault::None);

        if !allowed {
            assert!(matches!(result, Err(LiveError::Edit(_))), "step {step}");
            refused += 1;
        } else if fault == Fault::None {
            assert_eq!(result, Ok(()), "step {step}");
            model = next;
            made.extend(added);
        } else {
            assert!(matches!(result, Err(LiveError::Store(_))), "step {step}");
            let ahead = seen(live.contents(), &made) != model;
            assert!(!ahead, "step {step}: memory ran ahead");
            drop(live);
            live = reopened(&scratch);
            if fault == Fault::AfterAdvance {
                model = next;
                made.extend(added);
                kept += 1;
            } else {
                lost += 1;
            }
        }
        assert_eq!(seen(live.contents(), &made), model, "step {step}");
        if roll(10) == 0 {
            drop(live);
            live = reopened(&scratch);
            assert_eq!(seen(live.contents(), &made), model, "step {step}");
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
