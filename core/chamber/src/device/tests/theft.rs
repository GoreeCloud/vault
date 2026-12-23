// SPDX-License-Identifier: GPL-3.0-only
//! A thief has a family phone, its key, its passphrase and the server.

use super::*;

#[test]
fn a_lost_phone_cannot_read_anything_saved_afterwards() {
    let [mut laptop, mut tablet, phone] = family();
    let copy = report(&mut laptop);
    let shut_out = |copy: &[u8]| {
        let old = passphrase(OLD);
        !opens(copy, Unlock::Key(&phone.0.key)) && !opens(copy, Unlock::Passphrase(&old))
    };
    assert!(shut_out(&copy));

    // The tablet stops sending as soon as it sees the new key.
    assert_eq!(tablet.receive(&copy), Ok(Received::AskForNewPassphrase));
    tablet.save(label(2), &[add("tablet only")]);
    assert!(tablet.send().is_none(), "the thief could read it");
    assert_eq!(tablet.move_to(&copy, NEW), Ok(Moved::Done));
    let sent = tablet.send().unwrap();
    assert!(shut_out(&sent));
    assert_eq!(laptop.receive(&sent), Ok(Received::Combined));
    assert_eq!(texts(laptop.contents(), id(2)), ["tablet only"]);
}

#[test]
fn a_moved_device_ignores_everything_under_the_old_key() {
    let [mut laptop, _, mut phone] = family();
    report(&mut laptop);
    phone.save(label(3), &[replace(id(1), "thief"), add("junk")]);
    let before = laptop.contents().clone();
    let copy = phone.send().unwrap();
    assert_eq!(laptop.receive(&copy), Err(Refusal::EndedKey));
    assert_eq!(laptop.move_to(&copy, OLD), Err(Refusal::EndedKey));
    assert!(*laptop.contents() == before);
    assert!(laptop.send().is_some(), "and it is not held up");
}

/// The tablet does not know yet, and takes the thief's changes in good faith.
#[test]
fn a_thief_cannot_damage_the_new_chamber_through_a_device_that_moves_later() {
    let [mut laptop, mut tablet, mut phone] = family();
    let copy = report(&mut laptop);
    phone.save(label(3), &[replace(id(1), "thief"), retire("bank")]);
    let bait = [add("bait"), name(id(4), "mail"), Edit::Link(id(4), id(1))];
    phone.save(label(4), &bait);
    let sent = phone.send().unwrap();
    assert_eq!(tablet.receive(&sent), Ok(Received::Combined));
    assert_eq!(texts(tablet.contents(), id(1)), ["thief"]);

    tablet.move_to(&copy, NEW).unwrap();
    laptop.receive(&tablet.send().unwrap()).unwrap();
    for device in [&laptop, &tablet] {
        let contents = device.contents();
        assert_eq!(texts(contents, id(1)), ["bank password", "thief"]);
        assert_eq!(named(contents, "bank"), Named::Item(id(1)));
        assert_eq!(named(contents, "mail"), Named::Unknown);
        assert_eq!(contents.links().count(), 0);
    }
    // Removing the item from the old key's side does nothing either.
    let [mut laptop, mut tablet, mut phone] = family();
    let copy = report(&mut laptop);
    phone.save(label(3), &[remove(id(1))]);
    tablet.receive(&phone.send().unwrap()).unwrap();
    tablet.move_to(&copy, NEW).unwrap();
    assert_eq!(texts(tablet.contents(), id(1)), ["bank password"]);
}

/// The thief claims to have seen a save that is only on the laptop. If that
/// were believed, the laptop's new password would look like a removed one.
#[test]
fn a_false_list_of_saves_makes_nothing_disappear() {
    let [mut laptop, mut tablet, mut phone] = family();
    let copy = report(&mut laptop);
    laptop.save(label(9), &[add("made later")]);
    phone.save(label(9), &[]);
    phone.save(label(3), &[add("bait")]);
    tablet.receive(&phone.send().unwrap()).unwrap();
    tablet.move_to(&copy, NEW).unwrap();
    laptop.receive(&tablet.send().unwrap()).unwrap();
    assert_eq!(texts(laptop.contents(), id(9)), ["made later"]);
    assert_eq!(texts(laptop.contents(), id(3)), ["bait"]);
}

