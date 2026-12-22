// SPDX-License-Identifier: GPL-3.0-only
//! A thief has a family phone, its key, its passphrase and the server.

mod support;

use goreecloud_vault_sharing::device::{Device, Key, Moved, Received, Refusal, Sealed};
use goreecloud_vault_sharing::{Edit, Label, Named, Shared};
use std::collections::BTreeSet;
use support::{Random, add, id, label, name, replace, texts};

const OLD: &str = "old passphrase";
const NEW: &str = "new passphrase";

fn first_key() -> Key {
    Key::first(label(100), label(101), OLD)
}

/// Laptop, tablet and phone with the same item.
fn family() -> [Device; 3] {
    let shared = Shared::default()
        .save(label(1), &[add("bank password"), name(id(1), "bank")])
        .unwrap();
    [0; 3].map(|_| Device::new(first_key(), shared.clone()))
}

/// The laptop's owner reports the phone as lost.
fn report(laptop: &mut Device) -> Sealed {
    laptop
        .change_key(label(110), label(111), NEW, true)
        .unwrap();
    laptop.send().unwrap()
}

#[test]
fn a_lost_phone_cannot_read_anything_saved_afterwards() {
    let [mut laptop, mut tablet, phone] = family();
    let copy = report(&mut laptop);
    let old = phone.key();
    assert!(copy.open(&old.secret).is_none() && copy.unlock(OLD).is_none());

    // The tablet stops sending as soon as it sees the new key.
    assert_eq!(tablet.receive(&copy), Ok(Received::AskForNewPassphrase));
    tablet.save(label(2), &[add("tablet only")]).unwrap();
    assert!(tablet.send().is_none(), "the thief could read it");
    assert_eq!(tablet.move_to(&copy, NEW), Ok(Moved::Done));
    let sent = tablet.send().unwrap();
    assert!(sent.open(&old.secret).is_none() && sent.unlock(OLD).is_none());
    assert_eq!(laptop.receive(&sent), Ok(Received::Combined));
    assert_eq!(texts(laptop.shared(), id(2)), ["tablet only"]);
}

#[test]
fn a_moved_device_ignores_everything_under_the_old_key() {
    let [mut laptop, _, mut phone] = family();
    report(&mut laptop);
    phone
        .save(label(3), &[replace(id(1), "thief"), add("junk")])
        .unwrap();
    let before = laptop.shared().clone();
    let copy = phone.send().unwrap();
    assert_eq!(laptop.receive(&copy), Err(Refusal::EndedKey));
    assert_eq!(laptop.move_to(&copy, OLD), Err(Refusal::EndedKey));
    assert_eq!(*laptop.shared(), before);
    assert!(laptop.send().is_some(), "and it is not held up");
}

/// The tablet does not know yet, and takes the thief's changes in good faith.
#[test]
fn a_thief_cannot_damage_the_new_chamber_through_a_device_that_moves_later() {
    let [mut laptop, mut tablet, mut phone] = family();
    let copy = report(&mut laptop);
    let retire = Edit::RetireName {
        name: "bank".into(),
    };
    phone
        .save(label(3), &[replace(id(1), "thief"), retire])
        .unwrap();
    phone
        .save(label(4), &[add("bait"), name(id(4), "mail")])
        .unwrap();
    assert_eq!(
        tablet.receive(&phone.send().unwrap()),
        Ok(Received::Combined)
    );
    assert_eq!(texts(tablet.shared(), id(1)), ["thief"]);

    tablet.move_to(&copy, NEW).unwrap();
    laptop.receive(&tablet.send().unwrap()).unwrap();
    for device in [&laptop, &tablet] {
        let shared = device.shared();
        assert_eq!(texts(shared, id(1)), ["bank password", "thief"]);
        assert_eq!(shared.named("bank"), Named::Item(id(1)));
        assert_eq!(shared.named("mail"), Named::Unknown);
    }
    // Removing the item from the old key's side does nothing either.
    let [mut laptop, mut tablet, mut phone] = family();
    let copy = report(&mut laptop);
    phone
        .save(label(3), &[Edit::Remove { item: id(1) }])
        .unwrap();
    tablet.receive(&phone.send().unwrap()).unwrap();
    tablet.move_to(&copy, NEW).unwrap();
    assert_eq!(texts(tablet.shared(), id(1)), ["bank password"]);
}

