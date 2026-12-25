// SPDX-License-Identifier: GPL-3.0-only
//! The unencrypted export of 1Password 8 (`.1pux`).

use crate::build::{Raw, day, month};
use crate::{Brought, Why};
use goreecloud_vault_records::kinds::Kind;
use serde_json::Value;

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// The numbers that 1Password gives its categories. Its page about the format
/// names only the first one.
fn kind(category: &str) -> Kind {
    match category {
        "001" | "005" => Kind::Password,
        "002" => Kind::Card,
        "003" => Kind::Note,
        "004" => Kind::Person,
        "006" | "103" | "104" | "106" | "108" => Kind::Document,
        "100" => Kind::License,
        "101" => Kind::Bank,
        "102" => Kind::Database,
        "105" | "107" => Kind::Membership,
        "109" => Kind::Wifi,
        "110" => Kind::Server,
        "111" => Kind::Email,
        "112" => Kind::Token,
        "113" => Kind::Medical,
        "114" => Kind::SshKey,
        "115" => Kind::Wallet,
        _ => Kind::Other,
    }
}

/// Which field of Vault a field of 1Password is, by its ID there.
fn field(kind: Kind, id: &str) -> Option<&'static str> {
    Some(match (kind, id) {
        (Kind::Card, "cardholder") => "holder",
        (Kind::Card, "ccnum") => "number",
        (Kind::Card, "cvv") => "code",
        (Kind::Card, "expiry") => "expires",
        (Kind::Card, "pin") => "pin",
        (Kind::Card, "bank") => "bank",
        (Kind::Card, "phoneTollFree") => "phone",
        (Kind::Bank, "bankName") => "bank",
        (Kind::Bank, "owner") => "holder",
        (Kind::Bank, "accountType") => "type",
        (Kind::Bank, "accountNo") => "account",
        (Kind::Bank, "routingNo") => "routing",
        (Kind::Bank, "iban") => "iban",
        (Kind::Bank, "swift") => "bic",
        (Kind::Bank, "telephonePin") => "pin",
        (Kind::Bank, "branchPhone") => "phone",
        (Kind::Person, "firstname") => "first-name",
        (Kind::Person, "lastname") => "last-name",
        (Kind::Person, "birthdate") => "birthday",
        (Kind::Person, "email") => "email",
        (Kind::Person, "defphone") => "phone",
        (Kind::Person, "company") => "employer",
        (Kind::Document, "number") => "number",
        (Kind::Document, "fullname" | "name") => "holder",
        (Kind::Document, "issuing_country" | "country" | "state") => "country",
        (Kind::Document, "issue_date") => "issued",
        (Kind::Document, "expiry_date" | "expires") => "expires",
        (Kind::Document, "class") => "classes",
        (Kind::License, "reg_code") => "key",
        (Kind::License, "reg_name") => "holder",
        (Kind::License, "product_version") => "version",
        (Kind::Membership, "org_name" | "company_name") => "organization",
        (Kind::Membership, "membership_no") => "number",
        (Kind::Membership, "member_name") => "holder",
        (Kind::Membership, "expiry_date") => "expires",
        (Kind::Wifi, "network_name") => "network",
        (Kind::Wifi, "wireless_password") => "password",
        (Kind::Wifi, "server") => "router",
        (Kind::Wifi, "password") => "router-password",
        (Kind::Server, "url") => "address",
        (Kind::Server | Kind::Database, "username") => "login",
        (Kind::Server | Kind::Database, "password") => "password",
        (Kind::Database, "database_type") => "type",
        (Kind::Database, "hostname") => "address",
        (Kind::Database, "port") => "port",
        (Kind::Database, "database") => "database",
        (Kind::Email, "pop_username") => "address",
        (Kind::Email, "pop_password") => "password",
        (Kind::Email, "pop_server") => "incoming",
        (Kind::Email, "smtp_server") => "outgoing",
        (Kind::Token, "credential") => "token",
        (Kind::Token, "expires") => "expires",
        (Kind::Wallet, "recoveryPhrase") => "words",
        (Kind::Wallet, "walletAddress") => "address",
        _ => return None,
    })
}

/// The text of a value, which stands under the name of its type.
fn spoken(sort: &str, value: &Value) -> String {
    match (sort, value) {
        ("date", Value::Number(at)) => at.as_i64().map(day).unwrap_or_default(),
        ("monthYear", Value::Number(both)) => {
            let both = both.as_u64().unwrap_or_default();
            month(&(both % 100).to_string(), &(both / 100).to_string())
        }
        ("email", Value::Object(email)) => email.get("email_address").map_or("", text).to_owned(),
        (_, Value::String(text)) => text.clone(),
        (_, Value::Number(number)) => number.to_string(),
        (_, Value::Bool(yes)) => if *yes { "Yes" } else { "No" }.to_owned(),
        _ => String::new(),
    }
}

