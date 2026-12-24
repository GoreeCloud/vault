// SPDX-License-Identifier: GPL-3.0-only
//! One vault as a person uses it: setting up, locked, open, or in need of a
//! decision because its file is not the latest one.

mod copies;
mod entries;
mod finger;
mod rest;
mod setup;
mod words;

use crate::folder::Folder;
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
use goreecloud_vault_trial::counter::FileCounter;
use std::path::PathBuf;
use std::sync::Arc;
pub use words::explain;
use words::{bad, plain, uncertain};
use zeroize::Zeroizing;

pub type Secret = Zeroizing<String>;
/// Seconds since 1970. It goes on while the computer sleeps.
pub type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;
type Live = LiveChamber<FileCounter>;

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
    /// Copy the password of any row, without opening it.
    CopyFrom(u32),
    /// A new entry, or with `true` a change of the picked one.
    Edit(bool),
    MakeAnother(usize, Kinds),
    /// Name, user name, website and note. The password is the one that was made
    /// here: this preview has no way to give it a real one.
    Save([String; 4]),
    Remove,
    BackUp,
    PickCopy(usize),
    Restore,
    LeaveClosed,
    Setting(Setting),
    /// Let a fingerprint open this vault from now on. Needs the passphrase.
    FingerOn(Secret),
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
    LockAfter,
    ClearAfter,
    Appearance,
    Screenshots(Capture),
    SecretScreenshots(Capture),
    /// Only on a phone, which shows a picture of every app that was used.
    Recents,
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
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Tone {
    #[default]
    Plain,
    Good,
    Bad,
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
    pub user: String,
    pub changed: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Picked {
    pub name: String,
    pub user: String,
    pub site: String,
    pub note: String,
    pub changed: String,
    /// False for an entry that this version cannot read. It can be removed only.
    pub readable: bool,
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
    pub finger: Finger,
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
            || self.page == Page::Edit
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
    /// Numbers for the window. A number is never given to another item.
    numbers: Vec<ItemId>,
    query: String,
    /// "Remove" was pressed once.
    sure: bool,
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
            numbers: Vec::new(),
            query: String::new(),
            sure: false,
            view: View {
                lock_after: device.lock_after(),
                clear_after: 30,
                hidden_in_recents: true,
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
        self.view.finger = self.finger_now();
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
        if matches!(ask, Ask::Tick) {
            return Effect::None;
        }
        self.active = now;
        if matches!(ask, Ask::Touch) {
            return Effect::None;
        }
        let sure = std::mem::take(&mut self.sure);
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

    fn inside(&mut self, ask: Ask, sure: bool) -> Effect {
        match ask {
            Ask::NewPassphrase => {
                self.leave_page();
                self.view.step = 1;
                self.view.replacing = true;
            }
            Ask::Go(page) if page != Page::Edit => {
                self.leave_page();
                self.view.page = page;
            }
            Ask::Search(query) => {
                self.query = query;
                self.list();
            }
            Ask::Pick(id) => {
                self.view.password = None;
                self.pick(id);
            }
            Ask::ShowPassword(show) => self.show_password(show),
            Ask::CopyPassword => return self.copy_password(),
            Ask::CopyUser => return self.copy_user(),
            Ask::CopyFrom(id) => {
                self.view.password = None;
                self.pick(id);
                return self.copy_password();
            }
            Ask::Edit(existing) => self.edit(existing),
            Ask::MakeAnother(length, kinds) if self.view.page == Page::Edit => {
                self.make(length, kinds);
            }
            Ask::Save(parts) if self.view.page == Page::Edit => self.save(&parts),
            Ask::Remove if sure => self.remove(),
            Ask::Remove => self.ask_before_removing(),
            Ask::BackUp => self.back_up(),
            Ask::Setting(setting) => self.set(setting),
            Ask::FingerOn(phrase) => return self.finger_on(&phrase),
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
                Ok(()) if !recovery => vault.passphrase_was_used(),
                Ok(()) => {}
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
        self.list();
        self.list_backups();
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
            ..
        } = self.view;
        self.live = None;
        self.proposal = None;
        self.unsealed = None;
        self.copies.clear();
        self.numbers.clear();
        self.query.clear();
        self.sure = false;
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
