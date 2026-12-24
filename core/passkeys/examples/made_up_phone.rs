// SPDX-License-Identifier: GPL-3.0-only
//! Stands in for a phone with a vault, for `qualification/passkeys`.
//!
//! It reads one request in each line and answers in one line. The passkeys are
//! made up, stay in memory, and are gone when the program ends.

use std::io::{self, BufRead, Write};

use goreecloud_vault_passkeys::{Making, Page, Passkey, Refusal, SigningIn, Truth, make, sign};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
struct Request {
    make: bool,
    page: String,
    asked: String,
    text: String,
    checked: bool,
    copied: bool,
}

fn main() -> io::Result<()> {
    let mut vault: Vec<Passkey> = Vec::new();
    for line in io::stdin().lock().lines() {
        let request: Request = serde_json::from_str(&line?)?;
        let truth = Truth {
            checked: request.checked,
            copied: request.copied,
        };
        let page = Page::Text(request.text.as_bytes());
        let answer = if request.make {
            Making::read(&request.asked, &request.page).and_then(|asked| {
                let (passkey, answer) = make(&asked, &vault, truth, page, 0)?;
                // As it would come back from the vault.
                let stored = Passkey::from_bytes(&passkey.to_bytes());
                vault.push(stored.ok().expect("what was just written"));
                Ok(answer)
            })
        } else {
            SigningIn::read(&request.asked, &request.page).and_then(|asked| {
                let mut newest = vault.iter().rev();
                match newest.find(|passkey| asked.wants(passkey)) {
                    Some(passkey) => sign(&asked, passkey, truth, page),
                    None => Err(Refusal::NotAsked),
                }
            })
        };
        let line = match answer {
            Ok(answer) => json!({"answer": answer}),
            Err(refusal) => json!({"refused": refusal.website_name()}),
        };
        writeln!(io::stdout(), "{line}")?;
    }
    Ok(())
}
