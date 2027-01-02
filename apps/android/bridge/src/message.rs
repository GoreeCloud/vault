// SPDX-License-Identifier: GPL-3.0-only
//! The messages, and the answer to each of them.

use goreecloud_vault_app::codes::{Function, Other, Problem, Typed};
use goreecloud_vault_app::vault::{
    Ask, Asking, Blank, Capture, Code, CodeAsk, CodeRow, Codes, CodesLock, Effect, Finger, Give,
    Home, Line, LookAt, New as NewPasskey, Page, PasskeyAsk, PasskeyRow, Place, Recipe, Row,
    Secret, Setting, Tone, Vault, View, Waiting, Website, WebsiteAsk,
};
use goreecloud_vault_passwords::Kinds;
use goreecloud_vault_records::kinds::{Form, Kind};
use goreecloud_vault_records::passkeys::Keeper;
use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize};
use std::io::{self, Read, Write};
use std::path::PathBuf;
use zeroize::Zeroizing;

#[derive(Deserialize)]
#[serde(tag = "ask", rename_all = "kebab-case", deny_unknown_fields)]
enum Message {
    Unlock {
        secret: Secret,
        recovery: bool,
    },
    Lock {},
    Choose {
        secret: Secret,
    },
    Typed {
        secret: Secret,
    },
    WroteItDown {},
    Bring {
        path: PathBuf,
    },
    Confirm {
        secret: Secret,
    },
    BackAStep {},
    NewPassphrase {},
    Go {
        page: Tab,
    },
    Search {
        text: String,
    },
    Pick {
        id: u32,
    },
    Show {
        on: bool,
    },
    CopyPassword {},
    CopyUser {},
    CopyFrom {
        id: u32,
    },
    Edit {
        existing: bool,
    },
    Make {
        length: usize,
        letters: bool,
        digits: bool,
        symbols: bool,
    },
    Save {
        name: String,
        user: String,
        site: String,
        note: String,
        /// The fields that a person added. Without it, they stay as they are.
        own: Option<Vec<Own>>,
    },
    Remove {},
    PasskeyName {
        id: u32,
        name: String,
    },
    PasskeyDevice {
        id: u32,
        name: String,
    },
    PasskeyAside {
        id: u32,
        on: bool,
    },
    PasskeyRemove {
        id: u32,
    },
    /// Without a login it gets one of its own.
    PasskeyMove {
        id: u32,
        login: Option<u32>,
    },
    SecurityKey {
        name: String,
    },
    Belongs {
        id: u32,
        on: bool,
    },
    Join {
        id: u32,
    },
    CodesOpen {
        secret: Secret,
    },
    CodesWithFinger {
        secret: Zeroizing<Vec<u8>>,
    },
    CodesSealed {
        sealed: Vec<u8>,
    },
    CodesMake {
        secret: Secret,
        paper: Secret,
    },
    CodeRead {
        text: Secret,
    },
    CodeType {
        service: String,
        account: String,
        key: Secret,
        digits: u8,
        seconds: u16,
        #[serde(deserialize_with = "function")]
        function: Function,
    },
    /// Without a login it stands by itself.
    CodeKeep {
        login: Option<u32>,
    },
    CodeLeave {},
    CodesMoveIn {},
    /// Without a number it is the one that is new.
    CodeCopy {
        id: Option<u32>,
    },
    CodeManage {
        id: u32,
    },
    CodeEdit {
        handle: String,
        service: String,
        account: String,
        login: Option<u32>,
    },
    CodePrepareRemove {
        handle: String,
    },
    CodeCancelRemove {
        handle: String,
    },
    CodeRemove {
        handle: String,
    },
    CodesPickCopy {
        index: usize,
    },
    CodesRestore {},
    /// Which accounts could sign in to a website?
    WebsiteAccounts {
        json: String,
        origin: String,
    },
    WebsiteSave {
        json: String,
        origin: String,
    },
    /// A person agreed, and Android checked who it is.
    WebsiteSaveNow {
        json: String,
        origin: String,
        hash: [u8; 32],
        id: [u8; 32],
        home: Goes,
        name: String,
        on_device: bool,
    },
    WebsiteSignIn {
        json: String,
        origin: String,
        user: Vec<u8>,
    },
    WebsiteSignNow {
        json: String,
        origin: String,
        hash: [u8; 32],
        id: u32,
    },
    Favorite {
        on: bool,
    },
    Hide {
        on: bool,
    },
    PutInto {
        folder: u32,
        on: bool,
    },
    NewFolder {
        name: String,
    },
    RenameFolder {
        folder: u32,
        name: String,
    },
    RemoveFolder {
        folder: u32,
    },
    Reveal {
        secret: Secret,
    },
    RevealWithFinger {
        secret: Zeroizing<Vec<u8>>,
    },
    ShowPart {
        label: String,
    },
    HidePart {},
    CopyPart {
        label: String,
    },
    New {
        #[serde(deserialize_with = "kind")]
        kind: Kind,
    },
    SaveItem {
        name: String,
        parts: Vec<(String, Secret)>,
    },
    Generate {
        what: What,
    },
    CopyMade {},
    KeepMade {},
    BringIn {
        folders: bool,
    },
    Share {},
    CopyShared {
        what: Given,
    },
    BackUp {},
    /// The latest backup into this new file.
    Pack {
        path: PathBuf,
    },
    PickCopy {
        index: usize,
    },
    Restore {},
    LeaveClosed {},
    LockAfter {},
    ClearAfter {},
    Appearance {},
    Screenshots {
        choice: Choice,
    },
    SecretScreenshots {
        choice: Choice,
    },
    Recents {},
    LabsDot {},
    FingerFirst,
    FingerOn {
        secret: Secret,
    },
    FingerSealed {
        sealed: Vec<u8>,
    },
    FingerOff {
        changed: bool,
    },
    FingerOpen {
        secret: Zeroizing<Vec<u8>>,
    },
    Touch {},
    Tick {},
}

