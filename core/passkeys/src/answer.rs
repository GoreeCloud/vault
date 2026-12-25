// SPDX-License-Identifier: GPL-3.0-only
//! What the website gets back.

use base64ct::{Base64UrlUnpadded, Encoding};
use p256::ecdsa::signature::{Signer, Verifier};
use p256::ecdsa::{Signature, SigningKey, VerifyingKey};
use p256::pkcs8::EncodePublicKey;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::entry::{MAX_NAME, Passkey};
use crate::{Making, Refusal, SigningIn};

const PERSON_THERE: u8 = 0x01;
const PERSON_CHECKED: u8 = 0x04;
const CAN_BE_COPIED: u8 = 0x08;
const IS_COPIED: u8 = 0x10;
const KEY_FOLLOWS: u8 = 0x40;

/// What the website is told about this one use. It has to be true.
#[derive(Clone, Copy)]
pub struct Truth {
    /// The person was just checked, with a finger, a face or the passphrase.
    pub checked: bool,
    /// There is a copy of the passkey somewhere else, such as a backup. It says
    /// nothing about a passkey that belongs to one device.
    pub copied: bool,
}

/// A private key that the protected place of this device keeps, and that nobody
/// can read, not even Vault. It is for the curve P-256.
pub trait DeviceKey {
    /// The public half: a 4, then x and y with 32 bytes each.
    fn public(&self) -> [u8; 65];
    /// ECDSA with SHA-256 over `message`, in the form DER. `None` if the device
    /// did not sign, for example because nobody touched it.
    fn sign(&self, message: &[u8]) -> Option<Vec<u8>>;
}

/// What a website knows about a passkey that belongs to this device. The key is
/// not in here.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OnDevice {
    pub id: Vec<u8>,
    pub address: String,
    /// The user's number at the website.
    pub user: Vec<u8>,
    pub account: String,
    pub shown: String,
}

/// What the browser says about the page that is open. The website checks it.
#[derive(Clone, Copy)]
pub enum Page<'a> {
    /// The browser told us the text. It is only passed on.
    Text(&'a [u8]),
    /// The browser told us only the SHA-256 of it, and adds the text itself.
    Hash([u8; 32]),
}

impl Page<'_> {
    fn text(self) -> String {
        match self {
            Self::Text(bytes) => text(bytes),
            Self::Hash(_) => String::new(),
        }
    }

    fn hash(self) -> [u8; 32] {
        match self {
            Self::Text(bytes) => Sha256::digest(bytes).into(),
            Self::Hash(hash) => hash,
        }
    }
}

fn text(bytes: &[u8]) -> String {
    Base64UrlUnpadded::encode_string(bytes)
}

/// Says that the passkey can be copied, because backups hold it, unless it
/// belongs to this device. The counter of uses stays zero, which WebAuthn allows
/// for just that reason.
fn about(address: &str, truth: Truth, bound: bool, more: u8) -> Vec<u8> {
    let mut out = Sha256::digest(address.as_bytes()).to_vec();
    let checked = if truth.checked { PERSON_CHECKED } else { 0 };
    let copied = if truth.copied { IS_COPIED } else { 0 };
    let copies = if bound { 0 } else { CAN_BE_COPIED | copied };
    out.push(PERSON_THERE | checked | copies | more);
    out.extend_from_slice(&[0; 4]);
    out
}

fn random<const N: usize>() -> Result<Zeroizing<[u8; N]>, Refusal> {
    let mut bytes = Zeroizing::new([0; N]);
    getrandom::fill(&mut *bytes).map_err(|_| Refusal::NoRandomness)?;
    Ok(bytes)
}

fn new_key() -> Result<(SigningKey, Zeroizing<[u8; 32]>), Refusal> {
    // Nearly every number is a key. One in four billion is not.
    for _ in 0..8 {
        let bytes = random()?;
        if let Ok(key) = SigningKey::from_slice(&*bytes) {
            return Ok((key, bytes));
        }
    }
    Err(Refusal::NoRandomness)
}

