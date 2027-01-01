// SPDX-License-Identifier: GPL-3.0-only
//! One-time codes and their own lock, as on a phone. Made-up data only.

use goreecloud_vault_app::folder::Folder;
use goreecloud_vault_app::names::Names;
use goreecloud_vault_app::vault::{
    Ask, Boot, Capture, CodeAsk, CodeRow, CodesLock, Device, Effect, Finger, LookAt, Page, Place,
    Secret, Setting, Tone, Vault, View,
};
use goreecloud_vault_codes::{Other, Problem, Typed, read};
use std::collections::BTreeSet;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const PHRASE: &str = "made-up words for a test";
const NEW: &str = "quite different made-up words";
/// Noon in UTC on December 23, 2026.
const NOON: u64 = 1_798_027_200;
const MAIL: &str = "otpauth://totp/Example%20Mail:ada@mail.example?secret=JBSWY3DPEHPK3PXPJBSWY3DP&issuer=Example%20Mail";
const CLUB: &str =
    "otpauth://totp/Photo%20club:ada?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&digits=8";

/// The phone's own place for keys, which outlives the folder.
#[derive(Default)]
struct Keys {
    names: Mutex<BTreeSet<String>>,
    /// The phone goes off after so many more changes. Zero: it stays on.
    left: AtomicUsize,
}

impl Keys {
    fn change(&self, act: impl FnOnce(&mut BTreeSet<String>)) -> bool {
        let left = self.left.load(Ordering::Relaxed);
        if left == usize::MAX {
            return false; // it is off
        }
        act(&mut self.names.lock().unwrap());
        let next = match left {
            1 => usize::MAX,
            more => more.saturating_sub(1),
        };
        self.left.store(next, Ordering::Relaxed);
        next != usize::MAX
    }

    fn is_off(&self) -> bool {
        self.left.load(Ordering::Relaxed) == usize::MAX
    }
}

impl Names for Keys {
    fn all(&self) -> Option<Vec<String>> {
        let names = || self.names.lock().unwrap().iter().cloned().collect();
        (!self.is_off()).then(names)
    }

    fn make(&self, name: &str) -> bool {
        self.change(|names| {
            names.insert(name.into());
        })
    }

    fn remove(&self, name: &str) -> bool {
        self.change(|names| {
            names.remove(name);
        })
    }
}

struct Phone {
    path: PathBuf,
    keys: Arc<Keys>,
    time: Arc<AtomicU64>,
    /// How often it was started.
    boot: u64,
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
    fn empty() -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let name = format!("vault-codes-test-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir(&path).unwrap();
        Self {
            path,
            keys: Arc::default(),
            time: Arc::new(AtomicU64::new(NOON)),
            boot: 1,
            vault: None,
        }
    }

    fn start(&mut self) {
        self.start_with(true);
    }

    /// The app from before there were codes, or that of today.
    fn start_with(&mut self, codes: bool) {
        self.vault = None;
        self.keys.left.store(0, Ordering::Relaxed);
        let folder = Folder::open_with(&self.path.join("vault"), Some(self.keys.clone()));
        let (time, up) = (self.time.clone(), self.time.clone());
        let clock = Arc::new(move || time.load(Ordering::Relaxed));
        let up = Arc::new(move || up.load(Ordering::Relaxed) - NOON);
        let count = self.boot;
        let vault = Vault::new(folder.unwrap(), clock, Device::Phone);
        let vault = vault.with_finger(Boot { count, up });
        self.vault = Some(match codes {
            true => vault.with_codes(),
            false => vault,
        });
    }

    /// One that is set up and open, and what is on the paper.
    fn ready() -> (Self, String) {
        let mut phone = Self::empty();
        phone.start();
        let paper = phone.choose(PHRASE);
        phone.unlock(PHRASE);
        (phone, paper)
    }

    /// The same with its codes open, and one for a login.
    fn with_a_code() -> (Self, String) {
        let (mut phone, paper) = Self::ready();
        phone.login("Example Mail", "ada@mail.example");
        phone.open_codes(PHRASE);
        phone.keep(MAIL, Some("Example Mail"));
        (phone, paper)
    }

    fn choose(&mut self, phrase: &str) -> String {
        self.ask(Ask::Choose(secret(phrase)));
        assert_eq!(self.view().step, 2, "{:?}", self.view().note);
        let groups: Vec<_> = self.view().groups.iter().map(|g| g.to_string()).collect();
        self.ask(Ask::WroteItDown);
        self.ask(Ask::Confirm(secret(&groups.join("-"))));
        groups.join("-")
    }

    fn ask(&mut self, ask: Ask) -> Effect {
        self.vault.as_mut().unwrap().handle(ask)
    }

    fn code(&mut self, ask: CodeAsk) -> Effect {
        self.ask(Ask::Code(ask))
    }

    fn view(&self) -> &View {
        self.vault.as_ref().unwrap().view()
    }

    fn said(&self) -> (Tone, &str) {
        (self.view().note.tone, &self.view().note.text)
    }

    fn unlock(&mut self, phrase: &str) {
        self.ask(Ask::Unlock(secret(phrase), false));
        assert_eq!(self.view().place, Place::Open, "{:?}", self.view().note);
    }

    fn open_codes(&mut self, phrase: &str) -> Effect {
        let effect = self.code(CodeAsk::Open(secret(phrase)));
        assert_eq!(self.lock(), CodesLock::Open, "{:?}", self.view().note);
        effect
    }

