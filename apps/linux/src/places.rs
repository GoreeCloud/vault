// SPDX-License-Identifier: GPL-3.0-only
//! What each place in the window lists. Vault itself knows only one list and what
//! somebody searches for. Nothing here can see a secret.

use goreecloud_vault_app::vault::{Look, LookAt, Row};
use goreecloud_vault_records::kinds::Kind;

/// Every kind in the order in which it is offered: one of them, and many.
pub const KINDS: [(Kind, &str, &str); 21] = [
    (Kind::Password, "Login", "Logins"),
    (Kind::Card, "Card", "Cards"),
    (Kind::Bank, "Bank account", "Bank accounts"),
    (Kind::Person, "Personal details", "Personal details"),
    (Kind::Wifi, "Wi-Fi", "Wi-Fi"),
    (Kind::Note, "Secure note", "Secure notes"),
    (Kind::Document, "Document", "Documents"),
    (Kind::Insurance, "Insurance", "Insurance"),
    (Kind::Membership, "Membership", "Memberships"),
    (Kind::Medical, "Medical card", "Medical cards"),
    (Kind::License, "Software license", "Software licenses"),
    (Kind::SshKey, "SSH key", "SSH keys"),
    (Kind::Token, "Token", "Tokens"),
    (Kind::Server, "Server", "Servers"),
    (Kind::Database, "Database", "Databases"),
    (Kind::Email, "Email account", "Email accounts"),
    (Kind::Vpn, "VPN", "VPNs"),
    (Kind::Certificate, "Certificate", "Certificates"),
    (Kind::Codes, "Recovery codes", "Recovery codes"),
    (Kind::Wallet, "Crypto wallet", "Crypto wallets"),
    (Kind::Other, "Something else", "Something else"),
];

/// Its place in [`KINDS`], which is also where the window has its drawing.
pub fn index(kind: Option<Kind>) -> Option<usize> {
    KINDS.iter().position(|(known, ..)| Some(*known) == kind)
}

/// A place that lists something.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Place {
    /// It has pages of its own instead.
    #[default]
    NoList,
    Logins,
    Kind(Kind),
    Favorites,
    Folder(u32),
    Hidden,
    Search,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Only {
    Favorite,
    Twice,
    Weak,
    Soon,
}

pub const ONLY: [(Only, &str); 4] = [
    (Only::Favorite, "Favorites"),
    (Only::Twice, "Password used twice"),
    (Only::Weak, "Weak password"),
    (Only::Soon, "Runs out soon"),
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Since {
    Week,
    Month,
    Year,
}

pub const SINCE: [(Since, &str); 3] = [
    (Since::Week, "This week"),
    (Since::Month, "This month"),
    (Since::Year, "Over a year ago"),
];

/// What a search is narrowed down to. Nothing means everything.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Narrow {
    pub kind: Option<Kind>,
    pub folder: Option<u32>,
    pub only: Option<Only>,
    pub since: Option<Since>,
}

impl Narrow {
    fn fits(&self, row: &Row, now: u64) -> bool {
        let days = now.saturating_sub(row.changed_at) / 86_400;
        self.kind.is_none_or(|kind| row.kind == Some(kind))
            && self.folder.is_none_or(|id| row.folders.contains(&id))
            && self.only.is_none_or(|only| match only {
                Only::Favorite => row.favorite,
                Only::Twice => row.twice,
                Only::Weak => row.weak,
                Only::Soon => row.soon,
            })
            && self.since.is_none_or(|since| match since {
                Since::Week => days < 7,
                Since::Month => days < 31,
                Since::Year => days >= 365,
            })
    }
}

impl Place {
    /// `near` is what somebody types above a list, to make that list shorter.
    pub fn rows<'a>(
        self,
        rows: &'a [Row],
        hidden: Option<&'a [Row]>,
        narrow: &Narrow,
        near: &str,
        now: u64,
    ) -> Vec<&'a Row> {
        let all = match self {
            Self::Hidden => hidden.unwrap_or_default(),
            _ => rows,
        };
        let near = near.trim().to_lowercase();
        let text = |row: &Row| [&row.name, &row.user].map(|text| text.to_lowercase());
        all.iter()
            .filter(|row| match self {
                Self::NoList => false,
                Self::Logins => row.kind == Some(Kind::Password),
                Self::Kind(kind) => row.kind == Some(kind),
                Self::Favorites => row.favorite,
                Self::Folder(id) => row.folders.contains(&id),
                Self::Hidden => true,
                Self::Search => narrow.fits(row, now),
            })
            .filter(|row| text(row).iter().any(|text| text.contains(&near)))
            .collect()
    }

    /// Where something is found that was opened from elsewhere.
    pub fn home(row: &Row) -> Self {
        match row.kind {
            Some(Kind::Password) => Self::Logins,
            Some(kind) => Self::Kind(kind),
            // One that this version cannot read is only in a search.
            None => Self::Search,
        }
    }
}

