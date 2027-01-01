// SPDX-License-Identifier: GPL-3.0-only
//! The one-time codes. They are in a chamber of their own, so an open vault gives
//! away none of them and no key to them. `docs/ONE-TIME-CODES.md` says why.

use super::copies::newest;
use super::finger::Stored;
use super::sorting::unless;
use super::words::{bad, explain, good, plain};
use super::{Copy, Effect, Finger, Line, Live, Place, Secret, Vault, chamber};
use goreecloud_vault_catalog::{ChamberId, RecordKind};
use goreecloud_vault_chamber::contents::{Contents, EditError, ItemId};
use goreecloud_vault_chamber::live::LiveError;
use goreecloud_vault_chamber::quick::{DeviceSecret, QuickLock};
use goreecloud_vault_chamber::roster::DeviceName;
use goreecloud_vault_chamber::store::{StoreError, interrupted, review_backup};
use goreecloud_vault_chamber::unlock::{Passphrase, Proposal, RecoveryKey, Unlock};
use goreecloud_vault_codes::{Code, Other, Problem, Typed, read, typed};
use goreecloud_vault_passwords::Field;
use goreecloud_vault_records::places::Place as Sorted;
use std::collections::BTreeSet;
use zeroize::Zeroizing;

/// What a person can do with the codes.
pub enum CodeAsk {
    /// Open them with the passphrase.
    Open(Secret),
    /// With what the device kept, after it checked a finger.
    OpenWithFinger(Zeroizing<Vec<u8>>),
    /// The device sealed what [`Effect::SealCodes`] gave it.
    Sealed(Vec<u8>),
    /// Make the second lock for a vault that has none yet: the passphrase, and
    /// the recovery key from the paper.
    Make(Secret, Secret),
    /// What a link or a square code says. Nothing is stored.
    Read(Secret),
    /// The same for what somebody typed.
    Type(Typed),
    /// Store it, for this login or for none.
    Keep(Option<u32>),
    /// Forget what was read or typed.
    Leave,
    /// Copy the code of this moment: of a row, or of the one that is new.
    Copy(Option<u32>),
    /// Select one current item; it gets a handle for this selection only.
    Manage(u32),
    Edit {
        handle: String,
        service: String,
        account: String,
        login: Option<u32>,
    },
    PrepareRemove(String),
    CancelRemove(String),
    Remove(String),
    PickCopy(usize),
    /// Bring back the picked copy.
    Restore,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CodesLock {
    /// This app has none, or the vault is not open.
    #[default]
    None,
    /// The vault is from before there were codes.
    Missing,
    Shut,
    Open,
}

/// No `Debug`: a code is a secret for as long as it lasts.
#[derive(Clone, Default, Eq, PartialEq)]
pub struct CodeRow {
    pub id: u32,
    pub service: String,
    pub account: String,
    pub now: Secret,
    pub next: Secret,
    /// Seconds since 1970 at which `next` counts, and how many each one lasts.
    pub until: u64,
    pub seconds: u16,
    /// The number of its login.
    pub login: Option<u32>,
}

/// A login that a new code could be for.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LoginFor {
    pub id: u32,
    pub name: String,
    pub user: String,
    /// Something about it is like the new code.
    pub fits: bool,
}

#[derive(Clone, Default, Eq, PartialEq)]
pub struct NewCode {
    pub row: CodeRow,
    /// Those that fit come first.
    pub logins: Vec<LoginFor>,
    /// It is stored. Now the website wants to see it.
    pub kept: bool,
}

/// The selected item, without its seed or settings.
#[derive(Clone, Default, Eq, PartialEq)]
pub struct ManagedCode {
    pub handle: String,
    pub row: CodeRow,
    pub logins: Vec<LoginFor>,
    pub removing: bool,
    pub linked: bool,
}

/// Something that is no one-time code.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Wrong {
    pub problem: Problem,
    pub title: &'static str,
    pub text: &'static str,
}

/// What the window shows of them.
#[derive(Clone, Default, Eq, PartialEq)]
pub struct Codes {
    pub lock: CodesLock,
    pub finger: Finger,
    pub rows: Vec<CodeRow>,
    /// How many this version cannot read.
    pub unreadable: usize,
    pub new: Option<NewCode>,
    pub managed: Option<ManagedCode>,
    pub wrong: Option<Wrong>,
    /// Their file is not the latest one, so a person has to choose.
    pub copies: Vec<Line>,
    pub picked_copy: usize,
}

