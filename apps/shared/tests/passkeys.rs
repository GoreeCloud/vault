// SPDX-License-Identifier: GPL-3.0-only
//! Several passkeys in one login, as a person and a website see them. Made-up
//! data only: the numbers are invented, and there are no keys.

use goreecloud_vault_app::folder::Folder;
use goreecloud_vault_app::places::Places;
use goreecloud_vault_app::vault::{
    Ask, Clock, Device, Home, NewPasskey, Own, Page, PasskeyAsk, PasskeyRow, Place, Secret, This,
    Tone, Vault, View,
};
use goreecloud_vault_catalog::RecordKind;
use goreecloud_vault_chamber::contents::{Contents, ItemId};
use goreecloud_vault_passwords::Entry;
use goreecloud_vault_records::passkeys::{Card, Found, Keeper};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

const PHRASE: &str = "made-up words for a test";
/// Noon in UTC on December 23, 2026.
const NOON: u64 = 1_798_027_200;
const DAY: u64 = 86_400;
const SITE: &str = "id.example.org";

struct Phone {
    path: PathBuf,
    vault: Option<Vault>,
    time: Arc<AtomicU64>,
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

fn new(keeper: Keeper, id: u8) -> NewPasskey {
    NewPasskey {
        keeper,
        id: vec![id; 32],
        address: SITE.into(),
        account: "ada".into(),
        user: vec![7; 16],
    }
}

fn names(rows: &[PasskeyRow]) -> Vec<&str> {
    rows.iter().map(|row| &*row.name).collect()
}

impl Phone {
    fn ready() -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let name = format!("vault-passkeys-test-{}-{number}", std::process::id());
        let mut phone = Self {
            path: std::env::temp_dir().join(name),
            vault: None,
            time: Arc::new(AtomicU64::new(NOON)),
        };
        phone.start();
        phone.ask(Ask::Choose(secret(PHRASE)));
        let groups: Vec<_> = phone.view().groups.iter().map(|g| g.to_string()).collect();
        phone.ask(Ask::WroteItDown);
        phone.ask(Ask::Confirm(secret(&groups.join("-"))));
        phone.open();
        phone.is("Android Phone", &[]);
        phone
    }

    fn start(&mut self) {
        self.vault = None;
        let time = self.time.clone();
        let clock: Clock = Arc::new(move || time.load(Ordering::Relaxed));
        self.vault = Some(Vault::new(
            Folder::open(&self.path).unwrap(),
            clock,
            Device::Phone,
        ));
    }

    fn open(&mut self) {
        self.ask(Ask::Unlock(secret(PHRASE), false));
        assert_eq!(self.view().place, Place::Open, "{:?}", self.view().note);
    }

    fn later(&mut self, seconds: u64) {
        self.time.fetch_add(seconds, Ordering::Relaxed);
        if self.view().place == Place::Open {
            self.ask(Ask::Tick);
        }
        if self.view().place == Place::Locked {
            self.open();
        }
    }

    fn vault(&mut self) -> &mut Vault {
        self.vault.as_mut().unwrap()
    }

    fn ask(&mut self, ask: Ask) {
        self.vault().handle(ask);
    }

    fn passkey(&mut self, ask: PasskeyAsk) {
        self.ask(Ask::Passkey(ask));
    }

    fn view(&self) -> &View {
        self.vault.as_ref().unwrap().view()
    }

    fn note(&self) -> &str {
        &self.view().note.text
    }

    /// Which device this is, and the keys that it has.
    fn is(&mut self, name: &str, keys: &[u8]) {
        let keys = keys.iter().map(|id| vec![*id; 32]).collect();
        let name = name.into();
        self.vault().is_on(This { name, keys });
    }

    fn login(&mut self, name: &str, user: &str, site: &str) -> u32 {
        self.ask(Ask::Edit(false));
        self.ask(Ask::Save([name, user, site, ""].map(str::to_owned)));
        assert_eq!(self.note(), "Saved.");
        self.view().picked.as_ref().unwrap().0
    }

    fn pick(&mut self, id: u32) -> Vec<PasskeyRow> {
        self.ask(Ask::Pick(id));
        let (picked, whole) = self.view().picked.as_ref().unwrap();
        assert_eq!(*picked, id);
        whole.passkeys.clone()
    }