/// Where a new passkey goes.
#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Goes {
    Login(u32),
    InsteadOf(u32),
    Separate,
}

impl From<Goes> for Home {
    fn from(goes: Goes) -> Self {
        match goes {
            Goes::Login(id) => Self::Into(id),
            Goes::InsteadOf(id) => Self::InsteadOf(id),
            Goes::Separate => Self::Separate,
        }
    }
}

fn kind<'a, D: Deserializer<'a>>(from: D) -> Result<Kind, D::Error> {
    let word = String::deserialize(from)?;
    Kind::of_word(&word).ok_or_else(|| D::Error::custom("no such kind"))
}

fn function<'a, D: Deserializer<'a>>(from: D) -> Result<Function, D::Error> {
    let name = String::deserialize(from)?;
    Function::from_name(&name).ok_or_else(|| D::Error::custom("no such function"))
}

/// What the generator makes.
#[derive(Deserialize)]
#[serde(tag = "make", rename_all = "kebab-case", deny_unknown_fields)]
enum What {
    Password {
        length: usize,
        letters: bool,
        digits: bool,
        symbols: bool,
    },
    Phrase {
        words: usize,
        capitals: bool,
        number: bool,
    },
    Pin {
        length: usize,
    },
    UserName {},
    Network {},
    SshKey {},
    Token {},
}

