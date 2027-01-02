// SPDX-License-Identifier: GPL-3.0-only
//! Making an item of Vault from what a file said.

use crate::{Brought, Item, Told, Why};
use goreecloud_vault_passwords::{Entry, Field as Part, MAX_OWN, Own, Problem as EntryProblem};
use goreecloud_vault_records::kinds::{KIND, Kind};
use goreecloud_vault_records::{Field, MAX_FIELDS, Problem, Record, hidden, label_of};
use zeroize::Zeroizing;

/// What a file said about one item, before it is known whether it fits.
pub struct Raw {
    pub kind: Kind,
    pub name: String,
    pub folder: Option<String>,
    pub favorite: bool,
    pub changed: u64,
    fields: Vec<Field>,
    /// How a label was written in the file, for a field that is not one of ours.
    names: Vec<(String, String)>,
    /// What could not come along.
    left: Vec<(Why, String)>,
}

/// Lines end in one way here, and nothing that nobody can see is in a text that
/// only a person reads.
fn seen(text: &str) -> (String, bool) {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let clean: String = text
        .chars()
        .filter(|&c| !hidden(c) || c == '\n' || c == '\t')
        .collect();
    let changed = clean.len() != text.len();
    (clean, changed)
}

/// `totp`, `totp-2` and so on, or a link that says by itself what it is. Vault
/// keeps such a field apart from the passwords.
pub fn is_code(field: &Field) -> bool {
    let number = field.label.strip_prefix("totp");
    let number = number.map(|rest| rest.strip_prefix('-').unwrap_or(rest));
    let named = number.is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()));
    field.secret && !field.text.trim().is_empty() && (named || is_link(&field.text))
}

/// A link with the key of a one-time code.
pub fn is_link(text: &str) -> bool {
    let start = text.trim_start().get(..10);
    start.is_some_and(|start| start.eq_ignore_ascii_case("otpauth://"))
}

impl Raw {
    pub fn new(kind: Kind, name: &str, changed: u64) -> Self {
        Self {
            kind,
            name: name.trim().to_owned(),
            folder: None,
            favorite: false,
            changed,
            fields: Vec::new(),
            names: Vec::new(),
            left: Vec::new(),
        }
    }

    pub fn left(&mut self, why: Why, what: impl Into<String>) {
        self.left.push((why, what.into()));
    }

    fn free(&self, wanted: &str) -> String {
        let taken = |label: &str| self.fields.iter().any(|field| field.label == label);
        let mut others = (2..).map(|n| format!("{wanted}-{n}"));
        match taken(wanted) {
            false => wanted.to_owned(),
            true => others
                .find(|label| !taken(label))
                .expect("some number is free"),
        }
    }

    fn put(&mut self, wanted: &str, text: &str, secret: bool) {
        if !text.trim().is_empty() {
            self.fields.push(Field {
                label: self.free(wanted),
                text: Zeroizing::new(text.to_owned()),
                secret,
            });
        }
    }

    /// A field that this kind has. Whether it is a secret is known already.
    pub fn known(&mut self, label: &str, text: &str) {
        let part = self.kind.part(label);
        self.put(label, text, part.is_none_or(|part| part.secret));
    }

    /// As `known`, unless there is such a field already.
    pub fn known_if_new(&mut self, label: &str, text: &str) {
        if self.get(label).is_empty() {
            self.known(label, text);
        }
    }

    /// A field that a person or another product added.
    pub fn other(&mut self, name: &str, text: &str, secret: bool) {
        let label = self.free(label_of(name).as_deref().unwrap_or("field"));
        if !text.trim().is_empty() {
            self.put(&label, text, secret);
            self.names.push((label, name.trim().to_owned()));
        }
    }

    /// How the file called this field.
    fn name_of(&self, label: &str) -> &str {
        let found = self.names.iter().find(|(of, _)| of == label);
        found.map_or("", |(_, name)| name)
    }

    pub fn get(&self, label: &str) -> &str {
        let mut fields = self.fields.iter();
        let found = fields.find(|field| field.label == label);
        found.map_or("", |field| &field.text)
    }

    fn take(&mut self, label: &str) -> Zeroizing<String> {
        let at = self.fields.iter().position(|field| field.label == label);
        at.map(|at| self.fields.remove(at).text).unwrap_or_default()
    }