    fn lock(&self) -> CodesLock {
        self.view().codes.lock
    }

    fn login(&mut self, name: &str, user: &str) {
        self.ask(Ask::Edit(false));
        let parts = [name, user, "", ""].map(str::to_owned);
        self.ask(Ask::Save(parts));
        assert_eq!(self.said(), (Tone::Good, "Saved."));
    }

    fn id(&self, name: &str) -> u32 {
        let mut rows = self.view().rows.iter();
        rows.find(|row| row.name == name).unwrap().id
    }

    fn keep(&mut self, link: &str, login: Option<&str>) {
        self.code(CodeAsk::Read(secret(link)));
        let login = login.map(|name| self.id(name));
        self.code(CodeAsk::Keep(login));
        let new = self.view().codes.new.as_ref();
        assert!(new.is_some_and(|new| new.kept), "{:?}", self.said());
        self.code(CodeAsk::Leave);
    }

    fn rows(&self) -> &[CodeRow] {
        &self.view().codes.rows
    }

    fn services(&self) -> Vec<&str> {
        self.rows().iter().map(|row| &*row.service).collect()
    }

    /// Which logins say that they have a code.
    fn marked(&self) -> Vec<&str> {
        let rows = self.view().rows.iter().filter(|row| row.code);
        rows.map(|row| &*row.name).collect()
    }

    fn wait(&self, seconds: u64) {
        self.time.fetch_add(seconds, Ordering::Relaxed);
    }

    fn file(&self, name: &str) -> PathBuf {
        self.path.join("vault").join(name)
    }

    /// A new phone, with this file from the old one.
    fn bring(&self, file: &Path) -> Self {
        let mut phone = Self::empty();
        phone.start();
        phone.ask(Ask::Bring(file.to_owned()));
        assert!(phone.view().brought, "{:?}", phone.said());
        phone
    }

    fn packed(&mut self) -> PathBuf {
        self.ask(Ask::BackUp);
        let file = self.path.join("packed");
        self.ask(Ask::Pack(file.clone()));
        assert_eq!(self.said(), (Tone::Good, "Backup made."));
        file
    }

    fn says(&self, what: LookAt) -> Option<&str> {
        let mut looks = self.view().looks.iter();
        looks
            .find(|look| look.what == what)
            .map(|look| &*look.title)
    }
}

/// What a finger gives back later. The test plays the phone's protected place.
fn kept(effect: Effect) -> Option<Vec<u8>> {
    match effect {
        Effect::SealCodes(secret) => Some(secret.as_bytes().to_vec()),
        _ => None,
    }
}

#[test]
fn an_open_vault_does_not_open_the_codes() {
    let (mut phone, _) = Phone::ready();
    assert_eq!(phone.lock(), CodesLock::Shut);
    let mode = |name| phone.file(name).metadata().unwrap().permissions().mode() & 0o777;
    assert_eq!(mode("codes.db"), 0o600);
    phone.login("Example Mail", "ada@mail.example");
    // Nothing works while they are closed.
    for ask in [
        CodeAsk::Read(secret(MAIL)),
        CodeAsk::Keep(None),
        CodeAsk::Copy(None),
        CodeAsk::Copy(Some(0)),
        CodeAsk::Restore,
        CodeAsk::Sealed(vec![1; 60]),
        CodeAsk::Make(secret(PHRASE), secret("")),
    ] {
        assert!(matches!(phone.code(ask), Effect::None));
        assert_eq!(phone.lock(), CodesLock::Shut);
        assert!(phone.view().codes.new.is_none());
    }
    phone.code(CodeAsk::Open(secret("not the right words")));
    assert_eq!(
        phone.said(),
        (Tone::Bad, "That passphrase does not open your codes.")
    );
    phone.code(CodeAsk::Open(secret("short")));
    assert_eq!(
        phone.said(),
        (Tone::Bad, "That passphrase does not open your codes.")
    );
    phone.open_codes(PHRASE);
    phone.keep(MAIL, Some("Example Mail"));
    let id = phone.id("Example Mail");
    assert_eq!(phone.services(), ["Example Mail"]);
    assert_eq!(phone.rows()[0].login, Some(id));
    assert_eq!(phone.marked(), ["Example Mail"]);
    // Locking closes both, and the login still says that it has one.
    phone.ask(Ask::Lock);
    assert!(phone.view().codes == Default::default());
    phone.unlock(PHRASE);
    assert_eq!((phone.lock(), phone.rows().len()), (CodesLock::Shut, 0));
    assert_eq!(phone.marked(), ["Example Mail"]);
    phone.open_codes(PHRASE);
    assert_eq!(phone.services(), ["Example Mail"]);
}

#[test]
fn shows_the_code_of_this_moment_and_the_next() {
    let (mut phone, _) = Phone::with_a_code();
    let code = read(MAIL).ok().unwrap();
    let right = |phone: &Phone, now: u64| {
        let (row, moment) = (&phone.rows()[0], code.at(now));
        assert_eq!((&row.now, &row.next), (&moment.now, &moment.next));
        assert_eq!((row.until, row.seconds), (now / 30 * 30 + 30, 30));
    };
    right(&phone, NOON);
    phone.wait(31);
    phone.ask(Ask::Tick);
    right(&phone, NOON + 31);
    // What is copied is never the one from before, whatever the window showed last.
    phone.wait(15);
    let id = phone.rows()[0].id;
    let Effect::Copy(text, 30) = phone.code(CodeAsk::Copy(Some(id))) else {
        panic!("nothing was copied");
    };
    assert_eq!(text, code.at(NOON + 46).now);
    assert!(phone.view().note.text.starts_with("Code copied."));
    // Looking at a code is no reason to stay open.
    for _ in 0..6 {
        phone.wait(10);
        phone.ask(Ask::Tick);
    }
    assert_eq!(phone.view().place, Place::Locked);
    assert!(phone.rows().is_empty());
}

