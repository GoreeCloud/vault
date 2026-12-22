// SPDX-License-Identifier: GPL-3.0-only
//! Several devices, a server that misbehaves, and devices that lose time.

use goreecloud_vault_sharing::{Contradiction, Edit, EditError, ItemId, Label, Named, Shared};
use std::collections::BTreeSet;

/// Small repeatable random numbers, so that a failure can be run again.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, end: usize) -> usize {
        (self.next() % end as u64) as usize
    }

    fn label(&mut self) -> Label {
        let mut label = [0; 16];
        label[..8].copy_from_slice(&self.next().to_be_bytes());
        label[8..].copy_from_slice(&self.next().to_be_bytes());
        label
    }
}

fn label(n: u8) -> Label {
    [n; 16]
}

fn id(save: u8) -> ItemId {
    ItemId {
        save: label(save),
        index: 0,
    }
}

fn add(text: &str) -> Edit {
    Edit::Add {
        payload: text.into(),
    }
}

fn replace(item: ItemId, text: &str) -> Edit {
    Edit::Replace {
        item,
        payload: text.into(),
    }
}

fn name(item: ItemId, name: &str) -> Edit {
    Edit::Name {
        item,
        name: name.into(),
    }
}

fn texts(state: &Shared, item: ItemId) -> Vec<String> {
    let values = state.values(item).into_iter();
    let mut texts: Vec<_> = values
        .map(|v| String::from_utf8(v.payload).unwrap())
        .collect();
    texts.sort();
    texts
}

/// One item that the laptop and the phone both have.
fn start() -> Shared {
    Shared::default()
        .save(label(1), &[add("old"), name(id(1), "bank")])
        .unwrap()
}

#[test]
fn a_save_on_one_device_reaches_the_other_and_an_old_copy_undoes_nothing() {
    let old = start();
    let laptop = old.save(label(2), &[replace(id(1), "new")]).unwrap();
    let phone = old.combine(&laptop).unwrap();
    assert_eq!(texts(&phone, id(1)), ["new"]);
    // The server hands out the old copy again.
    assert!(phone.includes(&old) && !old.includes(&phone));
    assert_eq!(phone.combine(&old).unwrap(), phone);
    // The same after a removal.
    let removed = phone
        .save(label(3), &[Edit::Remove { item: id(1) }])
        .unwrap();
    assert_eq!(removed.combine(&laptop).unwrap(), removed);
    assert_eq!(removed.items().count(), 0);
}

#[test]
fn two_new_items_made_offline_are_both_kept() {
    let old = start();
    let laptop = old.save(label(2), &[add("laptop")]).unwrap();
    let phone = old.save(label(3), &[add("phone")]).unwrap();
    let both = laptop.combine(&phone).unwrap();
    assert_eq!(both.items().count(), 3);
    assert_eq!(both.conflicts().count(), 0);
}

#[test]
fn two_changes_to_one_item_are_both_kept_until_a_person_chooses() {
    let old = start();
    let laptop = old.save(label(2), &[replace(id(1), "laptop")]).unwrap();
    let phone = old.save(label(3), &[replace(id(1), "phone")]).unwrap();
    let both = laptop.combine(&phone).unwrap();
    assert_eq!(texts(&both, id(1)), ["laptop", "phone"]);
    assert_eq!(both.conflicts().collect::<Vec<_>>(), [id(1)]);
    // Choosing on one device settles it everywhere.
    let chosen = both.save(label(4), &[replace(id(1), "phone")]).unwrap();
    for other in [&laptop, &phone, &both] {
        assert_eq!(texts(&other.combine(&chosen).unwrap(), id(1)), ["phone"]);
    }
}

/// Losing a changed password is worse than seeing a removed one again.
#[test]
fn an_item_changed_on_one_device_survives_removal_on_another() {
    let old = start();
    let laptop = old.save(label(2), &[Edit::Remove { item: id(1) }]).unwrap();
    let phone = old.save(label(3), &[replace(id(1), "changed")]).unwrap();
    let both = laptop.combine(&phone).unwrap();
    assert_eq!(texts(&both, id(1)), ["changed"]);
    assert_eq!(both.named("bank"), Named::Retired, "its name stays retired");
    let again = both
        .save(label(4), &[Edit::Remove { item: id(1) }])
        .unwrap();
    assert_eq!(phone.combine(&again).unwrap().items().count(), 0);
}

