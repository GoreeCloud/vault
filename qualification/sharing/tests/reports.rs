// SPDX-License-Identifier: GPL-3.0-only
//! What a thief does before the loss is reported, and two people who report the
//! same loss on two devices.

mod support;

use goreecloud_vault_sharing::device::{Device, Key, Moved, Refusal};
use goreecloud_vault_sharing::{Contradiction, Edit, ItemId, Label, Named, Shared};
use std::collections::BTreeSet;
use support::{Random, add, id, label, name, replace, texts};

const OLD: &str = "old passphrase";
const LAPTOP: &str = "laptop passphrase";
const TABLET: &str = "tablet passphrase";
const THIRD: &str = "third passphrase";

fn start() -> Shared {
    Shared::default()
        .save(label(1), &[add("bank password"), name(id(1), "bank")])
        .unwrap()
}

fn family<const N: usize>() -> [Device; N] {
    let key = Key::first(label(100), label(101), OLD);
    [0; N].map(|_| Device::new(key.clone(), start()))
}

fn remove(item: ItemId) -> Edit {
    Edit::Remove { item }
}

/// The thief removes the bank password. The tablet and the desk computer accept
/// that. The laptop never sees it, and reports the loss.
fn attack() -> [Device; 3] {
    let [mut laptop, mut tablet, mut desk, mut phone] = family();
    phone.save(label(3), &[remove(id(1))]).unwrap();
    for device in [&mut tablet, &mut desk] {
        device.receive(&phone.send().unwrap()).unwrap();
        assert_eq!(device.shared().items().count(), 0);
    }
    laptop
        .report_loss(label(110), label(111), LAPTOP, None)
        .unwrap();
    [laptop, tablet, desk]
}

#[test]
fn two_reports_of_one_loss_do_not_carry_out_what_the_thief_did() {
    // The laptop settles it in one round and the tablet in the other.
    for laptop_first in [true, false] {
        let [mut laptop, mut tablet, mut desk] = attack();
        tablet
            .report_loss(label(120), label(121), TABLET, None)
            .unwrap();
        tablet.save(label(4), &[add("added later")]).unwrap();
        // The desk computer had already followed the tablet.
        desk.move_to(&tablet.send().unwrap(), TABLET).unwrap();
        let (first, second, passphrase) = match laptop_first {
            true => (&mut laptop, &mut tablet, TABLET),
            false => (&mut tablet, &mut laptop, LAPTOP),
        };
        let moved = first.move_to(&second.send().unwrap(), passphrase);
        assert_eq!(moved, Ok(Moved::ChooseAgain));
        first
            .change_key(label(130), label(131), THIRD, false)
            .unwrap();
        let last = first.send().unwrap();
        for device in [second, &mut desk] {
            assert_eq!(device.move_to(&last, THIRD), Ok(Moved::Done));
            first.receive(&device.send().unwrap()).unwrap();
            device.receive(&first.send().unwrap()).unwrap();
        }
        for device in [&laptop, &tablet, &desk] {
            let shared = device.shared();
            assert_eq!(texts(shared, id(1)), ["bank password"]);
            assert_eq!(texts(shared, id(4)), ["added later"]);
            assert_eq!(shared.named("bank"), Named::Item(id(1)));
            assert!(shared.to_change().any(|item| item == id(1)));
        }
    }
}

/// The two sides may also have changed their keys a different number of times.
#[test]
fn reports_of_different_losses_are_treated_the_same() {
    let [mut laptop, mut tablet, _] = attack();
    tablet
        .change_key(label(119), label(118), "in between", false)
        .unwrap();
    tablet
        .report_loss(label(120), label(121), TABLET, None)
        .unwrap();
    laptop.move_to(&tablet.send().unwrap(), TABLET).unwrap();
    assert_eq!(texts(laptop.shared(), id(1)), ["bank password"]);
}

/// Only one side knows of the loss: it is right, and the other only adds.
#[test]
fn one_report_and_one_ordinary_change() {
    let [mut laptop, mut tablet] = family();
    laptop
        .report_loss(label(110), label(111), LAPTOP, None)
        .unwrap();
    laptop.save(label(5), &[remove(id(1))]).unwrap();
    tablet
        .change_key(label(120), label(121), TABLET, false)
        .unwrap();
    tablet.save(label(6), &[add("tablet")]).unwrap();
    laptop.move_to(&tablet.send().unwrap(), TABLET).unwrap();
    assert_eq!(
        texts(laptop.shared(), id(1)),
        [""; 0],
        "removed by the owner"
    );
    assert_eq!(texts(laptop.shared(), id(6)), ["tablet"]);
}