    fn keep(&mut self, new: &NewPasskey, home: Home) -> u32 {
        let login = self.vault().keep_passkey(new, home);
        login.unwrap_or_else(|| panic!("{}", self.note()))
    }

    /// The example of the owner: one login with six passkeys.
    fn six(&mut self) -> u32 {
        let login = self.login("GoreeCloud Identity", "ada", "https://id.example.org/");
        for (id, device) in [
            (1, "Android Phone"),
            (2, "Android Tablet"),
            (3, "Linux Desktop"),
            (4, "Windows Laptop"),
        ] {
            self.is(device, &[]);
            self.keep(&new(Keeper::Device, id), Home::Into(login));
        }
        self.is("Recovery Passkey", &[]);
        self.keep(&new(Keeper::Vault, 5), Home::Into(login));
        self.pick(login);
        self.passkey(PasskeyAsk::SecurityKey("Hardware Security Key".into()));
        assert_eq!(self.view().note.tone, Tone::Good);
        self.is("Android Phone", &[1, 5]);
        login
    }

    fn row(&self, id: u32) -> (String, usize) {
        let row = self.view().rows.iter().find(|row| row.id == id).unwrap();
        (row.name.clone(), row.passkeys)
    }
}

#[test]
fn one_login_holds_six_passkeys() {
    let mut phone = Phone::ready();
    let login = phone.six();
    assert_eq!(phone.row(login), ("GoreeCloud Identity".into(), 6));
    // The cards are on no list of their own.
    assert_eq!((phone.view().total, phone.view().rows.len()), (1, 1));
    assert!(phone.view().loose.is_empty());
    let rows = phone.pick(login);
    let first = ["Android Phone", "Recovery Passkey"];
    let rest = [
        "Android Tablet",
        "Hardware Security Key",
        "Linux Desktop",
        "Windows Laptop",
    ];
    assert_eq!(names(&rows), [&first[..], &rest[..]].concat());
    let states: Vec<_> = rows.iter().map(|row| (&*row.state, row.ready)).collect();
    assert_eq!(states[0], ("Works here", true));
    assert_eq!(states[2], ("Works on its own device only", false));
    assert_eq!(states[3], ("Needs the security key", false));
    assert_eq!(rows[0].kept, "Only on that device");
    assert_eq!(rows[1].kept, "In your vault, on all your devices");
    assert_eq!((&*rows[0].website, &*rows[0].account), (SITE, "ada"));
    assert_eq!((&*rows[0].made, &*rows[0].used), ("Dec 23", "Never"));
    // The same after closing the app.
    phone.start();
    phone.open();
    assert_eq!(phone.row(login).1, 6);
    phone.is("Android Phone", &[1]);
    let recovery = phone
        .pick(login)
        .into_iter()
        .find(|r| r.name == "Recovery Passkey");
    assert_eq!(recovery.unwrap().state, "Its key has not arrived here yet");
}

#[test]
fn there_is_no_limit_worth_naming() {
    let mut phone = Phone::ready();
    let login = phone.login("Example", "ada", SITE);
    for id in 1..=40 {
        phone.keep(&new(Keeper::Vault, id), Home::Into(login));
    }
    let rows = phone.pick(login);
    assert_eq!((rows.len(), phone.row(login).1), (40, 40));
    let mut all: Vec<_> = names(&rows);
    assert!(all.contains(&"Android Phone") && all.contains(&"Android Phone 40"));
    all.sort_unstable();
    all.dedup();
    assert_eq!(all.len(), 40);
}

