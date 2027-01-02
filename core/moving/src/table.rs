// SPDX-License-Identifier: GPL-3.0-only
//! CSV files. Every product names its columns differently, so they are found by
//! what they are called, and a column that is not known comes along by its name.

use crate::build::Raw;
use crate::{Brought, Problem, Why};
use goreecloud_vault_records::kinds::Kind;
use zeroize::Zeroizing;

type Row = Vec<Zeroizing<String>>;

/// As RFC 4180 says, and with `;` or a tab instead of a comma too.
fn rows(text: &str, comma: char) -> Option<Vec<Row>> {
    let (mut rows, mut row, mut cell) = (Vec::new(), Row::new(), Zeroizing::new(String::new()));
    let mut signs = text.chars().peekable();
    let mut quoted = false;
    while let Some(c) = signs.next() {
        match c {
            '"' if quoted && signs.peek() == Some(&'"') => {
                signs.next();
                cell.push('"');
            }
            '"' if quoted => quoted = false,
            _ if quoted => cell.push(c),
            '"' if cell.is_empty() => quoted = true,
            '\r' if signs.peek() == Some(&'\n') => {}
            '\n' | '\r' => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            _ if c == comma => row.push(std::mem::take(&mut cell)),
            _ => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows.retain(|row| row.iter().any(|cell| !cell.is_empty()));
    // A quote that never ends means that the file was cut off.
    (!quoted).then_some(rows)
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Column {
    Name,
    User,
    Email,
    Password,
    Site,
    Note,
    Totp,
    Folder,
    Favorite,
    Type,
    /// Belongs to the other product, and says nothing to a person.
    Useless,
    Other,
}

fn column(name: &str) -> Column {
    match &*name.trim().to_lowercase() {
        "name" | "title" | "account" | "item name" | "entry" => Column::Name,
        "username" | "login_username" | "user name" | "user" | "login" | "login name" => {
            Column::User
        }
        "email" => Column::Email,
        "password" | "login_password" => Column::Password,
        "url" | "login_uri" | "website" | "web site" | "website address" | "uri" | "urls" => {
            Column::Site
        }
        "note" | "notes" | "extra" | "comment" | "comments" => Column::Note,
        "totp" | "login_totp" | "otpauth" | "otpurl" | "otpsecret" | "otp" => Column::Totp,
        "folder" | "grouping" | "group" | "vault" | "collections" | "category" => Column::Folder,
        "favorite" | "fav" | "favourite" => Column::Favorite,
        "type" => Column::Type,
        "guid"
        | "timecreated"
        | "timelastused"
        | "timepasswordchanged"
        | "createtime"
        | "modifytime"
        | "created"
        | "last modified"
        | "icon"
        | "reprompt"
        | "httprealm"
        | "formactionorigin"
        | "autofill" => Column::Useless,
        _ => Column::Other,
    }
}

/// Who makes a table with these columns, as far as that can be told.
fn maker(head: &[String]) -> &'static str {
    let has = |name: &str| head.iter().any(|column| column == name);
    match () {
        () if has("login_uri") => "Bitwarden or Vaultwarden",
        () if has("grouping") && has("extra") => "LastPass",
        () if has("formactionorigin") => "Firefox",
        () if has("createtime") && has("vault") => "Proton Pass",
        () if has("otpauth") && has("archived") => "1Password",
        () if has("otpauth") => "Apple Passwords",
        () if has("username2") => "Dashlane",
        () if has("cardholdername") => "NordPass",
        () if has("group") && has("last modified") => "KeePassXC",
        () if head == ["name", "url", "username", "password", "note"]
            || head == ["name", "url", "username", "password"] =>
        {
            "Chrome or a browser like it"
        }
        () => "A CSV file",
    }
}

/// `router.example` from `https://router.example/login`.
fn host(site: &str) -> &str {
    let rest = site.split_once("://").map_or(site, |(_, rest)| rest);
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    rest[..end].trim_start_matches("www.")
}

fn kind(word: &str) -> Kind {
    match &*word.to_lowercase() {
        "note" | "secure note" | "securenote" => Kind::Note,
        "card" | "credit_card" | "creditcard" | "credit card" => Kind::Card,
        "identity" => Kind::Person,
        _ => Kind::Password,
    }
}

fn item(head: &[String], columns: &[Column], row: &Row, now: u64) -> Raw {
    let cells = || columns.iter().zip(row).filter(|(_, cell)| !cell.is_empty());
    let get = |wanted: Column| {
        let mut found = cells().filter(|(column, _)| **column == wanted);
        found.next().map_or("", |(_, cell)| &**cell)
    };
    let (site, kind) = (get(Column::Site), kind(get(Column::Type)));
    // LastPass marks its notes with an address that does not exist.
    let (site, kind) = match site {
        "http://sn" => ("", Kind::Note),
        site => (site, kind),
    };
    let name = Some(get(Column::Name)).filter(|name| !name.trim().is_empty());
    let mut raw = Raw::new(kind, name.unwrap_or_else(|| host(site)), now);
    raw.folder = Some(get(Column::Folder).trim())
        .filter(|folder| !folder.is_empty())
        .map(str::to_owned);
    raw.favorite = matches!(&*get(Column::Favorite).to_lowercase(), "1" | "true" | "yes");
    let (user, email) = (get(Column::User), get(Column::Email));
    let is_login = kind == Kind::Password;
    match (is_login, user.is_empty()) {
        (true, true) => raw.known("login", email),
        (true, false) => {
            raw.known("login", user);
            if email != user {
                raw.other("Email", email, false);
            }
        }
        (false, _) => {
            raw.other("user name", user, false);
            raw.other("Email", email, false);
        }
    }
    match is_login {
        true => {
            raw.known("password", get(Column::Password));
            // Several addresses stand in one cell, with a comma between them.
            let mut sites = site.split([',', '\n']).map(str::trim);
            raw.known("site", sites.next().unwrap_or_default());
            for site in sites {
                raw.other("Other website", site, false);
            }
        }
        false => {
            raw.other("password", get(Column::Password), true);
            raw.other("website", site, false);
        }
    }
    raw.known(
        if kind == Kind::Note { "text" } else { "note" },
        get(Column::Note),
    );
    raw.other("totp", get(Column::Totp), true);
    for ((name, column), cell) in head.iter().zip(columns).zip(row) {
        if *column == Column::Other {
            card_or(&mut raw, name, cell);
        }
    }
    raw
}

/// NordPass has the fields of cards and people in columns of their own.
fn card_or(raw: &mut Raw, name: &str, cell: &str) {
    let known = match (raw.kind, &*name.to_lowercase()) {
        (Kind::Card, "cardholdername") => Some("holder"),
        (Kind::Card, "cardnumber") => Some("number"),
        (Kind::Card, "cvc") => Some("code"),
        (Kind::Card, "expirydate") => Some("expires"),
        (Kind::Person, "phone_number") => Some("phone"),
        (Kind::Person, "address1") => Some("street"),
        (Kind::Person, "city") => Some("city"),
        (Kind::Person, "state") => Some("state"),
        (Kind::Person, "zipcode") => Some("zip"),
        (Kind::Person, "country") => Some("country"),
        _ => None,
    };
    match known {
        Some(label) => raw.known(label, cell),
        // Nobody knows what is in it, so it is covered.
        None => raw.other(name, cell, true),
    }
}

pub fn read(text: &str, now: u64) -> Result<Brought, Problem> {
    let first = text.lines().next().unwrap_or_default();
    let mut commas = [',', ';', '\t'].into_iter();
    let comma = commas.find(|comma| {
        let head = first
            .split(*comma)
            .map(|name| column(name.trim_matches('"')));
        let known = head.filter(|column| !matches!(column, Column::Other | Column::Useless));
        known.count() >= 2
    });
    let rows = rows(text, comma.ok_or(Problem::Unknown)?).ok_or(Problem::Damaged)?;
    let (head, rows) = rows.split_first().ok_or(Problem::Unknown)?;
    let head: Vec<String> = head.iter().map(|name| name.trim().to_owned()).collect();
    let columns: Vec<_> = head.iter().map(|name| column(name)).collect();
    if !columns
        .iter()
        .any(|c| matches!(c, Column::Password | Column::Note))
    {
        return Err(Problem::Unknown);
    }
    let mut out = Brought {
        from: maker(
            &head
                .iter()
                .map(|name| name.to_lowercase())
                .collect::<Vec<_>>(),
        ),
        items: Vec::new(),
        told: Vec::new(),
    };
    for row in rows {
        let mut raw = item(&head, &columns, row, now);
        if row.len() != head.len() {
            raw.left(
                Why::Line,
                "Its line has not as many columns as the first one. Compare it with the original.",
            );
        }
        raw.finish(&mut out);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_quotes_and_lines_inside_of_a_cell() {
        let text = "a,b\r\n\"one, \"\"two\"\"\",\"three\nfour\"\n\n,last";
        let read = rows(text, ',').unwrap();
        let read: Vec<Vec<&str>> = read
            .iter()
            .map(|row| row.iter().map(|cell| cell.as_str()).collect())
            .collect();
        let wanted = [["a", "b"], ["one, \"two\"", "three\nfour"], ["", "last"]];
        assert_eq!(read, wanted);
        assert!(rows("a,\"cut off", ',').is_none());
        assert_eq!(host("https://www.router.example/login?x"), "router.example");
    }
}