#[test]
fn says_what_was_found_before_anything_is_stored() {
    let (mut phone, _) = Phone::ready();
    for (name, user) in [
        ("Aunt's garden", "ada"),
        ("Example Mail, old", "ada.old@mail.example"),
        ("Example Mail", "ada@mail.example"),
        ("Mail of the club", "ada@mail.example"),
        ("Secret", "ada@mail.example"),
    ] {
        phone.login(name, user);
    }
    let hidden = phone.id("Secret");
    phone.ask(Ask::Pick(hidden));
    phone.ask(Ask::Hide(true));
    phone.ask(Ask::Search("garden".into()));
    phone.open_codes(PHRASE);
    phone.code(CodeAsk::Read(secret(MAIL)));
    let new = phone.view().codes.new.clone().unwrap();
    assert_eq!(
        (&*new.row.service, &*new.row.account),
        ("Example Mail", "ada@mail.example")
    );
    assert_eq!((new.row.now.len(), new.kept), (6, false));
    let logins: Vec<_> = new.logins.iter().map(|l| (&*l.name, l.fits)).collect();
    let expected = [
        ("Example Mail", true),
        ("Example Mail, old", true),
        ("Mail of the club", true),
        ("Aunt's garden", false),
    ];
    assert_eq!(logins, expected);
    assert!(phone.rows().is_empty() && phone.marked().is_empty());
    phone.code(CodeAsk::Leave);
    assert!(phone.view().codes.new.is_none());
    // Going elsewhere forgets it too.
    phone.code(CodeAsk::Read(secret(MAIL)));
    phone.ask(Ask::Go(Page::Settings));
    assert!(phone.view().codes.new.is_none());
    // One without a login stands by itself, and nobody has the same one twice.
    phone.keep(CLUB, None);
    assert_eq!(phone.rows()[0].login, None);
    assert!(phone.marked().is_empty());
    phone.code(CodeAsk::Read(secret(CLUB)));
    phone.code(CodeAsk::Keep(None));
    assert_eq!(phone.said(), (Tone::Plain, "You have this code already."));
    assert_eq!(phone.rows().len(), 1);
    // A login that nobody has.
    phone.code(CodeAsk::Read(secret(MAIL)));
    phone.code(CodeAsk::Keep(Some(4_000_000)));
    assert_eq!(phone.rows().len(), 1);
}

#[test]
fn a_new_code_can_be_copied_before_and_after_it_is_kept() {
    let (mut phone, _) = Phone::ready();
    phone.open_codes(PHRASE);
    phone.code(CodeAsk::Read(secret(MAIL)));
    let now = read(MAIL).ok().unwrap().at(NOON).now;
    for keep in [true, false] {
        let Effect::Copy(text, _) = phone.code(CodeAsk::Copy(None)) else {
            panic!("nothing was copied");
        };
        assert_eq!(text, now);
        if keep {
            phone.code(CodeAsk::Keep(None));
        }
    }
    let new = phone.view().codes.new.clone().unwrap();
    assert!(new.kept && new.logins.is_empty());
    assert_eq!(new.row.id, phone.rows()[0].id);
}

#[test]
fn whatever_is_no_code_is_named() {
    let (mut phone, _) = Phone::ready();
    phone.open_codes(PHRASE);
    for (text, problem, title) in [
        (
            "WIFI:T:WPA;S:Made up;P:made-up;;",
            Problem::Other(Other::WiFi),
            "This is a code for a Wi-Fi",
        ),
        (
            "https://mail.example",
            Problem::Other(Other::Website),
            "This is the address of a website",
        ),
        (
            "otpauth://totp/a?secret=1",
            Problem::Key,
            "Vault cannot use this code",
        ),
    ] {
        phone.code(CodeAsk::Read(secret(text)));
        let wrong = phone.view().codes.wrong.clone().unwrap();
        assert_eq!((wrong.problem, wrong.title), (problem, title));
        assert!(phone.view().codes.new.is_none());
    }
    phone.code(CodeAsk::Read(secret(MAIL)));
    assert!(phone.view().codes.wrong.is_none());
    let mut parts = Typed {
        service: "Made up".into(),
        key: secret("jbsw y3dp ehpk 3px1"),
        ..Typed::default()
    };
    phone.code(CodeAsk::Leave);
    phone.code(CodeAsk::Type(parts.clone()));
    assert_eq!(phone.view().note.tone, Tone::Bad);
    assert!(phone.view().codes.new.is_none());
    parts.key = secret("jbsw y3dp ehpk 3pxp");
    phone.code(CodeAsk::Type(parts));
    assert!(phone.view().codes.new.is_some());
}

#[test]
fn codes_are_covered_as_secrets_are() {
    let (mut phone, _) = Phone::ready();
    phone.ask(Ask::Setting(Setting::Screenshots(Capture::Always)));
    assert!(!phone.view().covered_when_left());
    phone.open_codes(PHRASE);
    assert!(phone.view().covered_when_left());
}

// A finger.