#[test]
fn a_new_passkey_goes_where_the_person_wants() {
    let mut phone = Phone::ready();
    let other = phone.login("Example of Ben", "ben", SITE);
    // Somebody else's login is on the list, and never suggested.
    let homes = phone.vault().homes(&new(Keeper::Device, 1));
    assert_eq!(homes, [(other, "Example of Ben".into(), false)]);
    let login = phone.login("Example", "Ada", SITE);
    phone.login("Elsewhere", "ada", "example.net");
    let homes = phone.vault().homes(&new(Keeper::Device, 1));
    let expected = [
        (login, "Example".into(), true),
        (other, "Example of Ben".into(), false),
    ];
    assert_eq!(homes, expected);
    assert_eq!(
        phone.keep(&new(Keeper::Device, 1), Home::Into(login)),
        login
    );
    assert_eq!(phone.note(), "The passkey is in your vault.");
    // The same one a second time changes nothing.
    assert!(
        phone
            .vault()
            .keep_passkey(&new(Keeper::Device, 1), Home::Separate)
            .is_none()
    );
    assert_eq!(phone.note(), "Vault has this passkey already.");
    assert!(
        phone
            .vault()
            .keep_passkey(&new(Keeper::Device, 2), Home::Into(99))
            .is_none()
    );
    assert_eq!(phone.pick(login).len(), 1);

    // Instead of an old one, which stays until a person removes it.
    let old = phone.pick(login)[0].id;
    assert_eq!(
        phone.keep(&new(Keeper::Device, 2), Home::InsteadOf(old)),
        login
    );
    let rows = phone.pick(login);
    assert_eq!(
        rows.iter().map(|r| r.aside).collect::<Vec<_>>(),
        [false, true]
    );
    assert_eq!(rows[1].id, old);
    assert_eq!(phone.row(login).1, 1);

    // A login of its own has no password, and says so.
    let own = phone.keep(&new(Keeper::Device, 3), Home::Separate);
    assert_eq!(phone.view().total, 4);
    assert_eq!(phone.pick(own).len(), 1);
    phone.ask(Ask::CopyPassword);
    assert_eq!(phone.note(), "This login has no password.");
    phone.ask(Ask::ShowPassword(true));
    assert!(phone.view().password.is_none());
    let row = phone.view().rows.iter().find(|row| row.id == own).unwrap();
    assert_eq!((&*row.name, &*row.user), (SITE, "ada"));
    assert!(!row.weak && !row.twice);
    assert!(!phone.view().picked.as_ref().unwrap().1.has_password);
    phone.ask(Ask::Edit(true));
    phone.ask(Ask::Save(["Mine", "ada", SITE, ""].map(str::to_owned)));
    assert_eq!((phone.note(), phone.row(own).1), ("Saved.", 1));
    // One that was made with a password cannot lose it by mistake.
    assert_eq!(phone.view().page, Page::Passwords);
}

#[test]
fn each_passkey_can_be_named_moved_put_aside_and_removed() {
    let mut phone = Phone::ready();
    let login = phone.six();
    let other = phone.login("Another", "ben", "example.net");
    let find =
        |rows: &[PasskeyRow], name: &str| rows.iter().find(|row| row.name == name).unwrap().id;
    let rows = phone.pick(login);
    let tablet = find(&rows, "Android Tablet");
    phone.passkey(PasskeyAsk::Rename(tablet, " Kitchen tablet ".into()));
    phone.passkey(PasskeyAsk::Device(tablet, "Old tablet".into()));
    let rows = phone.pick(login);
    let row = rows.iter().find(|row| row.id == tablet).unwrap();
    assert_eq!((&*row.name, &*row.device), ("Kitchen tablet", "Old tablet"));
    phone.passkey(PasskeyAsk::Rename(tablet, " ".into()));
    assert_eq!(phone.note(), "Give it a name first.");

    // Never removed in one step.
    phone.passkey(PasskeyAsk::Remove(tablet));
    phone.passkey(PasskeyAsk::Remove(tablet));
    assert_eq!(phone.note(), "Put it aside first. Then you can remove it.");
    phone.passkey(PasskeyAsk::Aside(tablet, true));
    assert_eq!(phone.row(login).1, 5);
    assert_eq!(phone.pick(login).last().unwrap().id, tablet);
    phone.passkey(PasskeyAsk::Aside(tablet, false));
    assert_eq!(phone.row(login).1, 6);
    phone.pick(login);
    phone.passkey(PasskeyAsk::Aside(tablet, true));
    phone.passkey(PasskeyAsk::Remove(tablet));
    assert!(phone.note().contains("Press Remove once more"));
    // Something else in between, and a yes for something else, do not count.
    phone.pick(login);
    phone.ask(Ask::Remove);
    phone.passkey(PasskeyAsk::Remove(tablet));
    assert!(phone.note().contains("Press Remove once more"));
    assert_eq!(phone.pick(login).len(), 6);
    phone.passkey(PasskeyAsk::Remove(tablet));
    phone.ask(Ask::Remove);
    assert!(phone.note().starts_with("GoreeCloud Identity will be gone"));
    phone.passkey(PasskeyAsk::Remove(tablet));
    phone.passkey(PasskeyAsk::Remove(tablet));
    assert_eq!(phone.note(), "Removed.");
    assert_eq!(phone.pick(login).len(), 5);

    let laptop = find(&phone.pick(login), "Windows Laptop");
    phone.passkey(PasskeyAsk::Move(laptop, Some(other)));
    assert_eq!((phone.row(login).1, phone.row(other).1), (4, 1));
    phone.pick(other);
    phone.passkey(PasskeyAsk::Move(laptop, None));
    assert_eq!((phone.row(other).1, phone.view().total), (0, 3));
    // One that is not on the screen is left alone.
    phone.pick(other);
    phone.passkey(PasskeyAsk::Rename(laptop, "Not this".into()));
    let logins: Vec<_> = phone.view().rows.iter().map(|row| row.id).collect();
    for login in logins {
        assert!(!names(&phone.pick(login)).contains(&"Not this"));
    }
}

