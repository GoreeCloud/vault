// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::collections::BTreeSet;

const SITE: &str = "id.example.org";

fn card(keeper: Keeper, device: &str, id: u8) -> Card {
    Card {
        id: vec![id; 32],
        address: SITE.into(),
        account: "ada".into(),
        user: vec![7; 16],
        ..Card::new(keeper, device, 1_000 + u64::from(id))
    }
}

fn back(card: &Card) -> Option<Found> {
    let bytes = card.record().ok()?.to_bytes();
    Card::read(RecordKind::CustomRecord, &Record::from_bytes(&bytes).ok()?)
}

fn is(found: Option<Found>, card: &Card) -> bool {
    matches!(found, Some(Found::Card(other)) if *other == *card)
}

fn field(label: &str, text: &str) -> Field {
    Field {
        label: label.into(),
        text: String::from(text).into(),
        secret: false,
    }
}

/// A card with one field changed, or taken out.
fn changed(label: &str, text: Option<&str>) -> Option<Found> {
    let record = card(Keeper::Device, "Phone", 1).record().ok().unwrap();
    let mut fields = record.fields().to_vec();
    fields.retain(|field| field.label != label);
    fields.extend(text.map(|text| field(label, text)));
    let record = Record::new("Phone", fields, 5).ok().unwrap();
    Card::read(RecordKind::CustomRecord, &record)
}

#[test]
fn a_card_comes_back_as_it_was_stored() {
    for keeper in Keeper::ALL {
        let mut card = card(keeper, "Android Phone", 3);
        assert!(is(back(&card), &card));
        card.used = Some(9);
        card.aside = Some(0);
        card.name = "Größe".into();
        assert!(is(back(&card), &card));
    }
    // A security key that a person wrote down has no numbers.
    let mut by_hand = Card::new(Keeper::SecurityKey, "", 1);
    by_hand.name = "Blue key".into();
    by_hand.address = SITE.into();
    assert!(is(back(&by_hand), &by_hand));
    by_hand.keeper = Keeper::Device;
    assert!(by_hand.record().is_err());
}

/// The same fields are written out in docs/MANY-PASSKEYS.md.
#[test]
fn the_fields_are_those_of_the_document() {
    let mut card = card(Keeper::Device, "Phone", 1);
    (card.used, card.aside) = (Some(1), Some(2));
    let record = card.record().ok().unwrap();
    let document = include_str!("../../../../docs/MANY-PASSKEYS.md");
    for field in record.fields() {
        assert!(!field.secret);
        let row = format!("| `{}` |", field.label);
        assert!(document.contains(&row), "{row}");
    }
    for keeper in Keeper::ALL {
        assert!(document.contains(&format!("`{}`", keeper.word())));
    }
}

#[test]
fn what_is_no_card_or_no_clear_one() {
    let record = card(Keeper::Vault, "Phone", 1).record().ok().unwrap();
    assert!(Card::read(RecordKind::SecureNote, &record).is_none());
    assert!(changed(PASSKEY, None).is_none());
    assert!(is(changed("", None), &{
        let mut card = card(Keeper::Device, "Phone", 1);
        card.changed = 5;
        card
    }));
    for (label, text) in [
        (PASSKEY, Some("cloud")),
        (ID, None),
        (ID, Some("0")),
        (ID, Some("abc")),
        (ID, Some("0G")),
        (ID, Some("AB")),
        (USER, None),
        (ADDRESS, None),
        (ADDRESS, Some("a\nb")),
        (MADE, Some("yesterday")),
        (MADE, Some("+5")),
        (USED, Some("05")),
        (ASIDE, Some("-1")),
        (USER, Some(&"00".repeat(MAX_USER + 1))),
        (ID, Some(&"00".repeat(MAX_ID + 1))),
        (DEVICE, Some(&"x".repeat(MAX_LINE + 1))),
    ] {
        let found = changed(label, text);
        assert!(matches!(found, Some(Found::Unclear)), "{label} {text:?}");
    }
    assert!(matches!(
        changed(ID, Some(&"00".repeat(MAX_ID))),
        Some(Found::Card(_))
    ));
}

