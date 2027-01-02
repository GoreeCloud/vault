// SPDX-License-Identifier: GPL-3.0-only
//! One open vault: finding, reading, adding, changing and removing items.

use crate::Done;
use goreecloud_vault_app::folder::{Counter, Folder};
use goreecloud_vault_app::moving::Moving;
use goreecloud_vault_app::places::Places;
use goreecloud_vault_app::vault::{Clock, Secret, explain};
use goreecloud_vault_catalog::ChamberId;
use goreecloud_vault_chamber::contents::{EditError, ItemId, Named};
use goreecloud_vault_chamber::live::{LiveChamber, LiveError};
use goreecloud_vault_chamber::roster::DeviceName;
use goreecloud_vault_chamber::store::StoreError;
use goreecloud_vault_chamber::unlock::{Passphrase, Unlock};
use goreecloud_vault_passwords::{Entry, Field as Part, Own, OwnProblem, Problem as EntryProblem};
pub use goreecloud_vault_records::kinds::Kind;
use goreecloud_vault_records::kinds::{Doubt, Form, KIND, doubt, ending};
use goreecloud_vault_records::places::{PLACE, Place};
use goreecloud_vault_records::{Field, Problem, Record, is_label, label_of};

use serde::{Deserialize, Serialize};
use std::path::Path;
use zeroize::Zeroizing;

/// Labels with this at the start belong to Vault itself.
pub const RESERVED: &str = "vault-";
/// Holds what an assistant may do with an item of this vault. See `action`.
pub const ACTION: &str = "vault-action";

/// A kind in a message is its word.
pub mod word {
    use super::Kind;
    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(kind: &Kind, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(kind.facts().word)
    }

    pub fn deserialize<'a, D: Deserializer<'a>>(from: D) -> Result<Kind, D::Error> {
        let word = String::deserialize(from)?;
        Kind::of_word(&word).ok_or_else(|| D::Error::custom("no such kind"))
    }
}

/// What may be known about a field without seeing a secret.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Seen {
    pub label: String,
    /// `None` for a secret.
    pub text: Option<String>,
    /// The last characters of a long number, to tell two of them apart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ending: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Item {
    /// What a person and a project call it. `None` if it has only a title.
    pub name: Option<String>,
    pub title: String,
    #[serde(with = "word")]
    pub kind: Kind,
    pub fields: Vec<Seen>,
    pub changed: u64,
}

struct Read {
    kind: Kind,
    title: String,
    fields: Vec<Field>,
    /// The fields that a person added to a login, as the app calls them. Here
    /// each has a label too.
    own: Vec<Called>,
    changed: u64,
}

/// A field that a person added to a login and named.
struct Called {
    label: String,
    name: String,
    covered: bool,
}

/// What a login has here besides its title.
const LOGIN: [&str; 4] = ["login", "site", "note", "password"];

/// A label for each field that a person named, in the same order. Two of them
/// never get the same one, and none gets that of another field of a login.
fn labels(own: &[Own]) -> Vec<Called> {
    let mut all: Vec<Called> = Vec::new();
    for own in own {
        let wanted = label_of(&own.name).unwrap_or_else(|| "field".into());
        let taken = |label: &str| {
            LOGIN.contains(&label)
                || label.starts_with(RESERVED)
                || all.iter().any(|one| one.label == label)
        };
        let others = (2..).map(|number| format!("{wanted}-{number}"));
        let mut labels = std::iter::once(wanted.clone()).chain(others);
        all.push(Called {
            label: labels
                .find(|label| !taken(label))
                .unwrap_or_else(|| wanted.clone()),
            name: own.name.clone(),
            covered: own.covered,
        });
    }
    all
}

pub struct Store {
    live: LiveChamber<Counter>,
    folder: Folder,
    user: String,
    clock: Clock,
}

pub fn chamber() -> ChamberId {
    ChamberId::new(1).expect("one is a number")
}

fn failed(error: LiveError) -> String {
    match error {
        LiveError::Edit(EditError::NameUsed) => {
            "That name was used before. A name is never given twice, so that a project cannot get another secret than it meant. Choose a new one.".into()
        }
        error => explain(error).into(),
    }
}