/// `Home, Money and 3 more`.
pub fn some(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [one, two] => format!("{one} and {two}"),
        [one, two, rest @ ..] => format!("{one}, {two} and {} more", rest.len()),
    }
}

/// What a form says at its top, such as "New bank account" and "New SSH key".
pub fn new(one: &str) -> String {
    let mut signs = one.chars();
    let first = signs.next().unwrap_or_default();
    let usual = signs.next().is_some_and(char::is_lowercase) && !one.contains('-');
    match one {
        "" | "Something else" => one.into(),
        _ if usual => format!("New {}{}", first.to_lowercase(), &one[first.len_utf8()..]),
        _ => format!("New {one}"),
    }
}

pub fn things(count: usize) -> String {
    match count {
        1 => "1 thing".into(),
        n => format!("{n} things"),
    }
}

/// What the dashboard says first: a title, a line under it, and which part of the
/// vault is fine, from 0 to 1.
pub fn hero(rows: &[Row], total: usize, looks: &[Look]) -> (String, String, f32) {
    let flagged = rows.iter().filter(|r| r.twice || r.weak || r.soon).count();
    let fine = total.saturating_sub(flagged);
    let number = [
        "No", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine",
    ];
    let title = match looks.len() {
        _ if total == 0 => "Your vault is empty".into(),
        0 => "Everything is fine".into(),
        1 => "One thing needs a look".into(),
        n => match number.get(n) {
            Some(word) => format!("{word} things need a look"),
            None => format!("{n} things need a look"),
        },
    };
    let text = match (total, flagged) {
        (0, _) => "The plus button adds the first thing.".into(),
        (_, 0) => format!("{} in your vault.", things(total)),
        _ if fine == 0 => "Choose one to see what to do.".into(),
        _ if fine == 1 => "The other 1 in your vault is fine.".into(),
        _ => format!("The other {fine} in your vault are fine."),
    };
    let part = match total {
        0 => 1.0,
        total => fine as f32 / total as f32,
    };
    (title, text, part)
}

/// What a search has to be narrowed down to, to see what a look is about. Codes
/// and a backup are no search.
pub fn about(look: &Look) -> Option<Only> {
    match look.what {
        LookAt::Twice => Some(Only::Twice),
        LookAt::Weak => Some(Only::Weak),
        LookAt::Soon => Some(Only::Soon),
        LookAt::Codes | LookAt::Backup => None,
    }
}

/// The latest first.
pub fn lately(rows: &[Row], count: usize) -> Vec<&Row> {
    let mut rows: Vec<_> = rows.iter().filter(|row| row.kind.is_some()).collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.changed_at));
    rows.truncate(count);
    rows
}