/// The second chamber, and what belongs to it.
#[derive(Default)]
pub(super) struct Apart {
    /// There is a file here, or in a backup.
    there: bool,
    /// The latest backup has all of it.
    pub(super) saved: bool,
    pub(super) live: Option<Live>,
    pub(super) proposal: Option<Proposal>,
    copies: Vec<Copy>,
    lines: Vec<Line>,
    picked_copy: usize,
    pub(super) finger: Option<Stored>,
    pub(super) unsealed: Option<QuickLock>,
    /// Numbers for the window, as [`Vault::numbers`] has them.
    numbers: Vec<ItemId>,
    /// Read or typed, with the number that it was stored under.
    new: Option<(Code, Option<u32>)>,
    wrong: Option<Problem>,
    selected: Option<Selection>,
}

struct Selection {
    item: ItemId,
    handle: String,
    removing: bool,
}

fn selection_handle() -> Option<String> {
    let mut random = [0; 16];
    getrandom::fill(&mut random).ok()?;
    Some(u128::from_le_bytes(random).to_string())
}

/// The chamber of the passwords, or with `true` that of the codes.
pub(super) fn which(codes: bool) -> ChamberId {
    match codes {
        true => ChamberId::new(2).expect("two is a number"),
        false => chamber(),
    }
}

pub(super) fn codes_in(contents: &Contents) -> String {
    match contents.items().count() {
        1 => "1 code".into(),
        n => format!("{n} codes"),
    }
}

/// All versions of a record, in an order that is the same on every device. `None`
/// if this version of Vault cannot read one of them.
fn versions(contents: &Contents, item: ItemId) -> Option<Vec<Code>> {
    let mut values: Vec<_> = contents.values(item).collect();
    values.sort_by(|a, b| a.payload.cmp(&b.payload));
    let read = values.into_iter().map(|value| {
        Code::from_bytes(&value.payload)
            .ok()
            .filter(|_| value.kind == RecordKind::Totp)
    });
    read.collect()
}

/// What can be shown and copied. Two devices can have given it other names or
/// another login. It still makes the same codes, and nobody may be kept out of a
/// website because of a name.
fn read_code(contents: &Contents, item: ItemId) -> Option<Code> {
    let mut all = versions(contents, item)?.into_iter();
    let first = all.next()?;
    all.all(|other| other.same_as(&first)).then_some(first)
}

/// What can be changed or removed: only what nobody has to choose about first.
fn settled_code(contents: &Contents, item: ItemId) -> Option<Code> {
    let mut all = versions(contents, item)?;
    let only = all.pop()?;
    all.is_empty().then_some(only)
}

fn row(id: u32, code: &Code, login: Option<u32>, now: u64) -> CodeRow {
    let moment = code.at(now);
    CodeRow {
        id,
        service: code.service().into(),
        account: code.account().into(),
        now: moment.now,
        next: moment.next,
        until: moment.until,
        seconds: code.seconds(),
        login,
    }
}

fn wrong(problem: Problem) -> Wrong {
    let (title, text) = match problem {
        Problem::Other(Other::WiFi) => (
            "This is a code for a Wi-Fi",
            "Vault can read it, but it makes no codes for signing in. On the website, \
             look for \u{201c}two-step sign-in\u{201d} or \u{201c}authenticator\u{201d}.",
        ),
        Problem::Other(Other::Website) => (
            "This is the address of a website",
            "Vault did not open it, and it makes no codes for signing in. On the website, \
             look for \u{201c}two-step sign-in\u{201d} or \u{201c}authenticator\u{201d}.",
        ),
        Problem::Other(Other::Passkey) => (
            "This is a code for a passkey",
            "It signs in another device. Scan it with the camera of your phone, not here.",
        ),
        Problem::Other(Other::Export) => (
            "These are codes from Google Authenticator",
            "Vault cannot take over several at once yet. Set each of them up on its website again.",
        ),
        Problem::Other(Other::Unknown) => (
            "This is a code for something else",
            "It makes no codes for signing in. On the website, \
             look for \u{201c}two-step sign-in\u{201d} or \u{201c}authenticator\u{201d}.",
        ),
        Problem::Counts => (
            "This code does not use the time",
            "It counts how often it was used. Vault cannot do that yet. The website may offer \
             another way.",
        ),
        Problem::Function => (
            "This code is made in a way that Vault does not know",
            "Nothing was stored. The website may offer another way.",
        ),
        Problem::Unclear | Problem::Setting | Problem::Key | Problem::NoName | Problem::Name => (
            "Vault cannot use this code",
            "Something in it is missing, unclear or not allowed. Let the website show a new one, \
             or type the key.",
        ),
    };
    Wrong {
        problem,
        title,
        text,
    }
}

/// The same for somebody who typed it.
fn slip(problem: Problem) -> &'static str {
    match problem {
        Problem::Key => {
            "That is not a whole key. It has the letters A to Z and the numbers 2 to 7, and at \
             least 16 of them."
        }
        Problem::NoName => "Give it a service first, so that you find it again.",
        Problem::Name => "A name is too long, or has a character that nobody can see.",
        _ => "Vault cannot make codes with these settings.",
    }
}

