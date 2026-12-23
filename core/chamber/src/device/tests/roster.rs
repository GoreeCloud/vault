// SPDX-License-Identifier: GPL-3.0-only
//! What the list of devices says after passphrase changes, a theft and reports.

use super::*;
use crate::roster::Roster;

const PHONE: StoreId = [1; 16];
const TABLET: StoreId = [2; 16];
const DESK: StoreId = [3; 16];

fn sign(member: &mut Member, store: StoreId, name: &str, at: u64) {
    member.0.sign(store, DeviceName::new(name).unwrap(), at);
}

/// Name, time, and whether it has the present key.
fn list(member: &Member) -> Vec<(String, u64, bool)> {
    let Device { key, body } = &member.0;
    let entries = body.devices.0.values().filter(|e| !e.gone);
    entries
        .map(|e| (e.name.as_str().to_owned(), e.at, e.key == key.label))
        .collect()
}

fn entry(name: &str, at: u64, has_key: bool) -> (String, u64, bool) {
    (name.into(), at, has_key)
}

/// Three devices that know of each other, all under the first key.
fn family() -> [Member; 3] {
    let mut desk = Member::new(first_key(), Contents::default());
    sign(&mut desk, DESK, "desk", 1);
    let (mut phone, mut tablet) = (desk.clone(), desk.clone());
    sign(&mut phone, PHONE, "phone", 2);
    sign(&mut tablet, TABLET, "tablet", 3);
    let copies = [&phone, &tablet].map(|m| m.send().unwrap());
    for member in [&mut phone, &mut tablet, &mut desk] {
        for copy in &copies {
            member.receive(copy).unwrap();
        }
    }
    let all = [
        entry("phone", 2, true),
        entry("tablet", 3, true),
        entry("desk", 1, true),
    ];
    for member in [&phone, &tablet, &desk] {
        assert_eq!(list(member), all);
    }
    [phone, tablet, desk]
}

#[test]
fn after_a_passphrase_change_it_shows_who_still_has_the_old_one() {
    let [_, mut tablet, mut desk] = family();
    desk.change_key(NEW).unwrap();
    sign(&mut desk, DESK, "desk", 10);
    let behind = [entry("phone", 2, false), entry("tablet", 3, false)];
    assert_eq!(list(&desk)[..2], behind);

    tablet.receive(&desk.send().unwrap()).unwrap();
    tablet.move_to(&desk.send().unwrap(), NEW).unwrap();
    sign(&mut tablet, TABLET, "tablet", 11);
    desk.receive(&tablet.send().unwrap()).unwrap();
    let now = [
        entry("phone", 2, false),
        entry("tablet", 11, true),
        entry("desk", 10, true),
    ];
    assert_eq!(list(&desk), now);
    assert_eq!(list(&tablet), now);
}

/// Nobody was lost, so what both sides know counts in full.
#[test]
fn an_ordinary_passphrase_change_keeps_every_word() {
    let [_, mut tablet, mut desk] = family();
    let mut shelf = tablet.clone();
    sign(&mut shelf, [4; 16], "shelf", 4);
    tablet.receive(&shelf.send().unwrap()).unwrap();
    desk.change_key(NEW).unwrap();
    sign(&mut desk, DESK, "desk", 10);
    // The phone is taken off here. The tablet has not heard of that.
    assert!(desk.0.body.devices.forget(&PHONE));
    tablet.receive(&desk.send().unwrap()).unwrap();
    tablet.move_to(&desk.send().unwrap(), NEW).unwrap();
    sign(&mut tablet, TABLET, "tablet", 11);
    desk.receive(&tablet.send().unwrap()).unwrap();
    let expected = [
        entry("tablet", 11, true),
        entry("desk", 10, true),
        entry("shelf", 4, false),
    ];
    assert_eq!(list(&tablet), expected);
    assert_eq!(list(&desk), expected);
}

/// Before the report a thief can say anything about anyone, with a count that
/// nobody could ever pass. The report must end that.
#[test]
fn what_a_thief_said_does_not_outlast_the_report() {
    let [mut phone, mut tablet, mut desk] = family();
    let false_word = |roster: &mut Roster| {
        for entry in roster.0.values_mut() {
            (entry.count, entry.at) = (u64::MAX, u64::MAX);
        }
        let made_up = roster.0[&PHONE].clone();
        roster.0.insert([9; 16], made_up);
    };
    false_word(&mut phone.0.body.devices);
    for member in [&mut tablet, &mut desk] {
        member.receive(&phone.send().unwrap()).unwrap();
        assert_eq!(list(member)[1], entry("tablet", u64::MAX, true), "believed");
    }
    desk.report_loss(NEW, None).unwrap();
    sign(&mut desk, DESK, "desk", 20);
    assert_eq!(list(&desk)[2], entry("desk", 20, true));

    // The tablet still has everything that the thief wrote, and moves.
    tablet.receive(&desk.send().unwrap()).unwrap();
    tablet.move_to(&desk.send().unwrap(), NEW).unwrap();
    sign(&mut tablet, TABLET, "tablet", 21);
    desk.receive(&tablet.send().unwrap()).unwrap();
    for member in [&tablet, &desk] {
        let shown = list(member);
        assert_eq!(shown[0], entry("phone", u64::MAX, false), "still shown");
        assert_eq!(shown[1], entry("tablet", 21, true));
        assert_eq!(shown[2], entry("desk", 20, true));
        assert_eq!(shown.len(), 4);
    }
    // The person takes both off, and nothing brings them back.
    for store in [PHONE, [9; 16]] {
        assert!(desk.0.body.devices.forget(&store));
    }
    sign(&mut desk, DESK, "desk", 22);
    desk.receive(&tablet.send().unwrap()).unwrap();
    tablet.receive(&desk.send().unwrap()).unwrap();
    for member in [&tablet, &desk] {
        assert_eq!(
            list(member),
            [entry("tablet", 21, true), entry("desk", 22, true)]
        );
    }
}