#[test]
fn what_a_later_version_added_stays() {
    let Some(Found::Card(mut card)) = changed("color", Some("blue")) else {
        panic!("it is a card");
    };
    card.name = "Another name".into();
    let record = card.record().ok().unwrap();
    assert!(
        record
            .fields()
            .iter()
            .any(|f| f.label == "color" && f.text.as_str() == "blue")
    );
}

#[test]
fn two_devices_wrote_on_one_card() {
    let one = |name: &str, changed, used, aside| {
        let mut card = card(Keeper::Vault, "Phone", 1);
        card.name = name.into();
        (card.changed, card.used, card.aside) = (changed, used, aside);
        Found::Card(Box::new(card))
    };
    let both = |a: &Found, b: &Found| {
        let found = Card::together(vec![a.clone(), b.clone()]);
        assert!(found == Card::together(vec![b.clone(), a.clone()]));
        found
    };
    let (old, new) = (
        one("Old", 5, Some(90), Some(1)),
        one("New", 6, Some(40), None),
    );
    assert!(both(&old, &new) == one("New", 6, Some(90), None));
    let gone = one("Gone", 7, None, Some(3));
    assert!(both(&old, &gone) == one("Gone", 7, Some(90), Some(3)));
    assert!(both(&one("A", 5, None, None), &one("B", 5, None, None)) == one("B", 5, None, None));
    // Two passkeys in the place of one. Nobody guesses which is right.
    let other = Found::Card(Box::new(card(Keeper::Vault, "Phone", 2)));
    assert!(both(&old, &other) == Found::Unclear);
    assert!(both(&old, &Found::Unclear) == Found::Unclear);
    assert!(Card::together(Vec::new()) == Found::Unclear);
}

fn six() -> Vec<Card> {
    let mut cards = vec![
        card(Keeper::Device, "Android Phone", 1),
        card(Keeper::Device, "Android Tablet", 2),
        card(Keeper::Vault, "Linux Desktop", 3),
        card(Keeper::Vault, "", 4),
        card(Keeper::SecurityKey, "", 5),
        card(Keeper::Vault, "Windows Laptop", 6),
    ];
    cards[5].aside = Some(1);
    cards
}

#[test]
fn the_right_one_comes_first() {
    let cards = six();
    let cards: Vec<_> = cards.iter().collect();
    let keys = |ids: &[u8]| ids.iter().map(|id| vec![*id; 32]).collect::<BTreeSet<_>>();
    let any = Asked {
        address: SITE,
        wanted: &[],
    };
    let phone = keys(&[1, 3, 4, 6]);
    let here = Here {
        name: "Android Phone",
        keys: &phone,
    };
    let choice = choose(&cards, any, here);
    assert_eq!(choice.ready, [0, 3, 2]);
    assert_eq!((choice.security_keys, choice.away), (vec![4], vec![1]));
    let desktop = keys(&[3, 4]);
    let here_too = Here {
        name: "Linux Desktop",
        keys: &desktop,
    };
    assert_eq!(choose(&cards, any, here_too).ready, [2, 3]);
    // The website wants one of these.
    let wanted = [vec![2; 32], vec![4; 32]];
    let some = Asked {
        address: SITE,
        wanted: &wanted,
    };
    let choice = choose(&cards, some, here);
    assert_eq!((choice.ready, choice.away), (vec![3], vec![1]));
    assert!(choice.security_keys.is_empty());
    let other = Asked {
        address: "example.org",
        wanted: &[],
    };
    assert_eq!(choose(&cards, other, here), Choice::default());
    // Vault keeps it, but the key is not here.
    let none = Here {
        name: "",
        keys: &BTreeSet::new(),
    };
    let choice = choose(&cards, any, none);
    assert!(choice.ready.is_empty());
    assert_eq!(cards[2].reach(none), Reach::NotArrived);
    assert_eq!(cards[0].reach(none), Reach::OtherDevice);
    assert_eq!(cards[5].reach(here), Reach::Aside);
}