impl Vault {
    /// This app shows one-time codes.
    #[must_use]
    pub fn with_codes(mut self) -> Self {
        self.apart = Some(Apart {
            finger: Stored::read(&self.folder.finger(true)),
            ..Apart::default()
        });
        self
    }

    pub(super) fn code(&mut self, ask: CodeAsk) -> Effect {
        let Some(apart) = &mut self.apart else {
            return Effect::None;
        };
        if matches!(&ask, CodeAsk::Read(_) | CodeAsk::Type(_) | CodeAsk::Keep(_)) {
            apart.selected = None;
        }
        match (ask, apart.live.is_some()) {
            (CodeAsk::Open(phrase), false) => return self.open_codes_with(&phrase),
            (CodeAsk::OpenWithFinger(secret), false) => self.open_codes_with_finger(&secret),
            (CodeAsk::Sealed(sealed), true) => self.codes_sealed(sealed),
            (CodeAsk::Make(phrase, paper), false) => return self.make_codes(&phrase, &paper),
            (CodeAsk::Read(text), true) => match read(&text) {
                Ok(code) => (apart.new, apart.wrong) = (Some((code, None)), None),
                Err(why) => (apart.new, apart.wrong) = (None, Some(why)),
            },
            (CodeAsk::Type(parts), true) => match typed(&parts) {
                Ok(code) => (apart.new, apart.wrong) = (Some((code, None)), None),
                Err(why) => self.view.note = bad(slip(why)),
            },
            (CodeAsk::Keep(login), true) => self.keep_code(login),
            (CodeAsk::Manage(id), true) => self.manage_code(id),
            (
                CodeAsk::Edit {
                    handle,
                    service,
                    account,
                    login,
                },
                true,
            ) => {
                self.edit_code(&handle, &service, &account, login);
            }
            (CodeAsk::PrepareRemove(handle), true) => self.prepare_code_removal(&handle, true),
            (CodeAsk::CancelRemove(handle), true) => self.prepare_code_removal(&handle, false),
            (CodeAsk::Remove(handle), true) => self.remove_code(&handle),
            (CodeAsk::Leave, _) => self.leave_code(),
            (CodeAsk::Copy(id), true) => return self.copy_code(id),
            (CodeAsk::PickCopy(at), false) if at < apart.copies.len() => apart.picked_copy = at,
            (CodeAsk::Restore, false) => self.restore_codes(),
            _ => {} // too late, or not open
        }
        Effect::None
    }

    pub(super) fn leave_code(&mut self) {
        if let Some(apart) = &mut self.apart {
            (apart.new, apart.wrong, apart.selected) = (None, None, None);
        }
    }

    /// All but what the device needs to open them again.
    pub(super) fn close_codes(&mut self) {
        if let Some(apart) = &mut self.apart {
            *apart = Apart {
                there: apart.there,
                saved: apart.saved,
                finger: apart.finger.take(),
                ..Apart::default()
            };
        }
    }

    // Opening.

    pub(super) fn open_codes(&mut self, unlock: &Unlock) -> Result<(), LiveError> {
        let (path, counter) = (self.folder.codes(), self.folder.counter());
        let Some(apart) = &mut self.apart else {
            return Ok(());
        };
        let live = Live::open_and_finish(&path, unlock, counter, which(true))?;
        apart.live = Some(live);
        self.codes_are_open();
        Ok(())
    }

    fn codes_are_open(&mut self) {
        let clock = self.clock.clone();
        let name = DeviceName::new(self.device.name()).expect("a fixed name");
        if let Some(Apart {
            live: Some(live),
            there,
            copies,
            lines,
            ..
        }) = &mut self.apart
        {
            live.identify(name, Box::new(move || clock()));
            *there = true;
            copies.clear();
            lines.clear();
        }
        self.compare_codes();
        self.mark_logins();
    }

    /// The vault was opened just now. If a change of the passphrase stopped halfway,
    /// this finishes it. The recovery key opens the codes too, because both get new
    /// secrets then.
    pub(super) fn codes_after(&mut self, unlock: &Unlock, recovery: bool) {
        if self.apart.is_none() {
            return;
        }
        if recovery {
            // They may have another key, after a backup was brought back. Then they
            // stay as they are.
            let _ = self.open_codes(unlock);
        } else if interrupted(&self.folder.codes(), which(true)) == Ok(true) {
            // What cannot be finished now is told when somebody opens the codes.
            let _ = self.open_codes(unlock);
            self.close_codes();
        }
    }

