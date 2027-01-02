// SPDX-License-Identifier: GPL-3.0-only
//! One vault as a person uses it: setting up, locked, open, or in need of a
//! decision because its file is not the latest one.

mod codes;
mod coming;
mod copies;
mod covered;
mod entries;
mod finger;
mod looks;
mod making;
mod passkeys;
mod records;
mod rest;
mod setup;
mod sharing;
mod sorting;
mod websites;
mod words;

use crate::folder::{Counter, Folder};
use crate::moving::{Found, Moving};
use crate::places::Places;
use codes::Apart;
pub use codes::{CodeAsk, CodeRow, Codes, CodesLock, LoginFor, ManagedCode, NewCode, Wrong};
pub use covered::{CodesIn, Waiting};
pub use finger::Boot;
use finger::Stored;
use goreecloud_vault_catalog::ChamberId;
use goreecloud_vault_chamber::contents::ItemId;
use goreecloud_vault_chamber::live::{LiveChamber, LiveError};
use goreecloud_vault_chamber::quick::{DeviceSecret, QuickLock};
use goreecloud_vault_chamber::review::Reviewed;
use goreecloud_vault_chamber::roster::DeviceName;
use goreecloud_vault_chamber::store::StoreError;
use goreecloud_vault_chamber::unlock::{Passphrase, Proposal, RecoveryKey, Unlock};
use goreecloud_vault_passwords::Kinds;
pub use goreecloud_vault_passwords::Own;
use goreecloud_vault_records::kinds::{Form, Kind};
pub use passkeys::{Home, NewPasskey, Offer, PasskeyAsk, PasskeyRow, This};
pub use sharing::{Code, Give, SHARED_FOR, Shared};
use std::collections::BTreeSet;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
pub(crate) use websites::key;
pub use websites::{Account, Asking, DeviceKeys, New, Saving, Website, WebsiteAsk};
pub use words::explain;
pub(crate) use words::uncertain;
use words::{bad, plain};
use zeroize::Zeroizing;

pub type Secret = Zeroizing<String>;
/// Seconds since 1970. It goes on while the computer sleeps.
pub type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;
type Live = LiveChamber<Counter>;

/// What Vault runs on. It changes a few words and the first settings.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Device {
    Computer,
    Phone,
}

impl Device {
    /// Its name on the list of devices, and of its own file among the copies.
    fn name(self) -> &'static str {
        match self {
            Self::Computer => "This computer",
            Self::Phone => "This phone",
        }
    }

    /// A phone is put down and picked up all day, and lies around more often.
    fn lock_after(self) -> u64 {
        match self {
            Self::Computer => 5,
            Self::Phone => 1,
        }
    }
}