/// Every label made under the old key is known to the thief, who sends the
/// tablet something else for the desk computer's own save. If labels were taken
/// over, the desk computer's real password would be dropped, or its copies
/// refused for good.
#[test]
fn a_thief_who_rewrites_a_waiting_save_neither_hides_nor_blocks_it() {
    for order in 0..3 {
        let [mut laptop, mut tablet, mut desk, mut phone] = family();
        let copy = report(&mut laptop);
        desk.save(label(2), &[add("real")]);
        phone.receive(&desk.send().unwrap()).unwrap();
        phone.forge(id(2), "forged");
        tablet.receive(&phone.send().unwrap()).unwrap();
        assert_eq!(texts(tablet.contents(), id(2)), ["forged"]);
        // Until they move, the two contradict each other.
        let apart = desk.receive(&tablet.send().unwrap());
        assert_eq!(apart, Err(Refusal::Contradiction));

        // One after the other, in either order, or both from the same copy.
        let (first, second) = match order {
            0 => (&mut tablet, &mut desk),
            _ => (&mut desk, &mut tablet),
        };
        first.move_to(&copy, NEW).unwrap();
        let next = match order {
            2 => copy,
            _ => first.send().unwrap(),
        };
        second.move_to(&next, NEW).unwrap();
        let mut all = [laptop, tablet, desk];
        settle(&mut all, "after moving");
        assert_eq!(texts(all[0].contents(), id(2)), ["forged", "real"]);
    }
}

/// The same for a label that was made under the new key and leaked.
#[test]
fn a_label_that_leaks_cannot_block_combining() {
    let [mut laptop, mut tablet, mut phone] = family();
    let copy = report(&mut laptop);
    laptop.save(label(9), &[add("made later")]);
    phone.save(label(9), &[add("junk")]);
    tablet.receive(&phone.send().unwrap()).unwrap();
    tablet.move_to(&copy, NEW).unwrap();
    let mut both = [laptop, tablet];
    settle(&mut both, "a leaked label");
    assert_eq!(texts(both[0].contents(), id(9)), ["junk", "made later"]);
}

/// The thief knows the old passphrase and makes a chamber that it opens, in the
/// hope that somebody types it out of habit.
#[test]
fn an_old_passphrase_never_leads_to_a_new_key() {
    let [mut laptop, mut tablet, phone] = family();
    let copy = report(&mut laptop);
    let mut ends = laptop.0.key.ended.clone();
    let lock = phone.0.key.locks.passphrase();
    ends.insert(laptop.0.key.label, EndedKey { lock, lost: true });
    let trap = confirmed(&Proposal::ending(&passphrase(OLD), ends).unwrap());
    let trap = seal(&trap, &phone.0.body);
    for device in [&mut laptop, &mut tablet] {
        assert_eq!(device.receive(&trap), Ok(Received::AskForNewPassphrase));
        assert_eq!(device.move_to(&trap, OLD), Err(Refusal::OldPassphrase));
    }
    assert_eq!(tablet.move_to(&trap, NEW), Err(Refusal::WrongPassphrase));
    assert_eq!(tablet.move_to(&copy, NEW), Ok(Moved::Done));
    assert!(laptop.send().is_none());
    laptop.0 = laptop.0.nobody_changed_it();
    assert!(laptop.send().is_some());
    // Nor can the owner choose an old one again.
    for old in [OLD, NEW] {
        assert_eq!(laptop.change_key(old), Err(Refusal::OldPassphrase));
        assert_eq!(laptop.report_loss(old, None), Err(Refusal::OldPassphrase));
    }
}