#[test]
fn a_name_never_moves_to_another_item() {
    let old = start().save(label(2), &[add("a"), add("b")]).unwrap();
    let item = |index| ItemId {
        save: label(2),
        index,
    };
    let laptop = old.save(label(3), &[name(item(0), "mail")]).unwrap();
    let phone = old.save(label(4), &[name(item(1), "mail")]).unwrap();
    assert_eq!(laptop.named("mail"), Named::Item(item(0)));
    let both = laptop.combine(&phone).unwrap();
    assert_eq!(both.named("mail"), Named::Disputed);
    // Not even removing one of them lets the name slide to the other.
    let fewer = both.save(label(5), &[Edit::Remove { item: item(0) }]);
    assert_eq!(fewer.unwrap().named("mail"), Named::Disputed);
    let again = both.save(label(5), &[name(item(0), "mail")]);
    assert_eq!(again, Err(EditError::NameUsed));

    // Named on one device while it is removed on the other.
    let removed = old
        .save(label(6), &[Edit::Remove { item: item(0) }])
        .unwrap();
    let gone = removed.combine(&laptop).unwrap();
    assert_eq!(gone.named("mail"), Named::Retired);

    let retire = Edit::RetireName {
        name: "bank".into(),
    };
    let retired = old.save(label(7), &[retire]).unwrap();
    for both in [retired.combine(&laptop), laptop.combine(&retired)] {
        assert_eq!(both.unwrap().named("bank"), Named::Retired);
    }
    assert_eq!(old.named("bank"), Named::Item(id(1)));
    assert_eq!(old.named("nothing"), Named::Unknown);
}

#[test]
fn a_refused_edit_refuses_the_whole_save() {
    let old = start();
    let gone = id(9);
    let retire = Edit::RetireName { name: "x".into() };
    for (edit, error) in [
        (replace(gone, "x"), EditError::UnknownItem),
        (Edit::Remove { item: gone }, EditError::UnknownItem),
        (name(gone, "x"), EditError::UnknownItem),
        (retire, EditError::UnknownName),
    ] {
        assert_eq!(old.save(label(2), &[add("y"), edit]), Err(error));
    }
    assert_eq!(old.save(label(1), &[]), Err(EditError::LabelUsed));
}

#[test]
fn copies_that_disagree_about_one_save_are_refused() {
    let a = Shared::default().save(label(1), &[add("a")]).unwrap();
    let b = Shared::default().save(label(1), &[add("b")]).unwrap();
    assert_eq!(a.combine(&b), Err(Contradiction));
}

/// Everything that happened, written down apart from the code under test.
struct Done {
    save: Label,
    knew: BTreeSet<Label>,
    wrote: Vec<(ItemId, Vec<u8>)>,
    ended: Vec<ItemId>,
    /// Names that this save retired, knowingly.
    retired: Vec<String>,
}

type Values = BTreeSet<(ItemId, Label, Vec<u8>)>;

/// A value must be there exactly when nobody who knew it replaced or removed it.
fn expected(log: &[Done], known: &BTreeSet<Label>) -> Values {
    let happened: Vec<_> = log.iter().filter(|d| known.contains(&d.save)).collect();
    let mut values = Values::new();
    for done in &happened {
        for (item, payload) in &done.wrote {
            let over = happened.iter().any(|later| {
                later.knew.contains(&done.save)
                    && (later.ended.contains(item) || later.wrote.iter().any(|(i, _)| i == item))
            });
            if !over {
                values.insert((*item, done.save, payload.clone()));
            }
        }
    }
    values
}

fn actual(state: &Shared) -> Values {
    let all = state.items().flat_map(|item| {
        let values = state.values(item).into_iter();
        values.map(move |v| (item, v.save, v.payload))
    });
    all.collect()
}

const NAMES: [&str; 26] = [
    "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q", "r", "s",
    "t", "u", "v", "w", "x", "y", "z",
];