/// Everything that a person can do in the window.
pub enum Ask {
    /// The passphrase, or with `true` the recovery key.
    Unlock(Secret, bool),
    Lock,
    /// Setting up, or a new passphrase for an open vault.
    Choose(Secret),
    /// What was typed from the paper so far.
    Typed(Secret),
    WroteItDown,
    /// Instead of setting up: bring back a vault from a copy of this file.
    Bring(PathBuf),
    Confirm(Secret),
    BackAStep,
    NewPassphrase,
    Go(Page),
    Search(String),
    Pick(u32),
    ShowPassword(bool),
    CopyPassword,
    CopyUser,
    CopySite,
    /// Copy the password of any row, without opening it.
    CopyFrom(u32),
    /// A new entry, or with `true` a change of the picked one.
    Edit(bool),
    MakeAnother(usize, Kinds),
    /// Name, user name, website and note. The password is the one that was made
    /// here: this preview has no way to give it a real one.
    Save([String; 4]),
    /// The same, and the fields that a person added and named, in this order.
    /// Without it, those that the login has already stay as they are.
    SaveWith([String; 4], Vec<Own>),
    Remove,
    Passkey(PasskeyAsk),
    /// One-time codes, which have a lock of their own.
    Code(CodeAsk),
    /// A browser asks for a website.
    Website(WebsiteAsk),
    /// The picked one becomes a favorite, or no longer is one.
    Favorite(bool),
    /// Take the picked one off every list, or put it back.
    Hide(bool),
    /// Put the picked one into this folder, or take it out.
    PutInto(u32, bool),
    NewFolder(String),
    RenameFolder(u32, String),
    /// Its items stay.
    RemoveFolder(u32),
    /// Show the hidden ones, with the passphrase.
    Reveal(Secret),
    /// The same, with what the device kept, after it checked a finger.
    RevealWithFinger(Zeroizing<Vec<u8>>),
    /// Show a secret field of the picked one, or none.
    ShowPart(Option<String>),
    CopyPart(String),
    /// A new item of this kind.
    New(Kind),
    /// A name, and what was typed into each field of the form.
    SaveItem(String, Vec<(String, Secret)>),
    Generate(Recipe),
    CopyMade,
    /// Go on to the form that stores what was made.
    KeepMade,
    /// Look into the export of another password manager. Nothing is stored.
    LookInto(Box<dyn Read + Send>),
    /// Store what was found, and with `true` its folders too.
    BringIn(bool),
    /// Show the picked Wi-Fi to somebody who is there.
    Share,
    CopyShared(Give),
    BackUp,
    /// Write the latest backup into this new file, with everything in it.
    Pack(PathBuf),
    PickCopy(usize),
    Restore,
    LeaveClosed,
    Setting(Setting),
    /// Let a fingerprint open this vault from now on. Needs the passphrase.
    FingerOn(Secret),
    /// The same without it, as long as [`View::just_made`] says so.
    FingerFirst,
    /// The device sealed what [`Effect::Seal`] gave it.
    FingerSealed(Vec<u8>),
    /// With `true` the device says that its fingerprints changed.
    FingerOff(bool),
    /// What the device kept, after it checked a finger.
    FingerOpen(Zeroizing<Vec<u8>>),
    /// Something happened in the window, so somebody is there.
    Touch,
    /// Time passed.
    Tick,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Setting {
    /// The next choice in the round.
    LockAfter,
    /// One of the same choices, in minutes.
    Lock(u64),
    ClearAfter,
    Appearance,
    Screenshots(Capture),
    SecretScreenshots(Capture),
    /// Only on a phone, which shows a picture of every app that was used.
    Recents,
    /// Whether the settings say that Labs has something new.
    LabsDot,
}

/// What a picture of the screen may show while another window is in front. Linux
/// has no way to block screenshots that works on every desktop.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Capture {
    #[default]
    Block,
    /// Ends when the vault locks or the app closes, and is never stored.
    UntilLocked,
    Always,
}