/// The thief rewrites what the old key says about itself, so that a device
/// that has not moved yet would refuse the real new key.
#[test]
fn an_old_key_cannot_end_the_new_one() {
    let [mut laptop, mut tablet, phone] = family();
    let copy = report(&mut laptop);
    let new = laptop.0.key.label;
    let lock = phone.0.key.locks.passphrase();
    let mut lie = phone.0.key.clone();
    lie.ended.insert(new, EndedKey { lock, lost: false });
    let mut other_locks = phone.0.key.clone();
    other_locks.locks = laptop.0.key.locks;
    let before = tablet.contents().clone();
    for lie in [lie, other_locks] {
        let lie = seal(&lie, &phone.0.body);
        assert_eq!(tablet.receive(&lie), Err(Refusal::Altered));
        assert!(*tablet.contents() == before);
    }
    assert_eq!(tablet.move_to(&copy, NEW), Ok(Moved::Done));
    // Nor pretend to be the new key without its secret.
    let mut fake = phone.0.key.clone();
    fake.label = new;
    let fake = seal(&fake, &phone.0.body);
    assert_eq!(tablet.receive(&fake), Err(Refusal::Unreadable));
}

#[test]
fn the_owner_is_told_which_passwords_to_change() {
    let [mut laptop, mut tablet, _] = family();
    tablet.save(label(2), &[add("waiting")]);
    let copy = report(&mut laptop);
    tablet.move_to(&copy, NEW).unwrap();
    let list = |device: &Member| device.contents().to_change().count();
    assert_eq!(list(&tablet), 2);
    laptop.save(label(5), &[replace(id(1), "a new title"), add("safe")]);
    assert_eq!(list(&laptop), 1, "the password is still the old one");
    laptop.save(label(6), &[renew(id(1), "changed")]);
    assert_eq!(list(&laptop), 0);
    laptop.receive(&tablet.send().unwrap()).unwrap();
    let left: Vec<_> = laptop.contents().to_change().collect();
    assert_eq!(left, [id(2)], "what the thief has, and no more");
    // The mark survives combining with a copy that does not have it.
    let [plain] = family().map(|device: Member| device.contents().clone());
    let mut marked = plain.clone();
    marked.mark_exposed();
    for both in [plain.combine(&marked), marked.combine(&plain)] {
        assert_eq!(both.unwrap().to_change().count(), 1);
    }
    // A password that was also typed on a device with the old key is marked,
    // even if the same one is here without a mark.
    let [mut laptop, mut tablet] = family();
    report(&mut laptop);
    laptop.save(label(3), &[renew(id(1), "same")]);
    tablet.save(label(4), &[replace(id(1), "same")]);
    tablet.move_to(&laptop.send().unwrap(), NEW).unwrap();
    assert_eq!(texts(tablet.contents(), id(1)), ["same"], "not twice");
    assert_eq!(list(&tablet), 1);
}

fn edit_one(random: &mut Random, contents: &Contents) -> Edit {
    let items: Vec<_> = contents.items().collect();
    let text = format!("{:x}", random.next());
    match (items.is_empty(), random.below(4)) {
        (false, 0 | 1) => replace(items[random.below(items.len())], &text),
        (false, 2) => remove(items[random.below(items.len())]),
        _ => add(&text),
    }
}

/// Move, and check that every value which the new side did not know is there
/// afterwards. Returns how many those were.
fn follow(device: &mut Member, newest: &[u8]) -> usize {
    let secret = passphrase(NEW);
    let (_, _, theirs) = envelope::open(&Unlock::Passphrase(&secret), newest).unwrap();
    let theirs = theirs.contents;
    let mut news = Texts::new();
    for (&item, values) in &device.contents().items {
        for (save, value) in values {
            let present = theirs.items.get(&item);
            let present = present.is_some_and(|values| values.contains_key(save));
            if present || !theirs.saves.contains(save) {
                news.insert((item, value.payload.to_vec()));
            }
        }
    }
    assert_eq!(device.move_to(newest, NEW), Ok(Moved::Done));
    let after = all_texts(device.contents());
    assert!(news.is_subset(&after) && all_texts(&theirs).is_subset(&after));
    news.difference(&all_texts(&theirs)).count()
}