/// Let a finger open the vault, and say what the effect of opening the codes is.
fn with_a_finger(phone: &mut Phone) {
    let Effect::Seal(_) = phone.ask(Ask::FingerOn(secret(PHRASE))) else {
        panic!("{:?}", phone.said());
    };
    phone.ask(Ask::FingerSealed(vec![5; 60]));
    assert_eq!(phone.view().finger, Finger::Ready(vec![5; 60]));
}

#[test]
fn a_finger_opens_the_codes_with_a_key_of_its_own() {
    let (mut phone, _) = Phone::with_a_code();
    phone.ask(Ask::Lock);
    phone.unlock(PHRASE);
    assert!(kept(phone.open_codes(PHRASE)).is_none(), "no finger is on");
    with_a_finger(&mut phone);
    phone.ask(Ask::Lock);
    phone.unlock(PHRASE);
    assert_eq!(phone.view().codes.finger, Finger::Off);
    let secret_of_codes = kept(phone.open_codes(PHRASE)).unwrap();
    phone.code(CodeAsk::Sealed(vec![6; 60]));
    assert_eq!(phone.view().codes.finger, Finger::Ready(vec![6; 60]));
    phone.ask(Ask::Lock);
    phone.unlock(PHRASE);
    let secret_of_codes = || secret_of_codes.clone().into();
    // It opens the codes only.
    phone.code(CodeAsk::OpenWithFinger(vec![7; 32].into()));
    assert_eq!(phone.lock(), CodesLock::Shut);
    assert_eq!(phone.view().codes.finger, Finger::Off, "it did not fit");
    let again = kept(phone.open_codes(PHRASE)).unwrap();
    phone.code(CodeAsk::Sealed(vec![6; 60]));
    phone.ask(Ask::Lock);
    phone.start();
    phone.unlock(PHRASE);
    phone.code(CodeAsk::OpenWithFinger(again.clone().into()));
    assert_eq!(
        (phone.lock(), phone.services()),
        (CodesLock::Open, vec!["Example Mail"])
    );
    phone.ask(Ask::Lock);
    phone.ask(Ask::FingerOpen(secret_of_codes()));
    assert_eq!(phone.view().place, Place::Locked);
}

/// Nobody types anything, and both are open.
#[test]
fn two_touches_open_both() {
    let (mut phone, _) = Phone::with_a_code();
    let Effect::Seal(vault) = phone.ask(Ask::FingerOn(secret(PHRASE))) else {
        panic!("{:?}", phone.said());
    };
    let vault = vault.as_bytes().to_vec();
    phone.ask(Ask::FingerSealed(vec![5; 60]));
    phone.ask(Ask::Lock);
    phone.unlock(PHRASE);
    let codes = kept(phone.open_codes(PHRASE)).unwrap();
    phone.code(CodeAsk::Sealed(vec![6; 60]));
    phone.start();
    phone.ask(Ask::FingerOpen(vault.into()));
    assert_eq!(
        (phone.view().place, phone.lock()),
        (Place::Open, CodesLock::Shut)
    );
    phone.code(CodeAsk::OpenWithFinger(codes.into()));
    assert_eq!(
        (phone.lock(), phone.services()),
        (CodesLock::Open, vec!["Example Mail"])
    );
}

#[test]
fn the_passphrase_comes_first_for_the_codes_too() {
    let (mut phone, _) = Phone::with_a_code();
    with_a_finger(&mut phone);
    phone.ask(Ask::Lock);
    phone.unlock(PHRASE);
    let secret_of_codes = kept(phone.open_codes(PHRASE)).unwrap();
    phone.code(CodeAsk::Sealed(vec![6; 60]));
    phone.ask(Ask::Lock);
    phone.unlock(PHRASE);
    phone.boot = 2;
    phone.start();
    // One passphrase after a restart is enough for both.
    phone.unlock(PHRASE);
    assert_eq!(phone.view().codes.finger, Finger::Ready(vec![6; 60]));
    phone.ask(Ask::Setting(Setting::Lock(15)));
    // Nobody lets a phone lie open for three days, but the clock can say so.
    for _ in 0..3 * 24 * 6 {
        phone.wait(600);
        phone.ask(Ask::Touch);
    }
    assert_eq!(phone.view().codes.finger, Finger::PassphraseFirst);
    phone.code(CodeAsk::OpenWithFinger(secret_of_codes.into()));
    assert_eq!(
        phone.said(),
        (Tone::Bad, "This time the codes need the passphrase.")
    );
    assert!(kept(phone.open_codes(PHRASE)).is_none(), "it is on already");
    assert_eq!(phone.view().codes.finger, Finger::Ready(vec![6; 60]));
    // Turning it off is for both.
    phone.ask(Ask::FingerOff(false));
    assert_eq!(phone.view().codes.finger, Finger::Off);
    assert!(!phone.file("finger-codes").exists());
}

// A vault from before.

