// SPDX-License-Identifier: GPL-3.0-only
//! The passwords of an open vault.

use super::looks::{SOON, weak};
use super::words::{bad, good, own_problem, plain, problem};
use super::{Effect, Page, Part, Picked, Row, Secret, Sure, Vault};
use crate::places::Places;
use crate::when;
use goreecloud_vault_catalog::RecordKind;
use goreecloud_vault_chamber::contents::ItemId;
use goreecloud_vault_passwords::{Entry, Field, Kinds, Own, Unreadable, generate};
use goreecloud_vault_records::kinds::Kind;
use goreecloud_vault_records::places::Place;
use std::collections::{BTreeMap, BTreeSet};
use zeroize::Zeroizing;

/// What somebody looks for. `kind:card`, `folder:home` and `is:weak` stand for
/// what they say, and everything else is looked for in the text. Never in a
/// secret.
struct Wanted {
    words: Vec<String>,
    kinds: Vec<String>,
    /// The folders that fit each `folder:`.
    folders: Vec<Vec<u32>>,
    is: Vec<fn(&Row) -> bool>,
}

impl Wanted {
    fn new(query: &str, folders: &[(u32, String)]) -> Self {
        let mut wanted = Self {
            words: Vec::new(),
            kinds: Vec::new(),
            folders: Vec::new(),
            is: Vec::new(),
        };
        for word in query.to_lowercase().split_whitespace() {
            match word.split_once(':') {
                Some(("kind", kind)) => wanted.kinds.push(match kind {
                    // What the apps call a password.
                    "login" | "logins" => "password".into(),
                    kind => kind.into(),
                }),
                Some(("folder", start)) => {
                    let fits = |name: &str| name.to_lowercase().starts_with(start);
                    let found = folders.iter().filter(|(_, name)| fits(name));
                    wanted.folders.push(found.map(|(id, _)| *id).collect());
                }
                Some(("is", "weak")) => wanted.is.push(|row| row.weak),
                Some(("is", "twice")) => wanted.is.push(|row| row.twice),
                Some(("is", "soon")) => wanted.is.push(|row| row.soon),
                Some(("is", "favorite")) => wanted.is.push(|row| row.favorite),
                _ => wanted.words.push(word.into()),
            }
        }
        wanted
    }

    fn fits(&self, row: &Row, site: &str) -> bool {
        let text = [&row.name, &row.user, site].map(str::to_lowercase);
        let word = row.kind.map_or("", |kind| kind.facts().word);
        let known = row.kind.is_some() || self.words.is_empty();
        known
            && self
                .words
                .iter()
                .all(|w| text.iter().any(|t| t.contains(w)))
            && self.kinds.iter().all(|kind| word.starts_with(&**kind))
            && self
                .folders
                .iter()
                .all(|any| any.iter().any(|id| row.folders.contains(id)))
            && self.is.iter().all(|is| is(row))
    }
}

/// What the apps call a field that a person added to a login: its place.
const OWN: &str = "own-";

fn own_parts(entry: &Entry) -> Vec<Part> {
    let part = |(at, own): (usize, &Own)| Part {
        label: format!("{OWN}{at}"),
        name: own.name.clone(),
        text: (!own.covered).then(|| own.text.to_string()),
        ending: None,
    };
    entry.own().iter().enumerate().map(part).collect()
}

impl Vault {
    pub(super) fn leave_page(&mut self) {
        self.view.password = None;
        self.view.part = None;
        self.view.fresh = None;
        self.view.made = None;
        self.view.form_kind = None;
        self.view.blanks.clear();
        self.view.own.clear();
        self.view.found = None;
        self.view.moved = None;
        self.view.moved_codes = 0;
        self.view.waiting = None;
        self.view.shared = None;
        self.moving = None;
        self.leave_code();
        self.view.editing = false;
        self.view.page = Page::Passwords;
    }

    pub(super) fn number(&mut self, item: ItemId) -> u32 {
        let known = self.numbers.iter().position(|&known| known == item);
        let at = known.unwrap_or_else(|| {
            self.numbers.push(item);
            self.numbers.len() - 1
        });
        u32::try_from(at).expect("a chamber holds fewer items")
    }

