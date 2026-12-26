// SPDX-License-Identifier: GPL-3.0-only
//! Stands in for a phone with a vault, for `qualification/passkeys`.
//!
//! It reads one request in each line and answers in one line. The passkeys are
//! made up, stay in memory, and are gone when the program ends.

use std::io::{self, BufRead, Write};

use goreecloud_vault_passkeys::{
    DeviceKey, Making, OnDevice, Page, Passkey, Refusal, SigningIn, Truth, make, make_on_device,
    new_number, sign, sign_on_device,
};
use p256::ecdsa::{Signature, SigningKey, signature::Signer};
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
    /// With a key that belongs to this phone.
    #[serde(default)]
    bound: bool,
}

/// Plays the protected place of a phone. It protects nothing.
struct Chip(SigningKey);

impl DeviceKey for Chip {
    fn public(&self) -> [u8; 65] {
        let point = self.0.verifying_key().to_sec1_point(false);
        point.as_bytes().try_into().expect("it was not shortened")
    }

    fn sign(&self, message: &[u8]) -> Option<Vec<u8>> {
        let signature: Signature = self.0.sign(message);
        Some(signature.to_der().as_bytes().to_vec())
    }
}

fn chip() -> Chip {
    loop {
        let mut bytes = [0; 32];
        getrandom::fill(&mut bytes).expect("random numbers");
        if let Ok(key) = SigningKey::from_slice(&bytes) {
            return Chip(key);
        }
    }
}

fn main() -> io::Result<()> {
    let mut vault: Vec<Passkey> = Vec::new();
    let mut phone: Vec<(OnDevice, Chip)> = Vec::new();
    for line in io::stdin().lock().lines() {
        let request: Request = serde_json::from_str(&line?)?;
        let truth = Truth {
            checked: request.checked,
            copied: request.copied,
        };
        let page = Page::Text(request.text.as_bytes());
        let answer = if request.bound && request.make {
            Making::read(&request.asked, &request.page).and_then(|asked| {
                let chip = chip();
                let have = phone.iter().map(|(p, _)| (&*p.address, &p.id[..]));
                let (passkey, answer) =
                    make_on_device(&asked, have, truth, page, new_number()?, &chip)?;
                phone.push((passkey, chip));
                Ok(answer)
            })
        } else if request.bound {
            SigningIn::read(&request.asked, &request.page).and_then(|asked| {
                let (passkey, chip) = phone.last().ok_or(Refusal::NotAsked)?;
                sign_on_device(&asked, passkey, truth, page, chip)
            })
        } else if request.make {
            Making::read(&request.asked, &request.page).and_then(|asked| {
                let have = vault.iter().map(|p| (p.address(), p.id()));
                let (passkey, answer) = make(&asked, have, truth, page, 0)?;
                // As it would come back from the vault.
                let stored = Passkey::from_bytes(&passkey.to_bytes());
                vault.push(stored.expect("what was just written"));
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