#[test]
fn a_vault_from_before_gets_its_second_lock_with_both_secrets() {
    let mut phone = Phone::empty();
    phone.start_with(false);
    let paper = phone.choose(PHRASE);
    phone.unlock(PHRASE);
    phone.login("Example Mail", "ada@mail.example");
    assert_eq!(phone.lock(), CodesLock::None);
    assert!(!phone.file("codes.db").exists());
    phone.start();
    phone.unlock(PHRASE);
    assert_eq!(phone.lock(), CodesLock::Missing);
    assert_eq!(phone.says(LookAt::Backup), Some("There is no backup yet"));
    let other = "0000-0000-0000-0000-0000-0000-0000-0000";
    for (phrase, paper) in [
        (NEW, &*paper),
        (PHRASE, other),
        (PHRASE, "x"),
        ("x", &paper),
    ] {
        phone.code(CodeAsk::Make(secret(phrase), secret(paper)));
        assert_eq!(
            (phone.lock(), phone.said().0),
            (CodesLock::Missing, Tone::Bad)
        );
    }
    phone.code(CodeAsk::Make(secret(PHRASE), secret(&paper.to_lowercase())));
    assert_eq!(
        (phone.lock(), phone.said().0),
        (CodesLock::Open, Tone::Good)
    );
    phone.keep(MAIL, Some("Example Mail"));
    phone.ask(Ask::Lock);
    // The paper opens both.
    phone.ask(Ask::Unlock(secret(&paper), true));
    assert_eq!(
        (phone.lock(), phone.services()),
        (CodesLock::Open, vec!["Example Mail"])
    );
}

/// The phone stops before the second file is there.
#[test]
fn a_new_vault_without_its_second_file_is_one_from_before() {
    let mut phone = Phone::empty();
    phone.start();
    phone.choose(PHRASE);
    std::fs::remove_file(phone.file("codes.db")).unwrap();
    phone.unlock(PHRASE);
    assert_eq!(phone.lock(), CodesLock::Missing);
}

// A new passphrase.

#[test]
fn a_new_passphrase_needs_open_codes_and_is_for_both() {
    let (mut phone, paper) = Phone::with_a_code();
    phone.ask(Ask::Lock);
    phone.unlock(PHRASE);
    phone.ask(Ask::NewPassphrase);
    assert_eq!(phone.view().step, 0);
    assert!(phone.view().note.text.starts_with("Open your codes first."));
    phone.open_codes(PHRASE);
    phone.ask(Ask::NewPassphrase);
    let new_paper = phone.choose(NEW);
    assert_eq!(
        (phone.view().place, phone.said().0),
        (Place::Locked, Tone::Good)
    );
    phone.unlock(NEW);
    phone.code(CodeAsk::Open(secret(PHRASE)));
    assert_eq!(phone.lock(), CodesLock::Shut);
    phone.open_codes(NEW);
    phone.ask(Ask::Lock);
    phone.ask(Ask::Unlock(secret(&paper), true));
    assert_eq!(phone.view().place, Place::Locked);
    phone.ask(Ask::Unlock(secret(&new_paper), true));
    assert_eq!((phone.lock(), phone.view().step), (CodesLock::Open, 1));
    phone.choose("the third made-up words");
    phone.unlock("the third made-up words");
    phone.open_codes("the third made-up words");
    assert_eq!(phone.services(), ["Example Mail"]);
}

/// Wherever the phone stops, one passphrase opens both afterwards.
#[test]
fn a_change_that_stops_anywhere_finishes_by_itself() {
    let mut seen = BTreeSet::new();
    for changes in 1.. {
        let (mut phone, _) = Phone::with_a_code();
        phone.ask(Ask::NewPassphrase);
        phone.ask(Ask::Choose(secret(NEW)));
        let paper: Vec<_> = phone.view().groups.iter().map(|g| g.to_string()).collect();
        phone.ask(Ask::WroteItDown);
        phone.keys.left.store(changes, Ordering::Relaxed);
        phone.ask(Ask::Confirm(secret(&paper.join("-"))));
        let finished = !phone.keys.is_off();
        phone.start();
        phone.ask(Ask::Unlock(secret(NEW), false));
        let changed = phone.view().place == Place::Open;
        let right = if changed { NEW } else { PHRASE };
        if !changed {
            phone.unlock(PHRASE);
        }
        assert_eq!(phone.lock(), CodesLock::Shut, "stopped after {changes}");
        phone.open_codes(right);
        assert_eq!(phone.services(), ["Example Mail"]);
        assert_eq!(phone.marked(), ["Example Mail"]);
        seen.insert(changed);
        if finished {
            break;
        }
        assert!(changes < 20);
    }
    // The first change of the counter is the one that decides.
    assert!(seen.contains(&true));
}

/// Without the counter's change, nothing changed. The codes may be ready already.
#[test]
fn a_change_that_the_vault_refuses_leaves_both_as_they_were() {
    let (mut phone, _) = Phone::with_a_code();
    phone.ask(Ask::NewPassphrase);
    phone.ask(Ask::Choose(secret(NEW)));
    let paper: Vec<_> = phone.view().groups.iter().map(|g| g.to_string()).collect();
    phone.ask(Ask::WroteItDown);
    phone.keys.left.store(usize::MAX, Ordering::Relaxed);
    phone.ask(Ask::Confirm(secret(&paper.join("-"))));
    assert_eq!(phone.said().0, Tone::Bad);
    phone.start();
    phone.unlock(PHRASE);
    phone.open_codes(PHRASE);
    assert_eq!(phone.services(), ["Example Mail"]);
}

// Beside its login.

#[test]
fn a_login_learns_later_that_it_has_a_code() {
    let (mut phone, _) = Phone::ready();
    phone.login("Example Mail", "ada@mail.example");
    phone.open_codes(PHRASE);
    phone.code(CodeAsk::Read(secret(MAIL)));
    let login = phone.id("Example Mail");
    phone.keys.left.store(2, Ordering::Relaxed); // the code itself is stored
    phone.code(CodeAsk::Keep(Some(login)));
    phone.start();
    phone.unlock(PHRASE);
    assert!(phone.marked().is_empty());
    phone.open_codes(PHRASE);
    assert_eq!(phone.services(), ["Example Mail"]);
    assert_eq!(phone.marked(), ["Example Mail"]);
}

