// SPDX-License-Identifier: GPL-3.0-only
//! What a thief does before the loss is reported, and two people who report the
//! same loss on two devices.

use super::*;

/// The thief removes the bank password. The tablet and the desk computer accept
/// that. The laptop never sees it, and reports the loss.
fn attack() -> [Member; 3] {
    let [mut laptop, mut tablet, mut desk, mut phone] = family();
    phone.save(label(3), &[remove(id(1))]);
    for device in [&mut tablet, &mut desk] {
        device.receive(&phone.send().unwrap()).unwrap();
        assert_eq!(device.contents().items().count(), 0);
    }
    laptop.report_loss(LAPTOP, None).unwrap();
    [laptop, tablet, desk]
}

#[test]
fn two_reports_of_one_loss_do_not_carry_out_what_the_thief_did() {
    // The laptop settles it in one round and the tablet in the other.
    for laptop_first in [true, false] {
        let [mut laptop, mut tablet, mut desk] = attack();
        tablet.report_loss(TABLET, None).unwrap();
        tablet.save(label(4), &[add("added later")]);
        // The desk computer had already followed the tablet.
        desk.move_to(&tablet.send().unwrap(), TABLET).unwrap();
        let (first, second, text) = match laptop_first {
            true => (&mut laptop, &mut tablet, TABLET),
            false => (&mut tablet, &mut laptop, LAPTOP),
        };
        let moved = first.move_to(&second.send().unwrap(), text);
        assert_eq!(moved, Ok(Moved::ChooseAgain));
        first.change_key(THIRD).unwrap();
        let last = first.send().unwrap();
        for device in [second, &mut desk] {
            assert_eq!(device.move_to(&last, THIRD), Ok(Moved::Done));
            first.receive(&device.send().unwrap()).unwrap();
            device.receive(&first.send().unwrap()).unwrap();
        }
        for device in [&laptop, &tablet, &desk] {
            let contents = device.contents();
            assert_eq!(texts(contents, id(1)), ["bank password"]);
            assert_eq!(texts(contents, id(4)), ["added later"]);
            assert_eq!(named(contents, "bank"), Named::Item(id(1)));
            assert!(contents.to_change().any(|item| item == id(1)));
        }
    }
}

/// The two sides may also have changed their keys a different number of times.
#[test]
fn reports_of_different_losses_are_treated_the_same() {
    let [mut laptop, mut tablet, _] = attack();
    tablet.change_key(THIRD).unwrap();
    tablet.report_loss(TABLET, None).unwrap();
    laptop.move_to(&tablet.send().unwrap(), TABLET).unwrap();
    assert_eq!(texts(laptop.contents(), id(1)), ["bank password"]);
}

/// Only one side knows of the loss: it is right, and the other only adds.
#[test]
fn one_report_and_one_ordinary_change() {
    let [mut laptop, mut tablet] = family();
    laptop.report_loss(LAPTOP, None).unwrap();
    laptop.save(label(5), &[remove(id(1))]);
    tablet.change_key(TABLET).unwrap();
    tablet.save(label(6), &[add("tablet")]);
    let copy = tablet.send().unwrap();
    // Seen from the side that did not know, the same happens.
    tablet.move_to(&laptop.send().unwrap(), LAPTOP).unwrap();
    laptop.move_to(&copy, TABLET).unwrap();
    for device in [&laptop, &tablet] {
        let removed = texts(device.contents(), id(1));
        assert_eq!(removed, [""; 0], "removed by the owner");
        assert_eq!(texts(device.contents(), id(6)), ["tablet"]);
    }

    // Without knowing of the loss, the tablet had believed the thief.
    let [mut laptop, mut tablet, _] = attack();
    tablet.change_key(TABLET).unwrap();
    let copy = tablet.send().unwrap();
    tablet.move_to(&laptop.send().unwrap(), LAPTOP).unwrap();
    laptop.move_to(&copy, TABLET).unwrap();
    for device in [&laptop, &tablet] {
        assert_eq!(texts(device.contents(), id(1)), ["bank password"]);
    }
}

