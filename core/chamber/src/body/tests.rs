// SPDX-License-Identifier: GPL-3.0-only
//! Damage, and well-formed bytes that no device could have saved.

use super::*;
use crate::contents::MAX_ITEMS;
use crate::testing::{Random, id, item, label};

const KEY: KeyLabel = [0xa1; 16];

fn lock(byte: u8) -> Lock {
    Lock([byte; 88])
}

fn ended(label: u8, lost: bool) -> Ended {
    let key = EndedKey {
        lock: lock(label),
        lost,
    };
    BTreeMap::from([([label; 16], key)])
}

fn value(kind: RecordKind, text: &str, exposed: bool) -> Value {
    Value {
        kind,
        payload: text.as_bytes().to_vec().into(),
        exposed,
    }
}

/// One of everything, and two of what can differ.
fn sample() -> (Ended, Body) {
    let first = [
        (label(1), value(RecordKind::Password, "synthetic", true)),
        (label(3), value(RecordKind::Password, "", false)),
    ];
    let second = [(label(2), value(RecordKind::CustomRecord, "x", false))];
    let other = Other {
        lock: lock(0xb2),
        ended: ended(0xb1, false),
    };
    let contents = Contents {
        saves: BTreeSet::from([1, 2, 3].map(label)),
        items: BTreeMap::from([(id(1), first.into()), (item(2, 7), second.into())]),
        links: BTreeMap::from([((id(1), item(2, 7)), BTreeSet::from([label(3)]))]),
        names: BTreeMap::from([
            (
                "vault://home/a".into(),
                BTreeMap::from([(id(1), false), (id(9), true)]),
            ),
            (
                "vault://home/b".into(),
                BTreeMap::from([(item(2, 7), false)]),
            ),
        ]),
    };
    let entry = |count, gone, at, key, name| Entry {
        count,
        gone,
        at,
        key: [key; 16],
        name: DeviceName::new(name).unwrap(),
    };
    let devices = Roster(BTreeMap::from([
        ([4; 16], entry(5, false, 6, 0xa1, "laptop")),
        ([5; 16], entry(0, true, 7, 0xa0, "phone")),
    ]));
    let body = Body {
        contents,
        devices,
        asking: true,
        others: BTreeMap::from([([0xb2; 16], other)]),
    };
    (ended(0xa0, true), body)
}

fn encoded() -> Zeroizing<Vec<u8>> {
    let (ended, body) = sample();
    body.encode(&KEY, &ended).unwrap()
}

/// Fixed bytes. A failure here means stored chambers would stop opening.
#[test]
fn encoding_is_stable() {
    let n = |number: u8| [0, 0, 0, 0, 0, 0, 0, number];
    let l = |label: u8| [label; 16];
    let k = |lock: u8| [lock; 88];
    let mut expected = Vec::new();
    let mut add = |parts: &[&[u8]]| parts.iter().for_each(|p| expected.extend_from_slice(p));
    // Ended keys, the open question, and the other current key with its own.
    add(&[&n(1), &l(0xa0), &k(0xa0), &n(1), &n(1)]);
    add(&[&n(1), &l(0xb2), &k(0xb2)]);
    add(&[&n(1), &l(0xb1), &k(0xb1), &n(0)]);
    add(&[&n(3), &l(1), &l(2), &l(3)]);
    add(&[&n(2), &l(1), &n(0), &n(2)]);
    add(&[&l(1), &n(1), &n(1), &n(9), b"synthetic"]);
    add(&[&l(3), &n(1), &n(0), &n(0)]);
    add(&[&l(2), &n(7), &n(1), &l(2), &n(24), &n(0), &n(1), b"x"]);
    add(&[&n(1), &l(1), &n(0), &l(2), &n(7), &n(1), &l(3)]);
    add(&[&n(2), &n(14), b"vault://home/a"]);
    add(&[&n(2), &l(1), &n(0), &n(0), &l(9), &n(0), &n(1)]);
    add(&[&n(14), b"vault://home/b", &n(1), &l(2), &n(7), &n(0)]);
    add(&[
        &n(2),
        &l(4),
        &n(5),
        &n(0),
        &n(6),
        &l(0xa1),
        &n(6),
        b"laptop",
    ]);
    add(&[&l(5), &n(0), &n(1), &n(7), &l(0xa0), &n(5), b"phone"]);
    assert!(*encoded() == expected);
    assert!(Body::decode(&expected, &KEY) == Ok(sample()));
}