/// Three honest devices and a thief who edits, rewrites earlier saves, claims
/// false ones and sends what they like under the old key, for as long as they
/// like. Whatever was in the chamber when the loss was reported must still be
/// there, unless a device with the new key replaced or removed it. Whatever an
/// honest device brings along that is news must arrive as well.
#[test]
fn a_thief_never_undoes_or_removes_anything_in_five_hundred_histories() {
    let (mut thefts, mut refused, mut taken, mut late) = (0, 0, 0, 0);
    let (mut forged, mut blocked, mut brought) = (0, 0, 0);
    let first = first_key();
    let moved = |d: &Member| d.0.key.label != first.label;
    for seed in 0..500 {
        let mut random = Random(seed);
        let mut start = Contents::default();
        for _ in 0..6 {
            start = save(&start, random.label(), &[add("start")]).unwrap();
        }
        let mut devices = [0; 3].map(|_| Member::new(first.clone(), start.clone()));
        let mut thief = Member::new(first.clone(), start);
        let mut server: Vec<Vec<u8>> = Vec::new();
        let when = 10 + random.below(20);
        let mut kept: BTreeSet<(ItemId, SaveLabel)> = BTreeSet::new();
        let mut newest = Vec::new();
        for step in 0..80 {
            if step == when {
                newest = report(&mut devices[0]);
                let items = devices[0].contents().items.iter();
                kept = items
                    .flat_map(|(&item, values)| values.keys().map(move |&save| (item, save)))
                    .collect();
                server.push(newest.clone());
            }
            let at = random.below(4);
            match (at, random.below(4)) {
                (3, 0) => {
                    // Sometimes a claim to know a save made under the new key.
                    let known: Vec<_> = devices[0].contents().saves.iter().copied().collect();
                    let claim = known[random.below(known.len())];
                    thief.0.body.contents.saves.insert(claim);
                }
                (3, 1) if !server.is_empty() => {
                    let _ = thief.receive(&server[random.below(server.len())]);
                    thief.0 = thief.0.nobody_changed_it();
                    let items: Vec<_> = thief.contents().items().collect();
                    if !items.is_empty() && random.below(2) == 0 {
                        thief.forge(items[random.below(items.len())], "forged");
                        server.extend(thief.send());
                        forged += 1;
                    }
                }
                (3, _) => {
                    let edit = edit_one(&mut random, thief.contents());
                    thief.save(random.label(), &[edit]);
                    server.extend(thief.send());
                    thefts += 1;
                }
                (_, 0) => {
                    let edit = edit_one(&mut random, devices[at].contents());
                    if moved(&devices[at]) {
                        // An honest change under the new key does count.
                        if let Edit::Replace(item, _) | Edit::Remove(item) = edit {
                            kept.retain(|(i, _)| *i != item);
                        }
                    }
                    devices[at].save(random.label(), &[edit]);
                }
                (_, 1) => server.extend(devices[at].send()),
                (_, 2) if !server.is_empty() => {
                    let copy = &server[random.below(server.len())];
                    let before = devices[at].clone();
                    match devices[at].receive(copy) {
                        Ok(Received::Combined) if !moved(&before) => taken += 1,
                        Ok(_) => {}
                        Err(Refusal::EndedKey) => {
                            assert!(devices[at].contents() == before.contents());
                            refused += 1;
                        }
                        Err(Refusal::Contradiction) if !moved(&before) => blocked += 1,
                        Err(other) => panic!("seed {seed}: {other:?}"),
                    }
                }
                (1 | 2, 3) if step > when + 10 && !moved(&devices[at]) => {
                    brought += follow(&mut devices[at], &newest);
                    late += 1;
                }
                _ => {}
            }
            for device in devices.iter().filter(|d| moved(d)) {
                for (item, save) in &kept {
                    let values = device.contents().items.get(item);
                    let there = values.is_some_and(|v| v.contains_key(save));
                    assert!(there, "seed {seed}");
                }
            }
        }
        for device in devices.iter_mut().filter(|d| !moved(d)) {
            brought += follow(device, &newest);
        }
        // Everyone ends up the same, and the thief is still shut out.
        settle(&mut devices, &format!("seed {seed}"));
        let copy = devices[0].send().unwrap();
        assert!(!opens(&copy, Unlock::Key(&thief.0.key)));
        assert!(!opens(&copy, Unlock::Passphrase(&passphrase(OLD))));
    }
    println!(
        "{thefts} thief saves, {forged} rewritten, {taken} taken before moving, {blocked} \
         contradictions before moving, {refused} refused, {late} late, {brought} values brought"
    );
    assert!(thefts > 1_000 && taken > 500 && refused > 500 && late > 200);
    assert!(forged > 500 && blocked > 100 && brought > 500);
}
