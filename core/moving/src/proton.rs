// SPDX-License-Identifier: GPL-3.0-only
//! The JSON of Proton Pass, alone or in the ZIP file that it writes.

use crate::build::{Raw, month};
use crate::{Brought, Why};
use goreecloud_vault_records::kinds::Kind;
use serde_json::Value;

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn login(raw: &mut Raw, content: &Value) {
    // Until 2024 there was one field for both.
    let old = text(&content["username"]);
    let (email, user) = (text(&content["itemEmail"]), text(&content["itemUsername"]));
    let mut names = [user, email, old]
        .into_iter()
        .filter(|name| !name.is_empty());
    let first = names.next().unwrap_or_default();
    raw.known("login", first);
    if !email.is_empty() && email != first {
        raw.other("email", email, false);
    }
    raw.known("password", text(&content["password"]));
    let mut sites = list(&content["urls"]).iter().map(text);
    raw.known("site", sites.next().unwrap_or_default());
    for site in sites {
        raw.other("other website", site, false);
    }
    raw.other("totp", text(&content["totpUri"]), true);
    if !list(&content["passkeys"]).is_empty() {
        raw.left(
            Why::Passkey,
            "Its passkey was not brought along. Make a new one on the website.",
        );
    }
}

fn card(raw: &mut Raw, content: &Value) {
    raw.known("holder", text(&content["cardholderName"]));
    raw.known("number", text(&content["number"]));
    raw.known("code", text(&content["verificationNumber"]));
    raw.known("pin", text(&content["pin"]));
    // `2027-04`, or in old files `042027`.
    let expires = text(&content["expirationDate"]);
    match (expires.len(), expires.get(..2), expires.get(2..)) {
        (6, Some(m), Some(y)) => raw.known("expires", &month(m, y)),
        _ => raw.known("expires", expires),
    }
}

fn person(raw: &mut Raw, content: &Value) {
    let known = [
        ("firstName", "first-name"),
        ("lastName", "last-name"),
        ("birthdate", "birthday"),
        ("email", "email"),
        ("phoneNumber", "phone"),
        ("streetAddress", "street"),
        ("city", "city"),
        ("stateOrProvince", "state"),
        ("zipOrPostalCode", "zip"),
        ("countryOrRegion", "country"),
        ("company", "employer"),
    ];
    for (from, to) in known {
        raw.known(to, text(&content[from]));
    }
    for (name, value) in content.as_object().into_iter().flatten() {
        if known.iter().any(|(from, _)| from == name) {
            continue;
        }
        if let Some(value) = value.as_str() {
            let secret = matches!(
                &**name,
                "socialSecurityNumber" | "passportNumber" | "licenseNumber"
            );
            raw.other(&spaced(name), value, secret);
        }
        if name.starts_with("extra") {
            extra(raw, list(value));
        }
    }
}

/// `socialSecurityNumber` as a person reads it.
fn spaced(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_uppercase() {
            out.push(' ');
        }
        out.extend(c.to_lowercase());
    }
    out
}

fn extra(raw: &mut Raw, fields: &[Value]) {
    for field in fields {
        let data = &field["data"];
        let (name, sort) = (text(&field["fieldName"]), text(&field["type"]));
        match sort {
            "totp" => raw.other(name, text(&data["totpUri"]), true),
            "timestamp" => raw.other(name, text(&data["timestamp"]), false),
            _ => raw.other(name, text(&data["content"]), sort != "text"),
        }
    }
}

pub fn read(export: &Value, now: u64) -> Brought {
    let mut out = Brought {
        from: "Proton Pass",
        items: Vec::new(),
        told: Vec::new(),
    };
    let mut removed = 0;
    for vault in export["vaults"]
        .as_object()
        .into_iter()
        .flat_map(|v| v.values())
    {
        let folder = text(&vault["name"]);
        for item in list(&vault["items"]) {
            if item["state"] == 2 {
                removed += 1;
                continue;
            }
            let (data, content) = (&item["data"], &item["data"]["content"]);
            let sort = text(&data["type"]);
            let kind = match sort {
                "login" => Kind::Password,
                "note" => Kind::Note,
                "creditCard" => Kind::Card,
                "identity" => Kind::Person,
                "wifi" => Kind::Wifi,
                "sshKey" => Kind::SshKey,
                _ => Kind::Other,
            };
            let meta = &data["metadata"];
            let changed = item["modifyTime"].as_u64().unwrap_or(now);
            let mut raw = Raw::new(kind, text(&meta["name"]), changed);
            raw.folder = Some(folder.to_owned()).filter(|name| !name.is_empty());
            raw.favorite = item["pinned"] == true;
            match kind {
                Kind::Password => login(&mut raw, content),
                Kind::Card => card(&mut raw, content),
                Kind::Person => person(&mut raw, content),
                Kind::Wifi => {
                    raw.known("network", text(&content["ssid"]));
                    raw.known("password", text(&content["password"]));
                }
                Kind::SshKey => {
                    raw.known("private", text(&content["privateKey"]));
                    raw.known("public", text(&content["publicKey"]));
                }
                _ => {}
            }
            if sort == "alias" {
                raw.other("email alias", text(&item["aliasEmail"]), false);
                raw.left(
                    Why::Alias,
                    "Proton forwards the mail of this alias. It ends if you give up Proton.",
                );
            }
            for section in list(&content["sections"]) {
                extra(&mut raw, list(&section["sectionFields"]));
            }
            extra(&mut raw, list(&data["extraFields"]));
            let note = if kind == Kind::Note { "text" } else { "note" };
            raw.known(note, text(&meta["note"]));
            if !list(&item["files"]).is_empty() {
                raw.left(
                    Why::File,
                    "Files that were attached to it were not brought along.",
                );
            }
            raw.finish(&mut out);
        }
    }
    out.count(removed, 0);
    out
}