/// A name that was retired stays so, and it never changes to another item.
fn check_names(before: &Shared, after: &Shared, log: &[Done]) {
    for done in log.iter().filter(|d| after.seen().contains(&d.save)) {
        for name in &done.retired {
            assert!(!matches!(after.named(name), Named::Item(_)), "{name}");
        }
    }
    for name in NAMES {
        match (before.named(name), after.named(name)) {
            (Named::Item(old), Named::Item(new)) => assert_eq!(old, new, "{name}"),
            (Named::Disputed, now) => assert_eq!(now, Named::Disputed, "{name}"),
            (Named::Unknown, _) => {}
            (_, now) => assert_ne!(now, Named::Unknown, "{name}"),
        }
    }
}

/// One random save, and a separate note of what it did.
fn random_save(random: &mut Random, device: &Shared) -> (Shared, Done) {
    let items: Vec<_> = device.items().collect();
    let (save, text) = (random.label(), random.next().to_be_bytes().to_vec());
    let mut done = Done {
        save,
        knew: device.seen().clone(),
        wrote: Vec::new(),
        ended: Vec::new(),
        retired: Vec::new(),
    };
    // Mostly changes to the same few items, so that devices disagree.
    let choice = if items.is_empty() {
        9
    } else {
        random.below(10)
    };
    let few = items.len().min(3);
    // The next two unused names, so that devices apart often pick the same one.
    let unused = |n: &&&str| device.named(n) == Named::Unknown;
    let word = match choice {
        8 => NAMES[random.below(NAMES.len())],
        _ => NAMES
            .iter()
            .filter(unused)
            .nth(random.below(2))
            .unwrap_or(&"a"),
    }
    .to_owned();
    let edit = match choice {
        0..=4 => {
            let item = items[random.below(few)];
            done.wrote.push((item, text.clone()));
            Edit::Replace {
                item,
                payload: text,
            }
        }
        5 => {
            let item = items[random.below(few)];
            done.ended.push(item);
            let held = NAMES
                .iter()
                .filter(|n| device.named(n) == Named::Item(item));
            done.retired.extend(held.map(|&n| n.to_owned()));
            Edit::Remove { item }
        }
        6 | 7 if device.named(&word) == Named::Unknown => {
            let item = items[random.below(few)];
            Edit::Name { item, name: word }
        }
        8 if device.named(&word) != Named::Unknown => {
            done.retired.push(word.clone());
            Edit::RetireName { name: word }
        }
        _ => {
            done.wrote.push((ItemId { save, index: 0 }, text.clone()));
            Edit::Add { payload: text }
        }
    };
    (device.save(save, &[edit]).unwrap(), done)
}

