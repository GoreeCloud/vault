// SPDX-License-Identifier: GPL-3.0-only
//! Items that are no passwords: cards, networks, documents and all the others.

use super::words::{bad, good, plain, record_problem};
use super::{Blank, Effect, Page, Part, Secret, Vault};
use crate::{ssh, when};
use goreecloud_vault_chamber::contents::ItemId;
use goreecloud_vault_records::kinds::{Doubt, Form, KIND, Kind, doubt, ending};
use goreecloud_vault_records::{Field, Record};

/// More than this is not worth reading on a list.
const SHORT: usize = 60;

/// What a person reads for a field that belongs to no kind.
fn spoken(label: &str) -> String {
    let words = label.replace('-', " ");
    let mut letters = words.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

fn name(kind: Kind, label: &str) -> String {
    kind.part(label)
        .map_or_else(|| spoken(label), |part| part.name.into())
}

fn is_secret(kind: Kind, field: &Field) -> bool {
    field.secret || kind.part(&field.label).is_some_and(|part| part.secret)
}

fn ends(kind: Kind, field: &Field) -> Option<String> {
    kind.part(&field.label).filter(|part| part.ending)?;
    ending(&field.text)
}

impl Vault {
    /// Something that is no password, without the mark that says what it is.
    pub(super) fn record(&self, item: ItemId) -> Option<(Kind, Record)> {
        let live = self.live.iter();
        let values = live.flat_map(|live| live.contents().values(item));
        let value = values.min_by(|a, b| a.payload.cmp(&b.payload))?;
        let record = Record::from_bytes(&value.payload).ok()?;
        let mark = record.fields().iter().find(|field| field.label == KIND);
        let kind = Kind::of(value.kind, mark.map(|field| &**field.text))?;
        Some((kind, record))
    }

    /// What tells it from others of its kind. Never a secret.
    pub(super) fn tells(kind: Kind, record: &Record, now: u64) -> String {
        let fields = || record.fields().iter().filter(|field| field.label != KIND);
        if let Some(end) = fields().find_map(|field| ends(kind, field)) {
            return format!("Ends with {end}");
        }
        if let Some((_, date)) = Self::runs_out(record, now) {
            return format!("Until {date}");
        }
        let open = |field: &&Field| {
            let text = field.text.trim();
            !is_secret(kind, field)
                && !text.is_empty()
                && text != record.name()
                && !text.contains('\n')
                && text.chars().count() <= SHORT
        };
        let choice = |field: &&Field| {
            let part = kind.part(&field.label);
            part.is_none_or(|part| !matches!(part.form, Form::Choice(_)))
        };
        let found = fields().filter(open).find(choice);
        found.map_or_else(|| kind.facts().name.into(), |field| field.text.to_string())
    }

    /// Days until then, and the day as a person reads it.
    pub(super) fn runs_out(record: &Record, now: u64) -> Option<(i64, String)> {
        let field = record.fields().iter().find(|f| f.label == "expires")?;
        when::until(field.text.trim(), now)
    }

    pub(super) fn parts(kind: Kind, record: &Record) -> Vec<Part> {
        let known = |field: &&Field| {
            let parts = kind.facts().parts.iter();
            let mut labels = parts.map(|part| part.label);
            labels.position(|label| label == field.label)
        };
        let mut fields: Vec<_> = record.fields().iter().collect();
        fields.retain(|field| field.label != KIND && !field.text.is_empty());
        // In the order of its kind, and what a person added after that.
        fields.sort_by_key(|field| known(field).unwrap_or(usize::MAX));
        let part = |field: &Field| {
            let secret = is_secret(kind, field);
            Part {
                label: field.label.clone(),
                name: name(kind, &field.label),
                text: (!secret).then(|| field.text.to_string()),
                ending: ends(kind, field).filter(|_| secret),
            }
        };
        fields.into_iter().map(part).collect()
    }

    fn picked_field(&self, label: &str) -> Option<Field> {
        let (_, record) = self.record(self.picked_item()?)?;
        let mut fields = record.fields().iter();
        fields.find(|field| field.label == label).cloned()
    }

    pub(super) fn show_part(&mut self, label: Option<&str>) {
        let own = label.and_then(|label| Some((label.to_owned(), self.picked_own(label)?.text)));
        let field = || label.and_then(|label| self.picked_field(label));
        self.view.part = own.or_else(|| field().map(|field| (field.label, field.text)));
    }

    pub(super) fn copy_part(&mut self, label: &str) -> Effect {
        if let Some(own) = self.picked_own(label) {
            if own.text.is_empty() {
                self.view.note =
                    plain(format!("There is nothing in \u{201c}{}\u{201d}.", own.name));
                return Effect::None;
            }
            return self.copy(&own.name, own.text);
        }
        let kind = self.picked_item().and_then(|item| self.record(item));
        match (kind, self.picked_field(label)) {
            (Some((kind, _)), Some(field)) => self.copy(&name(kind, label), field.text),
            _ => Effect::None,
        }
    }

    /// The field that somebody most likely wants, for copying from a list.
    pub(super) fn copy_main(&mut self) -> Effect {
        let item = self.picked_item().and_then(|item| self.record(item));
        let Some((kind, record)) = item else {
            return self.copy_password();
        };
        let main = kind.facts().main;
        let main = main.filter(|main| record.fields().iter().any(|f| f.label == *main));
        let first = || record.fields().iter().find(|field| field.label != KIND);
        match main.or_else(|| first().map(|field| &*field.label)) {
            Some(label) => self.copy_part(label),
            None => Effect::None,
        }
    }

    pub(super) fn new_item(&mut self, kind: Kind) {
        if kind == Kind::Password {
            self.edit(false);
            return;
        }
        self.form(kind, None);
    }

    pub(super) fn form(&mut self, kind: Kind, record: Option<&Record>) {
        self.leave_page();
        self.view.page = Page::Edit;
        self.view.editing = record.is_some();
        self.view.form += 1;
        self.view.form_kind = Some(kind);
        let old = |label: &str| {
            let fields = record.into_iter().flat_map(Record::fields);
            let mut fields = fields.filter(|field| field.label == label);
            fields.next().map(|field| field.text.clone())
        };
        let blank = |label: &str, form, secret| Blank {
            label: label.into(),
            name: name(kind, label),
            text: old(label).unwrap_or_default(),
            form,
            secret,
        };
        // Vault makes both halves of a new SSH key.
        let made = |label: &str| {
            kind == Kind::SshKey && record.is_none() && matches!(label, "private" | "public")
        };
        let parts = kind.facts().parts.iter();
        let mut blanks: Vec<_> = parts
            .filter(|part| !made(part.label))
            .map(|part| blank(part.label, part.form, part.secret))
            .collect();
        for field in record.into_iter().flat_map(Record::fields) {
            if field.label != KIND && kind.part(&field.label).is_none() {
                blanks.push(blank(&field.label, Form::Lines, field.secret));
            }
        }
        self.view.blanks = blanks;
    }

    pub(super) fn save_item(&mut self, name: &str, parts: &[(String, Secret)]) {
        let Some(kind) = self.view.form_kind else {
            return;
        };
        let blanks = std::mem::take(&mut self.view.blanks);
        let mut fields: Vec<_> = blanks
            .iter()
            .filter_map(|blank| {
                let (_, text) = parts.iter().find(|(label, _)| *label == blank.label)?;
                Some(Field {
                    label: blank.label.clone(),
                    text: Secret::new(text.trim().to_owned()),
                    secret: blank.secret,
                })
            })
            .filter(|field| !field.text.is_empty())
            .collect();
        self.view.blanks = blanks;
        let typed = self
            .view
            .blanks
            .iter()
            .any(|blank| blank.label == "private");
        if kind == Kind::SshKey && !typed {
            match ssh::make(name.trim()) {
                Ok((private, public)) => {
                    let half = |label: &str, text, secret| Field {
                        label: label.into(),
                        text,
                        secret,
                    };
                    fields.push(half("private", private, true));
                    fields.push(half("public", public.into(), false));
                }
                Err(why) => {
                    self.view.note = bad(why);
                    return;
                }
            }
        }
        let doubts: String = fields
            .iter()
            .filter_map(|field| {
                let part = kind.part(&field.label)?;
                let why = match doubt(kind, &field.label, &field.text)? {
                    Doubt::Number => "has a digit that is wrong, missing or too many",
                    Doubt::Date if part.form == Form::Month => "is not a month like 2026-12",
                    Doubt::Date => "is not a day like 2026-12-24",
                    Doubt::WifiPassword => "is not one that a network accepts",
                };
                Some(format!(" Look again: \u{201c}{}\u{201d} {why}.", part.name))
            })
            .collect();
        fields.extend(kind.marked().map(|word| Field {
            label: KIND.into(),
            text: String::from(word).into(),
            secret: false,
        }));
        let record = match Record::new(name.trim(), fields, (self.clock)()) {
            Ok(record) => record,
            Err(why) => {
                self.view.note = bad(record_problem(&why, |label| self::name(kind, label)));
                return;
            }
        };
        if self.store(kind.stored(), record.to_bytes()) {
            self.view.note = good(format!("Saved.{doubts}"));
            self.warn();
        }
    }
}