/// The thief claims to have seen a save that is only on the laptop. If that
/// were believed, the laptop's new password would look like a removed one.
#[test]
fn a_false_list_of_saves_makes_nothing_disappear() {
    let [mut laptop, mut tablet, mut phone] = family();
    let copy = report(&mut laptop);
    laptop.save(label(9), &[add("made later")]).unwrap();
    phone.save(label(9), &[]).unwrap();
    phone.save(label(3), &[add("bait")]).unwrap();
    tablet.receive(&phone.send().unwrap()).unwrap();
    tablet.move_to(&copy, NEW).unwrap();
    laptop.receive(&tablet.send().unwrap()).unwrap();
    assert_eq!(texts(laptop.shared(), id(9)), ["made later"]);
    assert_eq!(texts(laptop.shared(), id(3)), ["bait"]);
}

/// The thief knows the old passphrase and makes a chamber that it opens, in the
/// hope that somebody types it out of habit.
#[test]
fn an_old_passphrase_never_leads_to_a_new_key() {
    let [mut laptop, mut tablet, phone] = family();
    let copy = report(&mut laptop);
    let mut trap = Key::first(label(200), label(201), OLD);
    trap.replaces = BTreeSet::from([label(100), label(110)]);
    let trap = Sealed::seal(trap, phone.shared().clone());
    for device in [&mut laptop, &mut tablet] {
        assert_eq!(device.receive(&trap), Ok(Received::AskForNewPassphrase));
        assert_eq!(device.move_to(&trap, OLD), Err(Refusal::OldPassphrase));
    }
    let refused = tablet.move_to(&trap, NEW);
    assert_eq!(refused, Err(Refusal::WrongPassphrase));
    assert_eq!(tablet.move_to(&copy, NEW), Ok(Moved::Done));
    assert!(laptop.send().is_none());
    laptop.nobody_changed_it();
    assert!(laptop.send().is_some());
    // Nor can the owner choose an old one again.
    for old in [OLD, NEW] {
        let refused = laptop.change_key(label(120), label(121), old, false);
        assert_eq!(refused, Err(Refusal::OldPassphrase));
    }
}

/// The thief rewrites what the old key says about itself, so that a device
/// that has not moved yet would refuse the real new key.
#[test]
fn an_old_key_cannot_end_the_new_one() {
    let [mut laptop, mut tablet, phone] = family();
    let copy = report(&mut laptop);
    let mut lie = first_key();
    lie.replaces.insert(label(110));
    let lie = Sealed::seal(lie, phone.shared().clone());
    let before = tablet.shared().clone();
    assert_eq!(tablet.receive(&lie), Err(Refusal::Altered));
    assert_eq!(*tablet.shared(), before);
    assert_eq!(tablet.move_to(&copy, NEW), Ok(Moved::Done));
    // Nor pretend to be the new key without its secret.
    let mut fake = first_key();
    fake.label = label(110);
    let fake = Sealed::seal(fake, phone.shared().clone());
    assert_eq!(tablet.receive(&fake), Err(Refusal::Altered));
}

#[test]
fn the_owner_is_told_which_passwords_to_change() {
    let [mut laptop, mut tablet, _] = family();
    tablet.save(label(2), &[add("waiting")]).unwrap();
    let copy = report(&mut laptop);
    tablet.move_to(&copy, NEW).unwrap();
    let list = |device: &Device| device.shared().to_change().collect::<Vec<_>>();
    assert_eq!(list(&tablet), [id(1), id(2)]);
    laptop
        .save(label(5), &[replace(id(1), "changed"), add("safe")])
        .unwrap();
    assert_eq!(list(&laptop), []);
    laptop.receive(&tablet.send().unwrap()).unwrap();
    assert_eq!(list(&laptop), [id(2)], "what the thief has, and no more");
    // The mark survives combining with a copy that does not have it.
    let plain = family()[0].shared().clone();
    let mut marked = plain.clone();
    marked.mark_exposed();
    for both in [plain.combine(&marked), marked.combine(&plain)] {
        assert_eq!(both.unwrap().to_change().count(), 1);
    }
}