/// The public key in the form that WebAuthn wants: a map with five entries.
fn public(key: &VerifyingKey) -> Vec<u8> {
    let point = key.to_sec1_point(false);
    let (x, y) = (&point.as_bytes()[1..33], &point.as_bytes()[33..]);
    // An elliptic curve (1: 2), ES256 (3: -7), P-256 (-1: 1), then -2: x and -3: y.
    [
        &[0xa5, 1, 2, 3, 0x26, 0x20, 1, 0x21, 0x58, 32][..],
        x,
        &[0x22, 0x58, 32],
        y,
    ]
    .concat()
}

/// Makes a passkey, and what the website gets. Store the passkey before the
/// website hears of it. Call this only after the person agreed to this website
/// and account.
///
/// `have` is the address and the number of every passkey that works on this
/// device: a website may already know passkeys of the other devices, and those
/// are no reason to refuse. `now` is in seconds since 1970.
pub fn make<'a>(
    asked: &Making,
    have: impl IntoIterator<Item = (&'a str, &'a [u8])>,
    truth: Truth,
    page: Page,
    now: u64,
) -> Result<(Passkey, String), Refusal> {
    may_make(asked, have, truth)?;
    let (key, bytes) = new_key()?;
    let id = new_number()?;
    let answer = made(asked, &id, key.verifying_key(), truth, false, page);
    let passkey = Passkey {
        id: id.to_vec(),
        address: asked.address.clone(),
        user: asked.user.clone(),
        account: asked.account.clone(),
        shown: asked.shown.clone(),
        name: asked.address.chars().take(MAX_NAME).collect(),
        made: now,
        key: bytes,
    };
    Ok((passkey, answer))
}

/// The number of a new passkey. A device needs it first, to find the key again.
pub fn new_number() -> Result<[u8; 32], Refusal> {
    random().map(|number| *number)
}

/// The same with a key that belongs to this device, made for the number `id`.
/// The key has to sign something first: a website must never learn of one that
/// does not work.
pub fn make_on_device<'a>(
    asked: &Making,
    have: impl IntoIterator<Item = (&'a str, &'a [u8])>,
    truth: Truth,
    page: Page,
    id: [u8; 32],
    key: &impl DeviceKey,
) -> Result<(OnDevice, String), Refusal> {
    may_make(asked, have, truth)?;
    // Too short to be anything that a website would accept.
    let (public, _) = device_signs(key, b"GoreeCloud Vault tries a new key")?;
    let answer = made(asked, &id, &public, truth, true, page);
    let passkey = OnDevice {
        id: id.to_vec(),
        address: asked.address.clone(),
        user: asked.user.clone(),
        account: asked.account.clone(),
        shown: asked.shown.clone(),
    };
    Ok((passkey, answer))
}

/// The public half and the signature, if they belong together. A website would
/// refuse a wrong one, and nobody would know why.
fn device_signs(
    key: &impl DeviceKey,
    message: &[u8],
) -> Result<(VerifyingKey, Vec<u8>), Refusal> {
    let public = VerifyingKey::from_sec1_bytes(&key.public()).map_err(|_| Refusal::Device)?;
    let signature = key.sign(message).ok_or(Refusal::Device)?;
    let right = Signature::from_der(&signature).map_err(|_| Refusal::Device)?;
    let good = public.verify(message, &right);
    good.map(|()| (public, signature))
        .map_err(|_| Refusal::Device)
}

fn may_make<'a>(
    asked: &Making,
    have: impl IntoIterator<Item = (&'a str, &'a [u8])>,
    truth: Truth,
) -> Result<(), Refusal> {
    if asked.must_check && !truth.checked {
        return Err(Refusal::NotChecked);
    }
    asked.may_have_another(have)
}

impl Making {
    /// Whether none of these is one that the website knows already. `have` is
    /// what [`make`] gets.
    pub fn may_have_another<'a>(
        &self,
        have: impl IntoIterator<Item = (&'a str, &'a [u8])>,
    ) -> Result<(), Refusal> {
        let named = |id: &[u8]| self.known.iter().any(|known| known == id);
        let mut have = have.into_iter();
        match have.any(|(address, id)| address == self.address && named(id)) {
            true => Err(Refusal::Exists),
            false => Ok(()),
        }
    }
}

