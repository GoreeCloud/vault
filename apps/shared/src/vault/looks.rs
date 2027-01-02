// SPDX-License-Identifier: GPL-3.0-only
//! What in the vault a person should look at.

use super::{Look, LookAt, Row, Vault};
use std::collections::{BTreeMap, BTreeSet};

/// About four months, so that there is time for a new passport.
pub(super) const SOON: i64 = 123;
/// Shown one by one. After that, their number has to do.
const NAMED: usize = 2;

/// Easy to guess for a program. Vault makes no such passwords, but others do.
pub(super) fn weak(password: &str) -> bool {
    let signs: BTreeSet<char> = password.chars().collect();
    let length = password.chars().count();
    length < 12 || signs.len() < 7
}

fn number(n: usize) -> String {
    let words = [
        "No", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine",
    ];
    words
        .get(n)
        .map_or_else(|| n.to_string(), |word| (*word).into())
}

fn names(rows: &[&Row]) -> String {
    let name = |at: usize| &rows[at].name;
    match rows.len() {
        0 => String::new(),
        1 => name(0).clone(),
        2 => format!("{} and {}", name(0), name(1)),
        3 => format!("{}, {} and {}", name(0), name(1), name(2)),
        n => format!("{}, {} and {} more", name(0), name(1), n - 2),
    }
}

fn left(days: i64) -> String {
    match days {
        ..0 => "ran out".into(),
        0 => "runs out today".into(),
        1 => "runs out tomorrow".into(),
        2..=45 => format!("runs out in {days} days"),
        _ => format!("runs out in {} months", (days + 15) / 30),
    }
}

/// `days` has the items that run out, by the number of their row.
pub(super) fn looks(rows: &[Row], days: &BTreeMap<u32, (i64, String)>) -> Vec<Look> {
    let mut looks = Vec::new();
    let mut look = |what, title: String, text: String| looks.push(Look { what, title, text });
    let twice: Vec<_> = rows.iter().filter(|row| row.twice).collect();
    if !twice.is_empty() {
        let title = format!("{} logins share a password", number(twice.len()));
        look(LookAt::Twice, title, names(&twice));
    }
    let weak: Vec<_> = rows.iter().filter(|row| row.weak).collect();
    match weak.len() {
        0 => {}
        1 => look(LookAt::Weak, "One password is weak".into(), names(&weak)),
        n => look(
            LookAt::Weak,
            format!("{} passwords are weak", number(n)),
            names(&weak),
        ),
    }
    let mut soon: Vec<_> = rows.iter().filter(|row| row.soon).collect();
    soon.sort_by_key(|row| days.get(&row.id).map(|(days, _)| *days));
    if soon.len() > NAMED {
        look(
            LookAt::Soon,
            format!("{} things run out", number(soon.len())),
            names(&soon),
        );
        return looks;
    }
    for row in soon {
        if let Some((days, date)) = days.get(&row.id) {
            look(
                LookAt::Soon,
                format!("{} {}", row.name, left(*days)),
                format!("Until {date}"),
            );
        }
    }
    looks
}

impl Vault {
    pub(super) fn look_around(&mut self, days: &BTreeMap<u32, (i64, String)>) {
        let mut looks = looks(&self.view.rows, days);
        match self.covered_codes() {
            0 => {}
            n => looks.push(Look {
                what: LookAt::Codes,
                title: match n {
                    1 => "1 code needs a lock of its own".into(),
                    n => format!("{n} codes need a lock of their own"),
                },
                text: "Covered beside your passwords".into(),
            }),
        }
        if self.view.total > 0 && (!self.backed_up || self.codes_need_backup()) {
            let title = match (self.view.backups.is_empty(), self.backed_up) {
                (true, _) => "There is no backup yet",
                (false, false) => "The last backup is out of date",
                (false, true) => "Your codes may be newer than the last backup",
            };
            looks.push(Look {
                what: LookAt::Backup,
                title: title.into(),
                text: "Make one somewhere else".into(),
            });
        }
        self.view.looks = looks;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_it_as_a_person_would() {
        let row = |id: u32, name: &str| Row {
            id,
            name: name.into(),
            ..Row::default()
        };
        let mut rows = vec![row(0, "Camera"), row(1, "Printer"), row(2, "Passport")];
        assert!(looks(&rows, &BTreeMap::new()).is_empty());
        (rows[0].twice, rows[1].twice, rows[2].soon) = (true, true, true);
        let days = BTreeMap::from([(2, (120, "Apr 23, 2027".into()))]);
        let said: Vec<_> = looks(&rows, &days)
            .into_iter()
            .map(|look| (look.title, look.text))
            .collect();
        let as_text = |(a, b): (&str, &str)| (a.to_owned(), b.to_owned());
        let wanted = [
            ("Two logins share a password", "Camera and Printer"),
            ("Passport runs out in 4 months", "Until Apr 23, 2027"),
        ];
        assert_eq!(said, wanted.map(as_text));
        let days = [
            (-3, "ran out"),
            (0, "runs out today"),
            (1, "runs out tomorrow"),
        ];
        assert!(days.iter().all(|(days, text)| left(*days) == *text));
        assert_eq!(left(45), "runs out in 45 days");
        assert_eq!(left(46), "runs out in 2 months");
        assert_eq!(names(&[&rows[0]; 5]), "Camera, Camera and 3 more");
    }

    #[test]
    fn a_short_or_monotonous_password_is_weak() {
        for text in ["", "paper23kite", "aaaaaaaaaaaaaaaaaaaa", "121212121212121"] {
            assert!(weak(text), "{text}");
        }
        for text in ["harbor-kettle-orbit", "8274 5519 3306", "Vq8#mR4t-Hazel9Wd"] {
            assert!(!weak(text), "{text}");
        }
    }
}
