// SPDX-License-Identifier: GPL-3.0-only
//! Items of every kind, folders, favorites, hidden items, searching and the
//! generator, as a person uses them on a phone. Made-up data only.

use goreecloud_vault_app::folder::{Counter, Folder};
use goreecloud_vault_app::vault::{
    Ask, Boot, Clock, Device, Effect, LookAt, Own, Page, Place, Recipe, Row, Secret, Tone, Vault,
    View,
};
use goreecloud_vault_catalog::{ChamberId, RecordKind};
use goreecloud_vault_chamber::live::LiveChamber;
use goreecloud_vault_chamber::unlock::{Passphrase, Unlock};
use goreecloud_vault_passwords::{Entry, Kinds};
use goreecloud_vault_records::Record;
use goreecloud_vault_records::kinds::Kind;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

const PHRASE: &str = "made-up words for a test";
/// Noon in UTC on December 23, 2026.
const NOON: u64 = 1_798_027_200;
/// Made up. The kind of number that shops use for tests.
const CARD: &str = "4111 1111 1111 1111";

struct Phone {
    path: PathBuf,
    vault: Option<Vault>,
}

impl Drop for Phone {
    fn drop(&mut self) {
        self.vault = None;
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn secret(text: &str) -> Secret {
    Secret::new(text.to_owned())
}

impl Phone {
    fn ready() -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let name = format!("vault-items-test-{}-{number}", std::process::id());
        let mut phone = Self {
            path: std::env::temp_dir().join(name),
            vault: None,
        };
        phone.start();
        phone.ask(Ask::Choose(secret(PHRASE)));
        let groups: Vec<_> = phone.view().groups.iter().map(|g| g.to_string()).collect();
        phone.ask(Ask::WroteItDown);
        phone.ask(Ask::Confirm(secret(&groups.join("-"))));
        phone.open();
        phone
    }

    fn start(&mut self) {
        self.vault = None;
        let clock: Clock = Arc::new(|| NOON);
        let vault = Vault::new(Folder::open(&self.path).unwrap(), clock, Device::Phone);
        let up = Arc::new(|| 100);
        self.vault = Some(vault.with_finger(Boot { count: 1, up }));
    }

    fn open(&mut self) {
        self.ask(Ask::Unlock(secret(PHRASE), false));
        assert_eq!(self.view().place, Place::Open, "{:?}", self.view().note);
    }

    fn ask(&mut self, ask: Ask) -> Effect {
        self.vault.as_mut().unwrap().handle(ask)
    }

    fn view(&self) -> &View {
        self.vault.as_ref().unwrap().view()
    }

    fn said(&self) -> &str {
        &self.view().note.text
    }

    fn names(&self) -> Vec<&str> {
        self.view().rows.iter().map(|row| &*row.name).collect()
    }

    fn row(&self, name: &str) -> &Row {
        let hidden = self.view().hidden.iter().flatten();
        let mut rows = self.view().rows.iter().chain(hidden);
        rows.find(|row| row.name == name).expect(name)
    }

    fn pick(&mut self, name: &str) {
        self.ask(Ask::Pick(self.row(name).id));
    }

    fn login(&mut self, name: &str) {
        self.ask(Ask::New(Kind::Password));
        self.ask(Ask::Save(
            [name, "me", "site.example", ""].map(String::from),
        ));
        assert_eq!(self.said(), "Saved.");
    }

    fn item(&mut self, kind: Kind, name: &str, parts: &[(&str, &str)]) {
        self.ask(Ask::New(kind));
        self.save(name, parts);
    }

    fn save(&mut self, name: &str, parts: &[(&str, &str)]) {
        let parts = parts
            .iter()
            .map(|(label, text)| ((*label).into(), secret(text)));
        self.ask(Ask::SaveItem(name.into(), parts.collect()));
    }

    fn search(&mut self, text: &str) -> Vec<String> {
        self.ask(Ask::Search(text.into()));
        let found = self.names().into_iter().map(String::from).collect();
        self.ask(Ask::Search(String::new()));
        found
    }

    fn folder(&self, name: &str) -> u32 {
        let mut folders = self.view().folders.iter();
        folders.find(|(_, other)| other == name).expect(name).0
    }

    /// The vault as another program finds it.
    fn behind(&mut self, act: impl FnOnce(&mut LiveChamber<Counter>)) {
        self.vault = None;
        let folder = Folder::open(&self.path).unwrap();
        let phrase = Passphrase::new(PHRASE).unwrap();
        let unlock = Unlock::Passphrase(&phrase);
        let chamber = ChamberId::new(1).unwrap();
        act(&mut LiveChamber::open(&folder.chamber(), &unlock, folder.counter(), chamber).unwrap());
        drop(folder);
        self.start();
        self.open();
    }
}

const EXPORT: &str = include_str!("../../../core/moving/tests/files/bitwarden.json");

impl Phone {
    fn look_into(&mut self, file: &str) {
        let file = std::io::Cursor::new(file.as_bytes().to_vec());
        self.ask(Ask::LookInto(Box::new(file)));
    }

