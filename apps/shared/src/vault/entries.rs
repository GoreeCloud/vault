// SPDX-License-Identifier: GPL-3.0-only
//! The passwords of an open vault.

use super::words::{bad, good, plain, problem};
use super::{Effect, Page, Picked, Row, Secret, Vault};
use crate::when;
use goreecloud_vault_catalog::RecordKind;
use goreecloud_vault_chamber::contents::ItemId;
use goreecloud_vault_passwords::{Entry, Field, Kinds, Unreadable, generate};
use goreecloud_vault_records::Record;

impl Vault {
    pub(super) fn leave_page(&mut self) {
        self.view.password = None;
        self.view.fresh = None;
        self.view.editing = false;
        self.view.page = Page::Passwords;
    }

    fn number(&mut self, item: ItemId) -> u32 {
        let known = self.numbers.iter().position(|&known| known == item);
        let at = known.unwrap_or_else(|| {
            self.numbers.push(item);
            self.numbers.len() - 1
        });
        u32::try_from(at).expect("a chamber holds fewer items")
    }

    /// The first value, in an order that does not depend on the device. This
    /// preview has one device, so there is never a second one.
    fn read(&self, item: ItemId) -> Result<Entry, Unreadable> {
        let live = self.live.iter();
        let values = live.flat_map(|live| live.contents().values(item));
        let value = values.min_by(|a, b| a.payload.cmp(&b.payload));
        let value = value.filter(|value| value.kind == RecordKind::Password);
        Entry::from_bytes(&value.ok_or(Unreadable::Damaged)?.payload)
    }

    /// The title of something that is not a password, and what it is. The apps
    /// cannot show more of it yet. The command line can.
    fn other(&self, item: ItemId) -> Option<(String, &'static str)> {
        let live = self.live.iter();
        let values = live.flat_map(|live| live.contents().values(item));
        let value = values.min_by(|a, b| a.payload.cmp(&b.payload))?;
        let kind = match value.kind {
            RecordKind::SecureNote => "Secure note. The command line shows it",
            RecordKind::SshKey => "SSH key. The command line shows it",
            RecordKind::AccessToken => "Token. The command line shows it",
            RecordKind::CustomRecord => "Made on the command line",
            _ => return None,
        };
        let record = Record::from_bytes(&value.payload).ok()?;
        Some((record.name().into(), kind))
    }

    fn picked_item(&self) -> Option<ItemId> {
        let (id, _) = self.view.picked.as_ref()?;
        self.numbers.get(*id as usize).copied()
    }

    fn picked_entry(&self) -> Option<Entry> {
        self.read(self.picked_item()?).ok()
    }

    pub(super) fn list(&mut self) {
        let live = self.live.iter();
        let items: Vec<_> = live.flat_map(|live| live.contents().items()).collect();
        let (now, query) = ((self.clock)(), self.query.trim().to_lowercase());
        self.view.total = items.len();
        self.view.rows = Vec::new();
        for item in items {
            let id = self.number(item);
            let row = match (self.read(item), self.other(item)) {
                (Ok(entry), _) => {
                    let parts = [Field::Name, Field::User, Field::Site].map(|f| entry.get(f));
                    if !parts
                        .iter()
                        .any(|part| part.to_lowercase().contains(&query))
                    {
                        continue;
                    }
                    Row {
                        id,
                        name: parts[0].into(),
                        user: parts[1].into(),
                        changed: when::day(entry.changed, now),
                    }
                }
                (Err(_), Some((name, kind))) => {
                    if !name.to_lowercase().contains(&query) {
                        continue;
                    }
                    Row {
                        id,
                        name,
                        user: kind.into(),
                        changed: String::new(),
                    }
                }
                (Err(_), None) if !query.is_empty() => continue,
                (Err(why), None) => Row {
                    id,
                    name: "Cannot be shown".into(),
                    user: match why {
                        Unreadable::Newer => "Made by a newer version of Vault".into(),
                        Unreadable::Damaged => "Not a password, or damaged".into(),
                    },
                    changed: String::new(),
                },
            };
            self.view.rows.push(row);
        }
        let rows = &mut self.view.rows;
        rows.sort_by_cached_key(|row| (row.name.to_lowercase(), row.id));
        let picked = self.view.picked.as_ref().map(|(id, _)| *id);
        let still = picked.filter(|id| rows.iter().any(|row| row.id == *id));
        let id = still.or(rows.first().map(|row| row.id));
        if id != picked {
            self.view.password = None;
        }
        self.view.picked = None;
        if let Some(id) = id {
            self.pick(id);
        }
    }