/// Lines of about the same length, none longer than `most`. With `words`, a line
/// ends only after a hyphen, so that every word stays in one piece.
pub fn in_lines(text: &str, most: usize, words: bool) -> Vec<String> {
    let signs: Vec<char> = text.chars().collect();
    let most = most.max(1);
    if !words {
        let lines = signs.len().div_ceil(most).max(1);
        let each = signs.len().div_ceil(lines).max(1);
        return signs.chunks(each).map(String::from_iter).collect();
    }
    let mut lines = vec![String::new()];
    for word in text.split_inclusive('-') {
        let last = lines.last_mut().expect("there is always one");
        if !last.is_empty() && last.chars().count() + word.chars().count() > most {
            lines.push(word.into());
        } else {
            last.push_str(word);
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 86_400;
    const NOW: u64 = 1_000 * DAY;

    fn row(id: u32, name: &str, kind: Kind) -> Row {
        Row {
            id,
            name: name.into(),
            kind: Some(kind),
            changed_at: NOW,
            ..Row::default()
        }
    }

    fn some() -> Vec<Row> {
        let mut rows = vec![
            row(0, "Router", Kind::Password),
            row(1, "Family card", Kind::Card),
            row(2, "Library", Kind::Password),
            row(3, "Passport", Kind::Document),
        ];
        rows[0].folders = vec![9];
        rows[0].twice = true;
        rows[1].favorite = true;
        rows[1].user = "Ends with 1111".into();
        rows[2].weak = true;
        rows[2].changed_at = NOW - 20 * DAY;
        rows[3].soon = true;
        rows[3].changed_at = NOW - 400 * DAY;
        rows
    }

    #[test]
    fn every_place_lists_only_its_own() {
        let rows = some();
        let hidden = [row(7, "Diary", Kind::Password)];
        let ids = |place: Place, narrow: Narrow, near: &str| -> Vec<u32> {
            let found = place.rows(&rows, Some(&hidden), &narrow, near, NOW);
            found.iter().map(|row| row.id).collect()
        };
        let all = Narrow::default();
        assert!(ids(Place::NoList, all, "").is_empty());
        assert_eq!(ids(Place::Logins, all, ""), [0, 2]);
        assert_eq!(ids(Place::Logins, all, " LIB "), [2]);
        assert_eq!(ids(Place::Kind(Kind::Card), all, "1111"), [1]);
        assert_eq!(ids(Place::Favorites, all, ""), [1]);
        assert_eq!(ids(Place::Folder(9), all, ""), [0]);
        assert!(ids(Place::Folder(8), all, "").is_empty());
        // Only one place shows what is hidden, and only after somebody proved it.
        assert_eq!(ids(Place::Hidden, all, ""), [7]);
        assert!(Place::Hidden.rows(&rows, None, &all, "", NOW).is_empty());
        assert_eq!(ids(Place::Search, all, ""), [0, 1, 2, 3]);
        for (narrow, found) in [
            (
                Narrow {
                    kind: Some(Kind::Password),
                    ..all
                },
                vec![0, 2],
            ),
            (
                Narrow {
                    folder: Some(9),
                    ..all
                },
                vec![0],
            ),
            (
                Narrow {
                    kind: Some(Kind::Card),
                    folder: Some(9),
                    ..all
                },
                vec![],
            ),
            (
                Narrow {
                    only: Some(Only::Favorite),
                    ..all
                },
                vec![1],
            ),
            (
                Narrow {
                    only: Some(Only::Twice),
                    ..all
                },
                vec![0],
            ),
            (
                Narrow {
                    only: Some(Only::Weak),
                    ..all
                },
                vec![2],
            ),
            (
                Narrow {
                    only: Some(Only::Soon),
                    ..all
                },
                vec![3],
            ),
            (
                Narrow {
                    since: Some(Since::Week),
                    ..all
                },
                vec![0, 1],
            ),
            (
                Narrow {
                    since: Some(Since::Month),
                    ..all
                },
                vec![0, 1, 2],
            ),
            (
                Narrow {
                    since: Some(Since::Year),
                    ..all
                },
                vec![3],
            ),
        ] {
            assert_eq!(ids(Place::Search, narrow, ""), found, "{narrow:?}");
        }
    }

    #[test]
    fn everything_has_a_home_that_lists_it() {
        let mut rows = some();
        rows.push(Row {
            id: 5,
            name: "Cannot be shown".into(),
            ..Row::default()
        });
        for row in &rows {
            let found = Place::home(row).rows(&rows, None, &Narrow::default(), "", NOW);
            assert!(found.iter().any(|it| it.id == row.id), "{row:?}");
        }
        assert_eq!(lately(&rows, 9).len(), 4);
        let ids: Vec<_> = lately(&rows, 3).iter().map(|row| row.id).collect();
        assert_eq!(ids, [0, 1, 2]);
    }

    #[test]
    fn the_dashboard_says_what_is_so() {
        let look = |what| Look {
            what,
            title: String::new(),
            text: String::new(),
        };
        let rows = some();
        let (title, text, part) = hero(&rows, 4, &[look(LookAt::Twice), look(LookAt::Weak)]);
        assert_eq!(title, "Two things need a look");
        assert_eq!(text, "The other 1 in your vault is fine.");
        assert!((part - 0.25).abs() < 0.001);
        assert_eq!(hero(&[], 0, &[]).0, "Your vault is empty");
        assert_eq!(hero(&rows[1..2], 1, &[]).1, "1 thing in your vault.");
        assert_eq!(
            hero(&rows[..1], 1, &[look(LookAt::Twice)]).1,
            "Choose one to see what to do."
        );
        assert_eq!(about(&look(LookAt::Backup)), None);
        assert_eq!(about(&look(LookAt::Soon)), Some(Only::Soon));
    }

    #[test]
    fn lines_are_even_and_words_stay_whole() {
        assert_eq!(in_lines("abcdefghij", 6, false), ["abcde", "fghij"]);
        assert_eq!(in_lines("abc", 6, false), ["abc"]);
        let words = "harbor-kettle-orbit-velvet7";
        let lines = in_lines(words, 14, true);
        assert_eq!(lines, ["harbor-kettle-", "orbit-velvet7"]);
        assert_eq!(in_lines("a-very-long", 1, true).concat(), "a-very-long");
        for most in 0..50 {
            for text in ["", "a", "abcdefg", words] {
                assert_eq!(in_lines(text, most, false).concat(), text);
                assert_eq!(in_lines(text, most, true).concat(), text);
            }
        }
    }

    #[test]
    fn every_kind_is_offered_once() {
        for (at, (kind, ..)) in KINDS.iter().enumerate() {
            assert_eq!(index(Some(*kind)), Some(at));
        }
        assert_eq!(index(None), None);
        let folders = ["Home", "Money", "Work", "Old"].map(String::from);
        let told = [0, 1, 2, 4].map(|n| super::some(&folders[..n]));
        assert_eq!(
            told,
            ["", "Home", "Home and Money", "Home, Money and 2 more"]
        );
        let titles = [
            "",
            "Bank account",
            "SSH key",
            "VPN",
            "Wi-Fi",
            "Something else",
        ]
        .map(new);
        let said = [
            "",
            "New bank account",
            "New SSH key",
            "New VPN",
            "New Wi-Fi",
            "Something else",
        ];
        assert_eq!(titles, said);
        assert_eq!(KINDS[0].0, Kind::Password);
    }
}