fn record(problem: Problem) -> String {
    match problem {
        Problem::NoName => "It needs a title.".into(),
        Problem::BadName => "The title is too long, or has a character that nobody can see.".into(),
        Problem::BadLabel => {
            "The name of a field has small letters, digits and single dashes, such as user-name."
                .into()
        }
        Problem::Twice(label) => format!("There are two fields called {label}."),
        Problem::Hidden(label) => {
            format!("The field {label} has a character that nobody can see.")
        }
        Problem::TooMuch => "That is more than one item can hold.".into(),
    }
}

fn entry(problem: EntryProblem) -> String {
    let (what, part) = match problem {
        EntryProblem::Missing(part) => ("is missing", part),
        EntryProblem::TooLong(part) => ("is too long", part),
        EntryProblem::Hidden(part) => ("has a character that nobody can see", part),
    };
    let part = match part {
        Part::Name => "title",
        Part::User => "login",
        Part::Site => "site",
        Part::Note => "note",
        Part::Password => "password",
    };
    format!("The {part} {what}.")
}

/// How the app calls a field that got its label here: `student-number` is
/// "Student number" there.
fn spoken(label: &str) -> String {
    let mut name = label.replace('-', " ");
    name[..1].make_ascii_uppercase();
    name
}

pub fn field(label: &str, text: &str, secret: bool) -> Field {
    Field {
        label: label.into(),
        text: Secret::new(text.to_owned()),
        secret,
    }
}

impl Store {
    pub fn open(path: &Path, user: &str, phrase: &str, clock: Clock) -> Done<Self> {
        // Looking must not make a vault.
        if path.symlink_metadata().is_err() {
            return Err(match user {
                crate::users::ME => "You have no vault yet. Start with: gc-vault setup".into(),
                user => format!("There is no user called {user}."),
            });
        }
        let folder = Folder::open(path)?;
        if !folder.used() {
            return Err("This vault was not set up to the end. Start with: gc-vault setup".into());
        }
        let wrong = || "That passphrase does not open the vault.".to_owned();
        let phrase = Passphrase::new(phrase).map_err(|_| wrong())?;
        let unlock = Unlock::Passphrase(&phrase);
        let live = LiveChamber::open(&folder.chamber(), &unlock, folder.counter(), chamber());
        let mut live = live.map_err(|error| match error {
            LiveError::Store(StoreError::Unreadable) => wrong(),
            LiveError::Store(StoreError::Stale | StoreError::Unanchored) => {
                "This is not your latest save. An old file may have been put back. The Vault app shows the copies, and lets you choose one.".into()
            }
            error => failed(error),
        })?;
        let name = DeviceName::new("This computer").expect("a fixed name");
        let time = clock.clone();
        live.identify(name, Box::new(move || time()));
        Ok(Self {
            live,
            folder,
            user: user.into(),
            clock,
        })
    }

    pub fn folder(&self) -> &Folder {
        &self.folder
    }

    /// As slow as opening the vault.
    pub fn opens_with(&self, phrase: &str) -> bool {
        let phrase = Passphrase::new(phrase).ok();
        phrase.is_some_and(|phrase| self.live.opens_with(&phrase).unwrap_or(false))
    }

    fn full(&self, name: &str) -> String {
        format!("vault://{}/{name}", self.user)
    }

    fn read(&self, item: ItemId) -> Option<Read> {
        // This preview has one device, so there is never a second value.
        let values = self.live.contents().values(item);
        let value = values.min_by(|a, b| a.payload.cmp(&b.payload))?;
        if value.kind == Kind::Password.stored() {
            let entry = Entry::from_bytes(&value.payload).ok()?;
            let parts = [
                ("login", Part::User, false),
                ("site", Part::Site, false),
                ("note", Part::Note, true),
                ("password", Part::Password, true),
            ];
            let mut fields: Vec<_> = parts
                .map(|(label, part, secret)| field(label, entry.get(part), secret))
                .into();
            let own = labels(entry.own());
            // The app never said that programs and assistants may see one that is not
            // covered there. So each of them is a secret here.
            let more = own.iter().zip(entry.own());
            fields.extend(more.map(|(named, own)| field(&named.label, &own.text, true)));
            return Some(Read {
                kind: Kind::Password,
                title: entry.get(Part::Name).into(),
                fields,
                own,
                changed: entry.changed,
            });
        }
        let record = Record::from_bytes(&value.payload).ok()?;
        let mut fields = record.fields().to_vec();
        let mark = fields.iter().find(|field| field.label == KIND);
        let kind = Kind::of(value.kind, mark.map(|field| &**field.text))?;
        // One that this version does not know stays, so that it is not lost.
        if kind.marked().is_some() {
            fields.retain(|field| field.label != KIND);
        }
        Some(Read {
            kind,
            title: record.name().into(),
            fields,
            own: Vec::new(),
            changed: record.changed,
        })
    }