    pub(super) fn pick(&mut self, id: u32) {
        let Some(row) = self.view.rows.iter().find(|row| row.id == id) else {
            return;
        };
        let mut picked = Picked {
            name: row.name.clone(),
            user: row.user.clone(),
            changed: row.changed.clone(),
            ..Picked::default()
        };
        if let Ok(entry) = self.read(self.numbers[id as usize]) {
            picked.site = entry.get(Field::Site).into();
            picked.note = entry.get(Field::Note).into();
            picked.readable = true;
        }
        self.view.picked = Some((id, picked));
    }

    pub(super) fn show_password(&mut self, show: bool) {
        let entry = self.picked_entry().filter(|_| show);
        self.view.password = entry.map(|e| e.get(Field::Password).to_owned().into());
    }

    fn copy(&mut self, what: &str, text: Secret) -> Effect {
        let after = self.view.clear_after;
        self.view.note = good(format!(
            "{what} copied. Vault clears the clipboard after {after} seconds."
        ));
        Effect::Copy(text, after)
    }

    pub(super) fn copy_password(&mut self) -> Effect {
        match self.picked_entry() {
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

    pub(super) fn edit(&mut self, existing: bool) {
        let entry = self.picked_entry().filter(|_| existing);
        if existing && entry.is_none() {
            return; // not one that this version can read
        }
        self.leave_page();
        self.view.page = Page::Edit;
        self.view.editing = existing;
        self.view.form += 1;
        match entry {
            Some(entry) => self.view.fresh = Some(entry.get(Field::Password).to_owned().into()),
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

    pub(super) fn save(&mut self, [name, user, site, note]: &[String; 4]) {
        let (Some(fresh), Some(live)) = (&self.view.fresh, &mut self.live) else {
            return;
        };
        let [name, user, site] = [name, user, site].map(|text| text.trim());
        let parts = [name, user, site, note.trim_end(), fresh];
        let entry = match Entry::new(parts, (self.clock)()) {
            Ok(entry) => entry,
            Err(why) => {
                self.view.note = bad(problem(why));
                return;
            }
        };
        let picked = self.view.picked.as_ref().filter(|_| self.view.editing);
        let old = picked.and_then(|(id, _)| self.numbers.get(*id as usize).copied());
        let saved = live.change(|draft| match old {
            Some(item) => draft.replace_payload(item, entry.to_bytes()).map(|()| item),
            None => draft.add_record(RecordKind::Password, entry.to_bytes()),
        });
        match saved {
            Ok(item) => {
                self.leave_page();
                self.query.clear(); // or the new entry might not be on the list
                self.list();
                let id = self.number(item);
                self.pick(id);
                self.view.note = good("Saved.");
                self.warn();
            }
            Err(error) => self.failed(error),
        }
    }

    pub(super) fn ask_before_removing(&mut self) {
        if let Some((_, picked)) = &self.view.picked {
            self.view.note = bad(format!(
                "{} will be gone for good. Press Remove once more to agree.",
                picked.name
            ));
            self.sure = true;
        }
    }

    pub(super) fn remove(&mut self) {
        let (Some(item), Some(live)) = (self.picked_item(), &mut self.live) else {
            return;
        };
        match live.change(|draft| draft.retire_record(item)) {
            Ok(()) => {
                self.view.password = None;
                self.list();
                self.view.note = good("Removed.");
                self.warn();
            }
            Err(error) => self.failed(error),
        }
    }

    /// Tell a person in time that the counter wears out.
    fn warn(&mut self) {
        let wear = self.live.as_ref().map(|live| live.wear());
        if let Some(Ok(Some(wear))) = wear
            && wear.warn
        {
            let left = match wear.left {
                1 => "1 more change".into(),
                left => format!("{left} more changes"),
            };
            self.view.note.text += &format!(" The counter allows only {left}.");
        }
    }
}
