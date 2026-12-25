// SPDX-License-Identifier: GPL-3.0-only
//! The messages, and the answer to each of them.

use goreecloud_vault_app::vault::{
    Ask, Blank, Capture, Effect, Finger, Line, LookAt, Page, PasskeyAsk, PasskeyRow, Place, Recipe,
    Row, Secret, Setting, Tone, Vault, View,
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
    BackUp {},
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

fn kind<'a, D: Deserializer<'a>>(from: D) -> Result<Kind, D::Error> {
    let word = String::deserialize(from)?;
    Kind::of_word(&word).ok_or_else(|| D::Error::custom("no such kind"))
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
            } => Self::Save([name, user, site, note]),
            Message::Remove {} => Self::Remove,
            Message::PasskeyName { id, name } => Self::Passkey(PasskeyAsk::Rename(id, name)),
            Message::PasskeyDevice { id, name } => Self::Passkey(PasskeyAsk::Device(id, name)),
            Message::PasskeyAside { id, on } => Self::Passkey(PasskeyAsk::Aside(id, on)),
            Message::PasskeyRemove { id } => Self::Passkey(PasskeyAsk::Remove(id)),
            Message::PasskeyMove { id, login } => Self::Passkey(PasskeyAsk::Move(id, login)),
            Message::SecurityKey { name } => Self::Passkey(PasskeyAsk::SecurityKey(name)),
            Message::Belongs { id, on } => Self::Passkey(PasskeyAsk::Belongs(id, on)),
            Message::Join { id } => Self::Passkey(PasskeyAsk::Join(id)),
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
            Message::BackUp {} => Self::BackUp,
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
        }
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
    kinds: Vec<Many<'a>>,
    notes: Vec<Words<'a>>,
    folders: &'a [String],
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
    /// Android must not let anything take a picture of what is shown.
    private: bool,
    /// Put this on the clipboard, and take it away again.
    copy: Option<Copied<'a>>,
    finger: &'a str,
    /// What Android sealed. It is told only while a fingerprint may open the vault.
    sealed: Option<&'a [u8]>,
    /// Seal this so that only a finger gets it back.
    seal: Option<&'a [u8]>,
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
    found: Option<Found<'a>>,
    moved: Option<usize>,
    /// Passkeys whose login is gone.
    loose: Vec<Passkey<'a>>,
    /// Logins that look like one account.
    same: &'a [Vec<u32>],
    joining: Option<Joining<'a>>,
}

impl<'a> Answer<'a> {
    fn new(view: &'a View, effect: &'a Effect) -> Self {
        let words = |lines: &'a [Line]| {
            let words = lines.iter().map(|line| Words {
                title: &line.title,
                text: &line.text,
            });
            words.collect()
        };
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
            parts: picked
                .parts
                .iter()
                .map(|part| Part {
                    label: &part.label,
                    name: &part.name,
                    text: part.text.as_deref(),
                    ending: part.ending.as_deref(),
                })
                .collect(),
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
            private: view.covered_when_left(),
            copy: match effect {
                Effect::Copy(text, seconds) => Some(Copied {
                    text,
                    seconds: *seconds,
                }),
                Effect::None | Effect::Seal(_) => None,
            },
            finger: match view.finger {
                Finger::Off => "off",
                Finger::PassphraseFirst => "passphrase-first",
                Finger::Ready(_) => "ready",
            },
            sealed: match &view.finger {
                Finger::Ready(sealed) => Some(sealed),
                Finger::Off | Finger::PassphraseFirst => None,
            },
            seal: match effect {
                Effect::Seal(secret) => Some(secret.as_bytes()),
                Effect::None | Effect::Copy(..) => None,
            },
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
            found: view.found.as_ref().map(|found| Found {
                from: &found.from,
                all: found.all,
                new: found.new,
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
            loose: view.loose.iter().map(Passkey::new).collect(),
            same: &view.same,
            joining: view.joining.as_ref().map(|joining| Joining {
                other: joining.other,
                lines: words(&joining.lines),
            }),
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