    /// With every opening of the vault, whatever opened it.
    pub(super) fn look_for_codes(&mut self) {
        if let Some(apart) = &mut self.apart {
            apart.there = self.folder.has_codes();
        }
    }

    fn open_codes_with(&mut self, phrase: &str) -> Effect {
        const WRONG: &str = "That passphrase does not open your codes.";
        let Ok(phrase) = Passphrase::new(phrase) else {
            self.view.note = bad(WRONG);
            return Effect::None;
        };
        let unlock = Unlock::Passphrase(&phrase);
        match self.open_codes(&unlock) {
            Ok(()) => {
                self.passphrase_was_used();
                return self.offer_finger_for_codes();
            }
            Err(LiveError::Store(StoreError::Unreadable)) if self.folder.codes().exists() => {
                let vault = self.live.as_ref();
                let fits = vault.is_some_and(|live| live.opens_with(&phrase) == Ok(true));
                self.view.note = bad(match fits {
                    true => {
                        "That opens your vault, but the codes still have another passphrase. Try \
                         the one that you had before, or after."
                    }
                    false => WRONG,
                });
            }
            Err(error) => self.codes_stay_shut(error, &unlock),
        }
        Effect::None
    }

    fn codes_stay_shut(&mut self, error: LiveError, unlock: &Unlock) {
        let gone = !self.folder.codes().exists();
        match error {
            LiveError::Store(StoreError::Stale | StoreError::Unanchored) => {}
            LiveError::Store(_) if gone => {}
            error => {
                self.view.note = bad(explain(error));
                return;
            }
        }
        let (found, left_out, _) = self.copies_for(unlock, true);
        if found.is_empty() {
            self.view.note = bad(match gone {
                true => "The file of your codes is gone, and that opens no backup of it.",
                false => "This file is not the latest one of your codes, and that opens no backup.",
            });
            return;
        }
        if left_out > 0 {
            self.view.note =
                plain("Another copy needs a different passphrase, and it may be newer.");
        }
        let lines = (0..found.len()).map(|at| self.describe(&found, at, true));
        let lines = lines.collect();
        if let Some(apart) = &mut self.apart {
            apart.picked_copy = newest(&found);
            apart.lines = lines;
            apart.copies = found;
        }
    }

    fn restore_codes(&mut self) {
        let Some(apart) = self.apart.as_ref().filter(|apart| !apart.copies.is_empty()) else {
            return;
        };
        let done = self.put_back(&apart.copies, apart.picked_copy, true);
        self.view.note = match done.and_then(|(key, earlier)| {
            self.open_codes(&Unlock::Key(&key)).map_err(explain)?;
            // Otherwise this device would be on the list of devices twice.
            let live = self.apart.as_mut().and_then(|apart| apart.live.as_mut());
            let live = live.ok_or("The codes could not be opened.")?;
            let mut stores = earlier.into_iter();
            let named = stores.try_for_each(|store| live.take_place_of(store));
            named.map_err(explain)
        }) {
            Ok(()) => good("Restored. The earlier file is kept beside it."),
            Err(why) => bad(why),
        };
    }

    /// A backup came from somewhere else, and its vault is open. This phone has no
    /// codes yet.
    pub(super) fn bring_codes(&mut self, number: u32, unlock: &Unlock, recovery: bool) {
        self.view.note = good("Your vault is back.");
        if self.apart.is_none() {
            return;
        }
        if self.folder.codes_of(number).is_none() {
            self.view.note = good("Your vault is back. There were no codes in this file.");
            return;
        }
        let (found, ..) = self.copies_for(unlock, true);
        if found.is_empty() {
            // The backup keeps them, and opening them says what to do.
            self.view.note = plain("Your vault is back. The codes need another passphrase.");
            return;
        }
        match self.put_back(&found, newest(&found), true) {
            Ok((key, _)) => {
                self.view.note = good("Your vault is back, and so are the codes.");
                if let Some(apart) = &mut self.apart {
                    apart.saved = true;
                }
                self.list();
                if recovery && let Err(error) = self.open_codes(&Unlock::Key(&key)) {
                    self.view.note = bad(explain(error));
                }
            }
            Err(why) => self.view.note = bad(why),
        }
    }

