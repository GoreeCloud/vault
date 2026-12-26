// SPDX-License-Identifier: GPL-3.0-only
//! What a website asks, in the JSON form that WebAuthn defines.
//!
//! Whatever Vault does not know is passed over, as WebAuthn wants it. Whatever
//! it knows has to be right.

use base64ct::{Base64UrlUnpadded, Encoding};
use serde::Deserialize;

use crate::Refusal;
use crate::entry::{MAX_ID, MAX_NAME, MAX_USER, hidden, is_address};

/// In bytes. A website that names two thousand passkeys still fits.
const MAX_REQUEST: usize = 256 * 1024;
/// What WebAuthn calls ES256.
const ES256: i64 = -7;

#[derive(Deserialize)]
struct Website {
    id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct User {
    id: String,
    name: String,
    display_name: Option<String>,
}

#[derive(Deserialize)]
struct Kind {
    #[serde(rename = "type")]
    kind: String,
    alg: i64,
}

#[derive(Deserialize)]
struct Known {
    #[serde(rename = "type")]
    kind: String,
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Wishes {
    user_verification: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Extensions {
    cred_props: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MakingJson {
    rp: Website,
    user: User,
    challenge: String,
    pub_key_cred_params: Vec<Kind>,
    exclude_credentials: Option<Vec<Known>>,
    authenticator_selection: Option<Wishes>,
    extensions: Option<Extensions>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SigningInJson {
    rp_id: Option<String>,
    challenge: String,
    allow_credentials: Option<Vec<Known>>,
    user_verification: Option<String>,
}

/// A website wants a new passkey.
pub struct Making {
    pub(crate) address: String,
    pub(crate) user: Vec<u8>,
    pub(crate) account: String,
    pub(crate) shown: String,
    /// The passkeys that the website already has for this account.
    pub(crate) known: Vec<Vec<u8>>,
    pub(crate) must_check: bool,
    pub(crate) wants_properties: bool,
}

/// A website wants somebody to sign in.
pub struct SigningIn {
    pub(crate) address: String,
    /// The passkeys that will do. Any will do if there are none here.
    pub(crate) wanted: Vec<Vec<u8>>,
    pub(crate) must_check: bool,
}

/// The address in what a browser calls the origin of a page, for example in
/// `https://login.example.org:8443`. `None` for a page without encryption, and
/// for anything that is not exactly an origin.
pub fn address_of(origin: &str) -> Option<&str> {
    let rest = origin.strip_prefix("https://")?;
    let (address, port) = match rest.split_once(':') {
        Some((address, port)) => (address, Some(port)),
        None => (rest, None),
    };
    let number =
        |port: &str| (1..=5).contains(&port.len()) && port.bytes().all(|b| b.is_ascii_digit());
    (is_address(address) && port.is_none_or(number)).then_some(address)
}

fn bytes(text: &str, longest: usize) -> Result<Vec<u8>, Refusal> {
    let bytes = Base64UrlUnpadded::decode_vec(text).map_err(|_| Refusal::Unclear)?;
    match (1..=longest).contains(&bytes.len()) {
        true => Ok(bytes),
        false => Err(Refusal::Unclear),
    }
}

/// The address that the passkey is for. A page may name its own address or one
/// above it, as `example.org` is above `shop.example.org`.
fn address(named: Option<String>, asking: &str) -> Result<String, Refusal> {
    let address = named.unwrap_or_else(|| asking.to_owned());
    let above = |rest: &str| rest.is_empty() || rest.ends_with('.');
    let allowed = is_address(asking)
        && is_address(&address)
        && asking.strip_suffix(&address).is_some_and(above);
    allowed.then_some(address).ok_or(Refusal::Address)
}

fn numbers(known: &[Known]) -> Result<Vec<Vec<u8>>, Refusal> {
    let ours = known.iter().filter(|known| known.kind == "public-key");
    ours.map(|known| bytes(&known.id, MAX_ID)).collect()
}

/// A name from a website is only shown. What nobody can see is left out, and
/// what is too long is cut, because refusing would help nobody.
fn name(text: &str) -> String {
    let mut name = String::new();
    for c in text.trim().chars().filter(|c| !hidden(*c)) {
        if name.len() + c.len_utf8() > MAX_NAME {
            break;
        }
        name.push(c);
    }
    name.trim_end().to_owned()
}

fn must(verification: &Option<String>) -> bool {
    verification.as_deref() == Some("required")
}

fn read<'a, T: Deserialize<'a>>(json: &'a str) -> Result<T, Refusal> {
    if json.len() > MAX_REQUEST {
        return Err(Refusal::Unclear);
    }
    serde_json::from_str(json).map_err(|_| Refusal::Unclear)
}

impl Making {
    /// `asking` is the address of the page, from somebody who knows it for sure.
    pub fn read(json: &str, asking: &str) -> Result<Self, Refusal> {
        let json: MakingJson = read(json)?;
        bytes(&json.challenge, MAX_REQUEST)?;
        let kinds = &json.pub_key_cred_params;
        let ours = |kind: &Kind| kind.kind == "public-key" && kind.alg == ES256;
        // An empty list means the usual kinds, and ES256 is one of them.
        if !kinds.is_empty() && !kinds.iter().any(ours) {
            return Err(Refusal::Algorithm);
        }
        Ok(Self {
            address: address(json.rp.id, asking)?,
            user: bytes(&json.user.id, MAX_USER)?,
            account: name(&json.user.name),
            shown: name(json.user.display_name.as_deref().unwrap_or_default()),
            known: numbers(&json.exclude_credentials.unwrap_or_default())?,
            must_check: json
                .authenticator_selection
                .is_some_and(|w| must(&w.user_verification)),
            wants_properties: json.extensions.is_some_and(|e| e.cred_props == Some(true)),
        })
    }

    pub fn address(&self) -> &str {
        &self.address
    }

    pub fn account(&self) -> &str {
        &self.account
    }

    /// The user's number at the website.
    pub fn user(&self) -> &[u8] {
        &self.user
    }
}

impl SigningIn {
    /// `asking` is the address of the page, from somebody who knows it for sure.
    pub fn read(json: &str, asking: &str) -> Result<Self, Refusal> {
        let json: SigningInJson = read(json)?;
        bytes(&json.challenge, MAX_REQUEST)?;
        let named = json.allow_credentials.unwrap_or_default();
        let wanted = numbers(&named)?;
        if wanted.is_empty() && !named.is_empty() {
            // It asks for something, and for nothing that is a passkey.
            return Err(Refusal::NotAsked);
        }
        Ok(Self {
            address: address(json.rp_id, asking)?,
            wanted,
            must_check: must(&json.user_verification),
        })
    }

    pub fn address(&self) -> &str {
        &self.address
    }
}