impl From<What> for Recipe {
    fn from(what: What) -> Self {
        match what {
            What::Password {
                length,
                letters,
                digits,
                symbols,
            } => Self::Password(
                length,
                Kinds {
                    letters,
                    digits,
                    symbols,
                },
            ),
            What::Phrase {
                words,
                capitals,
                number,
            } => Self::Phrase {
                words,
                capitals,
                number,
            },
            What::Pin { length } => Self::Pin(length),
            What::UserName {} => Self::UserName,
            What::Network {} => Self::Network,
            What::SshKey {} => Self::SshKey,
            What::Token {} => Self::Token,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Tab {
    Passwords,
    Backups,
    Settings,
    Screenshots,
    CodesIn,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Given {
    Network,
    Password,
    Both,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Choice {
    Block,
    UntilLocked,
    Always,
}

impl From<Choice> for Capture {
    fn from(choice: Choice) -> Self {
        match choice {
            Choice::Block => Self::Block,
            Choice::UntilLocked => Self::UntilLocked,
            Choice::Always => Self::Always,
        }
    }
}

impl From<Capture> for Choice {
    fn from(capture: Capture) -> Self {
        match capture {
            Capture::Block => Self::Block,
            Capture::UntilLocked => Self::UntilLocked,
            Capture::Always => Self::Always,
        }
    }
}

impl From<Message> for Ask {
    fn from(message: Message) -> Self {
        match message {
            Message::Unlock { secret, recovery } => Self::Unlock(secret, recovery),
            Message::Lock {} => Self::Lock,
            Message::Choose { secret } => Self::Choose(secret),
            Message::Typed { secret } => Self::Typed(secret),
            Message::WroteItDown {} => Self::WroteItDown,
            Message::Bring { path } => Self::Bring(path),
            Message::Confirm { secret } => Self::Confirm(secret),
            Message::BackAStep {} => Self::BackAStep,
            Message::NewPassphrase {} => Self::NewPassphrase,
            Message::Go { page } => Self::Go(match page {
                Tab::Passwords => Page::Passwords,
                Tab::Backups => Page::Backups,
                Tab::Settings => Page::Settings,
                Tab::Screenshots => Page::Screenshots,
                Tab::CodesIn => Page::CodesIn,
            }),
            Message::Search { text } => Self::Search(text),
            Message::Pick { id } => Self::Pick(id),
            Message::Show { on } => Self::ShowPassword(on),
            Message::CopyPassword {} => Self::CopyPassword,
            Message::CopyUser {} => Self::CopyUser,
            Message::CopyFrom { id } => Self::CopyFrom(id),
            Message::Edit { existing } => Self::Edit(existing),
            Message::Make {
                length,
                letters,
                digits,
                symbols,
            } => Self::MakeAnother(
                length,
                Kinds {
                    letters,
                    digits,
                    symbols,
                },
            ),
            Message::Save {
                name,
                user,
                site,
                note,
                own,
            } => {
                let parts = [name, user, site, note];
                match own {
                    None => Self::Save(parts),
                    Some(own) => Self::SaveWith(parts, own.into_iter().map(Into::into).collect()),
                }
            }
            Message::Remove {} => Self::Remove,
            Message::PasskeyName { id, name } => Self::Passkey(PasskeyAsk::Rename(id, name)),
            Message::PasskeyDevice { id, name } => Self::Passkey(PasskeyAsk::Device(id, name)),
            Message::PasskeyAside { id, on } => Self::Passkey(PasskeyAsk::Aside(id, on)),
            Message::PasskeyRemove { id } => Self::Passkey(PasskeyAsk::Remove(id)),
            Message::PasskeyMove { id, login } => Self::Passkey(PasskeyAsk::Move(id, login)),
            Message::SecurityKey { name } => Self::Passkey(PasskeyAsk::SecurityKey(name)),
            Message::Belongs { id, on } => Self::Passkey(PasskeyAsk::Belongs(id, on)),
            Message::Join { id } => Self::Passkey(PasskeyAsk::Join(id)),
            Message::CodesOpen { secret } => Self::Code(CodeAsk::Open(secret)),
            Message::CodesWithFinger { secret } => Self::Code(CodeAsk::OpenWithFinger(secret)),
            Message::CodesSealed { sealed } => Self::Code(CodeAsk::Sealed(sealed)),
            Message::CodesMake { secret, paper } => Self::Code(CodeAsk::Make(secret, paper)),
            Message::CodeRead { text } => Self::Code(CodeAsk::Read(text)),
            Message::CodeType {
                service,
                account,
                key,
                digits,
                seconds,
                function,
            } => Self::Code(CodeAsk::Type(Typed {
                service,
                account,
                key,
                function,
                digits: Some(digits),
                seconds: Some(seconds),
            })),
            Message::CodeKeep { login } => Self::Code(CodeAsk::Keep(login)),
            Message::CodeLeave {} => Self::Code(CodeAsk::Leave),
            Message::CodesMoveIn {} => Self::Code(CodeAsk::MoveIn),
            Message::CodeCopy { id } => Self::Code(CodeAsk::Copy(id)),
            Message::CodeManage { id } => Self::Code(CodeAsk::Manage(id)),
            Message::CodeEdit {
                handle,
                service,
                account,
                login,
            } => Self::Code(CodeAsk::Edit {
                handle,
                service,
                account,
                login,
            }),
            Message::CodePrepareRemove { handle } => Self::Code(CodeAsk::PrepareRemove(handle)),
            Message::CodeCancelRemove { handle } => Self::Code(CodeAsk::CancelRemove(handle)),
            Message::CodeRemove { handle } => Self::Code(CodeAsk::Remove(handle)),
            Message::CodesPickCopy { index } => Self::Code(CodeAsk::PickCopy(index)),
            Message::CodesRestore {} => Self::Code(CodeAsk::Restore),
            Message::WebsiteAccounts { json, origin } => {
                Self::Website(WebsiteAsk::Accounts { json, origin })
            }
            Message::WebsiteSave { json, origin } => {
                Self::Website(WebsiteAsk::Save { json, origin })
            }
            Message::WebsiteSaveNow {
                json,
                origin,
                hash,
                id,
                home,
                name,
                on_device,
            } => {
                let new = NewPasskey {
                    id,
                    home: home.into(),
                    name,
                    on_device,
                };
                let asking = Asking { json, origin, hash };
                Self::Website(WebsiteAsk::SaveNow(asking, Box::new(new)))
            }
            Message::WebsiteSignIn { json, origin, user } => {
                Self::Website(WebsiteAsk::SignIn { json, origin, user })
            }
            Message::WebsiteSignNow {
                json,
                origin,
                hash,
                id,
            } => Self::Website(WebsiteAsk::SignNow(Asking { json, origin, hash }, id)),
            Message::Favorite { on } => Self::Favorite(on),
            Message::Hide { on } => Self::Hide(on),
            Message::PutInto { folder, on } => Self::PutInto(folder, on),
            Message::NewFolder { name } => Self::NewFolder(name),
            Message::RenameFolder { folder, name } => Self::RenameFolder(folder, name),
            Message::RemoveFolder { folder } => Self::RemoveFolder(folder),
            Message::Reveal { secret } => Self::Reveal(secret),
            Message::RevealWithFinger { secret } => Self::RevealWithFinger(secret),
            Message::ShowPart { label } => Self::ShowPart(Some(label)),
            Message::HidePart {} => Self::ShowPart(None),
            Message::CopyPart { label } => Self::CopyPart(label),
            Message::New { kind } => Self::New(kind),
            Message::SaveItem { name, parts } => Self::SaveItem(name, parts),
            Message::Generate { what } => Self::Generate(what.into()),
            Message::CopyMade {} => Self::CopyMade,
            Message::KeepMade {} => Self::KeepMade,
            Message::BringIn { folders } => Self::BringIn(folders),
            Message::Share {} => Self::Share,
            Message::CopyShared { what } => Self::CopyShared(match what {
                Given::Network => Give::Network,
                Given::Password => Give::Password,
                Given::Both => Give::Both,
            }),
            Message::BackUp {} => Self::BackUp,
            Message::Pack { path } => Self::Pack(path),
            Message::PickCopy { index } => Self::PickCopy(index),
            Message::Restore {} => Self::Restore,
            Message::LeaveClosed {} => Self::LeaveClosed,
            Message::LockAfter {} => Self::Setting(Setting::LockAfter),
            Message::ClearAfter {} => Self::Setting(Setting::ClearAfter),
            Message::Appearance {} => Self::Setting(Setting::Appearance),
            Message::Screenshots { choice } => Self::Setting(Setting::Screenshots(choice.into())),
            Message::SecretScreenshots { choice } => {
                Self::Setting(Setting::SecretScreenshots(choice.into()))
            }
            Message::Recents {} => Self::Setting(Setting::Recents),
            Message::LabsDot {} => Self::Setting(Setting::LabsDot),
            Message::FingerFirst => Self::FingerFirst,
            Message::FingerOn { secret } => Self::FingerOn(secret),
            Message::FingerSealed { sealed } => Self::FingerSealed(sealed),
            Message::FingerOff { changed } => Self::FingerOff(changed),
            Message::FingerOpen { secret } => Self::FingerOpen(secret),
            Message::Touch {} => Self::Touch,
            Message::Tick {} => Self::Tick,
        }
    }
}

#[derive(Serialize)]
struct Words<'a> {
    title: &'a str,
    text: &'a str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Entry<'a> {
    id: u32,
    name: &'a str,
    user: &'a str,
    changed: &'a str,
    changed_at: u64,
    /// The word of its kind. Nothing for one that cannot be read.
    kind: &'a str,
    favorite: bool,
    folders: &'a [u32],
    weak: bool,
    twice: bool,
    soon: bool,
    passkeys: usize,
    code: bool,
}

impl<'a> Entry<'a> {
    fn new(row: &'a Row) -> Self {
        Self {
            id: row.id,
            name: &row.name,
            user: &row.user,
            changed: &row.changed,
            changed_at: row.changed_at,
            kind: row.kind.map_or("", |kind| kind.facts().word),
            favorite: row.favorite,
            folders: &row.folders,
            weak: row.weak,
            twice: row.twice,
            soon: row.soon,
            passkeys: row.passkeys,
            code: row.code,
        }
    }
}

#[derive(Serialize)]
struct Passkey<'a> {
    id: u32,
    name: &'a str,
    device: &'a str,
    /// Who holds its key, as a word. Nothing for one that cannot be read.
    keeper: &'static str,
    kept: &'a str,
    state: &'a str,
    website: &'a str,
    account: &'a str,
    made: &'a str,
    used: &'a str,
    ready: bool,
    aside: bool,
    number: &'a str,
}

impl<'a> Passkey<'a> {
    fn new(row: &'a PasskeyRow) -> Self {
        Self {
            id: row.id,
            name: &row.name,
            device: &row.device,
            keeper: row.keeper.map_or("", Keeper::word),
            kept: &row.kept,
            state: &row.state,
            website: &row.website,
            account: &row.account,
            made: &row.made,
            used: &row.used,
            ready: row.ready,
            aside: row.aside,
            number: &row.number,
        }
    }
}

#[derive(Serialize)]
struct Account<'a> {
    user: &'a [u8],
    name: &'a str,
}

/// What a person decides about before a passkey is saved.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Saving<'a> {
    id: [u8; 32],
    address: &'a str,
    account: &'a str,
    login: Option<Folder<'a>>,
    fits: bool,
    passkeys: Vec<Passkey<'a>>,
    name_there: &'a str,
    name_alone: &'a str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Offer<'a> {
    ready: Vec<Passkey<'a>>,
    security_keys: Vec<Passkey<'a>>,
    away: Vec<Passkey<'a>>,
}

/// The answer to what a browser asked. Exactly one of them is there.
#[derive(Default, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Told<'a> {
    #[default]
    Nothing,
    Accounts(Vec<Account<'a>>),
    Saving(Saving<'a>),
    Offer(Offer<'a>),
    /// For the website, as it is.
    Answer(&'a str),
    /// The name of an error that WebAuthn defines.
    Refused(&'static str),
    /// It could not be stored, and `note` says why.
    Failed,
}

impl<'a> Told<'a> {
    fn new(website: &'a Website) -> Self {
        let rows = |rows: &'a [PasskeyRow]| rows.iter().map(Passkey::new).collect();
        match website {
            Website::Accounts(accounts) => {
                let account = accounts.iter().map(|account| Account {
                    user: &account.user,
                    name: &account.name,
                });
                Self::Accounts(account.collect())
            }
            Website::Saving(saving) => Self::Saving(Saving {
                id: saving.id,
                address: &saving.address,
                account: &saving.account,
                login: saving
                    .login
                    .as_ref()
                    .map(|(id, name)| Folder { id: *id, name }),
                fits: saving.fits,
                passkeys: rows(&saving.passkeys),
                name_there: &saving.names.0,
                name_alone: &saving.names.1,
            }),
            Website::Offer(offer) => Self::Offer(Offer {
                ready: rows(&offer.ready),
                security_keys: rows(&offer.security_keys),
                away: rows(&offer.away),
            }),
            Website::Answer(json) => Self::Answer(json),
            Website::Refused(why) => Self::Refused(why.website_name()),
            Website::Failed => Self::Failed,
        }
    }
}

/// One-time codes. `until` is a time in seconds since 1970, so that the screen
/// can empty its rings by itself.
#[derive(Serialize)]
struct OneTime<'a> {
    id: u32,
    service: &'a str,
    account: &'a str,
    now: &'a str,
    next: &'a str,
    until: u64,
    seconds: u16,
    login: Option<u32>,
}

impl<'a> OneTime<'a> {
    fn new(row: &'a CodeRow) -> Self {
        Self {
            id: row.id,
            service: &row.service,
            account: &row.account,
            now: &row.now,
            next: &row.next,
            until: row.until,
            seconds: row.seconds,
            login: row.login,
        }
    }
}

#[derive(Serialize)]
struct LoginFor<'a> {
    id: u32,
    name: &'a str,
    user: &'a str,
    fits: bool,
}

#[derive(Serialize)]
struct NewCode<'a> {
    code: OneTime<'a>,
    logins: Vec<LoginFor<'a>>,
    kept: bool,
}

#[derive(Serialize)]
struct ManagedCode<'a> {
    handle: &'a str,
    code: OneTime<'a>,
    logins: Vec<LoginFor<'a>>,
    removing: bool,
    linked: bool,
}

/// `what` chooses the picture above the words.
#[derive(Serialize)]
struct Wrong<'a> {
    what: &'static str,
    title: &'a str,
    text: &'a str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Lock<'a> {
    lock: &'static str,
    finger: &'static str,
    sealed: Option<&'a [u8]>,
    rows: Vec<OneTime<'a>>,
    unreadable: usize,
    new: Option<NewCode<'a>>,
    managed: Option<ManagedCode<'a>>,
    wrong: Option<Wrong<'a>>,
    copies: Vec<Words<'a>>,
    picked_copy: usize,
}

impl<'a> Lock<'a> {
    fn new(codes: &'a Codes) -> Self {
        Self {
            lock: match codes.lock {
                CodesLock::None => "none",
                CodesLock::Missing => "missing",
                CodesLock::Shut => "shut",
                CodesLock::Open => "open",
            },
            finger: finger(&codes.finger).0,
            sealed: finger(&codes.finger).1,
            rows: codes.rows.iter().map(OneTime::new).collect(),
            unreadable: codes.unreadable,
            new: codes.new.as_ref().map(|new| NewCode {
                code: OneTime::new(&new.row),
                logins: new
                    .logins
                    .iter()
                    .map(|login| LoginFor {
                        id: login.id,
                        name: &login.name,
                        user: &login.user,
                        fits: login.fits,
                    })
                    .collect(),
                kept: new.kept,
            }),
            managed: codes.managed.as_ref().map(|managed| ManagedCode {
                handle: &managed.handle,
                code: OneTime::new(&managed.row),
                logins: managed
                    .logins
                    .iter()
                    .map(|login| LoginFor {
                        id: login.id,
                        name: &login.name,
                        user: &login.user,
                        fits: login.fits,
                    })
                    .collect(),
                removing: managed.removing,
                linked: managed.linked,
            }),
            wrong: codes.wrong.as_ref().map(|wrong| Wrong {
                what: match wrong.problem {
                    Problem::Other(Other::WiFi) => "wifi",
                    Problem::Other(Other::Website) => "website",
                    Problem::Other(Other::Passkey) => "passkey",
                    _ => "code",
                },
                title: wrong.title,
                text: wrong.text,
            }),
            copies: words(&codes.copies),
            picked_copy: codes.picked_copy,
        }
    }
}

fn words(lines: &[Line]) -> Vec<Words<'_>> {
    let words = lines.iter().map(|line| Words {
        title: &line.title,
        text: &line.text,
    });
    words.collect()
}

/// What Android sealed is told only while a fingerprint may open something.
fn finger(finger: &Finger) -> (&'static str, Option<&[u8]>) {
    match finger {
        Finger::Off => ("off", None),
        Finger::PassphraseFirst => ("passphrase-first", None),
        Finger::Ready(sealed) => ("ready", Some(sealed)),
    }
}

/// Two logins that become one, once a person agrees.
#[derive(Serialize)]
struct Joining<'a> {
    other: u32,
    lines: Vec<Words<'a>>,
}

/// A number and a name.
#[derive(Serialize)]
struct Folder<'a> {
    id: u32,
    name: &'a str,
}

