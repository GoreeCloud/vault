// SPDX-License-Identifier: GPL-3.0-only
//! The link that a website puts into its square code, and a key that was typed.

use crate::{Code, Function, Other, Problem};
use totp_rs::Secret;
use zeroize::Zeroizing;

/// No website needs that much.
const MAX_LINK: usize = 2048;

/// What somebody typed, or a link says. Nothing means the usual.
#[derive(Clone, Default)]
pub struct Typed {
    pub service: String,
    pub account: String,
    pub key: Zeroizing<String>,
    pub function: Function,
    pub digits: Option<u8>,
    pub seconds: Option<u16>,
}

/// Spaces, dashes, small letters and the signs at the end do not matter.
fn key(text: &str) -> Result<Zeroizing<Vec<u8>>, Problem> {
    let mut plain = Zeroizing::new(String::with_capacity(text.len()));
    let seen = text.trim_end_matches(['=', ' ', '-']).chars();
    plain.extend(
        seen.filter(|c| !matches!(c, ' ' | '-'))
            .map(|c| c.to_ascii_uppercase()),
    );
    let good = |c| matches!(c, 'A'..='Z' | '2'..='7');
    // A last group of these lengths cannot come from whole bytes.
    if plain.is_empty() || !plain.chars().all(good) || matches!(plain.len() % 8, 1 | 3 | 6) {
        return Err(Problem::Key);
    }
    let secret = Secret::try_from_base32(plain.as_str()).map_err(|_| Problem::Key)?;
    Ok(Zeroizing::new(secret.as_bytes().to_vec()))
}

pub fn typed(typed: &Typed) -> Result<Code, Problem> {
    let names = [typed.service.as_str(), typed.account.as_str()];
    let (digits, seconds) = (typed.digits.unwrap_or(6), typed.seconds.unwrap_or(30));
    Code::new(names, key(&typed.key)?, typed.function, digits, seconds)
}

/// The text behind `%41`. In a setting, a plus sign stands for a space.
fn decoded(text: &str, setting: bool) -> Result<Zeroizing<String>, Problem> {
    let mut out = Zeroizing::new(Vec::with_capacity(text.len()));
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        out.push(match byte {
            b'%' => {
                let pair = [bytes.next(), bytes.next()];
                let digit = |b: Option<u8>| char::from(b?).to_digit(16);
                let [Some(high), Some(low)] = pair.map(digit) else {
                    return Err(Problem::Unclear);
                };
                u8::try_from(high * 16 + low).map_err(|_| Problem::Unclear)?
            }
            b'+' if setting => b' ',
            byte => byte,
        });
    }
    let text = str::from_utf8(&out).map_err(|_| Problem::Unclear)?;
    Ok(Zeroizing::new(text.to_owned()))
}

/// The rest of `text` after this beginning, in small or large letters.
fn after<'a>(text: &'a str, start: &str) -> Option<&'a str> {
    let (head, rest) = text.split_at_checked(start.len())?;
    head.eq_ignore_ascii_case(start).then_some(rest)
}

fn number<T: std::str::FromStr>(text: &str) -> Result<T, Problem> {
    let digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let number = text.parse().ok().filter(|_| digits);
    number.ok_or(Problem::Setting)
}

/// Read what a square code or a link says: `otpauth://totp/Service:account?...`.
///
/// The names in it are only what the website claims. A setting that is not
/// known, such as the address of a picture, is left out and never followed.
pub fn read(text: &str) -> Result<Code, Problem> {
    let text = text.trim();
    let others = [
        ("otpauth-migration:", Other::Export),
        ("wifi:", Other::WiFi),
        ("fido:", Other::Passkey),
        ("https://", Other::Website),
        ("http://", Other::Website),
    ];
    let Some(rest) = after(text, "otpauth://") else {
        let other = others
            .iter()
            .find(|(start, _)| after(text, start).is_some());
        return Err(Problem::Other(
            other.map_or(Other::Unknown, |(_, what)| *what),
        ));
    };
    if text.len() > MAX_LINK {
        return Err(Problem::Unclear);
    }
    if after(rest, "hotp/").is_some() {
        return Err(Problem::Counts);
    }
    let rest = after(rest, "totp/").ok_or(Problem::Unclear)?;
    let (label, settings) = rest.split_once('?').ok_or(Problem::Unclear)?;
    // A part of the page is no part of the link.
    let settings = settings.split('#').next().unwrap_or_default();
    let label = decoded(label, false)?;
    let mut found = Typed::default();
    match label.split_once(':') {
        Some((service, account)) => {
            found.service = service.into();
            found.account = account.into();
        }
        None => found.account = label.to_string(),
    }
    let mut seen = Vec::new();
    let mut has_key = false;
    for setting in settings.split('&').filter(|setting| !setting.is_empty()) {
        let (name, value) = setting.split_once('=').ok_or(Problem::Unclear)?;
        let name = name.to_ascii_lowercase();
        let known = ["secret", "issuer", "algorithm", "digits", "period"];
        if !known.contains(&&*name) {
            continue;
        }
        if seen.contains(&name) {
            return Err(Problem::Unclear); // nobody knows which one counts
        }
        let value = decoded(value, true)?;
        match &*name {
            "secret" => {
                found.key = value;
                has_key = true;
            }
            "issuer" if value.trim().is_empty() => {}
            "issuer" => found.service = value.to_string(),
            "algorithm" => {
                found.function = Function::from_name(&value).ok_or(Problem::Function)?;
            }
            "digits" => found.digits = Some(number(&value)?),
            _ => found.seconds = Some(number(&value)?),
        }
        seen.push(name);
    }
    match has_key {
        true => typed(&found),
        false => Err(Problem::Unclear),
    }
}