#[test]
fn keeping_both_is_the_same_from_either_side_and_can_be_edited_as_usual() {
    let old = start();
    let mine = old.save(label(2), &[remove(id(1)), add("mine")]).unwrap();
    let theirs = old.save(label(3), &[add("theirs")]).unwrap();
    let both = mine.keep_both(&theirs).unwrap();
    let added = |shared: &Shared| shared.items().collect::<Vec<_>>();
    assert_eq!(added(&both), added(&theirs.keep_both(&mine).unwrap()));
    assert_eq!(both.items().count(), 3);
    // What came back can be removed for good.
    let removed = both
        .save(label(4), &[remove(id(1)), remove(id(3))])
        .unwrap();
    let again = removed.combine(&theirs).unwrap();
    assert_eq!(again.items().count(), 1);

    let one = Shared::default().save(label(1), &[add("a")]).unwrap();
    let other = Shared::default().save(label(1), &[add("b")]).unwrap();
    assert_eq!(one.keep_both(&other), Err(Contradiction));

    // One side knows that the thief may have a value.
    let mut marked = old.clone();
    marked.mark_exposed();
    for both in [old.keep_both(&marked), marked.keep_both(&old)] {
        assert_eq!(both.unwrap().to_change().count(), 1);
    }
}

/// The thief was quicker than the owner. A backup from before brings it back,
/// on every device.
#[test]
fn a_backup_undoes_what_the_thief_did_before_the_report() {
    let [mut laptop, mut tablet, mut phone] = family();
    let backup = laptop.shared().clone();
    laptop.save(label(2), &[add("after the backup")]).unwrap();
    phone.receive(&laptop.send().unwrap()).unwrap();
    phone
        .save(label(3), &[remove(id(1)), replace(id(2), "thief")])
        .unwrap();
    for device in [&mut laptop, &mut tablet] {
        device.receive(&phone.send().unwrap()).unwrap();
        assert_eq!(texts(device.shared(), id(1)), [""; 0]);
    }
    let refused = laptop.report_loss(label(110), label(111), OLD, Some(&backup));
    assert_eq!(refused, Err(Refusal::OldPassphrase));
    assert_eq!(texts(laptop.shared(), id(1)), [""; 0], "nothing changed");
    laptop
        .report_loss(label(110), label(111), LAPTOP, Some(&backup))
        .unwrap();
    tablet.move_to(&laptop.send().unwrap(), LAPTOP).unwrap();
    laptop.receive(&tablet.send().unwrap()).unwrap();
    for device in [&laptop, &tablet] {
        let shared = device.shared();
        assert_eq!(texts(shared, id(1)), ["bank password"]);
        assert_eq!(shared.named("bank"), Named::Item(id(1)));
        assert_eq!(shared.to_change().count(), 2);
        // What was made after the backup is still what the thief left.
        assert_eq!(texts(shared, id(2)), ["thief"]);
    }
}

/// Not a success. Without a backup, a removal from before the report stands.
#[test]
fn limit_nothing_protects_the_chamber_before_the_report() {
    let [_, mut tablet, _] = attack();
    tablet
        .report_loss(label(120), label(121), TABLET, None)
        .unwrap();
    assert_eq!(tablet.shared().items().count(), 0);
}

type Values = BTreeSet<(ItemId, Label)>;

fn values(shared: &Shared) -> Values {
    let all = shared.items();
    all.flat_map(|item| shared.values(item).into_iter().map(move |v| (item, v.save)))
        .collect()
}