#[derive(Serialize)]
struct Look<'a> {
    what: &'static str,
    title: &'a str,
    text: &'a str,
}

/// A field of an item that is no password. Without a text it is a secret.
#[derive(Serialize)]
struct Part<'a> {
    label: &'a str,
    name: &'a str,
    text: Option<&'a str>,
    ending: Option<&'a str>,
}

impl<'a> Part<'a> {
    fn new(part: &'a goreecloud_vault_app::vault::Part) -> Self {
        Self {
            label: &part.label,
            name: &part.name,
            text: part.text.as_deref(),
            ending: part.ending.as_deref(),
        }
    }
}

/// A field that a person adds to a login and names, in both directions.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Own {
    name: String,
    text: Secret,
    covered: bool,
}

impl From<Own> for goreecloud_vault_app::vault::Own {
    fn from(own: Own) -> Self {
        Self {
            name: own.name,
            text: own.text,
            covered: own.covered,
        }
    }
}

#[derive(Serialize)]
struct OwnNow<'a> {
    name: &'a str,
    text: &'a str,
    covered: bool,
}

impl<'a> OwnNow<'a> {
    fn new(own: &'a goreecloud_vault_app::vault::Own) -> Self {
        Self {
            name: &own.name,
            text: &own.text,
            covered: own.covered,
        }
    }
}