#[test]
fn a_code_outlives_its_login() {
    let (mut phone, _) = Phone::with_a_code();
    let login = phone.id("Example Mail");
    phone.ask(Ask::Pick(login));
    phone.ask(Ask::Remove);
    phone.ask(Ask::Remove);
    assert_eq!(phone.view().total, 0, "{:?}", phone.said());
    assert_eq!(
        (phone.services(), phone.rows()[0].login),
        (vec!["Example Mail"], None)
    );
}

// Managing a single code. The view only holds a selection, never its key.

fn manage(phone: &mut Phone, service: &str) -> String {
    let id = phone
        .rows()
        .iter()
        .find(|row| row.service == service)
        .unwrap()
        .id;
    phone.code(CodeAsk::Manage(id));
    phone.view().codes.managed.as_ref().unwrap().handle.clone()
}

fn edit_code(phone: &mut Phone, handle: &str, service: &str, account: &str, login: Option<u32>) {
    phone.code(CodeAsk::Edit {
        handle: handle.into(),
        service: service.into(),
        account: account.into(),
        login,
    });
}

fn confirm_removal(phone: &mut Phone, handle: &str) -> String {
    phone.code(CodeAsk::PrepareRemove(handle.into()));
    let selected = phone.view().codes.managed.as_ref().unwrap();
    assert!(selected.removing);
    assert_ne!(selected.handle, handle);
    selected.handle.clone()
}

#[test]
fn editing_and_removing_preserve_the_codes_and_other_logins() {
    let (mut phone, _) = Phone::with_a_code();
    phone.login("Other Mail", "ada@other.example");
    phone.keep(CLUB, Some("Example Mail"));
    let old = phone.packed();
    let handle = manage(&mut phone, "Example Mail");
    let original = phone.view().codes.managed.as_ref().unwrap().row.clone();
    let other = phone.id("Other Mail");
    for invalid in ["", "bad\u{200b}name", &"x".repeat(201)] {
        edit_code(&mut phone, &handle, invalid, "account", Some(other));
        assert_eq!(phone.said().0, Tone::Bad);
        assert_eq!(phone.services(), ["Example Mail", "Photo club"]);
    }
    edit_code(
        &mut phone,
        &handle,
        "Renamed Mail",
        "other account",
        Some(other),
    );
    assert_eq!(phone.said().0, Tone::Good);
    assert!(phone.view().codes.managed.is_none());
    let changed = phone
        .rows()
        .iter()
        .find(|row| row.service == "Renamed Mail")
        .unwrap();
    assert_eq!(
        (&changed.now, &changed.next, changed.seconds),
        (&original.now, &original.next, original.seconds)
    );
    assert_eq!(changed.account, "other account");
    assert_eq!(changed.login, Some(other));
    assert_eq!(phone.marked(), ["Example Mail", "Other Mail"]);
    assert!(phone.says(LookAt::Backup).is_some());

    // Removal takes a new explicit confirmation. Older backups are not deleted.
    let handle = manage(&mut phone, "Renamed Mail");
    phone.code(CodeAsk::Remove(handle.clone()));
    assert_eq!(phone.rows().len(), 2);
    let confirmed = confirm_removal(&mut phone, &handle);
    phone.code(CodeAsk::Remove(confirmed));
    assert_eq!(phone.said().0, Tone::Good);
    assert_eq!(phone.services(), ["Photo club"]);
    assert_eq!(phone.marked(), ["Example Mail"]);
    assert_eq!(phone.view().total, 2);
    let handle = manage(&mut phone, "Photo club");
    let confirmed = confirm_removal(&mut phone, &handle);
    phone.code(CodeAsk::Remove(confirmed));
    assert!(phone.rows().is_empty());
    assert!(phone.marked().is_empty());
    assert_eq!(phone.view().total, 2);
    let mut earlier = phone.bring(&old);
    earlier.unlock(PHRASE);
    earlier.open_codes(PHRASE);
    assert_eq!(earlier.services(), ["Example Mail", "Photo club"]);
}

#[test]
fn locked_stale_cancelled_or_hidden_selections_cannot_change_a_code() {
    let (mut phone, _) = Phone::with_a_code();
    phone.login("Hidden login", "ada");
    let hidden = phone.id("Hidden login");
    phone.ask(Ask::Pick(hidden));
    phone.ask(Ask::Hide(true));
    let handle = manage(&mut phone, "Example Mail");
    assert!(
        !phone
            .view()
            .codes
            .managed
            .as_ref()
            .unwrap()
            .logins
            .iter()
            .any(|login| login.id == hidden)
    );
    edit_code(&mut phone, &handle, "Wrong", "", Some(hidden));
    assert_eq!(phone.said().0, Tone::Bad);
    assert_eq!(phone.services(), ["Example Mail"]);
    let confirmed = confirm_removal(&mut phone, &handle);
    phone.code(CodeAsk::CancelRemove(confirmed.clone()));
    phone.code(CodeAsk::Remove(confirmed));
    assert_eq!(phone.services(), ["Example Mail"]);
    let handle = manage(&mut phone, "Example Mail");
    let confirmed = confirm_removal(&mut phone, &handle);
    phone.ask(Ask::Lock);
    phone.unlock(PHRASE);
    phone.code(CodeAsk::Remove(confirmed.clone()));
    edit_code(&mut phone, &handle, "Wrong", "", None);
    assert_eq!(phone.lock(), CodesLock::Shut);
    assert!(phone.view().codes.managed.is_none());
    phone.open_codes(PHRASE);
    let next = manage(&mut phone, "Example Mail");
    assert_ne!(next, handle);
    phone.code(CodeAsk::Remove(confirmed));
    edit_code(&mut phone, &handle, "Wrong", "", None);
    assert_eq!(phone.services(), ["Example Mail"]);
    phone.code(CodeAsk::Leave);
    edit_code(&mut phone, &next, "Wrong", "", None);
    assert_eq!(phone.services(), ["Example Mail"]);
}