/// Four devices save offline and exchange copies through a server that hands
/// out any copy it ever had. Now and then a device is put back to an earlier
/// state and goes on from there, as a phone restored from a backup would.
#[test]
fn nothing_is_lost_or_brought_back_in_a_thousand_random_histories() {
    let (mut saves, mut restores, mut conflicts, mut stale) = (0, 0, 0, 0);
    let mut disputes = 0;
    for seed in 0..1000 {
        let mut random = Random(seed);
        let mut log = Vec::new();
        // A family that already shares a few items.
        let mut shared = Shared::default();
        while shared.items().count() < 3 {
            let (next, done) = random_save(&mut random, &shared);
            log.push(done);
            shared = next;
        }
        let mut devices = vec![shared.clone(); 4];
        let mut past = vec![vec![shared.clone()]; 4];
        let mut server = vec![shared];
        for _ in 0..60 {
            let at = random.below(4);
            let device = devices[at].clone();
            devices[at] = match random.below(10) {
                0..=3 => {
                    let (next, done) = random_save(&mut random, &device);
                    log.push(done);
                    saves += 1;
                    next
                }
                4 | 5 => {
                    server.push(device.clone());
                    device.clone()
                }
                6..=8 => {
                    // Usually a recent copy, sometimes any old one.
                    let back = if random.below(4) == 0 {
                        server.len()
                    } else {
                        4
                    };
                    let back = random.below(back.min(server.len()));
                    let copy = &server[server.len() - 1 - back];
                    let next = device.combine(copy).unwrap();
                    let new = |id: &ItemId| device.values(*id).len() < 2;
                    conflicts += next.conflicts().filter(new).count();
                    check_names(copy, &next, &log);
                    let open = |n: &&&str| next.named(n) == Named::Disputed;
                    let was = |n: &&&str| device.named(n) != Named::Disputed;
                    disputes += NAMES.iter().filter(open).filter(was).count();
                    assert!(next.includes(&device) && next.includes(copy));
                    if device.includes(copy) {
                        assert_eq!(next, device, "an old copy changed something");
                        stale += 1;
                    }
                    next
                }
                _ => {
                    restores += 1;
                    let back = random.below(past[at].len().min(8));
                    past[at][past[at].len() - 1 - back].clone()
                }
            };
            let state = &devices[at];
            if state.includes(&device) {
                check_names(&device, state, &log);
            }
            assert_eq!(Shared::from_bytes(&state.to_bytes()).as_ref(), Some(state));
            assert_eq!(actual(state), expected(&log, state.seen()), "seed {seed}");
            past[at].push(state.clone());
        }

        // Everyone meets, in every direction: all must end up the same.
        let all: Vec<_> = devices.iter().chain(&server).cloned().collect();
        let join = |order: Vec<&Shared>| {
            let start = Shared::default();
            order
                .into_iter()
                .fold(start, |sum, next| sum.combine(next).unwrap())
        };
        let forward = join(all.iter().collect());
        assert_eq!(forward, join(all.iter().rev().collect()), "seed {seed}");
        assert_eq!(forward.combine(&forward).unwrap(), forward);
        let [a, b, c] = [0; 3].map(|_| &all[random.below(all.len())]);
        let grouped = a.combine(&b.combine(c).unwrap());
        assert_eq!(a.combine(b).unwrap().combine(c), grouped, "seed {seed}");
        assert_eq!(a.combine(b), b.combine(a), "seed {seed}");
    }
    println!(
        "{saves} saves, {restores} restores, {stale} old copies, \
         {conflicts} conflicts, {disputes} disputed names"
    );
    assert!(saves > 20_000 && restores > 4_000 && conflicts > 500 && stale > 2_000);
    assert!(disputes > 500);
}

/// The rejected design, in its smallest form: each device numbers its saves,
/// and a copy says how many it includes from each device.
#[test]
fn limit_numbered_saves_lose_a_change_after_a_device_is_restored() {
    #[derive(Clone, Default)]
    struct Numbered {
        phone_saves: u64,
        /// The number of the save that wrote each value.
        values: Vec<(u64, &'static str)>,
    }
    impl Numbered {
        fn save(&self, text: &'static str) -> Self {
            let mut next = self.clone();
            next.phone_saves += 1;
            next.values.push((next.phone_saves, text));
            next
        }
        fn combine(&self, other: &Self) -> Self {
            let mut next = self.clone();
            let news = other.values.iter().filter(|v| v.0 > self.phone_saves);
            next.values.extend(news);
            next.phone_saves = self.phone_saves.max(other.phone_saves);
            next
        }
    }
    let backup = Numbered::default();
    let laptop = backup.save("before the restore");
    let phone = backup.save("after the restore"); // number 1 again
    let both = laptop.combine(&phone);
    assert_eq!(both.values, [(1, "before the restore")], "silently lost");

    // The same story with random labels keeps both.
    let backup = Shared::default();
    let laptop = backup.save(label(1), &[add("before")]).unwrap();
    let phone = backup.save(label(2), &[add("after")]).unwrap();
    assert_eq!(laptop.combine(&phone).unwrap().items().count(), 2);
}

#[test]
fn damaged_bytes_are_never_a_state() {
    let state = start()
        .save(label(2), &[add("new"), name(id(1), "mail")])
        .unwrap();
    let good = state.to_bytes();
    assert_eq!(Shared::from_bytes(&good), Some(state.clone()));
    for end in 0..good.len() {
        assert_eq!(Shared::from_bytes(&good[..end]), None);
    }
    assert_eq!(Shared::from_bytes(&[&good[..], &[0]].concat()), None);
    // Any single change either is refused or means something else.
    for at in 0..good.len() {
        let mut bad = good.clone();
        bad[at] ^= 1;
        assert_ne!(Shared::from_bytes(&bad), Some(state.clone()), "byte {at}");
    }
    // An item from a save that the copy does not list.
    let mut foreign = good.clone();
    foreign[8] ^= 1;
    assert_eq!(Shared::from_bytes(&foreign), None);
}
