// SPDX-License-Identifier: GPL-3.0-only
//! Several devices, a server that misbehaves, and devices that lose time.

use super::*;
use crate::testing::*;
use crate::unlock::ChamberKey;

/// One item that the laptop and the phone both have.
fn start() -> Contents {
    save(
        &Contents::default(),
        label(1),
        &[add("old"), name(id(1), "bank")],
    )
    .unwrap()
}

fn after(state: &Contents, by: u8, edits: &[Edit]) -> Contents {
    save(state, label(by), edits).unwrap()
}

fn both(a: &Contents, b: &Contents) -> Contents {
    a.combine(b).unwrap()
}

#[test]
fn a_save_on_one_device_reaches_the_other_and_an_old_copy_undoes_nothing() {
    let old = start();
    let laptop = after(&old, 2, &[replace(id(1), "new")]);
    let phone = both(&old, &laptop);
    assert_eq!(texts(&phone, id(1)), ["new"]);
    // The server hands out the old copy again.
    assert!(phone.includes(&old) && !old.includes(&phone));
    assert!(both(&phone, &old) == phone);
    // The same after a removal.
    let removed = after(&phone, 3, &[remove(id(1))]);
    assert!(both(&removed, &laptop) == removed);
    assert_eq!(removed.items().count(), 0);
}

#[test]
fn two_new_items_made_offline_are_both_kept() {
    let old = start();
    let laptop = after(&old, 2, &[add("laptop")]);
    let phone = after(&old, 3, &[add("phone")]);
    let both = both(&laptop, &phone);
    assert_eq!(both.items().count(), 3);
    assert_eq!(both.conflicts().count(), 0);
}

#[test]
fn two_changes_to_one_item_are_both_kept_until_a_person_chooses() {
    let old = start();
    let laptop = after(&old, 2, &[replace(id(1), "laptop")]);
    let phone = after(&old, 3, &[replace(id(1), "phone")]);
    let all = both(&laptop, &phone);
    assert_eq!(texts(&all, id(1)), ["laptop", "phone"]);
    assert_eq!(all.conflicts().collect::<Vec<_>>(), [id(1)]);
    // Choosing on one device settles it everywhere.
    let chosen = after(&all, 4, &[replace(id(1), "phone")]);
    for other in [&laptop, &phone, &all] {
        assert_eq!(texts(&both(other, &chosen), id(1)), ["phone"]);
    }
}

/// Losing a changed password is worse than seeing a removed one again.
#[test]
fn an_item_changed_on_one_device_survives_removal_on_another() {
    let old = start();
    let laptop = after(&old, 2, &[remove(id(1))]);
    let phone = after(&old, 3, &[replace(id(1), "changed")]);
    let all = both(&laptop, &phone);
    assert_eq!(texts(&all, id(1)), ["changed"]);
    let stays = named(&all, "bank");
    assert_eq!(stays, Named::Retired, "its name stays retired");
    let again = after(&all, 4, &[remove(id(1))]);
    assert_eq!(both(&phone, &again).items().count(), 0);
}

#[test]
fn a_name_never_moves_to_another_item() {
    let old = after(&start(), 2, &[add("a"), add("b")]);
    let laptop = after(&old, 3, &[name(item(2, 0), "mail")]);
    let phone = after(&old, 4, &[name(item(2, 1), "mail")]);
    assert_eq!(named(&laptop, "mail"), Named::Item(item(2, 0)));
    let all = both(&laptop, &phone);
    assert_eq!(named(&all, "mail"), Named::Disputed);
    // Not even removing one of them lets the name slide to the other.
    let fewer = after(&all, 5, &[remove(item(2, 0))]);
    assert_eq!(named(&fewer, "mail"), Named::Disputed);
    let again = save(&all, label(5), &[name(item(2, 0), "mail")]);
    assert_eq!(again.err(), Some(EditError::NameUsed));

    // Named on one device while it is removed on the other.
    let removed = after(&old, 6, &[remove(item(2, 0))]);
    assert_eq!(named(&both(&removed, &laptop), "mail"), Named::Retired);

    let retired = after(&old, 7, &[retire("bank")]);
    for all in [both(&retired, &laptop), both(&laptop, &retired)] {
        assert_eq!(named(&all, "bank"), Named::Retired);
    }
    assert_eq!(named(&old, "bank"), Named::Item(id(1)));
    assert_eq!(named(&old, "nothing"), Named::Unknown);
    let listed: Vec<_> = all.names().collect();
    let (bank, mail) = (full("bank"), full("mail"));
    let expected = [(&*bank, Named::Item(id(1))), (&*mail, Named::Disputed)];
    assert_eq!(listed, expected);
}