#[test]
fn removing_a_login_removes_no_passkey() {
    let mut phone = Phone::ready();
    let login = phone.six();
    phone.pick(login);
    phone.ask(Ask::Remove);
    assert!(phone.note().contains("Its passkeys stay in the vault."));
    phone.ask(Ask::Remove);
    assert_eq!((phone.note(), phone.view().total), ("Removed.", 0));
    assert_eq!(phone.view().loose.len(), 6);
    let one = phone.view().loose[0].id;
    phone.passkey(PasskeyAsk::Move(one, None));
    assert_eq!((phone.view().loose.len(), phone.view().total), (5, 1));
}

#[test]
fn a_website_is_offered_what_fits_and_works_here() {
    let mut phone = Phone::ready();
    let login = phone.six();
    let offer = phone.vault().offer(SITE, &[]);
    assert_eq!(names(&offer.ready), ["Android Phone", "Recovery Passkey"]);
    assert_eq!(names(&offer.security_keys), ["Hardware Security Key"]);
    assert_eq!(offer.away.len(), 3);
    let offer = phone.vault().offer(SITE, &[vec![2; 32], vec![5; 32]]);
    assert_eq!(names(&offer.ready), ["Recovery Passkey"]);
    assert_eq!(names(&offer.away), ["Android Tablet"]);
    assert_eq!(phone.vault().offer("example.org", &[]), Default::default());
    phone.is("Linux Desktop", &[3, 5]);
    let offer = phone.vault().offer(SITE, &[]);
    assert_eq!(names(&offer.ready), ["Linux Desktop", "Recovery Passkey"]);
    // One of a hidden login is as hidden as its login.
    phone.pick(login);
    phone.ask(Ask::Hide(true));
    assert_eq!(phone.vault().offer(SITE, &[]), Default::default());
    assert!(phone.vault().homes(&new(Keeper::Device, 9)).is_empty());
    assert!(phone.view().loose.is_empty());
}

#[test]
fn a_use_is_noted_once_a_day() {
    let mut phone = Phone::ready();
    let login = phone.login("Example", "ada", SITE);
    phone.keep(&new(Keeper::Vault, 1), Home::Into(login));
    let file = |phone: &Phone| std::fs::read(phone.path.join("chamber.db")).ok();
    let used = |phone: &mut Phone| {
        phone.vault().was_used(SITE, &[1; 32]);
        phone.pick(login)[0].used.clone()
    };
    phone.later(3 * DAY);
    assert_eq!(phone.pick(login)[0].used, "Never");
    assert_eq!(used(&mut phone), "Today");
    let before = file(&phone);
    phone.later(60);
    assert_eq!(used(&mut phone), "Today");
    assert_eq!(before, file(&phone));
    phone.later(DAY);
    assert_eq!(used(&mut phone), "Today");
    phone.vault().was_used("example.org", &[1; 32]);
    phone.vault().was_used(SITE, &[2; 32]);
    assert_eq!(phone.pick(login)[0].used, "Today");
    phone.later(DAY);
    assert_eq!(phone.pick(login)[0].used, "Dec 27");
}