/// The one who reports has never heard of the shelf. It must still be listed, or
/// nobody would type the new passphrase there. What was said about it may come
/// from the thief, so its own first word counts more.
#[test]
fn a_device_that_only_the_old_side_knew_is_listed_after_moving() {
    let [_, mut tablet, mut desk] = family();
    let mut shelf = tablet.clone();
    sign(&mut shelf, [4; 16], "shelf", 4);
    tablet.receive(&shelf.send().unwrap()).unwrap();
    let forged = tablet.0.body.devices.0.get_mut(&[4; 16]).unwrap();
    forged.count = u64::MAX;
    desk.report_loss(NEW, None).unwrap();
    sign(&mut desk, DESK, "desk", 20);
    tablet.receive(&desk.send().unwrap()).unwrap();
    tablet.move_to(&desk.send().unwrap(), NEW).unwrap();
    sign(&mut tablet, TABLET, "tablet", 21);
    assert_eq!(list(&tablet)[3], entry("shelf", 4, false));
    desk.receive(&tablet.send().unwrap()).unwrap();
    assert_eq!(list(&desk), list(&tablet));
    shelf.receive(&desk.send().unwrap()).unwrap();
    shelf.move_to(&desk.send().unwrap(), NEW).unwrap();
    sign(&mut shelf, [4; 16], "shelf", 3); // its clock is behind
    desk.receive(&shelf.send().unwrap()).unwrap();
    assert_eq!(list(&desk)[3], entry("shelf", 3, true));
}

/// Two people report the same loss apart, and a third passphrase joins them.
#[test]
fn two_reports_leave_one_list() {
    let [_, mut tablet, mut desk] = family();
    tablet.report_loss(super::TABLET, None).unwrap();
    sign(&mut tablet, TABLET, "tablet", 30);
    desk.report_loss(NEW, None).unwrap();
    sign(&mut desk, DESK, "desk", 31);
    let from_tablet = tablet.send().unwrap();
    desk.receive(&from_tablet).unwrap();
    assert_eq!(
        desk.move_to(&from_tablet, super::TABLET),
        Ok(Moved::ChooseAgain)
    );
    assert_eq!(list(&desk)[1], entry("tablet", 30, false));
    desk.change_key(THIRD).unwrap();
    sign(&mut desk, DESK, "desk", 32);
    tablet.receive(&desk.send().unwrap()).unwrap();
    tablet.move_to(&desk.send().unwrap(), THIRD).unwrap();
    sign(&mut tablet, TABLET, "tablet", 33);
    desk.receive(&tablet.send().unwrap()).unwrap();
    let now = [
        entry("phone", 2, false),
        entry("tablet", 33, true),
        entry("desk", 32, true),
    ];
    assert_eq!(list(&desk), now);
    assert_eq!(list(&tablet), now);
}

/// Random histories with old copies and devices put back to earlier states. In
/// the end everybody shows the last word of each device.
#[test]
fn everybody_ends_with_the_last_word_of_each_device() {
    let mut random = Random(7);
    let mut restored = 0;
    for _ in 0..300 {
        let mut members = family();
        let stores = [PHONE, TABLET, DESK];
        let names = ["phone", "tablet", "desk"];
        let mut copies: Vec<Vec<u8>> = Vec::new();
        let mut earlier: Vec<(usize, Member)> = Vec::new();
        for _ in 0..40 {
            let who = random.below(3);
            match random.below(8) {
                0..=2 => {
                    // Clocks jump back and forth.
                    let at = random.below(1000) as u64;
                    sign(&mut members[who], stores[who], names[who], at);
                }
                3 => copies.push(members[who].send().unwrap()),
                4 => earlier.push((who, members[who].clone())),
                5 if !earlier.is_empty() => {
                    let (who, state) = earlier[random.below(earlier.len())].clone();
                    members[who] = state;
                    restored += 1;
                }
                _ if !copies.is_empty() => {
                    let copy = copies[random.below(copies.len())].clone();
                    members[who].receive(&copy).unwrap();
                }
                _ => {}
            }
        }
        // Each hears of all, says a last word, and that is heard by all.
        for round in 0..2 {
            for copy in &copies {
                for member in &mut members {
                    member.receive(copy).unwrap();
                }
            }
            copies.extend([0, 1, 2].map(|n| members[n].send().unwrap()));
            for copy in &copies {
                for member in &mut members {
                    member.receive(copy).unwrap();
                }
            }
            if round == 0 {
                for n in 0..3 {
                    sign(&mut members[n], stores[n], names[n], 500 + n as u64);
                }
            }
        }
        let last = [
            entry("phone", 500, true),
            entry("tablet", 501, true),
            entry("desk", 502, true),
        ];
        members.iter().for_each(|m| assert_eq!(list(m), last));
    }
    assert!(restored > 500, "{restored}");
}