/// Labels must stay secret. A thief who learns one made under the new key can
/// use it for something else, and then the two copies contradict each other.
#[test]
fn limit_a_label_that_leaks_can_block_combining() {
    let [mut laptop, mut tablet, mut phone] = family();
    let copy = report(&mut laptop);
    laptop.save(label(9), &[add("made later")]).unwrap();
    phone.save(label(9), &[add("junk")]).unwrap();
    tablet.receive(&phone.send().unwrap()).unwrap();
    tablet.move_to(&copy, NEW).unwrap();
    let blocked = laptop.receive(&tablet.send().unwrap());
    assert_eq!(blocked, Err(Refusal::Contradiction));
    assert_eq!(texts(laptop.shared(), id(9)), ["made later"], "not lost");
}

/// Nothing was lost, only changed: then waiting changes count in full.
#[test]
fn an_ordinary_change_carries_everything_over() {
    let [mut laptop, mut tablet, _] = family();
    laptop
        .change_key(label(110), label(111), NEW, false)
        .unwrap();
    let copy = laptop.send().unwrap();
    let retire = Edit::RetireName {
        name: "bank".into(),
    };
    tablet
        .save(label(2), &[replace(id(1), "tablet"), retire])
        .unwrap();
    assert_eq!(tablet.move_to(&copy, NEW), Ok(Moved::Done));
    assert_eq!(texts(tablet.shared(), id(1)), ["tablet"]);
    assert_eq!(tablet.shared().named("bank"), Named::Retired);
    assert_eq!(tablet.shared().to_change().count(), 0);

    // Later changes stay ordinary, but a device that slept through a loss
    // is still treated with care, even if it wakes up two keys later.
    let [mut laptop, mut tablet, mut phone] = family();
    let mut desk = tablet.clone();
    let lost = report(&mut laptop);
    desk.move_to(&lost, NEW).unwrap();
    laptop
        .change_key(label(120), label(121), "third passphrase", false)
        .unwrap();
    let third = laptop.send().unwrap();
    desk.save(label(6), &[Edit::Remove { item: id(1) }])
        .unwrap();
    desk.move_to(&third, "third passphrase").unwrap();
    assert_eq!(desk.shared().items().count(), 0, "believed");
    phone
        .save(label(3), &[Edit::Remove { item: id(1) }])
        .unwrap();
    tablet.receive(&phone.send().unwrap()).unwrap();
    tablet.move_to(&third, "third passphrase").unwrap();
    assert_eq!(tablet.shared().items().count(), 1, "not believed");
}

#[test]
fn two_changes_at_once_are_settled_by_a_third() {
    let [mut laptop, mut tablet, mut desk] = family();
    let copy = report(&mut laptop);
    tablet.save(label(2), &[add("tablet")]).unwrap();
    tablet
        .change_key(label(120), label(121), "tablet passphrase", false)
        .unwrap();
    let other = tablet.send().unwrap();
    assert_eq!(laptop.receive(&other), Ok(Received::AskForNewPassphrase));
    let moved = laptop.move_to(&other, "tablet passphrase");
    assert_eq!(moved, Ok(Moved::ChooseAgain));
    assert!(laptop.send().is_none());
    let old = laptop.change_key(label(130), label(131), "tablet passphrase", false);
    assert_eq!(old, Err(Refusal::OldPassphrase));
    laptop
        .change_key(label(130), label(131), "third passphrase", false)
        .unwrap();
    let last = laptop.send().unwrap();
    for device in [&mut tablet, &mut desk] {
        assert_eq!(device.move_to(&last, "third passphrase"), Ok(Moved::Done));
        assert_eq!(device.receive(&copy), Err(Refusal::EndedKey));
        assert_eq!(device.receive(&other), Err(Refusal::EndedKey));
        assert_eq!(device.shared().items().count(), 2);
    }
}

fn edit_one(random: &mut Random, shared: &Shared) -> Edit {
    let items: Vec<_> = shared.items().collect();
    let text = format!("{:x}", random.next());
    match (items.is_empty(), random.below(4)) {
        (false, 0 | 1) => replace(items[random.below(items.len())], &text),
        (false, 2) => Edit::Remove {
            item: items[random.below(items.len())],
        },
        _ => add(&text),
    }
}