fn section_field(raw: &mut Raw, one: &Value) {
    let (id, title) = (text(&one["id"]), text(&one["title"]));
    let Some((sort, value)) = one["value"].as_object().and_then(|v| v.iter().next()) else {
        return;
    };
    let named = if title.is_empty() { id } else { title };
    match &**sort {
        "address" => {
            for (from, to) in [
                ("street", "street"),
                ("city", "city"),
                ("state", "state"),
                ("zip", "zip"),
                ("country", "country"),
            ] {
                match raw.kind == Kind::Person {
                    true => raw.known(to, text(&value[from])),
                    false => raw.other(&format!("{named} {to}"), text(&value[from]), false),
                }
            }
            return;
        }
        "sshKey" => {
            raw.known("private", text(&value["privateKey"]));
            raw.known("public", text(&value["metadata"]["publicKey"]));
            return;
        }
        "file" => {
            raw.left(
                Why::File,
                "A file that was attached to it was not brought along.",
            );
            return;
        }
        "reference" => {
            raw.left(
                Why::Pointer,
                "It pointed to another item. Vault cannot keep that yet.",
            );
            return;
        }
        _ => {}
    }
    let said = spoken(sort, value);
    match field(raw.kind, id) {
        Some(label) => raw.known(label, &said),
        None if sort == "totp" => raw.other("totp", &said, true),
        None => {
            let secret = matches!(&**sort, "concealed" | "creditCardNumber");
            raw.other(named, &said, secret);
        }
    }
}

fn item(item: &Value, vault: &str, now: u64) -> Raw {
    let category = text(&item["categoryUuid"]);
    let (details, overview) = (&item["details"], &item["overview"]);
    let changed = item["updatedAt"].as_u64().unwrap_or(now);
    let mut raw = Raw::new(kind(category), text(&overview["title"]), changed);
    raw.favorite = item["favIndex"].as_u64().unwrap_or(0) > 0;
    raw.folder = Some(vault.to_owned()).filter(|name| !name.is_empty());
    match category {
        "103" => raw.known("type", "Driver's license"),
        "106" => raw.known("type", "Passport"),
        "108" => raw.known("type", "Social security number"),
        _ => {}
    }
    // Next to user name and password there can be anything else of the page.
    for one in list(&details["loginFields"]) {
        let value = text(&one["value"]);
        match text(&one["designation"]) {
            "username" => raw.known("login", value),
            "password" => raw.known("password", value),
            _ => {
                let secret = one["fieldType"] == "P" || one["type"] == "P";
                raw.other(text(&one["name"]), value, secret);
            }
        }
    }
    // A password alone stands apart from the fields.
    raw.known_if_new("password", text(&details["password"]));
    if raw.kind == Kind::Password {
        let first = text(&overview["url"]);
        raw.known("site", first);
        for site in list(&overview["urls"]) {
            let site = text(&site["url"]);
            if site != first {
                raw.other("other website", site, false);
            }
        }
    }
    let note = if raw.kind == Kind::Note {
        "text"
    } else {
        "note"
    };
    raw.known(note, text(&details["notesPlain"]));
    for section in list(&details["sections"]) {
        for one in list(&section["fields"]) {
            section_field(&mut raw, one);
        }
    }
    let tags: Vec<_> = list(&overview["tags"]).iter().map(text).collect();
    raw.other("tags", &tags.join(", "), false);
    if !list(&details["passkeys"]).is_empty() || details["passkey"].is_object() {
        raw.left(
            Why::Passkey,
            "Its passkey was not brought along. Make a new one on the website.",
        );
    }
    if item["file"].is_object() || details["documentAttributes"].is_object() {
        raw.left(Why::File, "The file in it was not brought along.");
    }
    if item["state"] == "archived" {
        raw.other("archived", "Yes", false);
    }
    raw
}

pub fn read(export: &Value, now: u64) -> Brought {
    let mut out = Brought {
        from: "1Password",
        items: Vec::new(),
        told: Vec::new(),
    };
    let accounts = list(&export["accounts"]).iter();
    let mut earlier = 0;
    for vault in accounts.flat_map(|account| list(&account["vaults"])) {
        let name = text(&vault["attrs"]["name"]);
        for one in list(&vault["items"]) {
            // Early versions of this file had one more level.
            let one = if one["item"].is_object() {
                &one["item"]
            } else {
                one
            };
            earlier += list(&one["details"]["passwordHistory"]).len();
            item(one, name, now).finish(&mut out);
        }
    }
    out.count(0, earlier);
    out
}