#[test]
fn links_follow_their_items_on_every_device() {
    let old = after(&start(), 2, &[add("code"), Edit::Link(id(2), id(1))]);
    let link = (id(1), id(2));
    let links = |state: &Contents| state.links().collect::<Vec<_>>();
    assert_eq!(links(&old), [link], "the lower one first");
    // Unlinked on one device: gone, unless it is linked again.
    let laptop = after(&old, 3, &[Edit::Unlink(id(1), id(2))]);
    assert_eq!(links(&both(&laptop, &old)), []);
    assert_eq!(links(&both(&old, &laptop)), []);
    let again = after(&laptop, 4, &[Edit::Link(id(1), id(2))]);
    assert_eq!(links(&both(&laptop, &again)), [link]);
    // Linked on two devices, then unlinked by one that knew of one of them.
    let phone = after(&laptop, 5, &[Edit::Link(id(1), id(2))]);
    let one = after(&again, 6, &[Edit::Unlink(id(1), id(2))]);
    assert_eq!(links(&both(&one, &phone)), [link]);
    let all = after(&both(&again, &phone), 7, &[Edit::Unlink(id(2), id(1))]);
    assert_eq!(links(&both(&all, &both(&again, &phone))), []);

    // Removed on one device while the other links it. The link sleeps, and
    // counts again only if the item turns out to be needed.
    let removed = after(&laptop, 8, &[remove(id(2))]);
    let quiet = both(&removed, &again);
    assert_eq!(links(&quiet), []);
    let changed = after(&laptop, 9, &[replace(id(2), "changed")]);
    for state in [
        both(&quiet, &changed),
        both(&removed, &both(&again, &changed)),
    ] {
        assert_eq!(links(&state), [link]);
    }
    let gone = after(&again, 8, &[remove(id(1))]);
    assert_eq!(links(&both(&gone, &again)), []);
}

#[test]
fn a_refused_edit_refuses_the_whole_save() {
    let old = after(&start(), 2, &[add("other")]);
    let gone = id(9);
    let big = "x".repeat(MAX_PAYLOAD + 1);
    let odd = Edit::Name(id(1), "vault://Home/x".into());
    let elsewhere = Edit::Name(id(1), "vault://hom/x".into());
    for (edit, error) in [
        (replace(gone, "x"), EditError::UnknownItem),
        (renew(gone, "x"), EditError::UnknownItem),
        (remove(gone), EditError::UnknownItem),
        (name(gone, "x"), EditError::UnknownItem),
        (Edit::Link(id(1), gone), EditError::UnknownItem),
        (Edit::Link(gone, id(1)), EditError::UnknownItem),
        (Edit::Unlink(id(1), gone), EditError::UnknownItem),
        (Edit::Unlink(gone, id(1)), EditError::UnknownItem),
        (Edit::Link(id(1), id(1)), EditError::SelfLink),
        (Edit::Unlink(id(1), id(2)), EditError::NotLinked),
        (retire("x"), EditError::UnknownName),
        (add(&big), EditError::PayloadTooLarge),
        (replace(id(1), &big), EditError::PayloadTooLarge),
        (odd, EditError::MalformedReference),
        (elsewhere, EditError::OtherChamberName),
    ] {
        let refused = save(&old, label(3), &[add("y"), edit.clone()]);
        assert_eq!(refused.err(), Some(error), "{edit:?}");
    }
    let twice = [Edit::Link(id(1), id(2)), Edit::Link(id(2), id(1))];
    let refused = save(&old, label(3), &twice);
    assert_eq!(refused.err(), Some(EditError::AlreadyLinked));
    let refused = save(&old, label(3), &[retire("bank"), retire("bank")]);
    assert_eq!(refused.err(), Some(EditError::AlreadyRetired));
    assert!(old.begin(label(1)).is_none(), "a label is used once");
    let fits = "x".repeat(MAX_PAYLOAD);
    assert!(save(&old, label(3), &[add(&fits), replace(id(1), &fits)]).is_ok());
}