/// Two people report the loss at different times, after the thief has reached
/// their devices in different ways. Everything that either one still had when
/// reporting, or added afterwards, must be on every device in the end.
#[test]
fn nothing_that_a_reporter_still_had_is_lost_in_two_thousand_histories() {
    let (mut saved, mut thefts) = (0, 0);
    for seed in 0..2_000 {
        let mut random = Random(seed);
        let mut shared = start();
        for _ in 0..5 {
            shared = shared.save(random.label(), &[add("start")]).unwrap();
        }
        let key = Key::first(label(100), label(101), OLD);
        let mut devices = [0; 4].map(|_| Device::new(key.clone(), shared.clone()));
        let mut phone = Device::new(key, shared);
        let mut kept = [Values::new(), Values::new()];
        let reports = [random.below(30), random.below(30)];
        for step in 0..30 {
            let items: Vec<_> = phone.shared().items().collect();
            let edit = match (items.is_empty(), random.below(3)) {
                (false, 0) => replace(items[random.below(items.len())], "thief"),
                (false, _) => remove(items[random.below(items.len())]),
                _ => add("junk"),
            };
            phone.save(random.label(), &[edit]).unwrap();
            thefts += 1;
            let at = random.below(4);
            let _ = devices[at].receive(&phone.send().unwrap());
            for who in [0, 1] {
                if step == reports[who] {
                    let passphrase = [LAPTOP, TABLET][who];
                    devices[who]
                        .report_loss(random.label(), random.label(), passphrase, None)
                        .unwrap();
                    devices[who].save(random.label(), &[add("later")]).unwrap();
                    kept[who] = values(devices[who].shared());
                }
            }
        }
        // The other two follow one of the reports each, or neither.
        for (at, who) in [(2, random.below(3)), (3, random.below(3))] {
            if who < 2 {
                let copy = devices[who].send().unwrap();
                let moved = devices[at].move_to(&copy, [LAPTOP, TABLET][who]);
                assert_eq!(moved, Ok(Moved::Done));
            }
        }
        let settles = random.below(2);
        let copy = devices[1 - settles].send().unwrap();
        let moved = devices[settles].move_to(&copy, [LAPTOP, TABLET][1 - settles]);
        assert_eq!(moved, Ok(Moved::ChooseAgain), "seed {seed}");
        devices[settles]
            .change_key(random.label(), random.label(), THIRD, false)
            .unwrap();
        let last = devices[settles].send().unwrap();
        for at in (0..4).filter(|&at| at != settles) {
            assert_eq!(devices[at].move_to(&last, THIRD), Ok(Moved::Done));
        }
        for _ in 0..2 {
            let copies = devices.clone().map(|d| d.send().unwrap());
            for device in &mut devices {
                for copy in &copies {
                    device.receive(copy).unwrap();
                }
            }
        }
        for device in &devices {
            assert_eq!(device.shared(), devices[0].shared(), "seed {seed}");
        }
        let bytes = devices[0].shared().to_bytes();
        let stored = Shared::from_bytes(&bytes);
        assert_eq!(stored.as_ref(), Some(devices[0].shared()), "seed {seed}");
        let end = values(devices[0].shared());
        for kept in &kept {
            assert!(kept.is_subset(&end), "seed {seed}");
        }
        saved += kept[0].symmetric_difference(&kept[1]).count();
    }
    println!("{thefts} thief saves, {saved} values that only one reporter still had");
    assert!(saved > 5_000);
}

/// Whatever the rules can produce must also survive being stored.
#[test]
fn every_result_of_the_rules_can_be_stored() {
    let stored = |shared: &Shared| Shared::from_bytes(&shared.to_bytes());
    // An item made and then changed while the new key was still unknown.
    let [mut laptop, mut tablet] = family();
    tablet.save(label(2), &[add("first")]).unwrap();
    tablet.save(label(4), &[replace(id(2), "second")]).unwrap();
    laptop
        .report_loss(label(110), label(111), LAPTOP, None)
        .unwrap();
    tablet.move_to(&laptop.send().unwrap(), LAPTOP).unwrap();
    assert_eq!(texts(tablet.shared(), id(2)), ["second"]);
    assert_eq!(stored(tablet.shared()).as_ref(), Some(tablet.shared()));
    // A name for such an item, from the other of two reports.
    let old = start();
    let mine = old.save(label(5), &[remove(id(1))]).unwrap();
    let theirs = tablet.shared().save(label(6), &[name(id(2), "mail")]);
    let both = mine.keep_both(&theirs.unwrap()).unwrap();
    assert_eq!(both.named("mail"), Named::Item(id(2)));
    assert_eq!(stored(&both), Some(both));
}