    fn tell(&self, out: &mut Brought, why: Why, what: String) {
        out.told.push(Told {
            name: self.name.clone(),
            what,
            why,
            count: 1,
        });
    }

    fn item(&self, name: &str, kind: Kind, bytes: Zeroizing<Vec<u8>>) -> Item {
        Item {
            name: name.to_owned(),
            kind,
            folder: self.folder.clone(),
            favorite: self.favorite,
            bytes,
        }
    }

    pub fn finish(mut self, out: &mut Brought) {
        let (name, changed) = seen(&self.name);
        self.name = match name.trim() {
            "" => format!("{} without a name", self.kind.facts().name),
            name => name.to_owned(),
        };
        let folder = self.folder.take().map(|folder| seen(&folder).0);
        self.folder = folder
            .map(|folder| folder.trim().to_owned())
            .filter(|folder| !folder.is_empty());
        let mut cleaned = changed;
        for field in &mut self.fields {
            // A password or a key is never touched: it would open nothing.
            if matches!(&*field.label, "password" | "login") {
                continue;
            }
            let (text, changed) = seen(&field.text);
            cleaned |= changed;
            field.text = text.into();
        }
        for (_, name) in &mut self.names {
            let (clean, changed) = seen(name);
            cleaned |= changed;
            *name = clean.split_whitespace().collect::<Vec<_>>().join(" ");
        }
        if cleaned {
            self.tell(
                out,
                Why::Cleaned,
                "Signs that nobody can see were taken out of its text.".into(),
            );
        }
        for (why, left) in std::mem::take(&mut self.left) {
            self.tell(out, why, left);
        }
        if self.kind == Kind::Password && !self.get("password").is_empty() {
            self.finish_login(out);
        } else {
            self.finish_record(out);
        }
    }

    fn finish_login(mut self, out: &mut Brought) {
        let [login, site, note, password] =
            ["login", "site", "note", "password"].map(|label| self.take(label));
        let parts = [
            &*self.name,
            login.trim(),
            site.trim(),
            note.trim_end(),
            &password,
        ];
        let entry = match Entry::new(parts, self.changed) {
            Ok(entry) => entry,
            Err(why) => {
                let (what, part) = match why {
                    EntryProblem::Missing(part) => ("is missing", part),
                    EntryProblem::TooLong(part) => ("is too long", part),
                    EntryProblem::Hidden(part) => ("has a sign that nobody can see", part),
                };
                let part = match part {
                    Part::Name => "name",
                    Part::User => "user name",
                    Part::Site => "website",
                    Part::Note => "note",
                    Part::Password => "password",
                };
                self.tell(out, Why::Lost, format!("Its {part} {what}."));
                return;
            }
        };
        let entry = self.fill(entry);
        let item = self.item(&self.name, Kind::Password, entry.to_bytes());
        out.items.push(item);
        // What is left goes into a record beside it.
        if !self.fields.is_empty() {
            let name = format!("{}, more", self.name);
            let names: Vec<_> = self
                .fields
                .iter()
                .map(|f| f.label.replace('-', " "))
                .collect();
            self.tell(
                out,
                Why::Beside,
                format!(
                    "Vault keeps this beside it, in \u{201c}{name}\u{201d}: {}.",
                    names.join(", ")
                ),
            );
            self.kind = Kind::Other;
            self.favorite = false;
            self.name = name;
            self.finish_record(out);
        }
    }

    /// Puts the other fields into the login, with the names of the file. One-time
    /// codes stay out of it: they get a lock of their own. So does whatever does
    /// not fit.
    fn fill(&mut self, entry: Entry) -> Entry {
        let mut full = entry;
        let mut left = Vec::new();
        for field in std::mem::take(&mut self.fields) {
            if is_code(&field) || full.own().len() == MAX_OWN {
                left.push(field);
                continue;
            }
            let named = match self.name_of(&field.label) {
                "" => "Field",
                name => name,
            };
            let taken = |name: &str| {
                let name = name.to_lowercase();
                full.own().iter().any(|own| own.name.to_lowercase() == name)
            };
            let mut names = std::iter::once(named.to_owned())
                .chain((2..).map(|number| format!("{named} {number}")));
            let name = names.find(|name| !taken(name));
            let mut own = full.own().to_vec();
            own.push(Own {
                name: name.expect("some number is free"),
                text: field.text.clone(),
                covered: field.secret,
            });
            match full.clone().with_own(own) {
                Ok(fits) => full = fits,
                Err(_) => left.push(field),
            }
        }
        self.fields = left;
        full
    }