    /// The first value, in an order that does not depend on the device. This
    /// preview has one device, so there is never a second one.
    pub(super) fn read(&self, item: ItemId) -> Result<Entry, Unreadable> {
        let live = self.live.iter();
        let values = live.flat_map(|live| live.contents().values(item));
        let value = values.min_by(|a, b| a.payload.cmp(&b.payload));
        let value = value.filter(|value| value.kind == RecordKind::Password);
        Entry::from_bytes(&value.ok_or(Unreadable::Damaged)?.payload)
    }

    pub(super) fn picked_item(&self) -> Option<ItemId> {
        let (id, _) = self.view.picked.as_ref()?;
        self.numbers.get(*id as usize).copied()
    }

    fn picked_entry(&self) -> Option<Entry> {
        self.read(self.picked_item()?).ok()
    }

    /// A field that a person added to the picked login.
    pub(super) fn picked_own(&self, label: &str) -> Option<Own> {
        let at: usize = label.strip_prefix(OWN)?.parse().ok()?;
        self.picked_entry()?.own().get(at).cloned()
    }

    /// Everything that is on a list, and what a person should know about it.
    pub(super) fn list(&mut self) {
        let live = self.live.iter();
        let items: Vec<_> = live.flat_map(|live| live.contents().items()).collect();
        let now = (self.clock)();
        let contents = self.live.as_ref().map(|live| live.contents());
        self.places = contents.map(Places::read).unwrap_or_default();
        let keys = self.places.keys().map(|(_, (_, id))| id.clone());
        self.usable = keys.chain(self.this.keys.iter().cloned()).collect();
        let folders: Vec<_> = self.places.all(Place::Folder);
        let folders: Vec<_> = folders
            .iter()
            .map(|(id, n)| (*id, (*n).to_owned()))
            .collect();
        self.view.folders = folders
            .into_iter()
            .map(|(id, name)| (self.number(id), name))
            .collect();
        let mut passwords = Vec::<(Secret, u32)>::new();
        let mut days = BTreeMap::new();
        let (mut rows, mut hidden) = (Vec::new(), Vec::new());
        for item in items {
            if self.places.is_place(item) {
                continue;
            }
            let is_hidden = self.places.is_in(item, Place::Hidden);
            let id = self.number(item);
            let folders: Vec<_> = self.places.of(item, Place::Folder).collect();
            let mut row = Row {
                id,
                favorite: self.places.is_in(item, Place::Favorites),
                folders: folders.into_iter().map(|id| self.number(id)).collect(),
                ..Row::default()
            };
            match (self.read(item), self.record(item)) {
                (Ok(entry), _) => {
                    row.kind = Some(Kind::Password);
                    row.name = entry.get(Field::Name).into();
                    row.user = entry.get(Field::User).into();
                    row.changed_at = entry.changed;
                    let password = entry.get(Field::Password);
                    row.weak = !password.is_empty() && weak(password);
                    row.passkeys = self.passkeys_of(item);
                    row.code = self.places.is_in(item, Place::Codes);
                    if !is_hidden && !password.is_empty() {
                        passwords.push((password.to_owned().into(), id));
                    }
                }
                (Err(_), Some((kind, record))) => {
                    row.kind = Some(kind);
                    row.name = record.name().into();
                    row.user = Self::tells(kind, &record, now);
                    row.changed_at = record.changed;
                    if let Some(left) = Self::runs_out(&record, now) {
                        row.soon = left.0 <= SOON;
                        days.insert(id, left);
                    }
                }
                (Err(why), None) => {
                    row.name = "Cannot be shown".into();
                    row.user = match why {
                        Unreadable::Newer => "Made by a newer version of Vault".into(),
                        Unreadable::Damaged => "Not a password, or damaged".into(),
                    };
                }
            }
            if row.kind.is_some() {
                row.changed = when::day(row.changed_at, now);
            }
            match is_hidden {
                true => hidden.push(row),
                false => rows.push(row),
            }
        }
        passwords.sort_by(|(a, _), (b, _)| a.as_str().cmp(b.as_str()));
        let same = passwords.chunk_by(|(a, _), (b, _)| a == b);
        let same = same.filter(|same| same.len() > 1).flatten();
        let twice: BTreeSet<_> = same.map(|(_, id)| *id).collect();
        drop(passwords);
        for row in &mut rows {
            row.twice = twice.contains(&row.id);
        }
        for rows in [&mut rows, &mut hidden] {
            rows.sort_by_cached_key(|row| (row.name.to_lowercase(), row.id));
        }
        self.view.total = rows.len();
        self.view.rows = rows;
        self.look_around(&days);
        let wanted = Wanted::new(&self.query, &self.view.folders);
        let sites = std::mem::take(&mut self.view.rows).into_iter();
        let sites = sites.map(|row| (self.site(row.id), row));
        let found = sites.filter(|(site, row)| wanted.fits(row, site));
        self.view.rows = found.map(|(_, row)| row).collect();
        self.view.hidden = self.revealed.then_some(hidden);
        self.gather();
        let picked = self.view.picked.as_ref().map(|(id, _)| *id);
        let shown = self
            .view
            .rows
            .iter()
            .chain(self.view.hidden.iter().flatten());
        let still = picked.filter(|id| shown.clone().any(|row| row.id == *id));
        let id = still.or(self.view.rows.first().map(|row| row.id));
        if id != picked {
            self.view.password = None;
            self.view.part = None;
        }
        self.view.picked = None;
        if let Some(id) = id {
            self.pick(id);
        }
    }