#[test]
fn a_hidden_link_is_not_a_default_choice_for_an_edit() {
    let (mut phone, _) = Phone::with_a_code();
    let login = phone.id("Example Mail");
    phone.ask(Ask::Pick(login));
    phone.ask(Ask::Hide(true));
    let handle = manage(&mut phone, "Example Mail");
    let selected = phone.view().codes.managed.as_ref().unwrap();
    assert!(selected.linked);
    assert_eq!(selected.row.login, None);
    assert!(selected.logins.is_empty());
    edit_code(&mut phone, &handle, "Renamed", "", Some(login));
    assert_eq!(phone.said().0, Tone::Bad);
    assert_eq!(phone.services(), ["Example Mail"]);
    // Explicit no-login selection is permitted, but no hidden target is usable.
    edit_code(&mut phone, &handle, "Renamed", "", None);
    assert_eq!(phone.said().0, Tone::Good);
    let _ = manage(&mut phone, "Renamed");
    assert!(!phone.view().codes.managed.as_ref().unwrap().linked);
}

#[test]
fn changing_a_login_repairs_both_marks_after_an_interrupted_save() {
    let (mut phone, _) = Phone::with_a_code();
    phone.login("Other Mail", "ada@other.example");
    let other = phone.id("Other Mail");
    let handle = manage(&mut phone, "Example Mail");
    phone.keys.left.store(2, Ordering::Relaxed);
    edit_code(&mut phone, &handle, "Moved Mail", "", Some(other));
    phone.start();
    phone.unlock(PHRASE);
    phone.open_codes(PHRASE);
    assert_eq!(phone.services(), ["Moved Mail"]);
    assert_eq!(phone.marked(), ["Other Mail"]);
    assert_eq!(phone.rows()[0].login, Some(phone.id("Other Mail")));
    phone.start();
    phone.unlock(PHRASE);
    phone.open_codes(PHRASE);
    assert_eq!(phone.marked(), ["Other Mail"]);
}

#[test]
fn interrupted_removal_repairs_the_mark_without_reviving_the_code() {
    let (mut phone, _) = Phone::with_a_code();
    let handle = manage(&mut phone, "Example Mail");
    let confirmed = confirm_removal(&mut phone, &handle);
    phone.keys.left.store(2, Ordering::Relaxed);
    phone.code(CodeAsk::Remove(confirmed));
    phone.start();
    phone.unlock(PHRASE);
    phone.open_codes(PHRASE);
    assert!(phone.rows().is_empty());
    assert!(phone.marked().is_empty());
    assert_eq!(phone.view().total, 1);
}

// Backups.

#[test]
fn a_backup_is_one_file_with_both() {
    let (mut phone, paper) = Phone::with_a_code();
    assert_eq!(phone.says(LookAt::Backup), Some("There is no backup yet"));
    let file = phone.packed();
    assert_eq!(phone.lock(), CodesLock::Open, "they stay open");
    assert_eq!(phone.services(), ["Example Mail"]);
    assert_eq!(phone.says(LookAt::Backup), None);
    assert!(
        phone.view().backups[0]
            .text
            .ends_with("1 item, and the codes.")
    );
    assert!(
        std::fs::read(&file)
            .unwrap()
            .starts_with(b"GCVBACK\x01\x02")
    );
    // Another code: the backup lacks it, and Vault says so, also when they are closed.
    phone.keep(CLUB, None);
    let newer = Some("Your codes may be newer than the last backup");
    phone.ask(Ask::Search(String::new()));
    assert_eq!(phone.says(LookAt::Backup), newer);
    phone.ask(Ask::Lock);
    phone.unlock(PHRASE);
    assert_eq!(phone.says(LookAt::Backup), newer);

    let mut new = phone.bring(&file);
    new.unlock(PHRASE);
    assert_eq!(
        new.said(),
        (Tone::Good, "Your vault is back, and so are the codes.")
    );
    assert_eq!(
        (new.lock(), new.marked()),
        (CodesLock::Shut, vec!["Example Mail"])
    );
    assert_eq!(new.says(LookAt::Backup), None);
    new.open_codes(PHRASE);
    assert_eq!(new.services(), ["Example Mail"]);
    assert_eq!(new.rows()[0].login, Some(new.id("Example Mail")));

    // With the paper, both get new secrets.
    let mut new = phone.bring(&file);
    new.ask(Ask::Unlock(secret(&paper), true));
    assert_eq!((new.lock(), new.view().step), (CodesLock::Open, 1));
    new.choose(NEW);
    new.unlock(NEW);
    new.open_codes(NEW);
    assert_eq!(new.services(), ["Example Mail"]);
}