    /// For a vault from before there were codes.
    fn make_codes(&mut self, phrase: &str, paper: &str) -> Effect {
        const WRONG: &str =
            "One of the two is not right. Look at the passphrase, and at each group on the paper.";
        let (Some(live), Some(apart)) = (&self.live, &mut self.apart) else {
            return Effect::None;
        };
        if apart.there {
            return Effect::None;
        }
        let (Ok(phrase), Some(paper)) = (Passphrase::new(phrase), RecoveryKey::parse(paper)) else {
            self.view.note = bad(WRONG);
            return Effect::None;
        };
        let made = live.key_beside(&phrase, &paper).and_then(|key| match key {
            Some(key) => {
                let counter = self.folder.counter();
                Live::create(&self.folder.codes(), key, counter, which(true)).map(Some)
            }
            None => Ok(None),
        });
        match made {
            Ok(Some(live)) => {
                apart.live = Some(live);
                self.codes_are_open();
                self.view.note = good("Your codes have their lock. Now add the first one.");
                self.passphrase_was_used();
                return self.offer_finger_for_codes();
            }
            Ok(None) => self.view.note = bad(WRONG),
            Err(error) => self.view.note = bad(explain(error)),
        }
        Effect::None
    }

    // The finger.

    /// The passphrase was checked just now. If a finger opens the vault, one can
    /// open the codes too.
    fn offer_finger_for_codes(&mut self) -> Effect {
        let live = self.apart.as_ref().and_then(|apart| match apart.finger {
            Some(_) => None,
            None => apart.live.as_ref(),
        });
        match live.filter(|_| self.finger_now() != Finger::Off) {
            Some(live) => {
                let made = QuickLock::new(live.key());
                self.hand_out(made, true)
            }
            None => Effect::None,
        }
    }

    fn codes_sealed(&mut self, sealed: Vec<u8>) {
        let lock = self.apart.as_mut().and_then(|apart| apart.unsealed.take());
        let Some(stored) = lock.and_then(|lock| self.sealed(lock, sealed)) else {
            return;
        };
        if let Some(apart) = &mut self.apart {
            apart.finger = Some(stored);
        }
        self.view.note = match self.store_finger(true) {
            true => good("From now on, a touch opens your codes."),
            false => bad("That could not be stored, so your fingerprint does not open the codes."),
        };
    }

    fn open_codes_with_finger(&mut self, secret: &[u8]) {
        let stored = self.apart.as_ref().and_then(|apart| apart.finger.as_ref());
        let (Some(stored), Finger::Ready(_)) = (stored, self.ready(stored)) else {
            self.view.note = bad("This time the codes need the passphrase.");
            return;
        };
        let lock = stored.lock;
        let Some(secret) = DeviceSecret::from_bytes(secret) else {
            return;
        };
        let unlock = Unlock::Device(&lock, &secret);
        match self.open_codes(&unlock) {
            Ok(()) => {}
            Err(LiveError::Store(StoreError::Unreadable)) if self.folder.codes().exists() => {
                self.forget_codes_finger();
                self.view.note =
                    bad("Your fingerprint does not fit these codes. Use the passphrase.");
            }
            Err(error) => self.codes_stay_shut(error, &unlock),
        }
    }

    // What is in there.

    fn login_of(&self, code: &Code) -> Option<ItemId> {
        let item = ItemId::from_bytes(code.login.as_ref()?)?;
        self.read(item).is_ok().then_some(item)
    }

    /// A login says that it has a code, and nothing more. If that is not so, because
    /// something was interrupted, then the codes are right.
    fn mark_logins(&mut self) -> bool {
        let Some(live) = self.apart.as_ref().and_then(|apart| apart.live.as_ref()) else {
            return false;
        };
        let contents = live.contents();
        // While nobody chose between two versions, the login of either may be right.
        let codes = contents.items().map(|item| versions(contents, item));
        let codes: Vec<_> = codes.collect();
        let known = codes.iter().all(Option::is_some);
        let has: BTreeSet<_> = codes
            .iter()
            .flatten()
            .flatten()
            .filter_map(|code| ItemId::from_bytes(code.login.as_ref()?))
            .collect();
        let vault = self.live.iter();
        let logins = vault.flat_map(|live| live.contents().items());
        let said: BTreeSet<_> = logins
            .filter(|&item| self.places.is_in(item, Sorted::Codes))
            .collect();
        for &login in has.difference(&said) {
            if self.read(login).is_ok() && !self.put(login, Sorted::Codes, true) {
                return false;
            }
        }
        // One that this version cannot read may belong to any login.
        let places: Vec<_> = self
            .places
            .all(Sorted::Codes)
            .iter()
            .map(|(id, _)| *id)
            .collect();
        let gone: Vec<_> = said.difference(&has).copied().filter(|_| known).collect();
        if !gone.is_empty() {
            return self.sort(|draft| {
                let mut links = places
                    .iter()
                    .flat_map(|&place| gone.iter().map(move |&item| (place, item)));
                links.try_for_each(|(place, item)| {
                    unless(EditError::NotLinked, draft.unlink(place, item))
                })
            });
        }
        true
    }