    fn site(&self, id: u32) -> String {
        let entry = self.read(self.numbers[id as usize]);
        entry.map_or_else(|_| String::new(), |entry| entry.get(Field::Site).into())
    }

    pub(super) fn pick_another(&mut self, id: u32) {
        self.view.password = None;
        self.view.part = None;
        self.pick(id);
    }

    pub(super) fn pick(&mut self, id: u32) {
        let hidden = self.view.hidden.iter().flatten();
        let mut rows = self.view.rows.iter().chain(hidden);
        let Some(row) = rows.find(|row| row.id == id) else {
            return;
        };
        let item = self.numbers[id as usize];
        let mut picked = Picked {
            name: row.name.clone(),
            user: row.user.clone(),
            changed: row.changed.clone(),
            kind: row.kind,
            hidden: self.places.is_in(item, Place::Hidden),
            ..Picked::default()
        };
        if let Ok(entry) = self.read(item) {
            picked.site = entry.get(Field::Site).into();
            picked.note = entry.get(Field::Note).into();
            picked.readable = true;
            picked.own = own_parts(&entry);
            picked.has_password = !entry.get(Field::Password).is_empty();
            picked.passkeys = self.passkey_rows(item);
            picked.with = self.belongings(item);
        } else if let Some((kind, record)) = self.record(item) {
            picked.parts = Self::parts(kind, &record);
        }
        self.view.picked = Some((id, picked));
    }

    pub(super) fn show_password(&mut self, show: bool) {
        let entry = self.picked_entry().filter(|_| show);
        let entry = entry.filter(|e| !e.get(Field::Password).is_empty());
        self.view.password = entry.map(|e| e.get(Field::Password).to_owned().into());
    }

    pub(super) fn copy(&mut self, what: &str, text: Secret) -> Effect {
        let after = self.view.clear_after;
        self.view.note = good(format!(
            "{what} copied. Vault clears the clipboard after {after} seconds."
        ));
        Effect::Copy(text, after)
    }

    pub(super) fn copy_password(&mut self) -> Effect {
        match self.picked_entry() {
            Some(entry) if entry.get(Field::Password).is_empty() => {
                self.view.note = plain("This login has no password.");
                Effect::None
            }
            Some(entry) => self.copy("Password", entry.get(Field::Password).to_owned().into()),
            None => Effect::None,
        }
    }

    pub(super) fn copy_user(&mut self) -> Effect {
        let entry = self.picked_entry();
        match entry.filter(|entry| !entry.get(Field::User).is_empty()) {
            Some(entry) => self.copy("User name", entry.get(Field::User).to_owned().into()),
            None => {
                self.view.note = plain("There is no user name to copy.");
                Effect::None
            }
        }
    }

    pub(super) fn copy_site(&mut self) -> Effect {
        let entry = self.picked_entry();
        match entry.filter(|entry| !entry.get(Field::Site).is_empty()) {
            Some(entry) => self.copy("Website", entry.get(Field::Site).to_owned().into()),
            None => {
                self.view.note = plain("There is no website to copy.");
                Effect::None
            }
        }
    }

    pub(super) fn edit(&mut self, existing: bool) {
        let entry = self.picked_entry().filter(|_| existing);
        if existing && entry.is_none() {
            // Something else that this version can read has a form of its own.
            let record = self.picked_item().and_then(|item| self.record(item));
            if let Some((kind, record)) = record {
                self.form(kind, Some(&record));
            }
            return;
        }
        self.leave_page();
        self.view.page = Page::Edit;
        self.view.editing = existing;
        self.view.form += 1;
        match entry {
            Some(entry) => {
                self.view.fresh = Some(entry.get(Field::Password).to_owned().into());
                self.view.own = entry.own().to_vec();
            }
            None => self.make(20, Kinds::ALL),
        }
    }