#[test]
fn a_backup_from_before_has_no_codes() {
    let mut old = Phone::empty();
    old.start_with(false);
    old.choose(PHRASE);
    old.unlock(PHRASE);
    old.ask(Ask::BackUp);
    let mut new = old.bring(&old.file("backups/backup-1.db"));
    new.unlock(PHRASE);
    let note = "Your vault is back. There were no codes in this file.";
    assert_eq!(
        (new.lock(), new.said()),
        (CodesLock::Missing, (Tone::Good, note))
    );
}

#[test]
fn a_file_with_something_missing_is_no_backup() {
    let (mut phone, _) = Phone::with_a_code();
    let file = phone.packed();
    let whole = std::fs::read(&file).unwrap();
    for bytes in [
        &whole[..whole.len() - 1],
        &[&whole[..], b"x"].concat(),
        &whole[..20],
    ] {
        std::fs::write(&file, bytes).unwrap();
        let mut new = Phone::empty();
        new.start();
        new.ask(Ask::Bring(file.clone()));
        assert_eq!(
            (new.view().place, new.said().0),
            (Place::SettingUp, Tone::Bad)
        );
        assert!(!new.file("brought.db").exists() && !new.file("brought-codes.db").exists());
    }
}

/// Codes that were left by an interruption are never taken for another backup.
#[test]
fn half_a_backup_is_none() {
    let (mut phone, _) = Phone::with_a_code();
    std::fs::write(phone.file("backups/codes-1.db"), "left behind").unwrap();
    phone.ask(Ask::BackUp);
    assert_eq!(phone.said(), (Tone::Good, "Backup made."));
    assert_eq!(phone.view().backups.len(), 1);
    let read = |name| std::fs::read(phone.file(name)).unwrap();
    assert_eq!(read("backups/codes-1.db"), read("codes.db"));
}

#[test]
fn an_old_file_of_codes_is_noticed_and_a_person_chooses() {
    let (mut phone, _) = Phone::with_a_code();
    phone.ask(Ask::BackUp);
    let old = std::fs::read(phone.file("codes.db")).unwrap();
    phone.keep(CLUB, None);
    phone.ask(Ask::BackUp);
    phone.ask(Ask::Lock);
    phone.vault = None;
    std::fs::write(phone.file("codes.db"), &old).unwrap();
    phone.start();
    phone.unlock(PHRASE);
    phone.code(CodeAsk::Open(secret(NEW)));
    assert_eq!(phone.lock(), CodesLock::Shut);
    assert!(phone.view().codes.copies.is_empty() && phone.said().0 == Tone::Bad);
    phone.code(CodeAsk::Open(secret(PHRASE)));
    assert_eq!(phone.lock(), CodesLock::Shut);
    let titles = |phone: &Phone| -> Vec<_> {
        let copies = phone.view().codes.copies.iter();
        copies.map(|line| line.title.clone()).collect()
    };
    assert_eq!(titles(&phone), ["This phone", "Backup 2", "Backup 1"]);
    assert_eq!(phone.view().codes.picked_copy, 1, "the newest");
    assert!(phone.view().codes.copies[1].text.contains("2 codes."));
    phone.code(CodeAsk::PickCopy(9));
    assert_eq!(phone.view().codes.picked_copy, 1);
    phone.code(CodeAsk::Restore);
    assert_eq!(
        (phone.lock(), phone.said().0),
        (CodesLock::Open, Tone::Good)
    );
    assert_eq!(phone.services(), ["Example Mail", "Photo club"]);
    // The old one never opens again, wherever it is put.
    phone.ask(Ask::Lock);
    phone.vault = None;
    std::fs::write(phone.file("codes.db"), &old).unwrap();
    phone.start();
    phone.unlock(PHRASE);
    phone.code(CodeAsk::Open(secret(PHRASE)));
    assert_eq!(phone.lock(), CodesLock::Shut);
    assert!(!titles(&phone).is_empty());
}

#[test]
fn a_lost_file_of_codes_comes_back_from_a_backup() {
    let (mut phone, _) = Phone::with_a_code();
    phone.ask(Ask::BackUp);
    phone.ask(Ask::Lock);
    phone.vault = None;
    std::fs::remove_file(phone.file("codes.db")).unwrap();
    phone.start();
    phone.unlock(PHRASE);
    assert_eq!(phone.lock(), CodesLock::Shut);
    phone.code(CodeAsk::Open(secret(PHRASE)));
    assert_eq!(phone.view().codes.copies.len(), 1);
    phone.code(CodeAsk::Restore);
    assert_eq!(
        (phone.lock(), phone.services()),
        (CodesLock::Open, vec!["Example Mail"])
    );
}

/// An older vault came back, but the codes have the passphrase of today.
#[test]
fn says_that_the_codes_have_another_passphrase() {
    let (mut phone, _) = Phone::with_a_code();
    phone.ask(Ask::BackUp);
    phone.ask(Ask::NewPassphrase);
    let paper = phone.choose(NEW);
    phone.vault = None;
    std::fs::remove_file(phone.file("chamber.db")).unwrap();
    phone.start();
    phone.ask(Ask::Unlock(secret(PHRASE), false));
    phone.ask(Ask::Restore);
    assert_eq!(phone.view().place, Place::Open, "{:?}", phone.said());
    phone.code(CodeAsk::Open(secret(PHRASE)));
    assert!(phone.view().note.text.contains("another passphrase"));
    phone.open_codes(NEW);
    // The next change makes them the same again.
    phone.ask(Ask::NewPassphrase);
    phone.choose("the third made-up words");
    phone.unlock("the third made-up words");
    phone.open_codes("the third made-up words");
    drop(paper);
}