    /// A new association must be an unambiguous visible password record.
    fn eligible_login(&self, item: ItemId) -> bool {
        let Some(live) = &self.live else { return false };
        live.contents().values(item).count() == 1
            && !self.places.is_place(item)
            && !self.places.is_in(item, Sorted::Hidden)
            && self.read(item).is_ok()
    }

    fn login_number(&self, id: u32) -> Option<ItemId> {
        self.numbers
            .get(id as usize)
            .copied()
            .filter(|&item| self.eligible_login(item))
    }

    fn manage_code(&mut self, id: u32) {
        let Some(apart) = &mut self.apart else { return };
        (apart.new, apart.wrong, apart.selected) = (None, None, None);
        let Some(item) = apart.numbers.get(id as usize).copied() else {
            return;
        };
        let Some(live) = &apart.live else { return };
        if settled_code(live.contents(), item).is_none() {
            self.view.note = bad("This code cannot be managed until its versions are settled.");
            return;
        }
        let Some(handle) = selection_handle() else {
            self.view.note = bad("Vault cannot choose a selection right now.");
            return;
        };
        apart.selected = Some(Selection {
            item,
            handle,
            removing: false,
        });
    }

    /// A handle is valid only for this selection with the second chamber open.
    fn selection(&self, handle: &str, removing: bool) -> Option<ItemId> {
        let apart = self.apart.as_ref()?;
        let selected = apart.selected.as_ref()?;
        if selected.handle != handle || selected.removing != removing {
            return None;
        }
        settled_code(apart.live.as_ref()?.contents(), selected.item)?;
        Some(selected.item)
    }

    fn prepare_code_removal(&mut self, handle: &str, removing: bool) {
        if self.selection(handle, !removing).is_none() {
            return;
        }
        let Some(apart) = &mut self.apart else { return };
        let Some(new_handle) = selection_handle() else {
            apart.selected = None;
            self.view.note = bad("Vault cannot choose a selection right now.");
            return;
        };
        if let Some(selected) = apart.selected.as_mut() {
            selected.handle = new_handle;
            selected.removing = removing;
        }
    }

    fn edit_code(&mut self, handle: &str, service: &str, account: &str, login: Option<u32>) {
        let Some(item) = self.selection(handle, false) else {
            self.view.note = bad("That selection is no longer open.");
            return;
        };
        let login = match login {
            Some(id) => match self.login_number(id) {
                Some(item) => Some(item),
                None => {
                    self.view.note = bad("Choose a login that is on the lists.");
                    return;
                }
            },
            None => None,
        };
        let Some(live) = self.apart.as_mut().and_then(|apart| apart.live.as_mut()) else {
            return;
        };
        let Some(mut code) = settled_code(live.contents(), item) else {
            return;
        };
        if let Err(why) = code.rename(service, account) {
            self.view.note = bad(slip(why));
            return;
        }
        code.changed = (self.clock)();
        code.login = login.map(ItemId::to_bytes);
        let payload = code.to_bytes();
        let result = live.change(|draft| draft.replace_payload(item, payload));
        self.code_changed(result, "Code saved.");
    }

    fn remove_code(&mut self, handle: &str) {
        let Some(item) = self.selection(handle, true) else {
            self.view.note = bad("That removal is no longer confirmed.");
            return;
        };
        let Some(live) = self.apart.as_mut().and_then(|apart| apart.live.as_mut()) else {
            return;
        };
        let result = live.change(|draft| draft.retire_record(item));
        self.code_changed(result, "Code removed. Your password is unchanged.");
    }

    fn code_changed(&mut self, result: Result<(), LiveError>, message: &'static str) {
        // A write (including a refused write) consumes the selection.
        self.leave_code();
        match result {
            Ok(()) => {
                self.compare_codes();
                if self.mark_logins() {
                    self.list();
                    self.view.note = good(message);
                } else if self.live.is_some() {
                    self.list();
                    self.view.note = bad(
                        "The code changed, but the login marks could not be updated. Open the codes again to reconcile them.",
                    );
                }
            }
            Err(error) => self.failed(error),
        }
    }

    fn keep_code(&mut self, login: Option<u32>) {
        let now = (self.clock)();
        let login = match login {
            Some(id) => match self.login_number(id) {
                Some(item) => Some(item),
                _ => return, // it is gone
            },
            None => None,
        };
        let Some(Apart {
            live: Some(live),
            new: Some((code, stored @ None)),
            numbers,
            ..
        }) = &mut self.apart
        else {
            return;
        };
        let contents = live.contents();
        // A conflicting record cannot be managed, but none of its readable
        // versions should be admitted again as a duplicate.
        let same = |item| {
            contents
                .values(item)
                .filter(|value| value.kind == RecordKind::Totp)
                .filter_map(|value| Code::from_bytes(&value.payload).ok())
                .any(|other| other.same_as(code))
        };
        if contents.items().any(same) {
            self.view.note = plain("You have this code already.");
            return;
        }
        code.changed = now;
        code.login = login.map(ItemId::to_bytes);
        let bytes = code.to_bytes();
        match live.change(|draft| draft.add_record(RecordKind::Totp, bytes)) {
            Ok(item) => {
                numbers.push(item);
                *stored = u32::try_from(numbers.len() - 1).ok();
                self.compare_codes();
                // The code comes first. If this stops here, the next opening of the
                // codes tells the login.
                match login {
                    Some(login) => drop(self.put(login, Sorted::Codes, true)),
                    None => self.list(),
                }
            }
            Err(error) => self.failed(error),
        }
    }

