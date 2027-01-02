// SPDX-License-Identifier: GPL-3.0-only
//! Uses the app as a person does, without its window. Made-up data only.

use goreecloud_vault_app::folder::{CHANGES, Folder};
use goreecloud_vault_app::vault::{
    Ask, Boot, Capture, Clock, Device, Effect, Finger, Page, Place, Secret, Setting, Tone, Vault,
};
use goreecloud_vault_catalog::{ChamberId, RecordKind};
use goreecloud_vault_chamber::live::LiveChamber;
use goreecloud_vault_chamber::unlock::{Passphrase, Unlock};
use goreecloud_vault_passwords::{Entry, Kinds};
use goreecloud_vault_trial::counter::FileCounter;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

const PHRASE: &str = "made-up words for a test";
const OTHER: &str = "quite different made-up words";
/// Noon in UTC on December 23, 2026.
const NOON: u64 = 1_798_027_200;

struct Desk {
    path: PathBuf,
    time: Arc<AtomicU64>,
    vault: Option<Vault>,
    device: Device,
    /// How often it was started, and for how long it runs.
    boot: (u64, Arc<AtomicU64>),
}

impl Drop for Desk {
    fn drop(&mut self) {
        self.vault = None;
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

impl Desk {
    fn new() -> Self {
        Self::on(Device::Computer)
    }

    fn on(device: Device) -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let name = format!("vault-app-test-{}-{number}", std::process::id());
        let mut desk = Self {
            path: std::env::temp_dir().join(name),
            time: Arc::new(AtomicU64::new(NOON)),
            vault: None,
            device,
            boot: (1, Arc::new(AtomicU64::new(100))),
        };
        desk.start();
        desk
    }

    /// Start the app, or start it again.
    fn start(&mut self) {
        self.vault = None;
        let time = self.time.clone();
        let clock: Clock = Arc::new(move || time.load(Ordering::Relaxed));
        let folder = Folder::open(&self.path).unwrap();
        let vault = Vault::new(folder, clock, self.device);
        let (count, up) = (self.boot.0, self.boot.1.clone());
        let up = Arc::new(move || up.load(Ordering::Relaxed));
        self.vault = Some(match self.device {
            Device::Phone => vault.with_finger(Boot { count, up }),
            Device::Computer => vault,
        });
    }

    /// One that is set up and open. Returns the recovery key.
    fn ready() -> (Self, String) {
        let mut desk = Self::new();
        let key = desk.set_up(PHRASE);
        desk.unlock(PHRASE);
        (desk, key)
    }

    fn set_up(&mut self, phrase: &str) -> String {
        self.ask(Ask::Choose(secret(phrase)));
        assert_eq!(self.view().step, 2, "{:?}", self.view().note);
        let groups: Vec<_> = self.view().groups.iter().map(|g| g.to_string()).collect();
        let key = groups.join("-");
        self.ask(Ask::WroteItDown);
        assert!(self.view().groups.is_empty(), "the key is shown only once");
        self.ask(Ask::Confirm(secret(&key)));
        assert_eq!(self.view().place, Place::Locked, "{:?}", self.view().note);
        key
    }

    fn unlock(&mut self, phrase: &str) {
        self.ask(Ask::Unlock(secret(phrase), false));
        assert_eq!(self.view().place, Place::Open, "{:?}", self.view().note);
    }

    fn ask(&mut self, ask: Ask) -> Effect {
        self.vault.as_mut().unwrap().handle(ask)
    }

    fn view(&self) -> &goreecloud_vault_app::vault::View {
        self.vault.as_ref().unwrap().view()
    }

    fn wait(&self, seconds: u64) {
        self.time.fetch_add(seconds, Ordering::Relaxed);
        self.boot.1.fetch_add(seconds, Ordering::Relaxed);
    }

    fn add(&mut self, name: &str) -> String {
        self.ask(Ask::Edit(false));
        let made = self.view().fresh.clone().unwrap().to_string();
        self.ask(Ask::Save(parts(name)));
        assert_eq!(self.note(), (Tone::Good, "Saved."));
        made
    }

    fn note(&self) -> (Tone, &str) {
        (self.view().note.tone, &self.view().note.text)
    }

    fn names(&self) -> Vec<&str> {
        self.view().rows.iter().map(|row| &*row.name).collect()
    }

    fn shown(&mut self) -> String {
        self.ask(Ask::ShowPassword(true));
        self.view().password.clone().unwrap().to_string()
    }

    fn file(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }

    /// The chamber itself, while the app is closed.
    fn behind_the_window(&self) -> LiveChamber<FileCounter> {
        let phrase = Passphrase::new(PHRASE).ok().unwrap();
        let counter = FileCounter::at(&self.file("counter.txt"));
        let (path, chamber) = (self.file("chamber.db"), ChamberId::new(1).unwrap());
        LiveChamber::open(&path, &Unlock::Passphrase(&phrase), counter, chamber).unwrap()
    }

    /// Put an earlier file in the place of the vault, as a backup program could.
    fn put_back(&self, from: &str) {
        std::fs::copy(self.file(from), self.file("chamber.db")).unwrap();
    }
}

fn secret(text: &str) -> Secret {
    text.to_owned().into()
}

fn parts(name: &str) -> [String; 4] {
    [name, "made-up-user", "site.example", "A note"].map(String::from)
}

#[test]
fn sets_up_in_three_steps() {
    let mut desk = Desk::new();
    assert_eq!((desk.view().place, desk.view().step), (Place::SettingUp, 1));
    desk.ask(Ask::Choose(secret("too short")));
    assert_eq!((desk.view().step, desk.view().note.tone), (1, Tone::Bad));
    desk.ask(Ask::Choose(secret(PHRASE)));
    assert_eq!((desk.view().step, desk.view().groups.len()), (2, 8));
    // Going back makes the key on the paper invalid, and another one is made.
    let first: Vec<_> = desk.view().groups.clone();
    desk.ask(Ask::BackAStep);
    assert!(desk.view().step == 1 && desk.view().groups.is_empty());
    desk.ask(Ask::Choose(secret(PHRASE)));
    let second: Vec<_> = desk.view().groups.clone();
    assert!(first != second);
    let text = |groups: &[Secret]| groups.iter().map(|g| g.to_string()).collect::<String>();
    // Not while the key is still on the screen: nobody would have to write it down.
    desk.ask(Ask::Confirm(secret(&text(&second))));
    assert_eq!((desk.view().place, desk.view().step), (Place::SettingUp, 2));
    desk.ask(Ask::WroteItDown);
    desk.ask(Ask::Confirm(secret(&text(&first))));
    assert_eq!((desk.view().step, desk.view().note.tone), (3, Tone::Bad));
    assert!(
        !desk.file("chamber.db").exists(),
        "nothing before the check"
    );
    desk.ask(Ask::Confirm(secret(&text(&second).to_lowercase())));
    assert_eq!((desk.view().place, desk.view().step), (Place::Locked, 0));
    assert_eq!(desk.view().note.tone, Tone::Good);
    desk.unlock(PHRASE);
    assert_eq!(desk.view().total, 0);
}

#[test]
fn helps_to_type_the_key_from_paper() {
    let mut desk = Desk::new();
    desk.ask(Ask::Choose(secret(PHRASE)));
    let groups: Vec<_> = desk.view().groups.iter().map(|g| g.to_string()).collect();
    desk.ask(Ask::WroteItDown);
    let mut note = |text: &str| {
        desk.ask(Ask::Typed(secret(text)));
        let (tone, text) = desk.note();
        (tone, text.to_owned())
    };
    let three = groups[..3].join(" ").to_lowercase();
    assert_eq!(
        note(&three),
        (Tone::Plain, "Right so far, 3 of 8 groups.".into())
    );
    // Whichever character comes next, these cannot both be the right one.
    let slips = ["2", "3"].map(|c| note(&format!("{three} {c}")));
    let slip = (Tone::Bad, "Something does not match in group 4.".to_owned());
    assert!(slips.contains(&slip));
    assert_eq!(note(&groups.join("-")).0, Tone::Good);
    assert_eq!(note(&(groups.join("-") + "7")).0, Tone::Bad);
    // 0 and 1 may be typed as the letters that look like them.
    let letters = groups.join("").replace('0', "o").replace('1', "l");
    assert_eq!(note(&letters).0, Tone::Good);
}

#[test]
fn adds_changes_finds_and_removes() {
    let (mut desk, _) = Desk::ready();
    let router = desk.add("Home router");
    let library = desk.add("a library");
    desk.add("Water company");
    assert_eq!(desk.names(), ["a library", "Home router", "Water company"]);
    assert_eq!(desk.view().picked.as_ref().unwrap().1.name, "Water company");
    assert_eq!(desk.view().rows[0].changed, "Dec 23");

    let id = desk.view().rows[1].id;
    desk.ask(Ask::Pick(id));
    assert_eq!(desk.shown(), router);
    desk.ask(Ask::Pick(desk.view().rows[0].id));
    assert!(desk.view().password.is_none(), "only one was asked for");
    assert_eq!(desk.shown(), library);
    desk.ask(Ask::ShowPassword(false));
    assert!(desk.view().password.is_none());

    // Changing keeps the password unless another one is made.
    desk.ask(Ask::Pick(id));
    desk.ask(Ask::Edit(true));
    assert_eq!(desk.view().fresh.as_ref().unwrap().as_str(), router);
    desk.wait(200);
    desk.ask(Ask::Save(parts("Router upstairs")));
    assert_eq!(desk.shown(), router);
    desk.ask(Ask::Edit(true));
    desk.ask(Ask::MakeAnother(30, Kinds::ALL));
    let another = desk.view().fresh.clone().unwrap();
    assert!(another.len() == 30 && *another != router);
    desk.ask(Ask::Save(parts("Router upstairs")));
    assert_eq!(desk.shown(), *another);
    assert_eq!(desk.view().rows.len(), 3);

    for (query, found) in [
        ("ROUTER", 1),
        ("made-up", 3),
        ("site.ex", 3),
        ("zzz", 0),
        (" ", 3),
    ] {
        desk.ask(Ask::Search(query.into()));
        assert_eq!(
            (desk.view().rows.len(), desk.view().total),
            (found, 3),
            "{query}"
        );
        assert_eq!(desk.view().picked.is_some(), found > 0);
    }

    // A password that somebody looks at does not stay for another entry.
    desk.ask(Ask::Pick(id));
    desk.ask(Ask::ShowPassword(true));
    desk.ask(Ask::Search("library".into()));
    assert_eq!(desk.view().picked.as_ref().unwrap().1.name, "a library");
    assert!(desk.view().password.is_none());
    desk.add("Weather station"); // found although the search did not match
    assert_eq!(desk.view().rows.len(), 4);
    desk.ask(Ask::Remove);
    desk.ask(Ask::Remove);

    // Everything is there after closing the app.
    desk.start();
    assert_eq!(desk.view().place, Place::Locked);
    desk.unlock(PHRASE);
    assert_eq!(
        desk.names(),
        ["a library", "Router upstairs", "Water company"]
    );
    desk.ask(Ask::Pick(desk.view().rows[1].id));
    assert_eq!(desk.shown(), *another);

    // Removing asks once, and anything in between takes the answer back.
    desk.ask(Ask::Remove);
    assert_eq!(desk.view().note.tone, Tone::Bad);
    assert!(desk.view().note.text.starts_with("Router upstairs"));
    desk.ask(Ask::Pick(desk.view().rows[2].id));
    desk.ask(Ask::Remove);
    assert_eq!(desk.view().total, 3);
    desk.ask(Ask::Remove);
    assert_eq!(desk.names(), ["a library", "Router upstairs"]);
    assert_eq!(desk.note(), (Tone::Good, "Removed."));
}

#[test]
fn a_form_that_is_not_complete_saves_nothing() {
    let (mut desk, _) = Desk::ready();
    desk.ask(Ask::Edit(false));
    let made = desk.view().fresh.clone();
    desk.ask(Ask::Save(parts("  ")));
    assert_eq!(desk.note(), (Tone::Bad, "Give it a name first."));
    let mut hidden = parts("Name");
    hidden[2] = "site\u{202e}.example".into();
    desk.ask(Ask::Save(hidden));
    assert_eq!(desk.view().note.tone, Tone::Bad);
    assert_eq!((desk.view().page, desk.view().total), (Page::Edit, 0));
    assert!(desk.view().fresh == made, "the form is as it was");
    let none = Kinds {
        letters: false,
        digits: false,
        symbols: false,
    };
    desk.ask(Ask::MakeAnother(20, none));
    assert!(desk.view().fresh == made && desk.view().note.tone == Tone::Bad);
    desk.ask(Ask::Go(Page::Passwords));
    assert!(desk.view().fresh.is_none());
}

#[test]
fn copies_only_what_was_asked_for() {
    let (mut desk, _) = Desk::ready();
    let made = desk.add("Home router");
    let Effect::Copy(text, 30) = desk.ask(Ask::CopyPassword) else {
        panic!("nothing was copied");
    };
    assert_eq!(*text, made);
    assert!(desk.view().password.is_none(), "copying does not show it");
    desk.ask(Ask::Setting(Setting::ClearAfter));
    let Effect::Copy(text, 60) = desk.ask(Ask::CopyUser) else {
        panic!("nothing was copied");
    };
    assert_eq!(*text, "made-up-user");
    desk.ask(Ask::Edit(true));
    desk.ask(Ask::Save(["No user", "", "", ""].map(String::from)));
    assert!(matches!(desk.ask(Ask::CopyUser), Effect::None));
}

#[test]
fn locks_itself_and_forgets_everything() {
    let (mut desk, _) = Desk::ready();
    desk.add("Home router");
    desk.ask(Ask::ShowPassword(true));
    desk.wait(299);
    desk.ask(Ask::Tick);
    assert_eq!(desk.view().place, Place::Open);
    desk.ask(Ask::Touch); // somebody is there
    desk.wait(299);
    desk.ask(Ask::Tick); // the passing of time is not somebody
    assert_eq!(desk.view().place, Place::Open);
    desk.wait(1);
    desk.ask(Ask::Tick);
    let view = desk.view();
    assert_eq!((view.place, view.total), (Place::Locked, 0));
    assert!(view.rows.is_empty() && view.picked.is_none() && view.password.is_none());
    assert!(view.fresh.is_none() && view.backups.is_empty());

    // A click that comes after the time is up locks, and does nothing else.
    desk.unlock(PHRASE);
    desk.wait(86_400);
    assert!(matches!(desk.ask(Ask::CopyPassword), Effect::None));
    assert_eq!(desk.view().place, Place::Locked);

    // So does a clock that was set back.
    desk.unlock(PHRASE);
    desk.time.fetch_sub(1, Ordering::Relaxed);
    desk.ask(Ask::Tick);
    assert_eq!(desk.view().place, Place::Locked);

    desk.unlock(PHRASE);
    desk.ask(Ask::Lock);
    assert_eq!(desk.view().place, Place::Locked);
}

#[test]
fn a_wrong_passphrase_opens_nothing() {
    let (mut desk, key) = Desk::ready();
    desk.ask(Ask::Lock);
    for (typed, by_key) in [
        (OTHER, false),
        ("", false),
        (&*key, false),
        (PHRASE, true),
        ("", true),
    ] {
        desk.ask(Ask::Unlock(secret(typed), by_key));
        assert_eq!(desk.view().place, Place::Locked, "{typed}");
        assert_eq!(desk.view().note.tone, Tone::Bad);
    }
    // Nothing else works from outside.
    let late = [
        Ask::ShowPassword(true),
        Ask::CopyPassword,
        Ask::Edit(false),
        Ask::Save(parts("x")),
        Ask::Remove,
        Ask::Remove,
        Ask::BackUp,
        Ask::Restore,
        Ask::PickCopy(0),
        Ask::NewPassphrase,
        Ask::Choose(secret(OTHER)),
        Ask::WroteItDown,
        Ask::Confirm(secret(&key)),
        Ask::BackAStep,
        Ask::Go(Page::Settings),
        Ask::Setting(Setting::LockAfter),
        Ask::Search("a".into()),
        Ask::Pick(0),
    ];
    for ask in late {
        assert!(matches!(desk.ask(ask), Effect::None));
        assert_eq!((desk.view().place, desk.view().step), (Place::Locked, 0));
        assert_eq!(desk.view().lock_after, 5);
    }
    desk.unlock(PHRASE);
    assert_eq!(desk.view().total, 0);
}

#[test]
fn an_old_file_is_noticed_and_a_backup_brings_everything_back() {
    let (mut desk, _) = Desk::ready();
    desk.add("Home router");
    desk.ask(Ask::Lock);
    std::fs::copy(desk.file("chamber.db"), desk.file("old.db")).unwrap();
    desk.wait(3_600);
    desk.unlock(PHRASE);
    let newer = desk.add("Town library");
    desk.ask(Ask::Go(Page::Backups));
    desk.ask(Ask::BackUp);
    assert_eq!(desk.note(), (Tone::Good, "Backup made."));
    assert_eq!(desk.view().page, Page::Backups);
    assert!(desk.view().backups[0].text.ends_with("2 items."));
    desk.ask(Ask::Lock);
    desk.put_back("old.db");

    desk.ask(Ask::Unlock(secret(OTHER), false));
    assert_eq!(
        desk.view().place,
        Place::Locked,
        "a wrong passphrase learns nothing"
    );
    desk.ask(Ask::Unlock(secret(PHRASE), false));
    assert_eq!(desk.view().place, Place::OldFile);
    let copies = desk.view().copies.clone();
    let titles: Vec<_> = copies.iter().map(|copy| &*copy.title).collect();
    assert_eq!(titles, ["This computer", "Backup 1"]);
    assert!(
        copies[0]
            .text
            .contains("1 item. Backup 1 has all of it, and more.")
    );
    assert!(
        copies[1]
            .text
            .contains("2 items. Has everything from this computer, and more.")
    );
    assert_eq!(desk.view().picked_copy, 1, "the newest one is suggested");
    assert_eq!(desk.view().total, 0, "nothing was opened");

    desk.ask(Ask::LeaveClosed);
    assert_eq!(desk.view().place, Place::Locked);
    desk.ask(Ask::Unlock(secret(PHRASE), false));
    desk.ask(Ask::Restore);
    assert_eq!(
        (desk.view().place, desk.view().note.tone),
        (Place::Open, Tone::Good)
    );
    assert_eq!(desk.names(), ["Home router", "Town library"]);
    desk.ask(Ask::Pick(desk.view().rows[1].id));
    assert_eq!(desk.shown(), newer);
    // The file that was in the way is kept, and the vault works as before.
    let kept = std::fs::read(desk.file("replaced-1.db")).unwrap();
    assert!(kept == std::fs::read(desk.file("old.db")).unwrap());
    assert!(!desk.file("restored.db").exists());
    desk.add("Water company");
    desk.start();
    desk.unlock(PHRASE);
    assert_eq!(desk.view().total, 3);

    // The same trick with the old file of the restored vault.
    desk.ask(Ask::Lock);
    desk.put_back("replaced-1.db");
    desk.ask(Ask::Unlock(secret(PHRASE), false));
    assert_eq!(desk.view().place, Place::OldFile);
}

/// Somebody kept the very last file from before a restore, and puts it back.
#[test]
fn nothing_from_before_a_restore_opens_again() {
    let (mut desk, _) = Desk::ready();
    desk.add("Home router");
    desk.ask(Ask::Lock);
    std::fs::copy(desk.file("chamber.db"), desk.file("old.db")).unwrap();
    desk.unlock(PHRASE);
    desk.ask(Ask::BackUp);
    desk.add("Town library");
    desk.ask(Ask::Lock);
    std::fs::copy(desk.file("chamber.db"), desk.file("last.db")).unwrap();
    desk.put_back("old.db");
    desk.ask(Ask::Unlock(secret(PHRASE), false));
    desk.ask(Ask::Restore);
    assert_eq!(desk.view().place, Place::Open, "{:?}", desk.view().note);
    desk.ask(Ask::BackUp);
    desk.add("Water company");
    desk.ask(Ask::Lock);
    std::fs::copy(desk.file("chamber.db"), desk.file("second.db")).unwrap();
    let before = ["last.db", "old.db", "replaced-1.db", "backups/backup-1.db"];
    for file in before {
        desk.put_back(file);
        desk.ask(Ask::Unlock(secret(PHRASE), false));
        assert_eq!(desk.view().place, Place::OldFile, "{file}");
        desk.ask(Ask::LeaveClosed);
    }
    desk.put_back("second.db");
    desk.unlock(PHRASE);
    assert_eq!(desk.names(), ["Home router", "Water company"]);

    // A copy from before the first restore is chosen. The vault of the first
    // restore is over as well, because one of the copies comes from it.
    desk.ask(Ask::Lock);
    desk.put_back("last.db");
    desk.ask(Ask::Unlock(secret(PHRASE), false));
    assert_eq!(&*desk.view().copies[0].title, "This computer");
    desk.ask(Ask::PickCopy(0));
    desk.ask(Ask::Restore);
    assert_eq!(desk.names(), ["Home router", "Town library"]);
    desk.vault = None;
    let live = desk.behind_the_window();
    assert_eq!(live.devices().len(), 1, "this computer is listed once");
    drop(live);
    desk.put_back("second.db");
    desk.start();
    desk.ask(Ask::Unlock(secret(PHRASE), false));
    assert_eq!(desk.view().place, Place::OldFile);
}

/// The counter allows no more changes just when the old vault should end.
#[test]
fn a_restore_that_cannot_end_the_old_vault_does_not_happen() {
    let (mut desk, _) = Desk::ready();
    desk.add("Home router");
    desk.ask(Ask::BackUp);
    desk.add("Town library");
    desk.ask(Ask::Lock);
    std::fs::copy(desk.file("chamber.db"), desk.file("last.db")).unwrap();
    desk.put_back("backups/backup-1.db");
    let counter = desk.file("counter.txt");
    let text = std::fs::read_to_string(&counter).unwrap();
    let used: u64 = text.split(' ').nth(1).unwrap().parse().unwrap();
    // One more change is enough to make a vault, and not to end another.
    let tight = text.replacen(&CHANGES.to_string(), &(used + 1).to_string(), 1);
    std::fs::write(&counter, tight).unwrap();
    desk.ask(Ask::Unlock(secret(PHRASE), false));
    desk.ask(Ask::Restore);
    assert_eq!(desk.view().place, Place::OldFile);
    assert_eq!(desk.view().note.tone, Tone::Bad);
    assert!(!desk.file("restored.db").exists() && !desk.file("replaced-1.db").exists());
    let there = std::fs::read(desk.file("chamber.db")).unwrap();
    assert!(there == std::fs::read(desk.file("backups/backup-1.db")).unwrap());
    // With room again, the same press of the button works.
    let text = std::fs::read_to_string(&counter).unwrap();
    let more = text.replacen(&(used + 1).to_string(), &CHANGES.to_string(), 2);
    let more = more.replacen(&CHANGES.to_string(), &(used + 1).to_string(), 1);
    std::fs::write(&counter, more).unwrap();
    desk.ask(Ask::Restore);
    assert_eq!(desk.view().place, Place::Open, "{:?}", desk.view().note);
    desk.ask(Ask::Lock);
    desk.put_back("last.db");
    desk.ask(Ask::Unlock(secret(PHRASE), false));
    assert_eq!(desk.view().place, Place::OldFile);
}

#[test]
fn a_person_can_choose_the_older_copy() {
    let (mut desk, _) = Desk::ready();
    desk.add("Home router");
    desk.ask(Ask::BackUp);
    desk.add("Town library");
    desk.ask(Ask::BackUp);
    desk.ask(Ask::Lock);
    desk.put_back("backups/backup-1.db");
    // What an interrupted restore can leave behind.
    std::fs::write(desk.file("restored.db"), "half a file").unwrap();
    desk.ask(Ask::Unlock(secret(PHRASE), false));
    let titles: Vec<_> = desk.view().copies.iter().map(|copy| &*copy.title).collect();
    assert_eq!(titles, ["This computer", "Backup 2", "Backup 1"]);
    assert!(
        desk.view().copies[2]
            .text
            .contains("Backup 2 has all of it, and more.")
    );
    assert_eq!(desk.view().picked_copy, 1);
    desk.ask(Ask::PickCopy(9));
    assert_eq!(desk.view().picked_copy, 1);
    desk.ask(Ask::PickCopy(2));
    desk.ask(Ask::Restore);
    assert_eq!(desk.names(), ["Home router"]);
}

#[test]
fn a_lost_counter_asks_which_copy_is_right() {
    let (mut desk, _) = Desk::ready();
    desk.add("Home router");
    desk.start();
    std::fs::remove_file(desk.file("counter.txt")).unwrap();
    desk.ask(Ask::Unlock(secret(PHRASE), false));
    assert_eq!(desk.view().place, Place::Locked);
    assert!(desk.view().note.text.contains("counter does not answer"));
    FileCounter::create_with(&desk.file("counter.txt"), CHANGES).unwrap();
    desk.start();
    assert_eq!(
        desk.view().place,
        Place::Locked,
        "it is not taken for a new vault"
    );
    desk.ask(Ask::Unlock(secret(PHRASE), false));
    assert_eq!(
        (desk.view().place, desk.view().copies.len()),
        (Place::OldFile, 1)
    );
    desk.ask(Ask::Restore);
    assert_eq!(desk.names(), ["Home router"]);
    desk.add("Town library");
    // The restored vault takes the place of the lost one, not one beside it.
    desk.vault = None;
    let live = desk.behind_the_window();
    assert_eq!(live.devices().len(), 1);
}

#[test]
fn a_file_replaced_while_open_is_not_overwritten() {
    let (mut desk, _) = Desk::ready();
    desk.add("Home router");
    std::fs::rename(desk.file("chamber.db"), desk.file("aside.db")).unwrap();
    std::fs::write(desk.file("chamber.db"), "somebody else's").unwrap();
    desk.ask(Ask::Edit(false));
    desk.ask(Ask::Save(parts("Town library")));
    assert_eq!(desk.view().place, Place::Locked);
    assert!(desk.view().note.text.contains("was moved or replaced"));
    let now = std::fs::read(desk.file("chamber.db")).unwrap();
    assert_eq!(now, b"somebody else's");
    std::fs::rename(desk.file("aside.db"), desk.file("chamber.db")).unwrap();
    desk.unlock(PHRASE);
    assert_eq!(desk.names(), ["Home router"]);
}

#[test]
fn a_missing_file_is_not_a_new_beginning() {
    let (mut desk, _) = Desk::ready();
    desk.add("Home router");
    desk.start();
    std::fs::rename(desk.file("chamber.db"), desk.file("moved-away.db")).unwrap();
    desk.start();
    assert_eq!(desk.view().place, Place::Locked);
    desk.ask(Ask::Unlock(secret(PHRASE), false));
    let gone = "The vault's file is gone, and there is no backup of it.";
    assert_eq!(desk.note(), (Tone::Bad, gone));
    std::fs::rename(desk.file("moved-away.db"), desk.file("backups/backup-1.db")).unwrap();
    desk.ask(Ask::Unlock(secret(PHRASE), false));
    assert_eq!(desk.view().place, Place::OldFile);
    desk.ask(Ask::Restore);
    assert_eq!(desk.names(), ["Home router"]);
}

#[test]
fn the_recovery_key_leads_to_a_new_passphrase() {
    let (mut desk, key) = Desk::ready();
    desk.add("Home router");
    desk.ask(Ask::BackUp);
    desk.ask(Ask::Lock);
    desk.ask(Ask::Unlock(secret(&key), true));
    let view = desk.view();
    assert_eq!(
        (view.place, view.step, view.replacing),
        (Place::Open, 1, true)
    );
    desk.ask(Ask::Choose(secret(PHRASE)));
    assert_eq!(desk.view().step, 1, "not the one from before");
    assert_eq!(desk.view().note.tone, Tone::Bad);
    let new = desk.set_up(OTHER);
    for (typed, by_key) in [(PHRASE, false), (&*key, true)] {
        desk.ask(Ask::Unlock(secret(typed), by_key));
        assert_eq!(desk.view().place, Place::Locked);
    }
    desk.unlock(OTHER);
    assert_eq!(desk.names(), ["Home router"]);
    assert!(
        desk.view().backups[0]
            .text
            .starts_with("Opens only with an earlier passphrase")
    );
    desk.ask(Ask::Lock);
    desk.ask(Ask::Unlock(secret(&new), true));
    desk.ask(Ask::BackAStep); // not now
    assert_eq!((desk.view().step, desk.view().page), (0, Page::Settings));
    desk.ask(Ask::Lock);
    desk.unlock(OTHER);
}

#[test]
fn giving_up_a_new_passphrase_changes_nothing() {
    let (mut desk, key) = Desk::ready();
    desk.ask(Ask::NewPassphrase);
    desk.ask(Ask::Choose(secret(OTHER)));
    assert_eq!(desk.view().step, 2);
    desk.wait(301);
    desk.ask(Ask::Tick); // also when the vault locks itself meanwhile
    assert_eq!((desk.view().place, desk.view().step), (Place::Locked, 0));
    assert!(desk.view().groups.is_empty());
    desk.unlock(PHRASE);
    desk.ask(Ask::Lock);
    desk.ask(Ask::Unlock(secret(&key), true));
    assert_eq!(desk.view().place, Place::Open);
}

#[test]
fn is_covered_until_somebody_allows_pictures() {
    let mut desk = Desk::new();
    assert!(desk.view().covered_when_left(), "while setting up");
    desk.set_up(PHRASE);
    assert!(desk.view().covered_when_left(), "while locked");
    desk.unlock(PHRASE);
    desk.add("Home router");
    assert!(desk.view().covered_when_left());

    // The rest may be seen. What gives a secret away still may not.
    desk.ask(Ask::Setting(Setting::Screenshots(Capture::Always)));
    for page in [
        Page::Settings,
        Page::Screenshots,
        Page::Backups,
        Page::Passwords,
    ] {
        desk.ask(Ask::Go(page));
        assert_eq!(desk.view().page, page);
        assert!(!desk.view().covered_when_left(), "{page:?}");
    }
    desk.ask(Ask::ShowPassword(true));
    assert!(desk.view().covered_when_left(), "a password is shown");
    desk.ask(Ask::ShowPassword(false));
    assert!(!desk.view().covered_when_left());
    desk.ask(Ask::Edit(false));
    assert!(desk.view().covered_when_left(), "a password is made");
    desk.ask(Ask::Go(Page::Settings));
    desk.ask(Ask::NewPassphrase);
    assert!(desk.view().covered_when_left(), "a passphrase is chosen");
    desk.ask(Ask::Choose(secret(OTHER)));
    assert_eq!(desk.view().step, 2);
    assert!(desk.view().covered_when_left(), "a recovery key is shown");
    desk.ask(Ask::BackAStep);
    desk.ask(Ask::BackAStep);
    desk.ask(Ask::Lock);
    assert!(desk.view().covered_when_left(), "a passphrase is typed");

    // Secrets may be seen as well. The other choice alone covers everything.
    desk.unlock(PHRASE);
    desk.ask(Ask::Setting(Setting::SecretScreenshots(Capture::Always)));
    desk.ask(Ask::ShowPassword(true));
    assert!(!desk.view().covered_when_left());
    desk.ask(Ask::Setting(Setting::Screenshots(Capture::Block)));
    assert!(desk.view().covered_when_left());
    desk.ask(Ask::ShowPassword(false));
    assert!(desk.view().covered_when_left());
}

#[test]
fn only_an_offered_time_can_be_chosen() {
    let (mut desk, _) = Desk::ready();
    for (minutes, then) in [(15, 15), (7, 15), (0, 15), (u64::MAX, 15), (1, 1)] {
        desk.ask(Ask::Setting(Setting::Lock(minutes)));
        assert_eq!(desk.view().lock_after, then, "{minutes}");
    }
    desk.start();
    assert_eq!(desk.view().lock_after, 1, "it is not stored");
    desk.unlock(PHRASE);
    desk.wait(60);
    desk.ask(Ask::Tick);
    assert_eq!(desk.view().place, Place::Locked);
}

#[test]
fn only_a_lasting_choice_about_pictures_lasts() {
    let (mut desk, _) = Desk::ready();
    let choose = |desk: &mut Desk, capture| {
        desk.ask(Ask::Setting(Setting::Screenshots(capture)));
        desk.ask(Ask::Setting(Setting::SecretScreenshots(capture)));
    };
    let chosen = |desk: &Desk| (desk.view().screenshots, desk.view().secret_screenshots);
    let both = |capture| (capture, capture);
    choose(&mut desk, Capture::UntilLocked);
    assert_eq!(chosen(&desk), both(Capture::UntilLocked));
    desk.ask(Ask::Edit(false));
    assert!(!desk.view().covered_when_left());
    desk.ask(Ask::Lock);
    assert_eq!(chosen(&desk), both(Capture::Block));

    // The vault locks itself, or the app is closed.
    desk.unlock(PHRASE);
    choose(&mut desk, Capture::UntilLocked);
    desk.wait(5 * 60);
    desk.ask(Ask::Tick);
    assert_eq!(desk.view().place, Place::Locked);
    assert_eq!(chosen(&desk), both(Capture::Block));
    desk.unlock(PHRASE);
    choose(&mut desk, Capture::UntilLocked);
    desk.start();
    assert_eq!(chosen(&desk), both(Capture::Block));

    desk.unlock(PHRASE);
    choose(&mut desk, Capture::Always);
    desk.ask(Ask::Lock);
    assert_eq!(chosen(&desk), both(Capture::Always));
    desk.start();
    assert_eq!(chosen(&desk), both(Capture::Always));
    // A temporary choice also ends a lasting one.
    desk.unlock(PHRASE);
    choose(&mut desk, Capture::UntilLocked);
    desk.start();
    assert_eq!(chosen(&desk), both(Capture::Block));
    // Each is stored for itself, and nothing else counts as allowed.
    for (text, expected) in [
        ("screenshots always", (Capture::Always, Capture::Block)),
        (
            "secret-screenshots always",
            (Capture::Block, Capture::Always),
        ),
        (
            "screenshots Always\nsecret-screenshots yes",
            both(Capture::Block),
        ),
    ] {
        std::fs::write(desk.file("settings.txt"), text).unwrap();
        desk.start();
        assert_eq!(chosen(&desk), expected, "{text}");
    }
}

#[test]
fn settings_stay_and_a_wrong_file_does_no_harm() {
    let (mut desk, _) = Desk::ready();
    for setting in [Setting::LockAfter, Setting::ClearAfter, Setting::Appearance] {
        desk.ask(Ask::Setting(setting));
    }
    desk.start();
    let view = desk.view();
    assert_eq!(
        (view.lock_after, view.clear_after, view.dark),
        (15, 60, true)
    );
    std::fs::write(
        desk.file("settings.txt"),
        "lock 0\nclear 99999\ndark maybe\nmore",
    )
    .unwrap();
    desk.start();
    let view = desk.view();
    assert_eq!(
        (view.lock_after, view.clear_after, view.dark),
        (5, 30, false)
    );
}

#[test]
fn says_when_the_counter_wears_out() {
    let (mut desk, _) = Desk::ready();
    desk.start();
    let text = std::fs::read_to_string(desk.file("counter.txt")).unwrap();
    let rest = text.split_once('\n').unwrap().1;
    let used = CHANGES - 2;
    std::fs::write(
        desk.file("counter.txt"),
        format!("changes {used} of {CHANGES}\n{rest}"),
    )
    .unwrap();
    desk.unlock(PHRASE);
    desk.ask(Ask::Edit(false));
    desk.ask(Ask::Save(parts("One")));
    assert_eq!(
        desk.note().1,
        "Saved. The counter allows only 1 more change."
    );
    desk.ask(Ask::Edit(false));
    desk.ask(Ask::Save(parts("Two")));
    desk.ask(Ask::Edit(false));
    desk.ask(Ask::Save(parts("Three")));
    assert!(
        desk.note()
            .1
            .starts_with("The counter has reached its limit.")
    );
    assert_eq!((desk.view().place, desk.view().total), (Place::Open, 2));
    desk.ask(Ask::Lock);
    desk.unlock(PHRASE);
    assert_eq!(desk.names(), ["One", "Two"]);
}

/// Something that a later version of Vault, or another app, put there.
#[test]
fn leaves_alone_what_it_cannot_read() {
    let (mut desk, _) = Desk::ready();
    desk.add("Home router");
    desk.vault = None;
    let mut live = desk.behind_the_window();
    live.change(|draft| {
        draft.add_record(RecordKind::Password, b"GCVP\x03later".to_vec().into())?;
        // It looks like a password entry, but the chamber says that it is not one.
        let note = Entry::new(["Not a password", "", "", "", "x"], 0);
        draft.add_record(RecordKind::SecureNote, note.ok().unwrap().to_bytes())
    })
    .unwrap();
    drop(live);
    desk.start();
    desk.unlock(PHRASE);
    assert_eq!(
        desk.names(),
        ["Cannot be shown", "Cannot be shown", "Home router"]
    );
    let users: Vec<_> = desk.view().rows.iter().map(|row| &*row.user).collect();
    assert!(users.contains(&"Made by a newer version of Vault"));
    desk.ask(Ask::Pick(desk.view().rows[0].id));
    assert!(!desk.view().picked.as_ref().unwrap().1.readable);
    desk.ask(Ask::ShowPassword(true));
    assert!(desk.view().password.is_none());
    assert!(matches!(desk.ask(Ask::CopyPassword), Effect::None));
    desk.ask(Ask::Edit(true));
    assert_eq!(desk.view().page, Page::Passwords);
    desk.add("Town library");
    assert_eq!(desk.view().total, 4);
}

#[test]
fn keeps_to_its_own_folder() {
    let desk = Desk::new();
    let mode = |name: &str| {
        let data = std::fs::metadata(desk.file(name)).unwrap();
        data.permissions().mode() & 0o777
    };
    assert_eq!((mode(""), mode("backups")), (0o700, 0o700));
    let second = Folder::open(&desk.path).err().unwrap();
    assert_eq!(second, "Vault is already open in another window.");

    let foreign = desk.file("somebody-elses");
    std::fs::create_dir(&foreign).unwrap();
    std::fs::write(foreign.join("chamber.db"), "theirs").unwrap();
    assert!(
        Folder::open(&foreign)
            .err()
            .unwrap()
            .contains("Nothing was touched")
    );
    assert_eq!(std::fs::read_dir(&foreign).unwrap().count(), 1);
    // Nor one with a file of the same name.
    std::fs::write(foreign.join("PREVIEW-ONLY.txt"), "something else").unwrap();
    assert!(Folder::open(&foreign).is_err());
    assert_eq!(std::fs::read_dir(&foreign).unwrap().count(), 2);
}

#[test]
fn a_phone_locks_sooner_and_speaks_of_itself() {
    let mut desk = Desk::on(Device::Phone);
    assert_eq!(desk.view().lock_after, 1);
    desk.set_up(PHRASE);
    desk.unlock(PHRASE);
    desk.add("Home router");
    desk.ask(Ask::BackUp);
    desk.add("Town library");
    desk.wait(60);
    desk.ask(Ask::Tick);
    assert_eq!(desk.view().place, Place::Locked);
    desk.put_back("backups/backup-1.db");
    desk.ask(Ask::Unlock(secret(PHRASE), false));
    let copies = &desk.view().copies;
    assert_eq!(copies[0].title, "This phone");
    assert!(
        copies[1].text.contains("The same as this phone."),
        "{}",
        copies[1].text
    );
    assert!(copies.iter().all(|copy| !copy.text.contains("computer")));
    std::fs::write(desk.file("settings.txt"), "lock 7").unwrap();
    desk.start();
    assert_eq!(desk.view().lock_after, 1);
}

#[test]
fn any_row_can_be_copied_without_opening_it() {
    let (mut desk, _) = Desk::ready();
    let first = desk.add("Home router");
    desk.add("Town library");
    desk.ask(Ask::ShowPassword(true));
    let id = desk.view().rows[0].id;
    let Effect::Copy(text, 30) = desk.ask(Ask::CopyFrom(id)) else {
        panic!("nothing was copied");
    };
    assert_eq!(*text, first);
    assert_eq!(
        desk.view().password,
        None,
        "the other one is no longer shown"
    );
    assert_eq!(desk.note().0, Tone::Good);
    assert!(matches!(
        desk.ask(Ask::CopyFrom(99)),
        Effect::Copy(..) | Effect::None
    ));
    desk.ask(Ask::Lock);
    assert!(matches!(desk.ask(Ask::CopyFrom(id)), Effect::None));
}

#[test]
fn the_picture_among_recent_apps_has_its_own_setting() {
    let (mut desk, _) = Desk::ready();
    assert!(desk.view().hidden_in_recents);
    desk.ask(Ask::Setting(Setting::Recents));
    assert!(!desk.view().hidden_in_recents);
    desk.start();
    assert!(!desk.view().hidden_in_recents, "it is remembered");
    std::fs::write(desk.file("settings.txt"), "hidden-in-recents maybe").unwrap();
    desk.start();
    assert!(desk.view().hidden_in_recents);
}

#[test]
fn labs_says_what_is_new_until_somebody_turns_that_off() {
    let (mut desk, _) = Desk::ready();
    assert!(desk.view().labs_dot);
    desk.ask(Ask::Setting(Setting::LabsDot));
    assert!(!desk.view().labs_dot);
    desk.ask(Ask::Lock);
    assert!(!desk.view().labs_dot, "locking changes no setting");
    desk.start();
    assert!(!desk.view().labs_dot, "it is remembered");
    assert!(desk.view().hidden_in_recents, "and nothing else changed");
    std::fs::write(desk.file("settings.txt"), "labs-dot maybe").unwrap();
    desk.start();
    assert!(desk.view().labs_dot);
}

#[test]
fn a_backup_from_an_old_phone_opens_on_a_new_one() {
    let mut old = Desk::on(Device::Phone);
    let key = old.set_up(PHRASE);
    old.unlock(PHRASE);
    let password = old.add("Home router");
    old.ask(Ask::BackUp);
    let backup = old.file("backups/backup-1.db");

    let mut new = Desk::on(Device::Phone);
    new.ask(Ask::Bring(new.file("nothing.db")));
    assert_eq!(new.view().place, Place::SettingUp);
    assert_eq!(new.note().0, Tone::Bad);

    new.ask(Ask::Bring(backup.clone()));
    assert!(new.view().brought && new.view().place == Place::Locked);
    new.ask(Ask::Unlock(secret(OTHER), false));
    assert_eq!(new.note().0, Tone::Bad);
    assert!(!new.file("chamber.db").exists() && !new.file("backups/backup-1.db").exists());
    new.unlock(PHRASE);
    assert_eq!(new.note(), (Tone::Good, "Your vault is back."));
    assert!(!new.view().brought && new.view().copies.is_empty());
    assert_eq!(new.names(), ["Home router"]);
    assert_eq!(new.shown(), password);
    assert_eq!(new.view().backups.len(), 1, "what was brought is kept");
    assert!(!new.file("brought.db").exists(), "and only once");
    new.add("Town library");
    new.ask(Ask::Lock);
    new.unlock(PHRASE);
    assert_eq!(new.view().total, 2);

    // Not possible once there is a vault: it would be a way to replace it.
    new.ask(Ask::Lock);
    new.ask(Ask::Bring(backup.clone()));
    assert!(!new.view().brought);

    let mut paper = Desk::on(Device::Phone);
    paper.ask(Ask::Bring(backup));
    paper.ask(Ask::Unlock(secret(&key), true));
    assert!(paper.view().place == Place::Open && paper.view().replacing);
}

#[test]
fn a_file_that_is_no_backup_is_forgotten_again() {
    let mut desk = Desk::on(Device::Phone);
    let other = desk.file("holiday.txt");
    std::fs::write(&other, "not a vault").unwrap();
    desk.ask(Ask::Bring(other.clone()));
    desk.ask(Ask::Unlock(secret(PHRASE), false));
    assert_eq!(desk.note().0, Tone::Bad);
    assert_eq!(desk.view().place, Place::Locked);
    desk.ask(Ask::BackAStep);
    assert!(desk.view().place == Place::SettingUp && desk.view().step == 1);
    assert!(!desk.file("brought.db").exists());
    assert!(other.exists(), "the person's own file is never touched");
    // The same after the app was closed in the middle of it.
    desk.ask(Ask::Bring(other));
    desk.start();
    assert_eq!(desk.view().place, Place::SettingUp);
    desk.set_up(PHRASE);
}

/// Seals nothing: it stands in for the protected storage of a phone.
fn turn_on(desk: &mut Desk) -> Vec<u8> {
    let Effect::Seal(kept) = desk.ask(Ask::FingerOn(secret(PHRASE))) else {
        panic!("{:?}", desk.note());
    };
    assert_eq!(desk.view().finger, Finger::Off, "not before it is sealed");
    desk.ask(Ask::FingerSealed(b"sealed by the phone".to_vec()));
    assert_eq!(desk.note().0, Tone::Good);
    assert_eq!(desk.view().finger, ready());
    kept.as_bytes().to_vec()
}

fn ready() -> Finger {
    Finger::Ready(b"sealed by the phone".to_vec())
}

fn with_a_finger() -> (Desk, Vec<u8>) {
    let mut desk = Desk::on(Device::Phone);
    desk.set_up(PHRASE);
    desk.unlock(PHRASE);
    desk.add("Home router");
    let kept = turn_on(&mut desk);
    desk.ask(Ask::Lock);
    (desk, kept)
}

fn touch(desk: &mut Desk, kept: &[u8]) -> Place {
    desk.ask(Ask::FingerOpen(kept.to_vec().into()));
    desk.view().place
}

#[test]
fn a_finger_opens_the_vault_after_it_was_turned_on() {
    let (mut desk, kept) = with_a_finger();
    for _ in 0..2 {
        assert_eq!(desk.view().finger, ready());
        assert_eq!(touch(&mut desk, &kept), Place::Open);
        assert_eq!(desk.names(), ["Home router"]);
        desk.ask(Ask::Lock);
        // Android ends apps all the time. That changes nothing.
        desk.start();
    }
    // The file is not enough without what the phone keeps.
    let file = std::fs::read(desk.file("finger")).unwrap();
    assert!(!file.windows(8).any(|part| part == &kept[..8]));
    let mode = std::fs::metadata(desk.file("finger"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    // It is not in a backup.
    desk.unlock(PHRASE);
    desk.ask(Ask::BackUp);
    let backup = std::fs::read(desk.file("backups/backup-1.db")).unwrap();
    assert!(!backup.windows(16).any(|part| part == &file[21..37]));
}

#[test]
fn turning_it_on_needs_the_passphrase() {
    let mut desk = Desk::on(Device::Phone);
    desk.set_up(PHRASE);
    assert!(matches!(
        desk.ask(Ask::FingerOn(secret(PHRASE))),
        Effect::None
    ));
    desk.unlock(PHRASE);
    for wrong in [OTHER, "", "short"] {
        assert!(matches!(
            desk.ask(Ask::FingerOn(secret(wrong))),
            Effect::None
        ));
        assert_eq!(desk.note().1, "That passphrase does not open the vault.");
    }
    // Nothing was handed out, so nothing can come back.
    desk.ask(Ask::FingerSealed(b"made up".to_vec()));
    assert_eq!(desk.view().finger, Finger::Off);
    // Nor after the vault was locked in between.
    assert!(matches!(
        desk.ask(Ask::FingerOn(secret(PHRASE))),
        Effect::Seal(_)
    ));
    desk.ask(Ask::Lock);
    desk.unlock(PHRASE);
    desk.ask(Ask::FingerSealed(b"too late".to_vec()));
    assert_eq!(desk.view().finger, Finger::Off);
    for size in [0, 257] {
        assert!(matches!(
            desk.ask(Ask::FingerOn(secret(PHRASE))),
            Effect::Seal(_)
        ));
        desk.ask(Ask::FingerSealed(vec![1; size]));
        assert_eq!(desk.view().finger, Finger::Off);
    }
    assert!(!desk.file("finger").exists());
}

#[test]
fn the_passphrase_comes_first_after_a_restart_and_every_three_days() {
    const DAYS: u64 = 3 * 24 * 60 * 60;
    let (mut desk, kept) = with_a_finger();
    let refused = |desk: &mut Desk| {
        assert_eq!(desk.view().finger, Finger::PassphraseFirst);
        assert_eq!(touch(desk, &kept), Place::Locked);
        assert_eq!(
            desk.note(),
            (Tone::Bad, "This time Vault needs the passphrase.")
        );
    };
    desk.wait(DAYS - 1);
    assert_eq!(touch(&mut desk, &kept), Place::Open);
    desk.ask(Ask::Lock);
    desk.wait(1);
    desk.ask(Ask::Tick);
    refused(&mut desk);
    // Setting the clock back does not help.
    desk.time.store(NOON, Ordering::Relaxed);
    refused(&mut desk);
    desk.unlock(PHRASE);
    desk.ask(Ask::Lock);
    assert_eq!(touch(&mut desk, &kept), Place::Open);
    desk.ask(Ask::Lock);

    // A restart. The phone runs for less time than it did before.
    desk.boot.0 += 1;
    desk.boot.1.store(5, Ordering::Relaxed);
    desk.start();
    refused(&mut desk);
    // Even if the phone did not count that start.
    desk.boot.0 -= 1;
    desk.start();
    refused(&mut desk);
    desk.boot.0 += 1;
    desk.start();
    // Even when it has run for as long again.
    desk.boot.1.store(DAYS + 200, Ordering::Relaxed);
    refused(&mut desk);
    desk.unlock(PHRASE);
    desk.ask(Ask::Lock);
    desk.start();
    assert_eq!(touch(&mut desk, &kept), Place::Open);
}

#[test]
fn turning_it_off_ends_it() {
    for changed in [false, true] {
        let (mut desk, kept) = with_a_finger();
        let old = std::fs::read(desk.file("finger")).unwrap();
        desk.ask(Ask::FingerOff(changed));
        assert_eq!(desk.view().finger, Finger::Off);
        assert_eq!(desk.note().1.contains("changed"), changed);
        assert!(!desk.file("finger").exists());
        assert_eq!(touch(&mut desk, &kept), Place::Locked);
        // Turning it on again makes another secret. The old file knows nothing of it.
        desk.unlock(PHRASE);
        let new = turn_on(&mut desk);
        assert!(new != kept);
        desk.ask(Ask::Lock);
        desk.vault = None;
        std::fs::write(desk.file("finger"), old).unwrap();
        desk.start();
        assert_eq!(touch(&mut desk, &new), Place::Locked);
        assert_eq!(
            desk.note().1,
            "Your fingerprint does not fit this vault. Use the passphrase."
        );
        assert!(!desk.file("finger").exists());
    }
}

#[test]
fn a_new_passphrase_ends_it_too() {
    let (mut desk, kept) = with_a_finger();
    let old = std::fs::read(desk.file("finger")).unwrap();
    desk.unlock(PHRASE);
    desk.ask(Ask::NewPassphrase);
    desk.set_up(OTHER);
    assert_eq!(desk.view().finger, Finger::Off);
    assert!(!desk.file("finger").exists());
    // Not even with a copy of its file.
    desk.vault = None;
    std::fs::write(desk.file("finger"), old).unwrap();
    desk.start();
    assert_eq!(touch(&mut desk, &kept), Place::Locked);
    desk.unlock(OTHER);
}

#[test]
fn an_old_file_is_noticed_with_a_finger_too() {
    let (mut desk, kept) = with_a_finger();
    desk.unlock(PHRASE);
    desk.ask(Ask::BackUp);
    desk.add("Town library");
    desk.ask(Ask::Lock);
    desk.put_back("backups/backup-1.db");
    assert_eq!(touch(&mut desk, &kept), Place::OldFile);
    desk.ask(Ask::Restore);
    assert_eq!(desk.view().place, Place::Open, "{:?}", desk.note());
    desk.ask(Ask::Lock);
    assert_eq!(touch(&mut desk, &kept), Place::Open);
}

#[test]
fn a_new_vault_gets_a_finger_without_the_passphrase_once_more() {
    let new = || {
        let mut desk = Desk::on(Device::Phone);
        desk.set_up(PHRASE);
        assert!(!desk.view().just_made, "it is not open yet");
        desk
    };
    let refused = |desk: &mut Desk| {
        assert!(!desk.view().just_made);
        assert!(matches!(desk.ask(Ask::FingerFirst), Effect::None));
        assert_eq!(desk.note().0, Tone::Bad);
        desk.ask(Ask::FingerSealed(b"sealed by the phone".to_vec()));
        assert_eq!(desk.view().finger, Finger::Off);
    };
    let mut desk = new();
    assert!(matches!(desk.ask(Ask::FingerFirst), Effect::None));
    desk.unlock(PHRASE);
    assert!(desk.view().just_made);
    let Effect::Seal(kept) = desk.ask(Ask::FingerFirst) else {
        panic!("{:?}", desk.note());
    };
    desk.ask(Ask::FingerSealed(b"sealed by the phone".to_vec()));
    let kept = kept.as_bytes().to_vec();
    desk.ask(Ask::Lock);
    assert_eq!(touch(&mut desk, &kept), Place::Open);
    // Whoever picks it up later has to know the passphrase.
    assert!(!desk.view().just_made);
    desk.ask(Ask::FingerOff(false));
    refused(&mut desk);

    // It locked once, or the app was ended, or some time went by.
    let mut desk = new();
    desk.unlock(PHRASE);
    desk.ask(Ask::Lock);
    desk.unlock(PHRASE);
    refused(&mut desk);
    let mut desk = new();
    desk.start();
    desk.unlock(PHRASE);
    refused(&mut desk);
    let mut desk = new();
    desk.unlock(PHRASE);
    desk.boot.1.fetch_add(299, Ordering::Relaxed);
    desk.ask(Ask::Touch);
    assert!(desk.view().just_made);
    desk.boot.1.fetch_add(1, Ordering::Relaxed);
    desk.ask(Ask::Touch);
    refused(&mut desk);

    // A new passphrase for an old vault is no new vault.
    let mut desk = new();
    desk.unlock(PHRASE);
    desk.ask(Ask::NewPassphrase);
    desk.set_up("other made-up words here");
    desk.unlock("other made-up words here");
    refused(&mut desk);
}

#[test]
fn a_computer_has_no_finger() {
    let (mut desk, _) = Desk::ready();
    assert!(matches!(
        desk.ask(Ask::FingerOn(secret(PHRASE))),
        Effect::None
    ));
    desk.ask(Ask::FingerSealed(vec![1; 40]));
    assert_eq!(desk.view().finger, Finger::Off);
}

/// The three days are there so that nobody forgets the passphrase.
#[test]
fn the_recovery_key_does_not_count_as_the_passphrase() {
    let mut desk = Desk::on(Device::Phone);
    let key = desk.set_up(PHRASE);
    desk.unlock(PHRASE);
    turn_on(&mut desk);
    desk.ask(Ask::Lock);
    desk.wait(3 * 24 * 60 * 60);
    desk.ask(Ask::Unlock(secret(&key), true));
    assert_eq!((desk.view().place, desk.view().step), (Place::Open, 1));
    desk.ask(Ask::BackAStep);
    desk.ask(Ask::Lock);
    assert_eq!(desk.view().finger, Finger::PassphraseFirst);
}