    fn write(&self, read: &Read) -> Done<Zeroizing<Vec<u8>>> {
        let now = (self.clock)();
        if read.kind != Kind::Password {
            let mut fields = read.fields.clone();
            for field in &mut fields {
                let part = read.kind.part(&field.label);
                field.secret |= part.is_some_and(|part| part.secret);
            }
            fields.extend(read.kind.marked().map(|word| field(KIND, word, false)));
            let record = Record::new(&read.title, fields, now).map_err(record)?;
            return Ok(record.to_bytes());
        }
        let get = |label| {
            let found = read.fields.iter().find(|field| field.label == label);
            found.map_or("", |field| &**field.text)
        };
        let parts = [
            &*read.title,
            get("login"),
            get("site"),
            get("note"),
            get("password"),
        ];
        let made = Entry::new(parts, now).map_err(entry)?;
        let more = read.fields.iter().filter(|f| !LOGIN.contains(&&*f.label));
        let more = more.map(|field| {
            let named = read.own.iter().find(|own| own.label == field.label);
            Own {
                name: named.map_or_else(|| spoken(&field.label), |own| own.name.clone()),
                text: field.text.clone(),
                covered: named.map_or(field.secret, |own| own.covered),
            }
        });
        let made = made.with_own(more.collect()).map_err(|why| match why {
            OwnProblem::Hidden(_) => "A field has a character that nobody can see.",
            OwnProblem::Twice(_) => "The app would show two fields with the same name.",
            _ => "That is more than one password can hold.",
        })?;
        Ok(made.to_bytes())
    }

    /// By title.
    pub(crate) fn everything(&self) -> Vec<Item> {
        self.described(|_| true)
    }

    /// Whether a person hid this in the app.
    pub(crate) fn is_hidden(&self, name: &str) -> bool {
        let places = Places::read(self.live.contents());
        self.find(name)
            .is_ok_and(|id| places.is_in(id, Place::Hidden))
    }

    fn described(&self, wanted: impl Fn(&ItemId) -> bool) -> Vec<Item> {
        let ids = self.live.contents().items().filter(wanted);
        let mut items: Vec<_> = ids
            .filter_map(|id| Some(self.describe(id, self.read(id)?)))
            .collect();
        items.sort_by_cached_key(|item| (item.title.to_lowercase(), item.name.clone()));
        items
    }

    /// Without those that belong to Vault itself, and without hidden ones.
    pub fn items(&self) -> Vec<Item> {
        let places = Places::read(self.live.contents());
        let seen = |id: &ItemId| !places.is_place(*id) && !places.is_in(*id, Place::Hidden);
        let mut items = self.described(seen);
        items.retain(|item| item.fields.iter().all(|field| field.label != ACTION));
        items
    }

    fn describe(&self, id: ItemId, read: Read) -> Item {
        let start = self.full("");
        let mut names = self.live.contents().names();
        let name = names.find_map(|(name, now)| {
            let mine = now == Named::Item(id);
            name.strip_prefix(&start).filter(|_| mine)
        });
        let ends = |field: &Field| {
            let part = read.kind.part(&field.label);
            part.filter(|part| part.ending && field.secret)
                .and_then(|_| ending(&field.text))
        };
        let seen = |field: &Field| Seen {
            label: field.label.clone(),
            text: (!field.secret).then(|| field.text.to_string()),
            ending: ends(field),
        };
        Item {
            name: name.map(str::to_owned),
            title: read.title,
            kind: read.kind,
            fields: read.fields.iter().map(seen).collect(),
            changed: read.changed,
        }
    }