    /// The titles of what is good to know, and whether there is a file at all.
    fn found(&self) -> (usize, usize, Vec<&str>) {
        let found = self.view().found.as_ref().expect("something was found");
        let notes = found.notes.iter().map(|note| &*note.title).collect();
        (found.all, found.new, notes)
    }
}

fn copied(effect: Effect) -> String {
    match effect {
        Effect::Copy(text, _) => text.to_string(),
        _ => panic!("nothing was copied"),
    }
}

#[test]
fn a_card_is_made_shown_changed_and_removed() {
    let mut phone = Phone::ready();
    phone.ask(Ask::New(Kind::Card));
    assert_eq!(phone.view().form_kind, Some(Kind::Card));
    assert!(phone.view().covered_when_left(), "a number is typed there");
    let labels: Vec<_> = phone.view().blanks.iter().map(|b| &*b.label).collect();
    assert_eq!(&labels[..4], ["holder", "number", "expires", "code"]);
    phone.save(
        "Family card",
        &[
            ("holder", "Ada Example"),
            ("number", CARD),
            ("expires", "2027-02"),
            ("made-up", "x"),
        ],
    );
    assert_eq!(
        (phone.view().note.tone, phone.said()),
        (Tone::Good, "Saved.")
    );
    let row = phone.row("Family card");
    assert_eq!(
        (&*row.user, row.kind, row.soon),
        ("Ends with 1111", Some(Kind::Card), true)
    );

    let (id, picked) = phone.view().picked.clone().unwrap();
    assert!(!picked.readable, "it is no password");
    let parts: Vec<_> = picked
        .parts
        .iter()
        .map(|p| (&*p.name, p.text.as_deref(), p.ending.as_deref()))
        .collect();
    assert_eq!(
        parts,
        [
            ("Name on the card", Some("Ada Example"), None),
            ("Card number", None, Some("1111")),
            ("Valid until", Some("2027-02"), None),
        ],
        "a field that the form does not have is not stored"
    );
    phone.ask(Ask::ShowPart(Some("number".into())));
    let part = phone.view().part.as_ref().unwrap();
    assert_eq!((&*part.0, &**part.1), ("number", CARD));
    phone.ask(Ask::ShowPart(None));
    assert!(phone.view().part.is_none());
    assert_eq!(copied(phone.ask(Ask::CopyPart("number".into()))), CARD);
    assert_eq!(
        copied(phone.ask(Ask::CopyFrom(id))),
        CARD,
        "the field that it is for"
    );
    assert!(phone.said().starts_with("Card number copied."));

    phone.ask(Ask::Edit(true));
    let number = phone.view().blanks.iter().find(|b| b.label == "number");
    assert_eq!(&**number.unwrap().text, CARD);
    phone.save("Family card", &[("number", "4111 1111 1111 1112")]);
    assert_eq!(
        phone.said(),
        "Saved. Look again: \u{201c}Card number\u{201d} has a digit that is wrong, missing or too many."
    );
    assert_eq!(phone.view().total, 1);
    phone.ask(Ask::Remove);
    phone.ask(Ask::Remove);
    assert_eq!((phone.view().total, phone.said()), (0, "Removed."));
}

#[test]
fn every_kind_can_be_made_and_read_again() {
    let mut phone = Phone::ready();
    for kind in Kind::ALL.into_iter().filter(|kind| *kind != Kind::Password) {
        phone.ask(Ask::New(kind));
        let labels: Vec<_> = phone
            .view()
            .blanks
            .iter()
            .map(|b| b.label.clone())
            .collect();
        let parts: Vec<_> = labels
            .iter()
            .map(|label| (&**label, "made up 2026"))
            .collect();
        let name = kind.facts().name;
        phone.save(name, &parts);
        assert!(
            phone.said().starts_with("Saved."),
            "{name}: {}",
            phone.said()
        );
        assert_eq!(phone.row(name).kind, Some(kind), "{name}");
        let (_, picked) = phone.view().picked.as_ref().unwrap();
        for part in &picked.parts {
            let secret = kind.part(&part.label).unwrap().secret;
            assert_eq!(part.text.is_none(), secret, "{name}: {}", part.label);
        }
    }
    assert_eq!(phone.view().total, 20);
    phone.ask(Ask::Lock);
    phone.open();
    assert_eq!(phone.view().total, 20);
}

#[test]
fn a_new_ssh_key_is_made_by_vault() {
    let mut phone = Phone::ready();
    phone.item(Kind::SshKey, "Shop server", &[("used", "shop.example")]);
    phone.ask(Ask::ShowPart(Some("private".into())));
    let private = &phone.view().part.as_ref().unwrap().1;
    assert!(private.starts_with("-----BEGIN OPENSSH PRIVATE KEY-----"));
    let public = copied(phone.ask(Ask::CopyPart("public".into())));
    assert!(public.starts_with("ssh-ed25519 ") && public.ends_with(" Shop server"));
}

#[test]
fn a_form_that_is_not_right_stores_nothing_and_keeps_what_was_typed() {
    let mut phone = Phone::ready();
    phone.item(Kind::Bank, "  ", &[]);
    assert_eq!(
        (phone.said(), phone.view().total),
        ("Give it a name first.", 0)
    );
    phone.save("Joint account", &[("bank", "Made\u{200b}up")]);
    assert_eq!(
        phone.said(),
        "\u{201c}Bank\u{201d} has a character that nobody can see. Remove it."
    );
    assert_eq!(phone.view().page, Page::Edit);
    phone.save("Joint account", &[("bank", "Made up")]);
    assert_eq!((phone.said(), phone.view().total), ("Saved.", 1));
    // A form that was left is gone.
    phone.save("Another", &[]);
    assert_eq!(phone.view().total, 1);
}

#[test]
fn folders_and_favorites_sort_without_changing_an_item() {
    let mut phone = Phone::ready();
    phone.login("Home router");
    phone.login("School portal");
    phone.ask(Ask::NewFolder(" Home ".into()));
    phone.ask(Ask::NewFolder("Another".into()));
    let names: Vec<_> = phone
        .view()
        .folders
        .iter()
        .map(|(_, name)| &**name)
        .collect();
    assert_eq!(names, ["Another", "Home"]);
    phone.ask(Ask::NewFolder("home".into()));
    assert_eq!(phone.said(), "There is a folder with that name already.");
    phone.ask(Ask::NewFolder(" ".into()));
    assert_eq!(phone.said(), "Give it a name first.");
    assert_eq!(
        phone.names(),
        ["Home router", "School portal"],
        "a folder is no item"
    );
    assert_eq!(phone.view().total, 2);

    let home = phone.folder("Home");
    phone.pick("Home router");
    phone.ask(Ask::PutInto(home, true));
    phone.ask(Ask::PutInto(home, true));
    phone.ask(Ask::Favorite(true));
    phone.pick("School portal");
    phone.ask(Ask::Favorite(true));
    phone.ask(Ask::Favorite(false));
    phone.ask(Ask::RenameFolder(home, "House".into()));
    phone.ask(Ask::Lock);
    phone.open();
    let house = phone.folder("House");
    assert_eq!(phone.row("Home router").folders, [house]);
    assert!(phone.row("Home router").favorite && !phone.row("School portal").favorite);

    phone.pick("Home router");
    phone.ask(Ask::PutInto(house, false));
    assert!(phone.row("Home router").folders.is_empty());
    phone.ask(Ask::PutInto(house, true));
    phone.ask(Ask::RemoveFolder(house));
    assert_eq!(
        phone.said(),
        "The folder is gone. What was in it is still there."
    );
    assert_eq!(phone.view().total, 2);
    assert!(phone.row("Home router").folders.is_empty());
    // The number of an item is not one of a folder.
    let item = phone.row("Home router").id;
    phone.ask(Ask::RemoveFolder(item));
    phone.ask(Ask::PutInto(item, true));
    assert_eq!(phone.view().total, 2);
}

#[test]
fn a_hidden_item_is_nowhere_until_the_passphrase_is_given_again() {
    let mut phone = Phone::ready();
    phone.login("Diary");
    phone.login("Home router");
    phone.pick("Diary");
    phone.ask(Ask::Favorite(true));
    phone.ask(Ask::ShowPassword(true));
    phone.ask(Ask::Hide(true));
    assert!(phone.view().password.is_none());
    let nowhere = |phone: &mut Phone| {
        assert_eq!(phone.names(), ["Home router"]);
        assert_eq!((phone.view().total, &phone.view().hidden), (1, &None));
        assert!(phone.search("diary").is_empty() && phone.search("is:favorite").is_empty());
        let (_, picked) = phone.view().picked.as_ref().unwrap();
        assert_eq!(picked.name, "Home router");
    };
    nowhere(&mut phone);
    phone.ask(Ask::BackUp);
    assert!(
        phone.view().backups[0].text.ends_with(" 1 item."),
        "{:?}",
        phone.view().backups
    );
    phone.ask(Ask::Reveal(secret("quite different made-up words")));
    assert_eq!(phone.said(), "That passphrase does not open the vault.");
    nowhere(&mut phone);
    phone.ask(Ask::RevealWithFinger(vec![7; 32].into()));
    nowhere(&mut phone);

    phone.ask(Ask::Reveal(secret(PHRASE)));
    let hidden = phone.view().hidden.as_ref().unwrap();
    assert_eq!((hidden.len(), &*hidden[0].name), (1, "Diary"));
    let id = hidden[0].id;
    phone.ask(Ask::Pick(id));
    assert!(phone.view().picked.as_ref().unwrap().1.hidden);
    phone.ask(Ask::ShowPassword(true));
    assert!(phone.view().password.is_some());
    phone.ask(Ask::Go(Page::Settings));
    assert!(phone.view().password.is_none());
    nowhere(&mut phone);
    // Its number is worth nothing any more.
    phone.ask(Ask::Pick(id));
    assert!(matches!(phone.ask(Ask::CopyFrom(id)), Effect::None));
    nowhere(&mut phone);

    phone.ask(Ask::Reveal(secret(PHRASE)));
    phone.ask(Ask::Lock);
    phone.open();
    nowhere(&mut phone);
    phone.ask(Ask::Reveal(secret(PHRASE)));
    phone.pick("Diary");
    phone.ask(Ask::Hide(false));
    phone.ask(Ask::Go(Page::Passwords));
    assert_eq!(phone.names(), ["Diary", "Home router"]);
    assert!(phone.row("Diary").favorite, "it stays what it was");
}

#[test]
fn a_finger_shows_the_hidden_ones_too() {
    let mut phone = Phone::ready();
    phone.login("Diary");
    phone.ask(Ask::Hide(true));
    let Effect::Seal(kept) = phone.ask(Ask::FingerOn(secret(PHRASE))) else {
        panic!("{}", phone.said());
    };
    phone.ask(Ask::FingerSealed(b"made up".to_vec()));
    let mut wrong = kept.as_bytes().to_vec();
    wrong[0] ^= 1;
    phone.ask(Ask::RevealWithFinger(wrong.into()));
    assert_eq!(phone.said(), "This time Vault needs the passphrase.");
    assert!(phone.view().hidden.is_none());
    phone.ask(Ask::RevealWithFinger(kept.as_bytes().to_vec().into()));
    assert_eq!(phone.view().hidden.as_ref().map(Vec::len), Some(1));
}

#[test]
fn searching_knows_kinds_folders_and_what_is_wrong() {
    let mut phone = Phone::ready();
    phone.login("Home router");
    phone.item(
        Kind::Card,
        "Family card",
        &[("number", CARD), ("note", "home")],
    );
    phone.item(
        Kind::Document,
        "Passport",
        &[("expires", "2027-04-23"), ("number", "X0000000")],
    );
    phone.item(Kind::Document, "Birth certificate", &[("holder", "Ada")]);
    phone.ask(Ask::NewFolder("Travel".into()));
    let travel = phone.folder("Travel");
    phone.pick("Passport");
    phone.ask(Ask::PutInto(travel, true));
    phone.pick("Home router");
    phone.ask(Ask::Favorite(true));
    for (text, found) in [
        ("home", &["Home router"][..]), // a note is a secret, so it is not searched
        ("SITE.example", &["Home router"]),
        ("kind:card", &["Family card"]),
        ("kind:doc", &["Birth certificate", "Passport"]),
        ("kind:login", &["Home router"]),
        ("kind:doc pass", &["Passport"]),
        ("folder:tr", &["Passport"]),
        ("folder:nothing", &[]),
        ("is:favorite", &["Home router"]),
        ("is:soon", &["Passport"]),
        ("is:weak", &[]),
        ("4111", &[]),
        ("0000", &["Passport"]), // the last four are on the list anyway
        ("mail:x", &[]),
    ] {
        assert_eq!(phone.search(text), found, "{text}");
    }
    assert_eq!(phone.view().rows.len(), 4);
}

#[test]
fn says_what_needs_a_look() {
    let mut phone = Phone::ready();
    assert!(phone.view().looks.is_empty(), "an empty vault is fine");
    phone.login("Home router");
    let looks = |phone: &Phone| -> Vec<(LookAt, String)> {
        let looks = phone.view().looks.iter();
        looks.map(|look| (look.what, look.title.clone())).collect()
    };
    let backup = |text: &str| (LookAt::Backup, String::from(text));
    assert_eq!(looks(&phone), [backup("There is no backup yet")]);
    phone.ask(Ask::BackUp);
    assert_eq!(looks(&phone), []);
    phone.behind(|live| {
        let entry = |name, password| {
            let entry = Entry::new([name, "me", "", "", password], NOON);
            entry.ok().unwrap().to_bytes()
        };
        live.change(|draft| {
            draft.add_record(RecordKind::Password, entry("Camera", "same-Password-42"))?;
            draft.add_record(RecordKind::Password, entry("Printer", "same-Password-42"))?;
            draft.add_record(RecordKind::Password, entry("Old site", "paper23"))
        })
        .unwrap();
    });
    phone.item(Kind::Document, "Passport", &[("expires", "2027-04-23")]);
    let wanted = [
        (LookAt::Twice, "Two logins share a password".into()),
        (LookAt::Weak, "One password is weak".into()),
        (LookAt::Soon, "Passport runs out in 4 months".into()),
        backup("The last backup is out of date"),
    ];
    assert_eq!(looks(&phone), wanted);
    assert_eq!(phone.search("is:twice"), ["Camera", "Printer"]);
    assert_eq!(phone.search("is:weak"), ["Old site"]);
    // Searching does not change what is wrong, and a hidden one is not named.
    phone.ask(Ask::Search("camera".into()));
    assert_eq!(looks(&phone), wanted);
    phone.ask(Ask::Search(String::new()));
    phone.pick("Camera");
    phone.ask(Ask::Hide(true));
    assert_eq!(looks(&phone)[0], wanted[1]);
}

#[test]
fn the_generator_makes_copies_and_keeps() {
    let mut phone = Phone::ready();
    let all = [
        Recipe::Password(20, Kinds::ALL),
        Recipe::Phrase {
            words: 6,
            capitals: true,
            number: true,
        },
        Recipe::Pin(6),
        Recipe::UserName,
        Recipe::Network,
        Recipe::Token,
        Recipe::SshKey,
    ];
    for recipe in all {
        phone.ask(Ask::Generate(recipe));
        let made = phone.view().made.clone().unwrap();
        assert!(phone.view().covered_when_left(), "{recipe:?}");
        assert!(!made.note.text.is_empty());
        assert_eq!(copied(phone.ask(Ask::CopyMade)), *made.text);
        phone.ask(Ask::KeepMade);
        assert_eq!(phone.view().total, 0, "nothing is stored yet");
        let form = (phone.view().page, phone.view().form_kind);
        match recipe {
            Recipe::Password(..) | Recipe::Phrase { .. } | Recipe::Pin(_) => {
                assert_eq!(form, (Page::Edit, None));
                assert!(phone.view().fresh.as_ref() == Some(&made.text));
            }
            Recipe::UserName => assert_eq!(form.0, Page::Passwords),
            Recipe::Network | Recipe::Token | Recipe::SshKey => {
                assert_eq!(form.0, Page::Edit);
                let mut blanks = phone.view().blanks.iter();
                assert!(blanks.any(|blank| blank.text == made.text), "{recipe:?}");
            }
        }
        phone.ask(Ask::Go(Page::Passwords));
        assert!(phone.view().made.is_none());
    }
    let none = Kinds {
        letters: false,
        digits: false,
        symbols: false,
    };
    phone.ask(Ask::Generate(Recipe::Password(20, none)));
    assert!(phone.view().made.is_none());
}

#[test]
fn a_key_from_the_generator_is_stored_whole() {
    let mut phone = Phone::ready();
    phone.ask(Ask::Generate(Recipe::SshKey));
    let public = phone.view().made.clone().unwrap().text;
    phone.ask(Ask::KeepMade);
    let blanks: Vec<_> = phone.view().blanks.clone();
    let parts: Vec<_> = blanks
        .iter()
        .map(|b| (b.label.clone(), b.text.clone()))
        .collect();
    phone.ask(Ask::SaveItem("Shop".into(), parts));
    assert_eq!(phone.said(), "Saved.");
    assert_eq!(copied(phone.ask(Ask::CopyPart("public".into()))), *public);
    phone.ask(Ask::ShowPart(Some("private".into())));
    assert!(
        phone
            .view()
            .part
            .as_ref()
            .unwrap()
            .1
            .contains("OPENSSH PRIVATE KEY")
    );
}

/// A record that a person made with fields of their own, on the command line.
#[test]
fn unknown_fields_are_shown_and_survive_a_change() {
    let mut phone = Phone::ready();
    phone.behind(|live| {
        let field = |label: &str, text: &str, secret| goreecloud_vault_records::Field {
            label: label.into(),
            text: String::from(text).into(),
            secret,
        };
        let fields = vec![field("door-code", "0000", true), field("floor", "2", false)];
        let record = Record::new("Cellar", fields, NOON).ok().unwrap();
        live.change(|draft| draft.add_record(RecordKind::CustomRecord, record.to_bytes()))
            .unwrap();
    });
    let parts = |phone: &Phone| -> Vec<(String, Option<String>)> {
        let (_, picked) = phone.view().picked.as_ref().unwrap();
        let parts = picked.parts.iter();
        parts
            .map(|part| (part.name.clone(), part.text.clone()))
            .collect()
    };
    let wanted = [
        ("Door code".into(), None),
        ("Floor".into(), Some("2".into())),
    ];
    assert_eq!(parts(&phone), wanted);
    phone.ask(Ask::Edit(true));
    phone.save("Cellar", &[("door-code", "0001"), ("floor", "2")]);
    assert_eq!((phone.said(), parts(&phone)), ("Saved.", wanted.into()));
}

#[test]
fn a_list_never_shows_a_secret() {
    let mut phone = Phone::ready();
    phone.item(
        Kind::Token,
        "Weather service",
        &[("token", "made-up-token")],
    );
    phone.item(Kind::Note, "A plan", &[("text", "dig a pond")]);
    phone.item(Kind::Medical, "Ada", &[("blood-type", "0")]);
    phone.item(
        Kind::Wifi,
        "Guests",
        &[("password", "made-up words"), ("network", "Attic")],
    );
    let seen = |name: &str| phone.row(name).user.clone();
    assert_eq!(seen("Weather service"), "Token");
    assert_eq!(seen("A plan"), "Secure note");
    assert_eq!(seen("Ada"), "Medical card");
    assert_eq!(seen("Guests"), "Attic");
    for secret in ["made-up", "pond"] {
        assert!(phone.search(secret).is_empty(), "{secret}");
    }
}

#[test]
fn a_change_after_the_backup_is_noticed() {
    let mut phone = Phone::ready();
    let out_of_date = |phone: &Phone| {
        let mut looks = phone.view().looks.iter();
        looks.any(|look| look.what == LookAt::Backup)
    };
    phone.login("Home router");
    let id = phone.row("Home router").id;
    let changes = [
        Ask::Save(["Router", "me", "", ""].map(String::from)),
        Ask::Favorite(true),
        Ask::Remove,
    ];
    for change in changes {
        phone.ask(Ask::BackUp);
        assert!(!out_of_date(&phone), "{}", phone.said());
        let id = phone.view().rows.first().map_or(id, |row| row.id);
        phone.ask(Ask::Pick(id));
        if matches!(change, Ask::Save(_)) {
            phone.ask(Ask::Edit(true));
        }
        let sure = matches!(change, Ask::Remove);
        phone.ask(change);
        if sure {
            phone.ask(Ask::Remove);
            phone.login("Another");
        }
        assert!(out_of_date(&phone), "{}", phone.said());
    }
}

#[test]
fn a_secret_cannot_be_photographed_although_the_rest_can() {
    use goreecloud_vault_app::vault::{Capture, Setting};
    let mut phone = Phone::ready();
    phone.item(Kind::Card, "Family card", &[("number", CARD)]);
    phone.ask(Ask::Setting(Setting::Screenshots(Capture::Always)));
    assert!(!phone.view().covered_when_left());
    phone.ask(Ask::ShowPart(Some("number".into())));
    assert!(phone.view().covered_when_left());
    phone.ask(Ask::ShowPart(None));
    assert!(!phone.view().covered_when_left());
    phone.ask(Ask::Generate(Recipe::Pin(6)));
    assert!(phone.view().covered_when_left());
    phone.ask(Ask::Go(Page::Passwords));
    phone.ask(Ask::New(Kind::Card));
    assert!(phone.view().covered_when_left(), "a number is typed there");
}

#[test]
fn moving_in_shows_first_and_stores_after_that() {
    let mut phone = Phone::ready();
    phone.login("Here before");
    phone.look_into(EXPORT);
    assert_eq!(phone.view().page, Page::Found);
    let (all, new, notes) = phone.found();
    assert_eq!((all, new), (7, 7));
    assert_eq!(
        notes,
        [
            "1 passkey cannot come along",
            "1 has more than a login of Vault holds",
            "1 in the trash stays there",
            "1 earlier password stays there",
        ]
    );
    let found = phone.view().found.clone().unwrap();
    assert_eq!(found.from, "Bitwarden or Vaultwarden");
    assert_eq!(found.kinds[0], (Kind::Password, 1));
    assert_eq!(found.kinds.iter().map(|(_, count)| count).sum::<usize>(), 7);
    assert_eq!(found.folders, ["Home"]);
    let told = format!("{found:?}");
    for secret in ["made-Up-1!", "4111", "JBSWY", "made-up private"] {
        assert!(
            !told.contains(secret),
            "{secret} is shown before it is kept"
        );
    }
    assert_eq!(phone.view().total, 1, "nothing is stored yet");

    phone.ask(Ask::BringIn(true));
    assert_eq!(
        (phone.view().page, phone.view().moved, phone.view().total),
        (Page::Moved, Some(7), 8)
    );
    assert!(phone.view().found.is_none());
    // And it is really in the file.
    phone.ask(Ask::Lock);
    phone.open();
    assert_eq!(phone.view().total, 8);
    let home = phone.folder("Home");
    let router = phone.row("Home router");
    assert_eq!((&router.folders[..], router.favorite), (&[home][..], true));
    phone.pick("Home router");
    assert_eq!(copied(phone.ask(Ask::CopyPassword)), "made-Up-1!");

    // The same file once more has nothing new, whatever is hidden here, and
    // although this one was saved again today.
    phone.ask(Ask::Edit(true));
    let parts = [
        "Home router",
        "admin",
        "https://router.example",
        "On\ntwo lines",
    ];
    phone.ask(Ask::Save(parts.map(String::from)));
    assert_eq!(phone.said(), "Saved.");
    phone.ask(Ask::Hide(true));
    phone.look_into(EXPORT);
    let (all, new, notes) = phone.found();
    assert_eq!((all, new, notes[0]), (7, 0, "7 are here already"));
    phone.ask(Ask::BringIn(true));
    assert_eq!((phone.view().page, phone.view().total), (Page::Found, 7));
}

#[test]
fn what_was_found_is_forgotten_when_somebody_goes_elsewhere() {
    let mut phone = Phone::ready();
    let gone: [fn(&mut Phone); 4] = [
        |phone| drop(phone.ask(Ask::Go(Page::Settings))),
        |phone| drop(phone.ask(Ask::New(Kind::Note))),
        |phone| phone.look_into("just some words"),
        |phone| {
            phone.ask(Ask::Lock);
            phone.open();
        },
    ];
    for go in gone {
        phone.look_into(EXPORT);
        assert_eq!(phone.found().0, 7);
        go(&mut phone);
        assert!(phone.view().found.is_none());
        phone.ask(Ask::BringIn(true));
        assert_eq!((phone.view().total, phone.view().moved), (0, None));
    }
    // Nobody gets to these pages without a file.
    for page in [Page::Found, Page::Moved] {
        phone.ask(Ask::Go(page));
        assert_eq!(phone.view().page, Page::Passwords);
    }
}

#[test]
fn a_file_that_cannot_be_read_says_why() {
    struct Broken;
    impl std::io::Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::PermissionDenied.into())
        }
    }
    let mut phone = Phone::ready();
    phone.ask(Ask::LookInto(Box::new(Broken)));
    assert_eq!(
        (phone.view().note.tone, phone.said(), phone.view().page),
        (Tone::Bad, "That file could not be read.", Page::Settings)
    );
    phone.look_into("{\"encrypted\": true, \"data\": \"x\"}");
    assert!(phone.said().contains("protected with a password"));
    phone.ask(Ask::Lock);
    phone.look_into(EXPORT);
    assert!(phone.view().found.is_none(), "it is locked");
}