#[test]
fn keeping_both_is_the_same_from_either_side_and_can_be_edited_as_usual() {
    let [old] = family().map(|device: Member| device.contents().clone());
    let old = save(&old, label(7), &[add("code"), Edit::Link(id(1), id(7))]).unwrap();
    let mine = save(&old, label(2), &[remove(id(1)), add("mine")]).unwrap();
    let theirs = save(&old, label(3), &[add("theirs"), name(id(3), "new")]).unwrap();
    // A save that did nothing but link two items must be listed as well.
    let theirs = save(&theirs, label(8), &[Edit::Link(id(3), id(7))]).unwrap();
    let both = mine.keep_both(&theirs).unwrap();
    assert!(both == theirs.keep_both(&mine).unwrap());
    assert_eq!(both.items().count(), 4);
    assert_eq!(both.links().count(), 2);
    assert_eq!(named(&both, "bank"), Named::Item(id(1)));
    assert_eq!(named(&both, "new"), Named::Item(id(3)));
    // What came back can be removed for good.
    let removed = save(&both, label(4), &[remove(id(1)), remove(id(3))]).unwrap();
    let again = removed.combine(&theirs).unwrap();
    assert_eq!(again.items().count(), 2);
    assert_eq!(again.links().count(), 0);

    // One side knows that the thief may have a value.
    let mut marked = old.clone();
    marked.mark_exposed();
    for both in [old.keep_both(&marked), marked.keep_both(&old)] {
        assert_eq!(both.unwrap().to_change().count(), 2);
    }
}

/// The thief told the two reporters different things about one save. That must
/// not keep them apart: they would never agree again.
#[test]
fn two_reporters_who_were_told_different_things_keep_both() {
    let [mut laptop, mut tablet, mut desk, mut phone] = family();
    phone.save(label(2), &[add("one")]);
    laptop.receive(&phone.send().unwrap()).unwrap();
    phone.forge(id(2), "two");
    tablet.receive(&phone.send().unwrap()).unwrap();
    phone.forge(id(2), "three");
    desk.receive(&phone.send().unwrap()).unwrap();
    laptop.report_loss(LAPTOP, None).unwrap();
    tablet.report_loss(TABLET, None).unwrap();
    let copy = tablet.send().unwrap();
    assert_eq!(laptop.move_to(&copy, TABLET), Ok(Moved::ChooseAgain));
    assert_eq!(texts(laptop.contents(), id(2)), ["one", "two"]);
    laptop.change_key(THIRD).unwrap();
    let last = laptop.send().unwrap();
    tablet.move_to(&last, THIRD).unwrap();
    desk.move_to(&last, THIRD).unwrap();
    let mut all = [laptop, tablet, desk];
    settle(&mut all, "told different things");
    let expected = ["one", "three", "two"];
    assert_eq!(texts(all[0].contents(), id(2)), expected);
}

/// The thief was quicker than the owner. A backup from before brings it back,
/// on every device.
#[test]
fn a_backup_undoes_what_the_thief_did_before_the_report() {
    let [mut laptop, mut tablet, mut phone] = family();
    let backup = laptop.contents().clone();
    laptop.save(label(2), &[add("after the backup")]);
    phone.receive(&laptop.send().unwrap()).unwrap();
    phone.save(label(3), &[remove(id(1)), replace(id(2), "thief")]);
    for device in [&mut laptop, &mut tablet] {
        device.receive(&phone.send().unwrap()).unwrap();
        assert_eq!(texts(device.contents(), id(1)), [""; 0]);
    }
    let refused = laptop.report_loss(OLD, Some(&backup));
    assert_eq!(refused, Err(Refusal::OldPassphrase));
    assert_eq!(texts(laptop.contents(), id(1)), [""; 0], "nothing changed");
    laptop.report_loss(LAPTOP, Some(&backup)).unwrap();
    tablet.move_to(&laptop.send().unwrap(), LAPTOP).unwrap();
    laptop.receive(&tablet.send().unwrap()).unwrap();
    for device in [&laptop, &tablet] {
        let contents = device.contents();
        assert_eq!(texts(contents, id(1)), ["bank password"]);
        assert_eq!(named(contents, "bank"), Named::Item(id(1)));
        assert_eq!(contents.to_change().count(), 2);
        // What was made after the backup is still what the thief left.
        assert_eq!(texts(contents, id(2)), ["thief"]);
    }
}

/// The thief did not replace the value but rewrote the save that made it. The
/// backup brings the real one back, beside the other.
#[test]
fn a_backup_undoes_a_rewritten_save() {
    let [mut laptop, mut tablet, mut phone] = family();
    let backup = tablet.contents().clone();
    phone.forge(id(1), "forged");
    laptop.0.body.contents = phone.contents().clone();
    laptop.report_loss(LAPTOP, Some(&backup)).unwrap();
    let both = ["bank password", "forged"];
    assert_eq!(texts(laptop.contents(), id(1)), both);
    tablet.move_to(&laptop.send().unwrap(), LAPTOP).unwrap();
    assert_eq!(texts(tablet.contents(), id(1)), both);
}