#[test]
fn two_logins_of_one_account_become_one() {
    let mut phone = Phone::ready();
    let keep = phone.login("Identity", "ada", SITE);
    phone.keep(&new(Keeper::Device, 1), Home::Into(keep));
    let other = phone.login(
        "Identity on the tablet",
        "Ada",
        "https://www.id.example.org/login",
    );
    phone.keep(&new(Keeper::Device, 2), Home::Into(other));
    let codes = phone.login("Recovery codes", "", "");
    phone.pick(other);
    phone.passkey(PasskeyAsk::Belongs(codes, true));
    phone.ask(Ask::NewFolder("Home".into()));
    let folder = phone.view().folders[0].0;
    phone.pick(other);
    phone.ask(Ask::PutInto(folder, true));
    phone.pick(other);
    phone.ask(Ask::Favorite(true));
    phone.pick(other);
    phone.ask(Ask::ShowPassword(true));
    let password = phone.view().password.clone().unwrap();
    assert_eq!(phone.view().same, [[keep, other]]);

    phone.pick(keep);
    phone.passkey(PasskeyAsk::Join(other));
    assert!(phone.note().contains("Press Join once more"));
    let joining = phone.view().joining.clone().unwrap();
    assert_eq!(joining.other, other);
    let lines: Vec<_> = joining
        .lines
        .iter()
        .map(|l| (&*l.title, &*l.text))
        .collect();
    let expected = [
        ("Password", "The one of Identity"),
        ("2 passkeys", "Android Phone, Android Phone"),
        (
            "Also for Identity on the tablet",
            "Its user name, website and password, kept as an item",
        ),
    ];
    assert_eq!(lines, expected);
    phone.ask(Ask::Touch);
    assert!(phone.view().joining.is_some());
    assert_eq!(phone.view().total, 3);
    phone.passkey(PasskeyAsk::Join(codes));
    assert_eq!(phone.view().joining.as_ref().unwrap().other, codes);
    assert_eq!(phone.view().total, 3, "{}", phone.note());
    phone.passkey(PasskeyAsk::Join(other));
    phone.passkey(PasskeyAsk::Join(other));
    assert_eq!(phone.note(), "They are one login now.");
    assert!(phone.view().same.is_empty() && phone.view().joining.is_none());
    assert_eq!(phone.row(keep), ("Identity".into(), 2));
    assert!(phone.view().rows.iter().all(|row| row.id != other));
    let row = phone.view().rows.iter().find(|row| row.id == keep).unwrap();
    assert!(row.favorite && row.folders == [folder]);
    phone.pick(keep);
    let with = phone.view().picked.as_ref().unwrap().1.with.clone();
    let with_names: Vec<_> = with.iter().map(|(_, name)| &**name).collect();
    assert_eq!(
        with_names,
        ["Also for Identity on the tablet", "Recovery codes"]
    );
    // Its password is still there, and still a secret.
    phone.pick(with[0].0);
    let parts = &phone.view().picked.as_ref().unwrap().1.parts;
    let hidden = parts.iter().find(|part| part.label == "password").unwrap();
    assert!(hidden.text.is_none());
    phone.ask(Ask::ShowPart(Some("password".into())));
    assert_eq!(phone.view().part.as_ref().unwrap().1, password);
}

#[test]
fn joining_fills_what_was_empty_and_leaves_nothing_behind() {
    let mut phone = Phone::ready();
    let own = phone.keep(&new(Keeper::Device, 1), Home::Separate);
    let other = phone.login("Example", "ada", SITE);
    phone.ask(Ask::ShowPassword(true));
    let password = phone.view().password.clone();
    phone.pick(own);
    phone.passkey(PasskeyAsk::Join(other));
    phone.passkey(PasskeyAsk::Join(other));
    assert_eq!((phone.view().total, phone.row(own).1), (1, 1));
    phone.pick(own);
    phone.ask(Ask::ShowPassword(true));
    assert_eq!(phone.view().password, password);
    assert!(phone.view().picked.as_ref().unwrap().1.with.is_empty());
}