#[test]
fn folders_come_along_only_if_somebody_wants_them() {
    let table = "title,password,folder,favorite\nOne,made-Up-1,HOME,\nTwo,made-Up-2,Work,1\nThree,made-Up-3,";
    let long = "x".repeat(400);
    let table = format!("{table}{long},");
    let mut phone = Phone::ready();
    phone.look_into(&table);
    phone.ask(Ask::BringIn(false));
    assert_eq!((phone.view().total, phone.view().folders.len()), (3, 0));

    let mut phone = Phone::ready();
    phone.ask(Ask::NewFolder("Home".into()));
    phone.look_into(&table);
    let (_, _, notes) = phone.found();
    assert_eq!(notes, ["1 folder has a name that Vault cannot keep"]);
    phone.ask(Ask::BringIn(true));
    let names: Vec<_> = phone.view().folders.iter().map(|(_, n)| &**n).collect();
    assert_eq!(names, ["Home", "Work"], "the one that was here is used");
    assert_eq!(phone.row("One").folders, [phone.folder("Home")]);
    assert_eq!(phone.row("Two").folders, [phone.folder("Work")]);
    assert!(phone.row("Three").folders.is_empty());
}

#[test]
fn moving_in_makes_the_backup_old() {
    let mut phone = Phone::ready();
    phone.login("Forum");
    phone.ask(Ask::BackUp);
    let backup = |phone: &Phone| phone.view().looks.iter().any(|l| l.what == LookAt::Backup);
    assert!(!backup(&phone));
    phone.look_into(EXPORT);
    assert!(!backup(&phone), "looking changes nothing");
    phone.ask(Ask::BringIn(true));
    assert!(backup(&phone));
}