#[test]
fn kind_codes_are_one_to_twenty_four_in_order() {
    let codes: Vec<u64> = RecordKind::ALL.into_iter().map(code).collect();
    assert_eq!(codes, (1..=24).collect::<Vec<_>>());
}

/// Neither written nor read. Where the types already prevent a state, the
/// bytes for it are tried in `lists_have_one_order`.
#[test]
fn states_that_cannot_exist_are_refused() {
    type Change = fn(&mut Ended, &mut Body);
    let changes: [(&str, Change); 19] = [
        ("an item without a value", |_, b| {
            b.contents.items.insert(id(5), BTreeMap::new());
        }),
        ("a value from an unknown save", |_, b| {
            b.contents.saves.remove(&label(1));
        }),
        ("a link from an unknown save", |_, b| {
            let saves = b.contents.links.values_mut().next().unwrap();
            saves.insert(label(8));
        }),
        ("a link without a save", |_, b| {
            b.contents.links.values_mut().for_each(BTreeSet::clear);
        }),
        ("a link in the wrong order", |_, b| {
            let saves = BTreeSet::from([label(1)]);
            b.contents.links.insert((id(9), id(1)), saves);
        }),
        ("a link to itself", |_, b| {
            let saves = BTreeSet::from([label(1)]);
            b.contents.links.insert((id(1), id(1)), saves);
        }),
        ("a malformed name", |_, b| {
            let given = BTreeMap::from([(id(1), false)]);
            b.contents.names.insert("vault://Home/a".into(), given);
        }),
        ("a name for nothing", |_, b| {
            let nothing = BTreeMap::new();
            b.contents.names.insert("vault://home/c".into(), nothing);
        }),
        ("an oversized payload", |_, b| {
            let values = b.contents.items.get_mut(&id(1)).unwrap();
            let payload = &mut values.get_mut(&label(1)).unwrap().payload;
            *payload = vec![0; MAX_PAYLOAD + 1].into();
        }),
        ("a key that ends itself", |e, _| {
            e.extend(ended(0xa1, false));
        }),
        ("a key that ends the other current key", |e, _| {
            e.extend(ended(0xb2, true));
        }),
        ("another current key that ends this one", |_, b| {
            let other = b.others.values_mut().next().unwrap();
            other.ended.extend(ended(0xa1, false));
        }),
        ("another current key that ends itself", |_, b| {
            let other = b.others.values_mut().next().unwrap();
            other.ended.extend(ended(0xb2, false));
        }),
        ("another current key that ends a third", |_, b| {
            let third = Other {
                lock: lock(0xb1),
                ended: Ended::new(),
            };
            b.others.insert([0xb1; 16], third);
        }),
        ("this key as another one", |_, b| {
            let same = Other {
                lock: lock(0xa1),
                ended: Ended::new(),
            };
            b.others.insert(KEY, same);
        }),
        ("too many items", |_, b| {
            let values = b.contents.items[&item(2, 7)].clone();
            let many =
                (0..crate::contents::MAX_RECORDS as u32).map(|n| (item(4, n), values.clone()));
            b.contents.items.extend(many);
        }),
        ("too many saves", |_, b| {
            let many = (0..MAX_ITEMS as u128).map(|n| SaveLabel(n.to_be_bytes()));
            b.contents.saves.extend(many);
        }),
        ("too many devices", |_, b| {
            let entry = b.devices.0[&[4; 16]].clone();
            let many = (0..=MAX_ITEMS as u128).map(|n| (n.to_be_bytes(), entry.clone()));
            b.devices.0.extend(many);
        }),
        ("more than fits", |_, b| {
            let full = value(RecordKind::SecureNote, &"x".repeat(MAX_PAYLOAD), false);
            let many = (0..1024).map(|n| (item(4, n), BTreeMap::from([(label(1), full.clone())])));
            b.contents.items.extend(many);
        }),
    ];
    for (name, change) in changes {
        let (mut ended, mut body) = sample();
        change(&mut ended, &mut body);
        let refused = body.encode(&KEY, &ended);
        assert_eq!(refused.err(), Some(InvalidBody), "{name}");
        // The same as somebody with the key could write it.
        let mut bytes = Vec::new();
        body.write(&ended, &mut |part| bytes.extend_from_slice(part));
        let read = Body::decode(&bytes, &KEY);
        assert_eq!(read.is_err(), name != "more than fits", "{name}");
    }
    let (ended, mut body) = sample();
    body.contents
        .links
        .insert((id(1), id(9)), BTreeSet::from([label(1)]));
    let sleeping = body.encode(&KEY, &ended);
    assert!(sleeping.is_ok(), "a link to a removed item is possible");
}