fn made(
    asked: &Making,
    id: &[u8; 32],
    key: &VerifyingKey,
    truth: Truth,
    bound: bool,
    page: Page,
) -> String {
    let mut about = about(&asked.address, truth, bound, KEY_FOLLOWS);
    // Which product made the key: not told, so sixteen zeros.
    about.extend_from_slice(&[0; 16]);
    about.extend_from_slice(&[0, 32]);
    about.extend_from_slice(id);
    about.extend_from_slice(&public(key));
    let length = u8::try_from(about.len()).expect("it always has the same length");
    // {"fmt": "none", "attStmt": {}, "authData": about}
    let object = [
        &b"\xa3\x63fmt\x64none\x67attStmt\xa0\x68authData\x58"[..],
        &[length],
        &about,
    ]
    .concat();
    let public = key.to_public_key_der();
    let public = public.expect("a key of this kind always has this form");
    let results = match asked.wants_properties {
        true => json!({"credProps": {"rk": true}}),
        false => json!({}),
    };
    let response = json!({
        "clientDataJSON": page.text(),
        "attestationObject": text(&object),
        "authenticatorData": text(&about),
        "publicKey": text(public.as_bytes()),
        "publicKeyAlgorithm": -7,
        "transports": ["internal", "hybrid"],
    });
    whole(id, response, results)
}

/// Signs in. Call this only after the person agreed to this website and account.
pub fn sign(
    asked: &SigningIn,
    passkey: &Passkey,
    truth: Truth,
    page: Page,
) -> Result<String, Refusal> {
    may_sign(asked, &passkey.address, &passkey.id, truth)?;
    let about = about(&passkey.address, truth, false, 0);
    let key = SigningKey::from_slice(&*passkey.key).expect("checked when it was read");
    let signature: Signature = key.sign(&[&about[..], &page.hash()].concat());
    let signature = signature.to_der();
    Ok(signed(
        &passkey.id,
        &passkey.user,
        &about,
        signature.as_bytes(),
        page,
    ))
}

/// The same with a key that belongs to this device.
pub fn sign_on_device(
    asked: &SigningIn,
    passkey: &OnDevice,
    truth: Truth,
    page: Page,
    key: &impl DeviceKey,
) -> Result<String, Refusal> {
    may_sign(asked, &passkey.address, &passkey.id, truth)?;
    let about = about(&passkey.address, truth, true, 0);
    let message = [&about[..], &page.hash()].concat();
    let (_, signature) = device_signs(key, &message)?;
    Ok(signed(&passkey.id, &passkey.user, &about, &signature, page))
}

fn may_sign(asked: &SigningIn, address: &str, id: &[u8], truth: Truth) -> Result<(), Refusal> {
    if address != asked.address {
        return Err(Refusal::OtherWebsite);
    }
    if !asked.wants_id(id) {
        return Err(Refusal::NotAsked);
    }
    match asked.must_check && !truth.checked {
        true => Err(Refusal::NotChecked),
        false => Ok(()),
    }
}

fn signed(id: &[u8], user: &[u8], about: &[u8], signature: &[u8], page: Page) -> String {
    let response = json!({
        "clientDataJSON": page.text(),
        "authenticatorData": text(about),
        "signature": text(signature),
        "userHandle": text(user),
    });
    whole(id, response, json!({}))
}

fn whole(id: &[u8], response: Value, results: Value) -> String {
    json!({
        "id": text(id),
        "rawId": text(id),
        "type": "public-key",
        "authenticatorAttachment": "platform",
        "response": response,
        "clientExtensionResults": results,
    })
    .to_string()
}

impl SigningIn {
    /// Whether this passkey answers what the website asks.
    pub fn wants(&self, passkey: &Passkey) -> bool {
        self.address == passkey.address && self.wants_id(&passkey.id)
    }

    fn wants_id(&self, id: &[u8]) -> bool {
        self.wanted.is_empty() || self.wanted.iter().any(|wanted| wanted == id)
    }

    /// The numbers of the passkeys that will do, or none if any will.
    pub fn wanted(&self) -> &[Vec<u8>] {
        &self.wanted
    }
}