/// Two devices can start with different chamber names while apart. Neither
/// name may stop working, and combining must not get stuck.
#[test]
fn names_that_were_started_apart_all_keep_working() {
    let old = save(&Contents::default(), label(1), &[add("a")]).unwrap();
    let give = |name: &str| Edit::Name(id(1), name.into());
    let laptop = after(&old, 2, &[give("vault://home/a")]);
    let phone = after(&old, 3, &[give("vault://house/a")]);
    let all = both(&laptop, &phone);
    assert!(all.is_sound());
    let next = after(&all, 4, &[give("vault://home/b"), give("vault://house/b")]);
    assert!(next.names().all(|(_, now)| now == Named::Item(id(1))));
    let third = save(&next, label(5), &[give("vault://other/a")]);
    assert_eq!(third.err(), Some(EditError::OtherChamberName));
}

#[test]
fn copies_that_disagree_about_one_save_are_refused() {
    let a = save(&Contents::default(), label(1), &[add("a")]).unwrap();
    let b = save(&Contents::default(), label(1), &[add("b")]).unwrap();
    assert_eq!(a.combine(&b).err(), Some(Contradiction));
    // The same text as another kind of item is not the same value.
    let mut other = a.clone();
    let values = other.items.get_mut(&id(1)).unwrap();
    values.get_mut(&label(1)).unwrap().kind = RecordKind::Pin;
    assert_eq!(a.combine(&other).err(), Some(Contradiction));
}

#[test]
fn a_replacement_keeps_the_kind_and_the_warning() {
    let mut draft = start().begin(label(2)).unwrap();
    let code = draft
        .add_record(RecordKind::Totp, b"code".to_vec().into())
        .unwrap();
    let mut old = draft.finish();
    let plain = after(&old, 3, &[replace(id(1), "plain")]);
    assert_eq!(plain.to_change().count(), 0);
    old.mark_exposed();
    let list = |state: &Contents| state.to_change().collect::<Vec<_>>();

    // A corrected title says nothing about the password itself.
    let edited = after(&old, 4, &[replace(id(1), "edited"), replace(code, "2")]);
    assert_eq!(list(&edited), [id(1), code]);
    let kinds = edited.values(code).map(|v| v.kind);
    assert_eq!(kinds.collect::<Vec<_>>(), [RecordKind::Totp]);
    let renewed = after(&old, 4, &[renew(id(1), "renewed")]);
    assert_eq!(list(&renewed), [code]);

    // Choosing between two values keeps what is known about the chosen one.
    let two = both(&old, &after(&start(), 5, &[replace(id(1), "safe")]));
    let two = both(&two, &after(&old, 6, &[replace(id(1), "seen")]));
    assert_eq!(texts(&two, id(1)), ["safe", "seen"]);
    for (text, left) in [("safe", 1), ("seen", 2), ("typed", 2)] {
        let chosen = after(&two, 7, &[replace(id(1), text)]);
        assert_eq!(chosen.to_change().count(), left, "{text}");
    }
    // One text can be there twice, and only once as seen by a lost device.
    let twice = both(&old, &after(&start(), 8, &[replace(id(1), "seen")]));
    let twice = both(&twice, &after(&old, 9, &[replace(id(1), "seen")]));
    assert_eq!(texts(&twice, id(1)), ["seen", "seen"]);
    let chosen = after(&twice, 7, &[replace(id(1), "seen")]);
    assert_eq!(list(&chosen), [id(1), code]);
}

#[test]
fn labels_are_not_printed() {
    let shown = format!("{:?}", id(0xab));
    assert_eq!(shown, "ItemId { save: SaveLabel(hidden), index: 0 }");
    let labels = [0; 2].map(|_| SaveLabel::random().unwrap());
    assert!(labels[0] != labels[1]);
}