/// Three honest devices and a thief who edits, claims false saves and sends
/// what they like under the old key, for as long as they like. Whatever was in
/// the chamber when the loss was reported must still be there, unless a device
/// with the new key replaced or removed it.
#[test]
fn a_thief_never_undoes_or_removes_anything_in_five_hundred_histories() {
    let (mut thefts, mut refused, mut taken, mut late) = (0, 0, 0, 0);
    for seed in 0..500 {
        let mut random = Random(seed);
        let mut start = Shared::default();
        for _ in 0..6 {
            start = start.save(random.label(), &[add("start")]).unwrap();
        }
        let mut devices = [0; 3].map(|_| Device::new(first_key(), start.clone()));
        let mut thief = Device::new(first_key(), start);
        let mut server: Vec<Sealed> = Vec::new();
        let when = 10 + random.below(20);
        let mut kept: BTreeSet<(_, Label)> = BTreeSet::new();
        let mut newest = None;
        for step in 0..80 {
            if step == when {
                devices[0]
                    .change_key(random.label(), random.label(), NEW, true)
                    .unwrap();
                let shared = devices[0].shared();
                kept = shared
                    .items()
                    .flat_map(|i| shared.values(i).into_iter().map(move |v| (i, v.save)))
                    .collect();
                newest = devices[0].send();
                server.extend(newest.clone());
            }
            let at = random.below(4);
            let moved = |d: &Device| d.key().passphrase == NEW;
            match (at, random.below(4)) {
                (3, 0) => {
                    // Sometimes a claim to know a save made under the new key.
                    let known: Vec<_> = devices[0].shared().seen().iter().copied().collect();
                    let _ = thief.save(known[random.below(known.len())], &[]);
                }
                (3, 1) if !server.is_empty() => {
                    let _ = thief.receive(&server[random.below(server.len())]);
                    thief.nobody_changed_it();
                }
                (3, _) => {
                    let edit = edit_one(&mut random, thief.shared());
                    thief.save(random.label(), &[edit]).unwrap();
                    server.extend(thief.send());
                    thefts += 1;
                }
                (_, 0) => {
                    let edit = edit_one(&mut random, devices[at].shared());
                    if moved(&devices[at]) {
                        // An honest change under the new key does count.
                        if let Edit::Replace { item, .. } | Edit::Remove { item } = edit {
                            kept.retain(|(i, _)| *i != item);
                        }
                    }
                    devices[at].save(random.label(), &[edit]).unwrap();
                }
                (_, 1) => server.extend(devices[at].send()),
                (_, 2) if !server.is_empty() => {
                    let copy = &server[random.below(server.len())];
                    let before = devices[at].clone();
                    match devices[at].receive(copy) {
                        Ok(Received::Combined) if !moved(&devices[at]) => taken += 1,
                        Ok(_) => {}
                        Err(Refusal::EndedKey) => {
                            assert_eq!(devices[at].shared(), before.shared());
                            refused += 1;
                        }
                        Err(other) => panic!("seed {seed}: {other:?}"),
                    }
                }
                (1 | 2, 3) if step > when + 10 && !moved(&devices[at]) => {
                    let copy = newest.as_ref().unwrap();
                    assert_eq!(devices[at].move_to(copy, NEW), Ok(Moved::Done));
                    late += 1;
                }
                _ => {}
            }
            for device in devices.iter().filter(|d| moved(d)) {
                let stored = Shared::from_bytes(&device.shared().to_bytes());
                assert_eq!(stored.as_ref(), Some(device.shared()), "seed {seed}");
                for (item, save) in &kept {
                    let values = device.shared().values(*item);
                    assert!(values.iter().any(|v| v.save == *save), "seed {seed}");
                }
            }
        }
        for device in &mut devices {
            if device.key().passphrase != NEW {
                device.move_to(newest.as_ref().unwrap(), NEW).unwrap();
            }
        }
        // Everyone ends up the same, and the thief is still shut out.
        for _ in 0..2 {
            let copies = devices.clone().map(|d| d.send().unwrap());
            for device in &mut devices {
                for copy in &copies {
                    device.receive(copy).unwrap();
                }
            }
        }
        assert_eq!(devices[0].shared(), devices[1].shared(), "seed {seed}");
        assert_eq!(devices[1].shared(), devices[2].shared(), "seed {seed}");
        let copy = devices[0].send().unwrap();
        assert!(copy.open(&thief.key().secret).is_none() && copy.unlock(OLD).is_none());
    }
    println!("{thefts} thief saves, {taken} taken before moving, {refused} refused, {late} late");
    assert!(thefts > 1_000 && taken > 500 && refused > 500 && late > 200);
}