/// Not a success. Without a backup, a removal from before the report stands.
#[test]
fn limit_nothing_protects_the_chamber_before_the_report() {
    let [_, mut tablet, _] = attack();
    tablet.report_loss(TABLET, None).unwrap();
    assert_eq!(tablet.contents().items().count(), 0);
}

/// Two people report the loss at different times, after the thief has reached
/// their devices in different ways and told them different things. Everything
/// that either one still had when reporting, or added afterwards, must be on
/// every device in the end.
#[test]
fn nothing_that_a_reporter_still_had_is_lost_in_two_thousand_histories() {
    let (mut saved, mut thefts, mut forged, mut blocked) = (0, 0, 0, 0);
    let key = first_key();
    let [start] = family().map(|device: Member| device.contents().clone());
    for seed in 0..2_000 {
        let mut random = Random(seed);
        let mut shared = start.clone();
        for _ in 0..5 {
            shared = save(&shared, random.label(), &[add("start")]).unwrap();
        }
        let mut devices = [0; 4].map(|_| Member::new(key.clone(), shared.clone()));
        let mut phone = Member::new(key.clone(), shared);
        let mut kept = [Texts::new(), Texts::new()];
        let reports = [random.below(30), random.below(30)];
        for step in 0..30 {
            let items: Vec<_> = phone.contents().items().collect();
            let pick = items.get(random.below(items.len().max(1))).copied();
            match (pick, random.below(8)) {
                (Some(item), 0 | 1) => phone.save(random.label(), &[replace(item, "thief")]),
                (Some(item), 2..=4) => phone.save(random.label(), &[remove(item)]),
                (Some(item), 5) => {
                    phone.forge(item, &format!("forged {step}"));
                    forged += 1;
                }
                _ => phone.save(random.label(), &[add("junk")]),
            }
            thefts += 1;
            let at = random.below(4);
            let answer = devices[at].receive(&phone.send().unwrap());
            blocked += usize::from(answer == Err(Refusal::Contradiction));
            for who in [0, 1] {
                if step == reports[who] {
                    let device = &mut devices[who];
                    device.report_loss([LAPTOP, TABLET][who], None).unwrap();
                    device.save(random.label(), &[add("later")]);
                    kept[who] = all_texts(device.contents());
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
        devices[settles].change_key(THIRD).unwrap();
        let last = devices[settles].send().unwrap();
        for at in (0..4).filter(|&at| at != settles) {
            assert_eq!(devices[at].move_to(&last, THIRD), Ok(Moved::Done));
        }
        settle(&mut devices, &format!("seed {seed}"));
        let end = all_texts(devices[0].contents());
        for kept in &kept {
            assert!(kept.is_subset(&end), "seed {seed}");
        }
        saved += kept[0].symmetric_difference(&kept[1]).count();
    }
    println!(
        "{thefts} thief saves, {forged} of them rewritten ones, {blocked} contradictions, \
         {saved} values that only one reporter still had"
    );
    assert!(saved > 5_000 && forged > 1_000 && blocked > 500);
}

/// Whatever the rules can produce must also survive being stored. `Member`
/// checks that each time; these are the cases that once failed.
#[test]
fn every_result_of_the_rules_can_be_stored() {
    // An item made and then changed while the new key was still unknown.
    let [mut laptop, mut tablet] = family();
    let old = laptop.contents().clone();
    tablet.save(label(2), &[add("first")]);
    tablet.save(label(4), &[replace(id(2), "second")]);
    laptop.report_loss(LAPTOP, None).unwrap();
    tablet.move_to(&laptop.send().unwrap(), LAPTOP).unwrap();
    assert_eq!(texts(tablet.contents(), id(2)), ["second"]);
    // A name for such an item, from the other of two reports.
    let mine = save(&old, label(5), &[remove(id(1))]).unwrap();
    let theirs = save(tablet.contents(), label(6), &[name(id(2), "mail")]).unwrap();
    let both = mine.keep_both(&theirs).unwrap();
    assert_eq!(named(&both, "mail"), Named::Item(id(2)));
    assert_storable(&both.into(), &first_key());
}
