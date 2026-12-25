// SPDX-License-Identifier: GPL-3.0-only
//! Bitwarden's JSON, which Vaultwarden writes too.

use crate::build::{Raw, month, seconds};
use crate::{Brought, Why};
use goreecloud_vault_records::kinds::Kind;
use serde_json::Value;
use std::collections::BTreeMap;

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn login(raw: &mut Raw, login: &Value) {
    raw.known("login", text(&login["username"]));
    raw.known("password", text(&login["password"]));
    let mut sites = list(&login["uris"]).iter().map(|uri| text(&uri["uri"]));
    raw.known("site", sites.next().unwrap_or_default());
    for site in sites {
        raw.other("other website", site, false);
    }
    raw.other("totp", text(&login["totp"]), true);
    if !list(&login["fido2Credentials"]).is_empty() {
        raw.left(
            Why::Passkey,
            "Its passkey was not brought along. Make a new one on the website.",
        );
    }
}

fn card(raw: &mut Raw, card: &Value) {
    raw.known("holder", text(&card["cardholderName"]));
    raw.known("number", text(&card["number"]));
    let (m, y) = (text(&card["expMonth"]), text(&card["expYear"]));
    raw.known("expires", &month(m, y));
    raw.known("code", text(&card["code"]));
    raw.other("brand", text(&card["brand"]), false);
}

fn person(raw: &mut Raw, person: &Value) {
    let lines = ["address1", "address2", "address3"].map(|part| text(&person[part]));
    let street: Vec<_> = lines.into_iter().filter(|line| !line.is_empty()).collect();
    raw.known("first-name", text(&person["firstName"]));
    raw.known("last-name", text(&person["lastName"]));
    raw.known("email", text(&person["email"]));
    raw.known("phone", text(&person["phone"]));
    raw.known("street", &street.join("\n"));
    for (from, to) in [
        ("city", "city"),
        ("state", "state"),
        ("postalCode", "zip"),
        ("country", "country"),
        ("company", "employer"),
    ] {
        raw.known(to, text(&person[from]));
    }
    for (from, to, secret) in [
        ("title", "title", false),
        ("middleName", "middle name", false),
        ("username", "user name", false),
        ("ssn", "social security number", true),
        ("passportNumber", "passport number", true),
        ("licenseNumber", "license number", true),
    ] {
        raw.other(to, text(&person[from]), secret);
    }
}

pub fn read(export: &Value, now: u64) -> Brought {
    let mut out = Brought {
        from: "Bitwarden or Vaultwarden",
        items: Vec::new(),
        told: Vec::new(),
    };
    let names = |lists: &Value| -> BTreeMap<String, String> {
        let pair = |one: &Value| (text(&one["id"]).to_owned(), text(&one["name"]).to_owned());
        list(lists).iter().map(pair).collect()
    };
    let (folders, collections) = (names(&export["folders"]), names(&export["collections"]));
    let (mut removed, mut earlier) = (0, 0);
    for item in list(&export["items"]) {
        if !item["deletedDate"].is_null() {
            removed += 1;
            continue;
        }
        let kind = match item["type"].as_u64() {
            Some(1) => Kind::Password,
            Some(2) => Kind::Note,
            Some(3) => Kind::Card,
            Some(4) => Kind::Person,
            Some(5) => Kind::SshKey,
            _ => Kind::Other,
        };
        let changed = seconds(text(&item["revisionDate"])).unwrap_or(now);
        let mut raw = Raw::new(kind, text(&item["name"]), changed);
        raw.favorite = item["favorite"] == true;
        let shared = list(&item["collectionIds"]).first();
        let folder = folders.get(text(&item["folderId"]));
        let folder = folder.or_else(|| collections.get(text(shared?)));
        raw.folder = folder.cloned().filter(|name| !name.is_empty());
        match kind {
            Kind::Password => login(&mut raw, &item["login"]),
            Kind::Card => card(&mut raw, &item["card"]),
            Kind::Person => person(&mut raw, &item["identity"]),
            Kind::SshKey => {
                raw.known("private", text(&item["sshKey"]["privateKey"]));
                raw.known("public", text(&item["sshKey"]["publicKey"]));
            }
            Kind::Other => raw.left(
                Why::Unknown,
                "Vault does not know this kind of item. Compare it with the original.",
            ),
            _ => {}
        }
        // Everything of a kind that is not known, so that nothing gets lost.
        if kind == Kind::Other {
            for (name, value) in item.as_object().into_iter().flatten() {
                for (part, value) in value.as_object().into_iter().flatten() {
                    raw.other(&format!("{name} {part}"), text(value), true);
                }
            }
        }
        let note = if kind == Kind::Note { "text" } else { "note" };
        raw.known(note, text(&item["notes"]));
        for field in list(&item["fields"]) {
            // 0 is a text, 1 is hidden, 2 is yes or no, 3 points to another field.
            if field["type"] != 3 {
                raw.other(
                    text(&field["name"]),
                    text(&field["value"]),
                    field["type"] == 1,
                );
            }
        }
        earlier += list(&item["passwordHistory"]).len();
        raw.finish(&mut out);
    }
    out.count(removed, earlier);
    out
}

impl Brought {
    /// What a person threw away before, and passwords that were replaced.
    pub(crate) fn count(&mut self, removed: usize, earlier: usize) {
        let mut tell = |why: Why, count: usize, name: &str, what: String| {
            self.told.push(crate::Told {
                name: name.into(),
                what,
                why,
                count,
            });
        };
        if removed > 0 {
            tell(
                Why::Trash,
                removed,
                "The trash",
                format!("{removed} in the trash were left there."),
            );
        }
        if earlier > 0 {
            tell(
                Why::Earlier,
                earlier,
                "Earlier passwords",
                format!("{earlier} that were replaced long ago were left out."),
            );
        }
    }
}