fn own(name: &str, text: &str, covered: bool) -> Own {
    Own {
        name: name.into(),
        text: secret(text),
        covered,
    }
}

#[test]
fn a_login_has_fields_that_a_person_named() {
    let mut phone = Phone::ready();
    phone.login("School portal");
    let parts = || ["School portal", "me", "site.example", ""].map(String::from);
    let shown = |phone: &Phone| {
        let own = &phone.view().picked.as_ref().unwrap().1.own;
        let show = |part: &goreecloud_vault_app::vault::Part| {
            (part.label.clone(), part.name.clone(), part.text.clone())
        };
        own.iter().map(show).collect::<Vec<_>>()
    };
    assert!(shown(&phone).is_empty());

    phone.ask(Ask::Edit(true));
    let fields = vec![
        own(" Student number ", "000-123", false),
        own("PIN for pick-up", "0000", true),
        own("Later", "", true),
    ];
    phone.ask(Ask::SaveWith(parts(), fields));
    assert_eq!(phone.said(), "Saved.");
    let expected = [
        ("own-0", "Student number", Some("000-123")),
        ("own-1", "PIN for pick-up", None),
        ("own-2", "Later", None),
    ];
    let expected = expected.map(|(a, b, c)| (a.into(), b.into(), c.map(String::from)));
    assert_eq!(shown(&phone), expected);

    // A covered one is shown and copied only on purpose.
    assert!(phone.view().part.is_none());
    phone.ask(Ask::ShowPart(Some("own-1".into())));
    let part = phone.view().part.clone().unwrap();
    assert_eq!((&*part.0, &**part.1), ("own-1", "0000"));
    phone.ask(Ask::ShowPart(None));
    assert!(phone.view().part.is_none());
    let copied = phone.ask(Ask::CopyPart("own-0".into()));
    assert!(matches!(copied, Effect::Copy(text, _) if *text == "000-123"));
    assert!(phone.said().starts_with("Student number copied."));
    assert!(matches!(
        phone.ask(Ask::CopyPart("own-2".into())),
        Effect::None
    ));
    assert!(phone.said().starts_with("There is nothing in"));
    for wrong in ["own-3", "own-", "own-x", "password"] {
        assert!(matches!(
            phone.ask(Ask::CopyPart(wrong.into())),
            Effect::None
        ));
    }

    // No search looks into one, covered or not.
    for word in ["0000", "000-123"] {
        phone.ask(Ask::Search(word.into()));
        assert!(phone.names().is_empty());
    }
    phone.ask(Ask::Search(String::new()));

    // A form that does not know them leaves them alone, and so does a restart.
    phone.pick("School portal");
    phone.ask(Ask::Edit(true));
    phone.ask(Ask::Save(parts()));
    phone.start();
    phone.open();
    phone.pick("School portal");
    assert_eq!(shown(&phone), expected);

    // What cannot be stored is said, and nothing is changed.
    for (fields, said) in [
        (vec![own(" ", "1", false)], "Give each of your own fields"),
        (
            vec![own("PIN", "1", true), own("pin", "2", true)],
            "Two of your own fields are called \u{201c}pin\u{201d}.",
        ),
        (
            vec![own("PIN", "1\u{200b}", true)],
            "The text in \u{201c}PIN\u{201d}",
        ),
    ] {
        phone.ask(Ask::Edit(true));
        phone.ask(Ask::SaveWith(parts(), fields));
        assert!(phone.said().starts_with(said), "{}", phone.said());
        assert_eq!(phone.view().page, Page::Edit);
        phone.ask(Ask::Go(Page::Passwords));
    }
    // Never echo a rejected field name in the error, including bidi controls.
    for invalid in ["PIN\u{202e}Invalid".to_owned(), "X".repeat(101)] {
        phone.ask(Ask::Edit(true));
        phone.ask(Ask::SaveWith(parts(), vec![own(&invalid, "1", true)]));
        assert_eq!(
            phone.said(),
            "The name of field 1 is too long, or has a character that nobody can see."
        );
        assert_eq!(phone.view().page, Page::Edit);
        phone.ask(Ask::Go(Page::Passwords));
    }
    phone.pick("School portal");
    assert_eq!(shown(&phone), expected);

    // And they can be taken away again.
    phone.ask(Ask::Edit(true));
    phone.ask(Ask::SaveWith(parts(), Vec::new()));
    assert!(shown(&phone).is_empty());
}