impl Capture {
    /// What is left of a choice when the vault locks.
    fn lasting(self) -> Self {
        match self {
            Self::Always => Self::Always,
            Self::Block | Self::UntilLocked => Self::Block,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Place {
    #[default]
    SettingUp,
    Locked,
    Open,
    OldFile,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Page {
    #[default]
    Passwords,
    Edit,
    Backups,
    Settings,
    Screenshots,
    /// What is in the export of another password manager.
    Found,
    /// It is stored.
    Moved,
    /// A Wi-Fi, for somebody else's camera.
    Share,
    /// The codes that came from another password manager and lie covered.
    CodesIn,
    /// The lock of the codes has to be open before something goes on, see
    /// [`View::waiting`].
    CodesFirst,
    /// They are at their place.
    CodesMoved,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Tone {
    #[default]
    Plain,
    Good,
    Bad,
}

/// What the generator makes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Recipe {
    Password(usize, Kinds),
    Phrase {
        words: usize,
        capitals: bool,
        number: bool,
    },
    Pin(usize),
    UserName,
    Network,
    SshKey,
    Token,
}

/// What the generator made. Gone when a person goes somewhere else.
#[derive(Clone, Eq, PartialEq)]
pub struct Made {
    pub recipe: Recipe,
    /// Of an SSH key, this is the public half.
    pub text: Secret,
    pub(crate) private: Option<Secret>,
    /// How hard it is to guess.
    pub note: Note,
}

/// Whether a fingerprint opens the vault.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum Finger {
    #[default]
    Off,
    /// It does, but the passphrase has to come first this time.
    PassphraseFirst,
    /// It does. The device can open what it sealed, and then ask.
    Ready(Vec<u8>),
}

/// One line that the window shows and a screen reader says.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Note {
    pub tone: Tone,
    pub text: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Row {
    pub id: u32,
    pub name: String,
    /// The user name, or what else tells it from others of its kind.
    pub user: String,
    pub changed: String,
    /// Seconds since 1970.
    pub changed_at: u64,
    /// `None` for one that this version cannot read.
    pub kind: Option<Kind>,
    pub favorite: bool,
    /// Numbers from [`View::folders`].
    pub folders: Vec<u32>,
    pub weak: bool,
    /// Another item has the same password.
    pub twice: bool,
    /// Runs out within four months, or did already.
    pub soon: bool,
    /// How many passkeys it has, without those that are put aside.
    pub passkeys: usize,
    /// It has a one-time code.
    pub code: bool,
}

/// A field of an item that is no password, as it is shown.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Part {
    pub label: String,
    pub name: String,
    /// `None` for a secret.
    pub text: Option<String>,
    /// The last characters of a long number, to tell two of them apart.
    pub ending: Option<String>,
}

/// A field of the form for an item that is no password. No `Debug`: it can hold
/// a secret.
#[derive(Clone, Eq, PartialEq)]
pub struct Blank {
    pub label: String,
    pub name: String,
    pub text: Secret,
    pub form: Form,
    pub secret: bool,
}

/// Something in the vault that a person should look at.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Look {
    pub what: LookAt,
    pub title: String,
    pub text: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LookAt {
    Twice,
    Weak,
    Soon,
    /// One-time codes lie covered beside the passwords.
    Codes,
    Backup,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Picked {
    pub name: String,
    pub user: String,
    pub site: String,
    pub note: String,
    pub changed: String,
    /// Whether this is a password that this version can read. Others can be
    /// removed, and shown as far as `parts` goes.
    pub readable: bool,
    pub kind: Option<Kind>,
    /// Not for a password.
    pub parts: Vec<Part>,
    /// The fields that a person added to a login and named.
    pub own: Vec<Part>,
    pub hidden: bool,
    /// Only for a login. One with passkeys can do without.
    pub has_password: bool,
    /// Only of a login. Those that are put aside come last.
    pub passkeys: Vec<PasskeyRow>,
    /// What else belongs to this account: number and name.
    pub with: Vec<(u32, String)>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Line {
    pub title: String,
    pub text: String,
}

/// Everything that the window shows.
#[derive(Clone, Default)]
pub struct View {
    pub place: Place,
    pub page: Page,
    pub note: Note,
    /// 1 to 3 while setting up or choosing a new passphrase, otherwise 0.
    pub step: u8,
    /// The passphrase of an open vault is being replaced.
    pub replacing: bool,
    /// What the secret has to open is a backup from somewhere else.
    pub brought: bool,
    /// The recovery key in groups, only while it has to be written down.
    pub groups: Vec<Secret>,
    pub rows: Vec<Row>,
    pub total: usize,
    pub picked: Option<(u32, Picked)>,
    /// Only while a person wants to see it.
    pub password: Option<Secret>,
    /// The password of the entry that is being made or changed.
    pub fresh: Option<Secret>,
    /// Changes whenever the fields of the form have to be filled again.
    pub form: u32,
    pub editing: bool,
    pub backups: Vec<Line>,
    pub copies: Vec<Line>,
    pub picked_copy: usize,
    pub lock_after: u64,
    pub clear_after: u64,
    pub dark: bool,
    pub screenshots: Capture,
    /// For what gives a secret away. It can only make the other choice stricter.
    pub secret_screenshots: Capture,
    /// Hide the picture among the recent apps although screenshots are allowed.
    pub hidden_in_recents: bool,
    /// Let a dot in the settings say when GoreeCloud Labs has something new to try.
    pub labs_dot: bool,
    pub finger: Finger,
    /// This vault was made a moment ago, by whoever is still there: the passphrase
    /// was chosen and used just now.
    pub just_made: bool,
    /// Number and name, by name.
    pub folders: Vec<(u32, String)>,
    pub looks: Vec<Look>,
    /// Only after a person proved again who is there, until they go elsewhere.
    pub hidden: Option<Vec<Row>>,
    /// The label and the text of a secret field that a person wants to see.
    pub part: Option<(String, Secret)>,
    pub made: Option<Made>,
    /// The form is for an item of this kind. `None` for a password.
    pub form_kind: Option<Kind>,
    pub blanks: Vec<Blank>,
    /// The fields of a person's own in the login that a form is open for, with
    /// what is in them.
    pub own: Vec<Own>,
    /// Only while a person decides about it.
    pub found: Option<Found>,
    /// How many things were stored just now.
    pub moved: Option<usize>,
    /// How many codes got their own place just now.
    pub moved_codes: usize,
    /// Only on the page for them.
    pub codes_in: Option<CodesIn>,
    /// What goes on once the codes are open.
    pub waiting: Option<Waiting>,
    /// Only on the page for it, and not longer than [`SHARED_FOR`].
    pub shared: Option<Shared>,
    /// Passkeys whose login is gone. They are never removed with it.
    pub loose: Vec<PasskeyRow>,
    /// How many passkeys work here, because their key belongs to this device or
    /// is in the vault. None that is put aside or hidden.
    pub works: (usize, usize),
    /// Logins that look like one account, by their numbers.
    pub same: Vec<Vec<u32>>,
    /// What the picked login will have once the other one is joined to it. Only
    /// while a person decides.
    pub joining: Option<Joining>,
    pub codes: Codes,
}

/// The other login of a pair, and what will become of both.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Joining {
    pub other: u32,
    pub lines: Vec<Line>,
}

impl View {
    /// Whether the window has to be covered while another one is in front.
    pub fn covered_when_left(&self) -> bool {
        self.screenshots == Capture::Block
            || self.secret_screenshots == Capture::Block && self.has_secrets()
    }

    /// A passphrase, a key or a password is on the screen, or is typed there.
    fn has_secrets(&self) -> bool {
        matches!(self.place, Place::SettingUp | Place::Locked)
            || self.step > 0
            || self.password.is_some()
            || self.part.is_some()
            || self.made.is_some()
            || self.shared.is_some()
            // They can be on any page of a login.
            || self.codes.lock == CodesLock::Open
            || matches!(self.page, Page::Edit | Page::CodesFirst)
    }
}

/// What has to happen outside of the vault.
#[derive(Default)]
pub enum Effect {
    #[default]
    None,
    /// Put this on the clipboard, and take it away again after so many seconds.
    Copy(Secret, u64),
    /// Seal this so that only a finger gets it back, and ask
    /// [`Ask::FingerSealed`] with the result.
    Seal(DeviceSecret),
    /// The same for the codes, with a key of their own, for [`CodeAsk::Sealed`].
    SealCodes(DeviceSecret),
    Website(Website),
}

/// What a person was asked to press once more for.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Sure {
    Remove(u32),
    RemovePasskey(u32),
    /// The first one stays.
    Join(u32, u32),
}

/// A copy that opened, while a person decides.
struct Copy {
    name: String,
    path: PathBuf,
    save: Reviewed,
}

pub struct Vault {
    folder: Folder,
    clock: Clock,
    device: Device,
    live: Option<Live>,
    proposal: Option<Proposal>,
    copies: Vec<Copy>,
    /// Only on a device that can check a finger.
    boot: Option<Boot>,
    finger: Option<Stored>,
    /// Its secret was handed out, and has not come back sealed yet.
    unsealed: Option<QuickLock>,
    /// When this vault was made, by the time of [`Boot::up`]. Forgotten once it
    /// locks.
    made: Option<u64>,
    /// Numbers for the window. A number is never given to another item.
    numbers: Vec<ItemId>,
    query: String,
    places: Places,
    /// The hidden ones may be shown.
    revealed: bool,
    /// Read from an export, and not stored yet.
    moving: Option<Moving>,
    /// Since when a Wi-Fi is shown to somebody.
    shared_at: u64,
    /// The latest backup has everything that is in the vault.
    backed_up: bool,
    /// Something that cannot be undone was asked for once.
    sure: Option<Sure>,
    this: This,
    /// The one-time codes. `None` if this app has none.
    apart: Option<Apart>,
    /// The protected place of this device.
    device_keys: Option<Arc<dyn DeviceKeys>>,
    /// The numbers of all passkeys that work here: with a key of this device, or
    /// with one that is in the vault.
    usable: BTreeSet<Vec<u8>>,
    /// When somebody last did something.
    active: u64,
    view: View,
}

fn chamber() -> ChamberId {
    ChamberId::new(1).expect("one is a number")
}

impl Vault {
    pub fn new(folder: Folder, clock: Clock, device: Device) -> Self {
        let mut vault = Self {
            active: clock(),
            folder,
            clock,
            device,
            live: None,
            proposal: None,
            copies: Vec::new(),
            boot: None,
            finger: None,
            unsealed: None,
            made: None,
            numbers: Vec::new(),
            query: String::new(),
            places: Places::default(),
            revealed: false,
            moving: None,
            shared_at: 0,
            backed_up: false,
            sure: None,
            this: This::default(),
            apart: None,
            device_keys: None,
            usable: BTreeSet::new(),
            view: View {
                lock_after: device.lock_after(),
                clear_after: 30,
                hidden_in_recents: true,
                labs_dot: true,
                ..View::default()
            },
        };
        vault.read_settings();
        if vault.folder.used() {
            vault.view.place = Place::Locked;
        } else {
            vault.view.step = 1;
        }
        vault
    }

    pub fn view(&self) -> &View {
        &self.view
    }

    /// Do one thing. The view says how it went.
    pub fn handle(&mut self, ask: Ask) -> Effect {
        let effect = self.act(ask);
        self.view.codes_in = self.codes_in_now();
        self.view.finger = self.finger_now();
        self.view.just_made = self.just_made();
        self.view.codes = self.codes_now();
        effect
    }

    fn act(&mut self, ask: Ask) -> Effect {
        let now = (self.clock)();
        // The clock can also have been set back. Then nobody knows how long it
        // was, and locking costs only a passphrase.
        let idle = now.checked_sub(self.active).unwrap_or(u64::MAX);
        if self.view.place == Place::Open && idle >= self.view.lock_after * 60 {
            self.lock();
            self.view.note = plain("Vault locked itself because nobody used it.");
            return Effect::None;
        }
        self.end_sharing(now);
        if matches!(ask, Ask::Tick) {
            return Effect::None;
        }
        // A website can ask this as often as it wants, with nobody there.
        if matches!(ask, Ask::Website(WebsiteAsk::Accounts { .. })) {
            return match (ask, self.view.place, self.view.step) {
                (Ask::Website(ask), Place::Open, 0) => self.website(ask),
                _ => Effect::None,
            };
        }
        self.active = now;
        if matches!(ask, Ask::Touch) {
            return Effect::None;
        }
        let sure = std::mem::take(&mut self.sure);
        self.view.joining = None;
        self.view.note = Note::default();
        match (self.view.place, ask) {
            (Place::Locked, Ask::Unlock(secret, recovery)) if self.view.brought => {
                self.open_brought(&secret, recovery);
            }
            (Place::Locked, Ask::BackAStep) if self.view.brought => self.forget_brought(),
            (Place::SettingUp, Ask::Bring(path)) if self.view.step == 1 => self.bring(&path),
            (Place::Locked, Ask::Unlock(secret, recovery)) => self.unlock(&secret, recovery),
            (Place::Locked, Ask::FingerOpen(secret)) if !self.view.brought => {
                self.open_with_finger(&secret);
            }
            (Place::Locked | Place::Open, Ask::FingerOff(changed)) => self.finger_off(changed),
            (Place::SettingUp | Place::Open, Ask::Choose(phrase)) => self.choose(&phrase),
            (_, Ask::WroteItDown) => self.wrote_it_down(),
            (_, Ask::Typed(typed)) => self.typed(&typed),
            (_, Ask::Confirm(typed)) => self.confirm(&typed),
            (_, Ask::BackAStep) => self.back_a_step(),
            (Place::OldFile, Ask::PickCopy(index)) if index < self.copies.len() => {
                self.view.picked_copy = index;
            }
            (Place::OldFile, Ask::Restore) => self.restore(),
            (Place::OldFile | Place::Open, Ask::Lock | Ask::LeaveClosed) => self.lock(),
            (Place::Open, ask) if self.view.step == 0 => return self.inside(ask, sure),
            _ => {} // a click that came too late
        }
        Effect::None
    }

    fn inside(&mut self, ask: Ask, sure: Option<Sure>) -> Effect {
        match ask {
            // They have to get the same one. If it stopped at closed codes later,
            // nobody would know which passphrase is theirs.
            Ask::NewPassphrase if self.view.codes.lock == CodesLock::Shut => {
                self.view.note = plain("Open your codes first. They get the new passphrase too.");
            }
            Ask::NewPassphrase => {
                self.leave_page();
                self.view.step = 1;
                self.view.replacing = true;
            }
            Ask::Go(page)
                if !matches!(
                    page,
                    Page::Edit
                        | Page::Found
                        | Page::Moved
                        | Page::Share
                        | Page::CodesFirst
                        | Page::CodesMoved
                ) =>
            {
                self.leave_page();
                self.cover();
                self.view.page = page;
            }
            Ask::Search(query) => {
                self.query = query;
                self.list();
            }
            Ask::Pick(id) => self.pick_another(id),
            Ask::ShowPassword(show) => self.show_password(show),
            Ask::CopyPassword => return self.copy_password(),
            Ask::CopyUser => return self.copy_user(),
            Ask::CopySite => return self.copy_site(),
            Ask::CopyFrom(id) => {
                self.pick_another(id);
                if self.view.picked.as_ref().is_some_and(|(it, _)| *it == id) {
                    return self.copy_main();
                }
            }
            Ask::Edit(existing) => self.edit(existing),
            Ask::MakeAnother(length, kinds) if self.view.page == Page::Edit => {
                self.make(length, kinds);
            }
            Ask::Save(parts) if self.view.page == Page::Edit => self.save(&parts, None),
            Ask::SaveWith(parts, own) if self.view.page == Page::Edit => {
                self.save(&parts, Some(own));
            }
            Ask::Remove => self.remove_picked(sure),
            Ask::Passkey(ask) => self.passkey(ask, sure),
            Ask::Code(ask) => {
                let effect = self.code(ask);
                self.go_on();
                return effect;
            }
            Ask::Website(ask) => return self.website(ask),
            Ask::Favorite(on) => self.favorite(on),
            Ask::Hide(on) => self.hide(on),
            Ask::PutInto(folder, on) => self.put_into(folder, on),
            Ask::NewFolder(name) => self.new_folder(&name),
            Ask::RenameFolder(folder, name) => self.rename_folder(folder, &name),
            Ask::RemoveFolder(folder) => self.remove_folder(folder),
            Ask::Reveal(phrase) => self.reveal(&phrase),
            Ask::RevealWithFinger(secret) => self.reveal_with_finger(&secret),
            Ask::ShowPart(label) => self.show_part(label.as_deref()),
            Ask::CopyPart(label) => return self.copy_part(&label),
            Ask::New(kind) => self.new_item(kind),
            Ask::SaveItem(name, parts) if self.view.page == Page::Edit => {
                self.save_item(&name, &parts);
            }
            Ask::Generate(recipe) => self.generate(recipe),
            Ask::CopyMade => return self.copy_made(),
            Ask::KeepMade => self.keep_made(),
            Ask::LookInto(file) => self.look_into(file),
            Ask::BringIn(folders) if self.view.page == Page::Found => self.bring_in(folders),
            Ask::Share => self.share(),
            Ask::CopyShared(what) => return self.copy_shared(what),
            Ask::BackUp => self.back_up(),
            Ask::Pack(path) => self.pack(&path),
            Ask::Setting(setting) => self.set(setting),
            Ask::FingerOn(phrase) => return self.finger_on(&phrase),
            Ask::FingerFirst => return self.finger_first(),
            Ask::FingerSealed(sealed) => self.finger_sealed(sealed),
            _ => {}
        }
        Effect::None
    }

    /// Do something with what was typed. Anything that cannot be right gets the
    /// same answer as a wrong one.
    fn with_secret(
        &mut self,
        secret: &str,
        recovery: bool,
        then: impl FnOnce(&mut Self, &Unlock, &str),
    ) {
        let wrong = match recovery {
            true => "That is not the recovery key. Look at each group again.",
            false if self.view.brought => "That passphrase does not open this file.",
            false => "That passphrase does not open the vault.",
        };
        let (phrase, key);
        let unlock = match recovery {
            true => {
                key = RecoveryKey::parse(secret);
                key.as_ref().map(Unlock::Recovery)
            }
            false => {
                phrase = Passphrase::new(secret).ok();
                phrase.as_ref().map(Unlock::Passphrase)
            }
        };
        match unlock {
            Some(unlock) => then(self, &unlock, wrong),
            None => self.view.note = bad(wrong),
        }
        if recovery && self.view.place == Place::Open {
            self.view.step = 1;
            self.view.replacing = true;
            self.view.note = plain("Your vault is open. Now choose a new passphrase.");
        }
    }

    fn unlock(&mut self, secret: &str, recovery: bool) {
        let gone = !self.folder.chamber().exists();
        self.with_secret(secret, recovery, |vault, unlock, wrong| {
            match vault.open(unlock) {
                Ok(()) => {
                    vault.codes_after(unlock, recovery);
                    if !recovery {
                        vault.passphrase_was_used();
                    }
                }
                Err(LiveError::Store(StoreError::Stale | StoreError::Unanchored)) => {
                    vault.look_at_copies(unlock);
                }
                Err(LiveError::Store(_)) if gone => vault.look_at_copies(unlock),
                Err(LiveError::Store(StoreError::Unreadable)) => vault.view.note = bad(wrong),
                Err(error) => vault.view.note = bad(explain(error)),
            }
        });
    }

    fn open(&mut self, unlock: &Unlock) -> Result<(), LiveError> {
        let (path, counter) = (self.folder.chamber(), self.folder.counter());
        let mut live = Live::open(&path, unlock, counter, chamber())?;
        let clock = self.clock.clone();
        let name = DeviceName::new(self.device.name()).expect("a fixed name");
        live.identify(name, Box::new(move || clock()));
        self.live = Some(live);
        self.copies.clear();
        self.view.copies.clear();
        self.view.place = Place::Open;
        self.view.page = Page::Passwords;
        self.look_for_codes();
        self.list_backups();
        self.look_at_keys();
        self.list();
        Ok(())
    }

    fn lock(&mut self) {
        let View {
            lock_after,
            clear_after,
            dark,
            form,
            screenshots,
            secret_screenshots,
            hidden_in_recents,
            labs_dot,
            ..
        } = self.view;
        self.live = None;
        self.close_codes();
        self.proposal = None;
        self.unsealed = None;
        self.made = None;
        self.copies.clear();
        self.numbers.clear();
        self.query.clear();
        self.places = Places::default();
        self.usable.clear();
        self.revealed = false;
        self.moving = None;
        self.sure = None;
        // A new view, so that nothing can be forgotten here.
        self.view = View {
            place: Place::Locked,
            lock_after,
            clear_after,
            dark,
            form,
            screenshots: screenshots.lasting(),
            secret_screenshots: secret_screenshots.lasting(),
            hidden_in_recents,
            labs_dot,
            ..View::default()
        };
    }

    /// Something could not be saved.
    fn failed(&mut self, error: LiveError) {
        if uncertain(error) {
            self.lock();
        }
        self.view.note = bad(explain(error));
    }
}