/// A field of a form.
#[derive(Serialize)]
struct Empty<'a> {
    label: &'a str,
    name: &'a str,
    text: &'a str,
    form: &'static str,
    choices: &'static [&'static str],
    secret: bool,
}

impl<'a> Empty<'a> {
    fn new(blank: &'a Blank) -> Self {
        let (form, choices): (_, &[&str]) = match blank.form {
            Form::Line => ("line", &[]),
            Form::Lines => ("lines", &[]),
            Form::Digits => ("digits", &[]),
            Form::Date => ("date", &[]),
            Form::Month => ("month", &[]),
            Form::Phone => ("phone", &[]),
            Form::Email => ("email", &[]),
            Form::Web => ("web", &[]),
            Form::Choice(choices) => ("choice", choices),
        };
        Self {
            label: &blank.label,
            name: &blank.name,
            text: &blank.text,
            form,
            choices,
            secret: blank.secret,
        }
    }
}

#[derive(Serialize)]
struct New<'a> {
    text: &'a str,
    tone: &'static str,
    note: &'a str,
}

fn tone(tone: Tone) -> &'static str {
    match tone {
        Tone::Plain => "plain",
        Tone::Good => "good",
        Tone::Bad => "bad",
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Whole<'a> {
    id: u32,
    name: &'a str,
    user: &'a str,
    site: &'a str,
    note: &'a str,
    changed: &'a str,
    readable: bool,
    kind: &'a str,
    kind_name: &'a str,
    parts: Vec<Part<'a>>,
    /// The fields that a person added to a login and named.
    own: Vec<Part<'a>>,
    hidden: bool,
    has_password: bool,
    passkeys: Vec<Passkey<'a>>,
    with: Vec<Folder<'a>>,
}