    fn find(&self, name: &str) -> Done<ItemId> {
        let contents = self.live.contents();
        if is_label(name) {
            match contents.named(&self.full(name)) {
                Named::Item(item) => return Ok(item),
                Named::Retired => return Err(format!("{name} was removed.")),
                Named::Disputed => return Err(format!("{name} stands for two items.")),
                Named::Unknown => {}
            }
        }
        // Those that the app made have a title only. A folder and the card of a
        // passkey are changed in the app, where a person sees what is in them.
        let places = Places::read(contents);
        let same = |id: &ItemId| {
            !places.is_place(*id) && self.read(*id).is_some_and(|read| read.title == name)
        };
        let mut found = contents.items().filter(same);
        match (found.next(), found.next()) {
            (Some(item), None) => Ok(item),
            (Some(_), Some(_)) => Err(format!(
                "Several items have the title {name}. Give one of them a name in the app's list first."
            )),
            _ => Err(format!("There is nothing called {name}.")),
        }
    }

    fn present(&self, name: &str) -> Done<(ItemId, Read)> {
        let id = self.find(name)?;
        let read = self.read(id).ok_or(format!(
            "{name} was made by a newer version of Vault, or is damaged."
        ))?;
        Ok((id, read))
    }

    /// As `present`, but not for what belongs to Vault itself.
    fn usual(&self, name: &str) -> Done<(ItemId, Read)> {
        let (id, read) = self.present(name)?;
        let has = |label| read.fields.iter().any(|field| field.label == label);
        if has(PLACE) {
            return Err(format!(
                "{name} is a folder or a list. The app changes those."
            ));
        }
        match has(ACTION) {
            true => Err(format!("{name} is an action. See: gc-vault action list")),
            false => Ok((id, read)),
        }
    }

    pub fn look(&self, name: &str) -> Done<Item> {
        let (id, read) = self.usual(name)?;
        Ok(self.describe(id, read))
    }

    /// The text of a field, secret or not. Without a label, the one that the
    /// item is for.
    pub fn get(&self, name: &str, label: Option<&str>) -> Done<Secret> {
        let (_, read) = self.usual(name)?;
        let mut secrets = read.fields.iter().filter(|field| field.secret);
        let only = match (secrets.next(), secrets.next()) {
            (Some(field), None) => Some(&*field.label),
            _ => None,
        };
        let label = label.or(read.kind.facts().main).or(only).ok_or(format!(
            "Say which field of {name} you mean, such as {name}.password"
        ))?;
        let found = read.fields.iter().find(|field| field.label == label);
        let found = found.ok_or(format!("{name} has no field called {label}."))?;
        Ok(found.text.clone())
    }

    fn allowed(fields: &[Field]) -> Done<()> {
        match fields.iter().any(|f| f.label.starts_with(RESERVED)) {
            true => Err(format!("Names that begin with {RESERVED} belong to Vault.")),
            false => Ok(()),
        }
    }

    pub fn add(&mut self, kind: Kind, name: &str, title: &str, fields: Vec<Field>) -> Done<()> {
        Self::allowed(&fields)?;
        self.put(kind, name, title, fields)
    }

    /// Also for what belongs to Vault itself.
    pub(crate) fn put(
        &mut self,
        kind: Kind,
        name: &str,
        title: &str,
        fields: Vec<Field>,
    ) -> Done<()> {
        if !is_label(name) {
            return Err(
                "A name has small letters, digits and single dashes, such as home-router. A title can have anything."
                    .into(),
            );
        }
        let full = self.full(name);
        // Until now this title found that item, and a project may count on it.
        let new = self.live.contents().named(&full) == Named::Unknown;
        if new && self.everything().iter().any(|item| item.title == name) {
            return Err(format!(
                "Another item has the title {name}. Choose a new name, or give that item the name first with: gc-vault name"
            ));
        }
        let read = Read {
            kind,
            title: title.into(),
            fields,
            own: Vec::new(),
            changed: 0,
        };
        let bytes = self.write(&read)?;
        let made = self.live.change(|draft| {
            let id = draft.add_record(kind.stored(), bytes)?;
            draft.add_reference(&full, id)
        });
        made.map_err(failed)
    }