#[test]
fn joining_keeps_the_fields_that_people_named() {
    let mut phone = Phone::ready();
    let add = |phone: &mut Phone, name: &str, fields: &[(&str, &str, bool)]| {
        let id = phone.login(name, "ada", SITE);
        phone.pick(id);
        phone.ask(Ask::Edit(true));
        let own = |&(name, text, covered): &(&str, &str, bool)| Own {
            name: name.into(),
            text: secret(text),
            covered,
        };
        let parts = [name, "ada", SITE, ""].map(String::from);
        phone.ask(Ask::SaveWith(parts, fields.iter().map(own).collect()));
        assert_eq!(phone.note(), "Saved.");
        id
    };
    let keep = add(
        &mut phone,
        "One",
        &[
            ("PIN", "1", true),
            ("Number", "7", false),
            ("PIN 2", "3", true),
        ],
    );
    let other = add(
        &mut phone,
        "Two",
        &[
            ("pin", "2", true),
            ("number", "7", true),
            ("Color", "blue", false),
        ],
    );
    phone.pick(keep);
    phone.passkey(PasskeyAsk::Join(other));
    let lines = phone.view().joining.clone().unwrap().lines;
    let more = lines.iter().find(|line| line.title == "More fields");
    assert_eq!(more.unwrap().text, "pin 3, Color");
    phone.passkey(PasskeyAsk::Join(other));
    assert_eq!(phone.note(), "They are one login now.");
    phone.pick(keep);
    let own = phone.view().picked.as_ref().unwrap().1.own.clone();
    let own: Vec<_> = own.iter().map(|o| (&*o.name, o.text.as_deref())).collect();
    let expected = [
        ("PIN", None),
        // It was covered in one of them.
        ("Number", None),
        ("PIN 2", None),
        ("pin 3", None),
        ("Color", Some("blue")),
    ];
    assert_eq!(own, expected);
    phone.ask(Ask::ShowPart(Some("own-3".into())));
    assert_eq!(&*phone.view().part.as_ref().unwrap().1, "2");
}

#[test]
fn a_hidden_login_is_not_joined_with_an_open_one() {
    let mut phone = Phone::ready();
    let keep = phone.login("One", "ada", SITE);
    let other = phone.login("Two", "ada", SITE);
    phone.pick(other);
    phone.ask(Ask::Hide(true));
    phone.pick(keep);
    phone.passkey(PasskeyAsk::Join(other));
    assert_eq!(phone.note(), "");
    assert!(phone.view().same.is_empty());
    phone.ask(Ask::Reveal(secret(PHRASE)));
    phone.pick(keep);
    phone.passkey(PasskeyAsk::Join(other));
    assert!(phone.note().starts_with("One of them is a hidden item."));
}

#[test]
fn a_backup_brings_all_of_them_back() {
    let mut phone = Phone::ready();
    let login = phone.six();
    phone.pick(login);
    phone.ask(Ask::BackUp);
    let copy = std::fs::read_dir(phone.path.join("backups"))
        .unwrap()
        .next();
    let copy = copy.unwrap().unwrap().path();
    let mut second = Phone::ready_from(&copy);
    assert_eq!(second.view().total, 1);
    let login = second.view().rows[0].id;
    assert_eq!(second.pick(login).len(), 6);
}

impl Phone {
    /// A new phone that gets its vault from a backup.
    fn ready_from(copy: &std::path::Path) -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let name = format!("vault-passkeys-copy-{}-{number}", std::process::id());
        let mut phone = Self {
            path: std::env::temp_dir().join(name),
            vault: None,
            time: Arc::new(AtomicU64::new(NOON)),
        };
        phone.start();
        phone.ask(Ask::Bring(copy.to_owned()));
        phone.ask(Ask::Unlock(secret(PHRASE), false));
        phone.ask(Ask::PickCopy(0));
        if phone.view().place == Place::OldFile {
            phone.ask(Ask::Restore);
        }
        assert_eq!(phone.view().place, Place::Open, "{:?}", phone.view().note);
        phone
    }
}