    pub(super) fn make(&mut self, length: usize, kinds: Kinds) {
        if !kinds.any() {
            self.view.note = bad("A password needs at least one kind of character.");
            return;
        }
        match generate(length, kinds) {
            Ok(made) => self.view.fresh = Some(made),
            Err(_) => {
                self.view.note = bad("There is no randomness to be had now. No password was made.");
            }
        }
    }

    pub(super) fn save(&mut self, [name, user, site, note]: &[String; 4], own: Option<Vec<Own>>) {
        let Some(fresh) = &self.view.fresh else {
            return;
        };
        let [name, user, site] = [name, user, site].map(|text| text.trim());
        let parts = [name, user, site, note.trim_end(), fresh];
        // A login that has passkeys only can stay that way.
        let old = self.picked_entry().filter(|_| self.view.editing);
        let none = old
            .as_ref()
            .is_some_and(|old| old.get(Field::Password).is_empty());
        let make = match none {
            true => Entry::account,
            false => Entry::new,
        };
        let entry = match make(parts, (self.clock)()) {
            Ok(entry) => entry,
            Err(why) => {
                self.view.note = bad(problem(why));
                return;
            }
        };
        let kept = || old.map(|old| old.own().to_vec()).unwrap_or_default();
        let mut own = own.unwrap_or_else(kept);
        for own in &mut own {
            own.name = own.name.trim().into();
        }
        let names: Vec<_> = own.iter().map(|own| own.name.clone()).collect();
        let entry = match entry.with_own(own) {
            Ok(entry) => entry,
            Err(why) => {
                self.view.note = bad(own_problem(why, &names));
                return;
            }
        };
        if self.store(RecordKind::Password, entry.to_bytes()) {
            self.view.note = good("Saved.");
            self.warn();
        }
    }

    /// Write what the form was for, and show it.
    pub(super) fn store(&mut self, kind: RecordKind, bytes: Zeroizing<Vec<u8>>) -> bool {
        let picked = self.view.picked.as_ref().filter(|_| self.view.editing);
        let old = picked.and_then(|(id, _)| self.numbers.get(*id as usize).copied());
        let Some(live) = &mut self.live else {
            return false;
        };
        let saved = live.change(|draft| match old {
            Some(item) => draft.replace_payload(item, bytes).map(|()| item),
            None => draft.add_record(kind, bytes),
        });
        match saved {
            Ok(item) => {
                self.backed_up = false;
                self.leave_page();
                self.query.clear(); // or the new entry might not be on the list
                self.list();
                let id = self.number(item);
                self.pick(id);
                true
            }
            Err(error) => {
                self.failed(error);
                false
            }
        }
    }

    pub(super) fn remove_picked(&mut self, sure: Option<Sure>) {
        let Some((id, picked)) = &self.view.picked else {
            return;
        };
        if sure == Some(Sure::Remove(*id)) {
            self.remove();
            return;
        }
        let kept = match picked.passkeys.len() {
            0 => "",
            1 => " Its passkey stays in the vault.",
            _ => " Its passkeys stay in the vault.",
        };
        let text = format!(
            "{} will be gone for good.{kept} Press Remove once more to agree.",
            picked.name
        );
        self.sure = Some(Sure::Remove(*id));
        self.view.note = bad(text);
    }

    fn remove(&mut self) {
        let (Some(item), Some(live)) = (self.picked_item(), &mut self.live) else {
            return;
        };
        match live.change(|draft| draft.retire_record(item)) {
            Ok(()) => {
                self.backed_up = false;
                self.view.password = None;
                self.view.part = None;
                self.list();
                self.view.note = good("Removed.");
                self.warn();
            }
            Err(error) => self.failed(error),
        }
    }

    /// Tell a person in time that the counter wears out.
    pub(super) fn warn(&mut self) {
        let wear = self.live.as_ref().map(|live| live.wear());
        if let Some(Ok(Some(wear))) = wear
            && wear.warn
        {
            let left = match wear.left {
                1 => "1 more change".into(),
                left => format!("{left} more changes"),
            };
            let text = format!("{} The counter allows only {left}.", self.view.note.text);
            self.view.note.text = text.trim_start().into();
        }
    }
}