#[test]
fn the_last_used_one_comes_before_the_others() {
    let mut cards = [card(Keeper::Vault, "", 1), card(Keeper::Vault, "", 2)];
    let keys: BTreeSet<_> = cards.iter().map(|card| card.id.clone()).collect();
    let here = Here {
        name: "Phone",
        keys: &keys,
    };
    let any = Asked {
        address: SITE,
        wanted: &[],
    };
    let ready = |cards: &[Card; 2]| choose(&cards.each_ref(), any, here).ready;
    assert_eq!(ready(&cards), [1, 0]);
    cards[0].used = Some(1);
    assert_eq!(ready(&cards), [0, 1]);
}

#[test]
fn one_that_belongs_to_this_device_comes_before_a_newer_one_in_the_vault() {
    let mut cards = [card(Keeper::Device, "", 1), card(Keeper::Vault, "Phone", 2)];
    cards[1].used = Some(9);
    let keys: BTreeSet<_> = cards.iter().map(|card| card.id.clone()).collect();
    let here = Here {
        name: "Phone",
        keys: &keys,
    };
    let any = Asked {
        address: SITE,
        wanted: &[],
    };
    assert_eq!(choose(&cards.each_ref(), any, here).ready, [0, 1]);
}

#[test]
fn a_security_key_without_a_number_is_offered_too() {
    let mut key = card(Keeper::SecurityKey, "", 1);
    key.id.clear();
    let wanted = [vec![9; 32]];
    let asked = Asked {
        address: SITE,
        wanted: &wanted,
    };
    let here = Here {
        name: "",
        keys: &BTreeSet::new(),
    };
    assert_eq!(choose(&[&key], asked, here).security_keys, [0]);
}

fn login<'a>(user: &'a str, site: &'a str, cards: &[&'a Card]) -> Login<'a> {
    Login {
        user,
        site,
        cards: cards.to_vec(),
    }
}

#[test]
fn a_new_passkey_finds_its_login() {
    let new = card(Keeper::Device, "Tablet", 9);
    let first = card(Keeper::Device, "Phone", 1);
    let mut stranger = card(Keeper::Device, "Phone", 2);
    stranger.user = vec![8; 16];
    let logins = [
        login("bob", "https://id.example.org/login?a=b", &[]),
        login("Ada ", "ID.example.org:8443", &[]),
        login("other name", "", &[&first]),
        login("ada", "id.example.org", &[&stranger]),
        login("ada", "example.net", &[]),
        login("ada", "notid.example.org.example.net", &[]),
        login("", "www.id.example.org", &[]),
        login("ada", "https://id.example.org@example.net/", &[]),
        login("ada", "example.org", &[]),
        login("ada", "myid.example.org", &[]),
    ];
    let expected = [
        (2, Fit::Account),
        (1, Fit::Name),
        (6, Fit::Name),
        (3, Fit::Website),
        (0, Fit::Website),
    ];
    assert_eq!(homes(&logins, &new), expected);
    assert!(homes(&[], &new).is_empty());
}

#[test]
fn one_account_that_was_stored_twice() {
    let first = card(Keeper::Device, "Phone", 1);
    let second = card(Keeper::Device, "Tablet", 2);
    let mut stranger = card(Keeper::Device, "Phone", 3);
    stranger.user = vec![8; 16];
    let same = |a: &Login, b: &Login| {
        assert_eq!(same_account(a, b), same_account(b, a));
        same_account(a, b)
    };
    let one = login("ada", "https://www.id.example.org/a", &[&first]);
    assert!(same(&one, &login("Ada", "id.example.org", &[&second])));
    assert!(same(&one, &login("ada", "id.example.org", &[])));
    assert!(!same(&one, &login("ada", "id.example.org", &[&stranger])));
    assert!(!same(&one, &login("bob", "id.example.org", &[])));
    assert!(!same(&one, &login("ada", "example.org", &[])));
    assert!(!same(
        &login("", "a.example", &[]),
        &login("", "a.example", &[])
    ));
    assert!(!same(&login("ada", "", &[]), &login("ada", " ", &[])));
}