#[derive(Serialize)]
struct Many<'a> {
    word: &'a str,
    count: usize,
}

/// What is in the export of another password manager.
#[derive(Serialize)]
struct Found<'a> {
    from: &'a str,
    all: usize,
    new: usize,
    codes: usize,
    kinds: Vec<Many<'a>>,
    notes: Vec<Words<'a>>,
    folders: &'a [String],
}

/// Codes that lie covered, and what would happen with each.
#[derive(Serialize)]
struct CodesIn<'a> {
    moving: Vec<Words<'a>>,
    different: Vec<Words<'a>>,
    doubles: usize,
}

/// What goes on once the codes are open.
#[derive(Serialize)]
struct Waits {
    codes: usize,
    /// Only if a file is brought in.
    things: Option<usize>,
}

/// A Wi-Fi, for somebody else's camera. Each row of the code is a text of 0 and 1.
#[derive(Serialize)]
struct Shared<'a> {
    network: &'a str,
    password: Option<&'a str>,
    code: Vec<Secret>,
    message: &'a str,
}

fn squares(code: &Code) -> Vec<Secret> {
    let row = |squares: &[u8]| {
        let mut text = String::with_capacity(squares.len());
        text.extend(
            squares
                .iter()
                .map(|&dark| if dark == 1 { '1' } else { '0' }),
        );
        Secret::new(text)
    };
    code.squares.chunks(code.side).map(row).collect()
}