    /// What looks like a typing mistake in this item, in words.
    pub fn doubts(&self, name: &str) -> Vec<String> {
        let Ok((_, read)) = self.usual(name) else {
            return Vec::new();
        };
        let doubtful = |field: &Field| {
            let part = read.kind.part(&field.label)?;
            let why = match doubt(read.kind, &field.label, &field.text)? {
                Doubt::Number => "has a digit that is wrong, missing or too many",
                Doubt::Date if part.form == Form::Month => "is not a month like 2026-12",
                Doubt::Date => "is not a day like 2026-12-24",
                Doubt::WifiPassword => {
                    "is not one that a network accepts: 8 to 63 letters without accents, digits and symbols"
                }
            };
            Some(format!(
                "Look again: {} {why}. It is saved as you typed it.",
                field.label
            ))
        };
        read.fields.iter().filter_map(doubtful).collect()
    }

    fn change(&mut self, name: &str, edit: impl FnOnce(&mut Read) -> Done<()>) -> Done<()> {
        let (id, mut read) = self.usual(name)?;
        edit(&mut read)?;
        let bytes = self.write(&read)?;
        let changed = self.live.change(|draft| draft.replace_payload(id, bytes));
        changed.map_err(failed)
    }

    /// Give a field another text, or add it. `None` removes it.
    pub fn set(&mut self, name: &str, label: &str, new: Option<Field>) -> Done<()> {
        Self::allowed(new.as_slice())?;
        self.change(name, |read| {
            let at = read.fields.iter().position(|field| field.label == label);
            match (at, new) {
                (Some(at), Some(new)) => {
                    // It stays a secret, whatever is said now.
                    let secret = read.fields[at].secret || new.secret;
                    read.fields[at] = Field { secret, ..new };
                }
                (None, Some(new)) => read.fields.push(new),
                (Some(at), None) => drop(read.fields.remove(at)),
                (None, None) => return Err(format!("{name} has no field called {label}.")),
            }
            Ok(())
        })
    }

    pub fn rename(&mut self, name: &str, title: &str) -> Done<()> {
        self.change(name, |read| {
            read.title = title.into();
            Ok(())
        })
    }

    /// A name for an item that the app made. Projects need one.
    pub fn name(&mut self, title: &str, name: &str) -> Done<()> {
        if !is_label(name) {
            return Err("A name has small letters, digits and single dashes.".into());
        }
        let (id, full) = (self.find(title)?, self.full(name));
        let named = self.live.change(|draft| draft.add_reference(&full, id));
        named.map_err(failed)
    }

    /// What another password manager exported. Nothing is stored.
    pub fn look_into(&self, path: &Path) -> Done<Moving> {
        let unread = |error| format!("{} cannot be read: {error}.", path.display());
        // Anything else could keep everybody waiting.
        if !std::fs::metadata(path).map_err(unread)?.is_file() {
            return Err(format!("{} is not a file.", path.display()));
        }
        let file = std::fs::File::open(path).map_err(unread)?;
        let moving = Moving::look(file, self.live.contents(), (self.clock)());
        moving.map_err(|why| why.explain().into())
    }

    /// All of it, or nothing.
    pub fn bring_in(&mut self, moving: &Moving, folders: bool) -> Done<usize> {
        let stored = moving.store(&mut self.live, folders, (self.clock)());
        stored.map_err(failed)
    }

    pub fn remove(&mut self, name: &str) -> Done<()> {
        // One that this version cannot read can still be removed.
        let id = match self.usual(name) {
            Ok((id, _)) => id,
            Err(_) if self.action(name).is_none() => self.find(name)?,
            Err(why) => return Err(why),
        };
        self.retire(id)
    }

    fn retire(&mut self, id: ItemId) -> Done<()> {
        let removed = self.live.change(|draft| draft.retire_record(id));
        removed.map_err(failed)
    }

    /// What an assistant may do under this name, as `keeper` wrote it.
    pub(crate) fn action(&self, name: &str) -> Option<Secret> {
        let (_, read) = self.present(name).ok()?;
        let mut fields = read.fields.into_iter();
        fields.find(|f| f.label == ACTION).map(|field| field.text)
    }

    pub(crate) fn remove_action(&mut self, name: &str) -> Done<()> {
        let id = self.find(name)?;
        self.retire(id)
    }
}