/// Everything that happened, written down apart from the code under test.
struct Done {
    save: SaveLabel,
    knew: BTreeSet<SaveLabel>,
    wrote: Vec<(ItemId, Vec<u8>)>,
    ended: Vec<ItemId>,
    linked: Vec<Link>,
    unlinked: Vec<Link>,
    /// Names that this save retired, knowingly.
    retired: Vec<String>,
}

type Found = BTreeSet<(ItemId, SaveLabel, Vec<u8>)>;

/// A value must be there exactly when nobody who knew it replaced or removed
/// it, and a link when nobody who knew it undid it.
fn expected(log: &[Done], known: &BTreeSet<SaveLabel>) -> (Found, BTreeSet<(Link, SaveLabel)>) {
    let happened: Vec<_> = log.iter().filter(|d| known.contains(&d.save)).collect();
    let (mut values, mut links) = (Found::new(), BTreeSet::new());
    for done in &happened {
        let later = || happened.iter().filter(|l| l.knew.contains(&done.save));
        for (item, payload) in &done.wrote {
            let over = later()
                .any(|l| l.ended.contains(item) || l.wrote.iter().any(|(other, _)| other == item));
            if !over {
                values.insert((*item, done.save, payload.clone()));
            }
        }
        for link in &done.linked {
            if !later().any(|l| l.unlinked.contains(link)) {
                links.insert((*link, done.save));
            }
        }
    }
    (values, links)
}

fn actual(state: &Contents) -> (Found, BTreeSet<(Link, SaveLabel)>) {
    let values = state.items.iter().flat_map(|(&item, values)| {
        let values = values.iter();
        values.map(move |(&save, v)| (item, save, v.payload.to_vec()))
    });
    let links = state.links.iter();
    let links = links.flat_map(|(&link, saves)| saves.iter().map(move |&save| (link, save)));
    (values.collect(), links.collect())
}

const NAMES: [&str; 26] = [
    "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q", "r", "s",
    "t", "u", "v", "w", "x", "y", "z",
];

/// A name that was retired stays so, and it never changes to another item.
fn check_names(before: &Contents, after: &Contents, log: &[Done]) {
    for done in log.iter().filter(|d| after.saves.contains(&d.save)) {
        for name in &done.retired {
            assert!(!matches!(named(after, name), Named::Item(_)), "{name}");
        }
    }
    for name in NAMES {
        match (named(before, name), named(after, name)) {
            (Named::Item(old), Named::Item(new)) => assert_eq!(old, new, "{name}"),
            (Named::Disputed, now) => assert_eq!(now, Named::Disputed, "{name}"),
            (Named::Unknown, _) => {}
            (_, now) => assert_ne!(now, Named::Unknown, "{name}"),
        }
    }
}

/// One random save, and a separate note of what it did.
fn random_save(random: &mut Random, device: &Contents) -> (Contents, Done) {
    let items: Vec<_> = device.items().collect();
    let (by, text) = (random.label(), format!("{:x}", random.next()));
    let mut done = Done {
        save: by,
        knew: device.saves.clone(),
        wrote: Vec::new(),
        ended: Vec::new(),
        linked: Vec::new(),
        unlinked: Vec::new(),
        retired: Vec::new(),
    };
    // Mostly changes to the same few items, so that devices disagree.
    let choice = if items.is_empty() {
        9
    } else {
        random.below(13)
    };
    let few = items.len().min(3);
    // The next two unused names, so that devices apart often pick the same one.
    let unused = |n: &&&str| named(device, n) == Named::Unknown;
    let word = match choice {
        8 => NAMES[random.below(NAMES.len())],
        _ => NAMES
            .iter()
            .filter(unused)
            .nth(random.below(2))
            .unwrap_or(&"a"),
    };
    let (one, two) = match few {
        0 | 1 => (id(0), id(0)),
        _ => {
            let at = random.below(few);
            let two = (at + 1 + random.below(few - 1)) % few;
            (items[at], items[two])
        }
    };
    let link = pair(one, two);
    let edit = match choice {
        0..=4 => {
            let item = items[random.below(few)];
            done.wrote.push((item, text.clone().into()));
            replace(item, &text)
        }
        5 => {
            let item = items[random.below(few)];
            done.ended.push(item);
            let touched = device.links.keys().copied();
            done.unlinked
                .extend(touched.filter(|(a, b)| *a == item || *b == item));
            let held = NAMES
                .iter()
                .filter(|n| named(device, n) == Named::Item(item));
            done.retired.extend(held.map(|&n| n.to_owned()));
            remove(item)
        }
        6 | 7 if named(device, word) == Named::Unknown => name(items[random.below(few)], word),
        8 if device
            .names
            .get(&full(word))
            .is_some_and(|given| given.values().any(|retired| !retired)) =>
        {
            done.retired.push(word.to_owned());
            retire(word)
        }
        10..=12 if few > 1 => match device.links.contains_key(&link) {
            true => {
                done.unlinked.push(link);
                Edit::Unlink(two, one)
            }
            false => {
                done.linked.push(link);
                Edit::Link(two, one)
            }
        },
        _ => {
            let new = ItemId { save: by, index: 0 };
            done.wrote.push((new, text.clone().into()));
            add(&text)
        }
    };
    (save(device, by, &[edit]).unwrap(), done)
}