    fn finish_record(mut self, out: &mut Brought) {
        // A login without a password is still worth keeping.
        let kind = match self.kind {
            Kind::Password => Kind::Other,
            kind => kind,
        };
        // Keep a name that no label can hold together with its text.
        for at in 0..self.fields.len() {
            let name = self.name_of(&self.fields[at].label);
            if !name.is_empty() && label_of(name).is_none() {
                let text = format!("{name}: {}", *self.fields[at].text);
                self.fields[at].text = text.into();
            }
        }
        let mark = usize::from(kind.marked().is_some());
        if self.fields.len() + mark > MAX_FIELDS {
            // Join the last ones, so that all of them come along.
            let rest = self.fields.split_off(MAX_FIELDS - mark - 1);
            let mut text = Zeroizing::new(String::new());
            for field in &rest {
                text.push_str(&format!("{}: {}\n", field.label, *field.text));
            }
            self.put("more", &text, true);
        }
        let mut fields = std::mem::take(&mut self.fields);
        fields.extend(kind.marked().map(|word| Field {
            label: KIND.into(),
            text: String::from(word).into(),
            secret: false,
        }));
        match Record::new(&self.name, fields, self.changed) {
            Ok(record) => {
                let item = self.item(&self.name, kind, record.to_bytes());
                out.items.push(item);
            }
            Err(why) => {
                let why = match why {
                    Problem::BadName => "Its name is too long.",
                    Problem::TooMuch => "It is bigger than one item of Vault.",
                    Problem::NoName | Problem::BadLabel | Problem::Twice(_) => {
                        "Vault could not store it."
                    }
                    Problem::Hidden(_) => "A field has a sign that nobody can see.",
                };
                self.tell(out, Why::Lost, why.into());
            }
        }
    }
}

/// `2026-12-24` for seconds since 1970.
pub fn day(seconds: i64) -> String {
    // Days since March 1 of the year 0, so that a leap day is the last of a year.
    let days = seconds.div_euclid(86_400) + 719_468;
    let era = days.div_euclid(146_097);
    let of_era = days.rem_euclid(146_097);
    let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = year + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Seconds since 1970 for a time like `2026-12-24T12:00:00.000Z`. Only for
/// showing, so another time zone than UTC does not matter.
pub fn seconds(text: &str) -> Option<u64> {
    let number = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let (year, from_march) = match month {
        1 | 2 => (year - 1, month + 9),
        _ => (year, month - 3),
    };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let of_year = (153 * from_march + 2) / 5 + day - 1;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;
    let time = |from, to| number(from, to).unwrap_or(0);
    u64::try_from(days * 86_400 + time(11, 13) * 3_600 + time(14, 16) * 60 + time(17, 19)).ok()
}

/// `4` and `2027` become `2027-04`.
pub fn month(month: &str, year: &str) -> String {
    let (month, year) = (month.trim(), year.trim());
    match (month.parse::<u8>(), year.len()) {
        (Ok(number @ 1..=12), 4) => format!("{year}-{number:02}"),
        (Ok(number @ 1..=12), 2) => format!("20{year}-{number:02}"),
        _ if month.is_empty() => year.to_owned(),
        _ => format!("{month}/{year}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_there_and_back() {
        for (text, at) in [
            ("1970-01-01", 0),
            ("2000-02-29", 951_782_400),
            ("2026-12-24", 1_798_070_400),
            ("2100-03-01", 4_107_542_400),
        ] {
            assert_eq!(day(at), text);
            assert_eq!(seconds(text), u64::try_from(at).ok(), "{text}");
        }
        assert_eq!(day(-86_400), "1969-12-31");
        assert_eq!(seconds("2026-12-24T01:02:03.000Z"), Some(1_798_074_123));
        assert_eq!(seconds("soon"), None);
        assert_eq!(seconds("2026-13-01"), None);
        assert_eq!(month("4", "2027"), "2027-04");
        assert_eq!(month("04", "27"), "2027-04");
        assert_eq!(month("April", "2027"), "April/2027");
    }
}