#[derive(Serialize)]
struct Copied<'a> {
    text: &'a str,
    seconds: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Answer<'a> {
    place: &'a str,
    page: &'a str,
    tone: &'a str,
    note: &'a str,
    step: u8,
    replacing: bool,
    brought: bool,
    groups: Vec<&'a str>,
    rows: Vec<Entry<'a>>,
    total: usize,
    picked: Option<Whole<'a>>,
    password: Option<&'a str>,
    fresh: Option<&'a str>,
    form: u32,
    editing: bool,
    backups: Vec<Words<'a>>,
    copies: Vec<Words<'a>>,
    picked_copy: usize,
    lock_after: u64,
    clear_after: u64,
    dark: bool,
    screenshots: Choice,
    secret_screenshots: Choice,
    hidden_in_recents: bool,
    labs_dot: bool,
    /// Android must not let anything take a picture of what is shown.
    private: bool,
    /// Put this on the clipboard, and take it away again.
    copy: Option<Copied<'a>>,
    finger: &'a str,
    sealed: Option<&'a [u8]>,
    /// Seal this so that only a finger gets it back.
    seal: Option<&'a [u8]>,
    /// The same for the codes, with another key.
    seal_codes: Option<&'a [u8]>,
    codes: Lock<'a>,
    folders: Vec<Folder<'a>>,
    looks: Vec<Look<'a>>,
    /// Nothing until somebody proved again who is there.
    hidden: Option<Vec<Entry<'a>>>,
    /// The secret field of the picked item that is shown.
    part: Option<Words<'a>>,
    made: Option<New<'a>>,
    /// The kind that the form is for, unless it is a password.
    form_name: Option<&'a str>,
    blanks: Vec<Empty<'a>>,
    own: Vec<OwnNow<'a>>,
    found: Option<Found<'a>>,
    moved: Option<usize>,
    moved_codes: usize,
    codes_in: Option<CodesIn<'a>>,
    waiting: Option<Waits>,
    shared: Option<Shared<'a>>,
    /// Passkeys whose login is gone.
    loose: Vec<Passkey<'a>>,
    works_here: usize,
    works_everywhere: usize,
    just_made: bool,
    /// Logins that look like one account.
    same: &'a [Vec<u32>],
    joining: Option<Joining<'a>>,
    website: Told<'a>,
}