    fn copy_code(&mut self, id: Option<u32>) -> Effect {
        let now = (self.clock)();
        let code = self.apart.as_ref().and_then(|apart| match id {
            None => apart.new.as_ref().map(|(code, _)| code.at(now)),
            Some(id) => {
                let item = *apart.numbers.get(id as usize)?;
                let code = read_code(apart.live.as_ref()?.contents(), item)?;
                Some(code.at(now))
            }
        });
        match code {
            Some(code) => self.copy("Code", code.now),
            None => Effect::None,
        }
    }

    /// Whether the latest backup has them all. While they are closed, only a file
    /// that is the same can say so.
    pub(super) fn compare_codes(&mut self) {
        let Some(apart) = &mut self.apart else {
            return;
        };
        let latest = self.folder.backups().first().map(|(number, _)| *number);
        let latest = latest.and_then(|number| self.folder.codes_of(number));
        apart.saved = match (&apart.live, latest) {
            (Some(live), Some(path)) => {
                let saves = review_backup(&path, &Unlock::Key(live.key()), which(true));
                let save = saves.ok().and_then(|saves| saves.into_iter().next());
                save.is_some_and(|save| save.contents().includes(live.contents()))
            }
            (Some(live), None) => live.contents().items().next().is_none(),
            (None, _) => self.folder.codes_are_backed_up(),
        };
    }

    /// Only this is wrong with the latest backup.
    pub(super) fn codes_need_backup(&self) -> bool {
        self.apart.as_ref().is_some_and(|apart| !apart.saved)
    }

    /// Every login that is on a list, whatever somebody looks for just now.
    fn logins_for(&self, code: &Code) -> Vec<LoginFor> {
        let plain = |text: &str| -> String {
            let letters = text.chars().filter(|c| c.is_alphanumeric());
            letters.flat_map(char::to_lowercase).collect()
        };
        let (service, account) = (plain(code.service()), plain(code.account()));
        let like = |a: &str, b: &str| {
            a.chars().count() > 2 && b.chars().count() > 2 && (a.contains(b) || b.contains(a))
        };
        let numbers = self.numbers.iter().zip(0..);
        let seen = numbers.filter(|(item, _)| self.eligible_login(**item));
        let logins = seen.filter_map(|(&item, id)| {
            let entry = self.read(item).ok()?;
            let [name, user, site] =
                [Field::Name, Field::User, Field::Site].map(|field| plain(entry.get(field)));
            let place = like(&name, &service) || like(&site, &service);
            let person = !account.is_empty() && user == account;
            let login = LoginFor {
                id,
                name: entry.get(Field::Name).into(),
                user: entry.get(Field::User).into(),
                fits: place || person,
            };
            Some((u8::from(place) * 2 + u8::from(person), login))
        });
        let mut logins: Vec<_> = logins.collect();
        logins.sort_by_cached_key(|(points, login)| {
            (
                std::cmp::Reverse(*points),
                login.name.to_lowercase(),
                login.id,
            )
        });
        logins.into_iter().map(|(_, login)| login).collect()
    }