// Two devices that change the same vault while apart.

fn card(id: u8, name: &str, changed: u64) -> Card {
    let mut card = Card::new(Keeper::Device, name, changed);
    let new = new(Keeper::Device, id);
    (card.id, card.address, card.user) = (new.id, new.address, new.user);
    card
}

fn add(contents: &Contents, login: ItemId, card: &Card) -> (Contents, ItemId) {
    let bytes = card.record().ok().unwrap().to_bytes();
    let done = contents.edit(|draft| {
        let card = draft.add_record(RecordKind::CustomRecord, bytes)?;
        draft.link(login, card)?;
        Ok(card)
    });
    done.unwrap()
}

fn start() -> (Contents, ItemId) {
    let entry = Entry::new(["Example", "ada", SITE, "", "made-up"], 0);
    let bytes = entry.ok().unwrap().to_bytes();
    let new = Contents::default().edit(|draft| draft.add_record(RecordKind::Password, bytes));
    new.unwrap()
}

#[test]
fn passkeys_from_two_devices_end_up_in_one_login() {
    let (both, login) = start();
    let (phone, _) = add(&both, login, &card(1, "Phone", 1));
    let (tablet, _) = add(&both, login, &card(2, "Tablet", 1));
    let together = phone.combine(&tablet).unwrap();
    assert!(together == tablet.combine(&phone).unwrap());
    assert_eq!(together.conflicts().count(), 0);
    let places = Places::read(&together);
    assert_eq!(places.with(login, true).count(), 2);
    assert_eq!(places.seen(&together), 1);

    // One device removes the login while another one adds a passkey to it.
    let (gone, ()) = both.edit(|draft| draft.retire_record(login)).unwrap();
    let together = gone.combine(&phone).unwrap();
    let places = Places::read(&together);
    assert_eq!((places.cards().count(), places.seen(&together)), (1, 0));
}

#[test]
fn both_devices_wrote_on_the_same_card() {
    let (both, login) = start();
    let (both, item) = add(&both, login, &card(1, "Phone", 1));
    let write = |card: &Card| {
        let bytes = card.record().ok().unwrap().to_bytes();
        both.edit(|draft| draft.replace_payload(item, bytes))
            .unwrap()
            .0
    };
    let mut named = card(1, "My phone", 5);
    named.made = 1;
    let mut used = card(1, "Phone", 4);
    (used.made, used.used) = (1, Some(4));
    let together = write(&named).combine(&write(&used)).unwrap();
    named.used = Some(4);
    let places = Places::read(&together);
    let found = places.card(item).unwrap();
    assert!(matches!(found, Found::Card(card) if **card == named));
}

#[test]
fn a_card_that_became_something_else_on_another_device_is_unclear() {
    let (both, login) = start();
    let (both, item) = add(&both, login, &card(1, "Phone", 1));
    let write = |bytes| both.edit(|draft| draft.replace_payload(item, bytes));
    let other = goreecloud_vault_records::Record::new("Not a card", Vec::new(), 9);
    let other = write(other.ok().unwrap().to_bytes()).unwrap().0;
    let named = write(card(1, "My phone", 5).record().ok().unwrap().to_bytes());
    let together = other.combine(&named.unwrap().0).unwrap();
    let places = Places::read(&together);
    // It stays with its login, and nobody guesses which of the two is right.
    assert!(matches!(places.card(item), Some(Found::Unclear)));
    assert_eq!(places.with(login, true).count(), 1);
}

#[test]
fn a_card_that_nobody_can_read_is_shown_as_such() {
    let mut phone = Phone::ready();
    let login = phone.login("Example", "ada", SITE);
    let mut wrong = new(Keeper::Device, 1);
    wrong.user.clear();
    let kept = phone.vault().keep_passkey(&wrong, Home::Into(login));
    assert!(kept.is_none());
    assert_eq!(phone.view().note.tone, Tone::Bad);
    assert!(phone.pick(login).is_empty());
}