impl<'a> Answer<'a> {
    fn new(view: &'a View, effect: &'a Effect) -> Self {
        let rows = view.rows.iter().map(Entry::new);
        let picked = view.picked.as_ref().map(|(id, picked)| Whole {
            id: *id,
            name: &picked.name,
            user: &picked.user,
            site: &picked.site,
            note: &picked.note,
            changed: &picked.changed,
            readable: picked.readable,
            kind: picked.kind.map_or("", |kind| kind.facts().word),
            kind_name: picked.kind.map_or("", |kind| kind.facts().name),
            parts: picked.parts.iter().map(Part::new).collect(),
            own: picked.own.iter().map(Part::new).collect(),
            hidden: picked.hidden,
            has_password: picked.has_password,
            passkeys: picked.passkeys.iter().map(Passkey::new).collect(),
            with: picked
                .with
                .iter()
                .map(|(id, name)| Folder { id: *id, name })
                .collect(),
        });
        Self {
            place: match view.place {
                Place::SettingUp => "setting-up",
                Place::Locked => "locked",
                Place::Open => "open",
                Place::OldFile => "old-file",
            },
            page: match view.page {
                Page::Passwords => "passwords",
                Page::Edit => "edit",
                Page::Backups => "backups",
                Page::Settings => "settings",
                Page::Screenshots => "screenshots",
                Page::Found => "found",
                Page::Moved => "moved",
                Page::Share => "share",
                Page::CodesIn => "codes-in",
                Page::CodesFirst => "codes-first",
                Page::CodesMoved => "codes-moved",
            },
            tone: tone(view.note.tone),
            note: &view.note.text,
            step: view.step,
            replacing: view.replacing,
            brought: view.brought,
            groups: view.groups.iter().map(|group| group.as_str()).collect(),
            rows: rows.collect(),
            total: view.total,
            picked,
            password: view.password.as_ref().map(|text| text.as_str()),
            fresh: view.fresh.as_ref().map(|text| text.as_str()),
            form: view.form,
            editing: view.editing,
            backups: words(&view.backups),
            copies: words(&view.copies),
            picked_copy: view.picked_copy,
            lock_after: view.lock_after,
            clear_after: view.clear_after,
            dark: view.dark,
            screenshots: view.screenshots.into(),
            secret_screenshots: view.secret_screenshots.into(),
            hidden_in_recents: view.hidden_in_recents,
            labs_dot: view.labs_dot,
            private: view.covered_when_left(),
            copy: match effect {
                Effect::Copy(text, seconds) => Some(Copied {
                    text,
                    seconds: *seconds,
                }),
                _ => None,
            },
            finger: finger(&view.finger).0,
            sealed: finger(&view.finger).1,
            seal: match effect {
                Effect::Seal(secret) => Some(secret.as_bytes()),
                _ => None,
            },
            seal_codes: match effect {
                Effect::SealCodes(secret) => Some(secret.as_bytes()),
                _ => None,
            },
            codes: Lock::new(&view.codes),
            folders: view
                .folders
                .iter()
                .map(|(id, name)| Folder { id: *id, name })
                .collect(),
            looks: view
                .looks
                .iter()
                .map(|look| Look {
                    what: match look.what {
                        LookAt::Twice => "twice",
                        LookAt::Weak => "weak",
                        LookAt::Soon => "soon",
                        LookAt::Codes => "codes",
                        LookAt::Backup => "backup",
                    },
                    title: &look.title,
                    text: &look.text,
                })
                .collect(),
            hidden: view
                .hidden
                .as_ref()
                .map(|rows| rows.iter().map(Entry::new).collect()),
            part: view
                .part
                .as_ref()
                .map(|(title, text)| Words { title, text }),
            made: view.made.as_ref().map(|made| New {
                text: &made.text,
                tone: tone(made.note.tone),
                note: &made.note.text,
            }),
            form_name: view.form_kind.map(|kind| kind.facts().name),
            blanks: view.blanks.iter().map(Empty::new).collect(),
            own: view.own.iter().map(OwnNow::new).collect(),
            found: view.found.as_ref().map(|found| Found {
                from: &found.from,
                all: found.all,
                new: found.new,
                codes: found.codes,
                kinds: found
                    .kinds
                    .iter()
                    .map(|&(kind, count)| Many {
                        word: kind.facts().word,
                        count,
                    })
                    .collect(),
                notes: found
                    .notes
                    .iter()
                    .map(|note| Words {
                        title: &note.title,
                        text: &note.text,
                    })
                    .collect(),
                folders: &found.folders,
            }),
            moved: view.moved,
            moved_codes: view.moved_codes,
            codes_in: view.codes_in.as_ref().map(|codes| CodesIn {
                moving: words(&codes.moving),
                different: words(&codes.different),
                doubles: codes.doubles,
            }),
            waiting: view.waiting.map(|waiting| match waiting {
                Waiting::Codes(codes) => Waits {
                    codes,
                    things: None,
                },
                Waiting::File { things, codes, .. } => Waits {
                    codes,
                    things: Some(things),
                },
            }),
            shared: view.shared.as_ref().map(|shared| Shared {
                network: &shared.network,
                password: shared.password.as_deref().map(String::as_str),
                code: shared.code.as_ref().map(squares).unwrap_or_default(),
                message: &shared.message,
            }),
            loose: view.loose.iter().map(Passkey::new).collect(),
            works_here: view.works.0,
            works_everywhere: view.works.1,
            just_made: view.just_made,
            same: &view.same,
            joining: view.joining.as_ref().map(|joining| Joining {
                other: joining.other,
                lines: words(&joining.lines),
            }),
            website: match effect {
                Effect::Website(website) => Told::new(website),
                _ => Told::Nothing,
            },
        }
    }
}

struct Length(usize);

impl Write for Length {
    fn write(&mut self, part: &[u8]) -> io::Result<usize> {
        self.0 += part.len();
        Ok(part.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Memory of the right size at once: a buffer that grows leaves copies behind,
/// and this one can hold a password.
fn written(answer: &Answer) -> serde_json::Result<Zeroizing<Vec<u8>>> {
    let mut length = Length(0);
    serde_json::to_writer(&mut length, answer)?;
    let mut out = Zeroizing::new(Vec::with_capacity(length.0));
    serde_json::to_writer(&mut *out, answer)?;
    Ok(out)
}

/// Do what a message says. One that nobody understands changes nothing, and its
/// text is not repeated: it could hold a secret.
pub fn answer(vault: &mut Vault, message: &[u8]) -> Result<Zeroizing<Vec<u8>>, &'static str> {
    let message: Message =
        serde_json::from_slice(message).map_err(|_| "Vault did not understand its own app.")?;
    answered(vault, message.into())
}

/// Look into the export of another password manager. It is no message, so that
/// the file never has to be in the memory of Java, which nobody can clear.
pub fn look_into(
    vault: &mut Vault,
    file: impl Read + Send + 'static,
) -> Result<Zeroizing<Vec<u8>>, &'static str> {
    answered(vault, Ask::LookInto(Box::new(file)))
}

fn answered(vault: &mut Vault, ask: Ask) -> Result<Zeroizing<Vec<u8>>, &'static str> {
    let effect = vault.handle(ask);
    let answer = Answer::new(vault.view(), &effect);
    written(&answer).map_err(|_| "Vault could not answer its own app.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_written_without_a_second_copy() {
        let view = View {
            password: Some(String::from("made-up").into()),
            ..View::default()
        };
        let effect = Effect::None;
        let out = written(&Answer::new(&view, &effect)).unwrap();
        assert_eq!(out.len(), out.capacity());
    }
}