    /// What the window shows at this moment.
    pub(super) fn codes_now(&mut self) -> Codes {
        let now = (self.clock)();
        if self.view.place != Place::Open {
            return Codes::default();
        }
        // Every code gets its number first, so that nothing has to change later.
        if let Some(Apart {
            live: Some(live),
            numbers,
            ..
        }) = &mut self.apart
        {
            let items = live.contents().items();
            let new: Vec<_> = items.filter(|item| !numbers.contains(item)).collect();
            numbers.extend(new);
        }
        let Some(apart) = &self.apart else {
            return Codes::default();
        };
        let number = |item: ItemId| {
            let at = self.numbers.iter().position(|&known| known == item);
            at.and_then(|at| u32::try_from(at).ok())
        };
        let mut codes = Codes {
            lock: match (&apart.live, apart.there) {
                (Some(_), _) => CodesLock::Open,
                (None, true) => CodesLock::Shut,
                (None, false) => CodesLock::Missing,
            },
            finger: self.ready(apart.finger.as_ref()),
            wrong: apart.wrong.map(wrong),
            copies: apart.lines.clone(),
            picked_copy: apart.picked_copy,
            ..Codes::default()
        };
        let Some(live) = &apart.live else {
            return codes;
        };
        let contents = live.contents();
        for (&item, id) in apart.numbers.iter().zip(0..) {
            if contents.values(item).next().is_none() {
                continue; // it was removed
            }
            match read_code(contents, item) {
                Some(code) => {
                    let login = self.login_of(&code).and_then(number);
                    codes.rows.push(row(id, &code, login, now));
                }
                None => codes.unreadable += 1,
            }
        }
        codes.rows.sort_by_cached_key(|row| {
            let service = row.service.to_lowercase();
            (service, row.account.to_lowercase(), row.id)
        });
        codes.managed = apart.selected.as_ref().and_then(|selected| {
            let code = settled_code(contents, selected.item)?;
            let id = apart
                .numbers
                .iter()
                .position(|&known| known == selected.item)?;
            let id = u32::try_from(id).ok()?;
            Some(ManagedCode {
                handle: selected.handle.clone(),
                row: row(
                    id,
                    &code,
                    self.login_of(&code)
                        .filter(|&item| self.eligible_login(item))
                        .and_then(number),
                    now,
                ),
                logins: self.logins_for(&code),
                removing: selected.removing,
                linked: code.login.is_some(),
            })
        });
        codes.new = apart.new.as_ref().map(|(code, stored)| {
            let login = self.login_of(code).and_then(number);
            NewCode {
                row: row(stored.unwrap_or_default(), code, login, now),
                logins: match stored {
                    Some(_) => Vec::new(),
                    None => self.logins_for(code),
                },
                kept: stored.is_some(),
            }
        });
        codes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "otpauth://totp/Test:ada?secret=JBSWY3DPEHPK3PXPJBSWY3DP";

    fn one(code: &Code) -> (Contents, ItemId) {
        Contents::default()
            .edit(|draft| draft.add_record(RecordKind::Totp, code.to_bytes()))
            .unwrap()
    }

    /// What two devices make of the same record while they are apart.
    fn apart(old: &Contents, item: ItemId, versions: [Zeroizing<Vec<u8>>; 2]) -> Contents {
        let [first, second] = versions.map(|version| {
            old.edit(|draft| draft.replace_payload(item, version))
                .unwrap()
                .0
        });
        let both = first.combine(&second).unwrap();
        assert_eq!(both.values(item).count(), 2);
        both
    }

    #[test]
    fn two_names_for_one_key_still_show_its_code_but_cannot_be_managed() {
        let code = read(KEY).unwrap();
        let (old, item) = one(&code);
        assert!(read_code(&old, item).is_some() && settled_code(&old, item).is_some());
        let named = |name: &str, login: u8| {
            let mut code = code.clone();
            code.rename(name, "").unwrap();
            code.login = Some([login; 24]);
            code.to_bytes()
        };
        let both = apart(&old, item, [named("Second", 2), named("First", 1)]);
        let shown = read_code(&both, item).expect("nobody may lose a code to another name");
        assert_eq!(shown.at(59).now, code.at(59).now);
        // Every device shows the same one, in whatever order they met.
        let other = apart(&old, item, [named("First", 1), named("Second", 2)]);
        assert_eq!(read_code(&other, item).unwrap().service(), shown.service());
        // Nobody chose between them, so nothing may be written over them.
        assert!(settled_code(&both, item).is_none());
        // Both logins may be the right one, so neither loses its mark.
        let logins = versions(&both, item).unwrap();
        let logins: BTreeSet<_> = logins.iter().filter_map(|code| code.login).collect();
        assert_eq!(logins, BTreeSet::from([[1; 24], [2; 24]]));
    }

    #[test]
    fn versions_with_other_keys_or_unreadable_ones_are_never_guessed() {
        let code = read(KEY).unwrap();
        let (old, item) = one(&code);
        let other = read("otpauth://totp/Test:ada?secret=KRSXG5CTMVRXEZLUKRSXG5CT").unwrap();
        let broken = || Zeroizing::new(vec![0]);
        for second in [other.to_bytes(), broken()] {
            let both = apart(&old, item, [code.to_bytes(), second]);
            assert!(read_code(&both, item).is_none());
            assert!(settled_code(&both, item).is_none());
        }
        let (bad, ()) = old
            .edit(|draft| draft.replace_payload(item, broken()))
            .unwrap();
        assert!(read_code(&bad, item).is_none() && versions(&bad, item).is_none());
        assert_eq!(bad.items().count(), 1);
    }
}