/// Entries swapped or repeated, a yes-or-no that is neither, and numbers that
/// are out of range.
#[test]
fn lists_have_one_order_and_numbers_one_meaning() {
    let good = encoded();
    let find = |part: &[u8]| good.windows(part.len()).position(|w| w == part).unwrap();
    let mut lists = 0;
    // Equal lengths, so that two neighbors can be exchanged in place.
    let saves = find(&[label(1).0, label(2).0].concat());
    let given = find(&[&id(9).save.0[..], &[0; 8], &[0, 0, 0, 0, 0, 0, 0, 1]].concat()) - 32;
    for (at, size) in [(saves, 16), (saves + 16, 16), (given, 32)] {
        let mut swapped = good.to_vec();
        swapped[at..at + 2 * size].rotate_left(size);
        assert!(Body::decode(&swapped, &KEY).is_err());
        let mut repeated = good.to_vec();
        repeated.copy_within(at..at + size, at + size);
        assert!(Body::decode(&repeated, &KEY).is_err());
        lists += 1;
    }
    assert_eq!(lists, 3);

    let text = find(b"synthetic");
    // The second item's name: its label, then this number.
    let number = [&label(2).0[..], &7_u64.to_be_bytes()].concat();
    let index = find(&number) + 16;
    assert_eq!(good[index..index + 8], 7_u64.to_be_bytes());
    for (at, wrong) in [
        (8 + 16 + 88, 2),          // whether the ended key was lost
        (8 + 16 + 88 + 8, 2),      // whether a question is open
        (text - 16, 2),            // whether the value is exposed
        (text - 24, 0),            // a kind that does not exist
        (text - 24, 25),           // and another
        (index, 1 << 32),          // an item number that is too large
        (0, u64::MAX),             // a count without an end
        (find(b"laptop") - 40, 2), // whether a device is off the list
        (find(b"laptop") - 8, 0),  // a device without a name
    ] {
        let mut bad = good.to_vec();
        bad[at..at + 8].copy_from_slice(&u64::to_be_bytes(wrong));
        assert!(Body::decode(&bad, &KEY).is_err(), "{wrong} at {at}");
    }
}

#[test]
fn truncated_and_extended_bytes_are_refused() {
    let good = encoded();
    for length in 0..good.len() {
        assert!(Body::decode(&good[..length], &KEY).is_err());
    }
    assert!(Body::decode(&[&good[..], &[0]].concat(), &KEY).is_err());
    assert!(Body::decode(&[0xff; 64], &KEY).is_err());
    assert!(Body::decode(&good, &[0xa0; 16]).is_err(), "another key");
}

/// Changed bytes either fail or mean exactly what they say: no panic, and no
/// second encoding of the same state.
#[test]
fn changed_bytes_never_panic_or_alias_another_encoding() {
    let good = encoded();
    let mut random = Random(1);
    let mut accepted = 0;
    for _ in 0..200_000 {
        let mut bytes = good.to_vec();
        for _ in 0..1 + random.below(4) {
            let at = random.below(bytes.len());
            match random.below(4) {
                0 => bytes[at] = random.next() as u8,
                1 => bytes[at] ^= 1 << random.below(8),
                2 => bytes.truncate(at + 1),
                _ => bytes.insert(at, random.next() as u8),
            }
        }
        if let Ok((ended, body)) = Body::decode(&bytes, &KEY) {
            accepted += 1;
            assert!(*body.encode(&KEY, &ended).unwrap() == bytes);
        }
    }
    println!("{accepted} changed states were still possible ones");
    assert!(accepted > 1_000, "such as changed payloads and locks");
}

/// A name could otherwise rewrite what a person sees.
#[test]
fn a_device_name_that_hides_something_is_refused() {
    let good = encoded();
    let at = good.windows(6).position(|w| w == b"laptop").unwrap();
    for bad in [
        b"lap\ntp",
        b"\x1b[2Jxx",
        b" lapto",
        b"\xff\xfeabcd",
        b"ab\xe2\x80\xaed",
    ] {
        let mut bytes = good.to_vec();
        bytes[at..at + 6].copy_from_slice(bad);
        assert!(Body::decode(&bytes, &KEY).is_err(), "{bad:?}");
    }
    let mut bytes = good.to_vec();
    bytes[at..at + 6].copy_from_slice(b"tablet");
    assert!(Body::decode(&bytes, &KEY).is_ok());
}