/// Four devices save offline and exchange copies through a server that hands
/// out any copy it ever had. Now and then a device is put back to an earlier
/// state and goes on from there, as a phone restored from a backup would.
#[test]
fn nothing_is_lost_or_brought_back_in_a_thousand_random_histories() {
    let key = ChamberKey::for_test(1);
    let (mut saves, mut restores, mut conflicts, mut stale) = (0, 0, 0, 0);
    let (mut disputes, mut links, mut asleep) = (0, 0, 0);
    for seed in 0..1000 {
        let mut random = Random(seed);
        let mut log = Vec::new();
        // A family that already shares a few items.
        let mut shared = Contents::default();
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
                    links += done.linked.len();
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
                    let next = both(&device, copy);
                    let new = |id: &ItemId| device.values(*id).count() < 2;
                    conflicts += next.conflicts().filter(new).count();
                    check_names(copy, &next, &log);
                    let open = |n: &&&str| named(&next, n) == Named::Disputed;
                    let was = |n: &&&str| named(&device, n) != Named::Disputed;
                    disputes += NAMES.iter().filter(open).filter(was).count();
                    assert!(next.includes(&device) && next.includes(copy));
                    if device.includes(copy) {
                        assert!(next == device, "an old copy changed something");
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
            assert_storable(&state.clone().into(), &key);
            assert!(actual(state) == expected(&log, &state.saves), "seed {seed}");
            for (a, b) in state.links() {
                assert!(state.values(a).count() > 0 && state.values(b).count() > 0);
            }
            asleep += state.links.len() - state.links().count();
            past[at].push(state.clone());
        }

        // Everyone meets, in every direction: all must end up the same.
        let all: Vec<_> = devices.iter().chain(&server).cloned().collect();
        let join = |order: Vec<&Contents>| {
            let start = Contents::default();
            order.into_iter().fold(start, |sum, next| both(&sum, next))
        };
        let forward = join(all.iter().collect());
        assert!(forward == join(all.iter().rev().collect()), "seed {seed}");
        assert!(both(&forward, &forward) == forward);
        let [a, b, c] = [0; 3].map(|_| &all[random.below(all.len())]);
        let grouped = both(a, &both(b, c));
        assert!(both(&both(a, b), c) == grouped, "seed {seed}");
        assert!(both(a, b) == both(b, a), "seed {seed}");
    }
    println!(
        "{saves} saves, {restores} restores, {stale} old copies, {conflicts} conflicts, \
         {disputes} disputed names, {links} links, {asleep} sleeping links seen"
    );
    assert!(saves > 20_000 && restores > 4_000 && conflicts > 500 && stale > 2_000);
    assert!(disputes > 300 && links > 2_000 && asleep > 100);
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
    let all = laptop.combine(&phone);
    assert_eq!(all.values, [(1, "before the restore")], "silently lost");

    // The same story with random labels keeps both.
    let backup = Contents::default();
    let laptop = after(&backup, 1, &[add("before")]);
    let phone = after(&backup, 2, &[add("after")]);
    assert_eq!(both(&laptop, &phone).items().count(), 2);
}
