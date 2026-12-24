// SPDX-License-Identifier: GPL-3.0-only
//! What the bytes of a passkey mean.

use p256::ecdsa::SigningKey;
use zeroize::Zeroizing;

const MAGIC: &[u8; 4] = b"GCVK";
const VERSION: u8 = 1;
/// ECDSA with the curve P-256 and SHA-256, which WebAuthn calls -7.
const ES256: u8 = 1;
/// WebAuthn allows no longer ones.
pub(crate) const MAX_ID: usize = 1023;
pub(crate) const MAX_USER: usize = 64;
pub(crate) const MAX_ADDRESS: usize = 253;
/// Of each name, in bytes.
pub(crate) const MAX_NAME: usize = 200;

/// Why stored bytes are not a passkey.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Unreadable {
    /// Made by a later version of Vault. It must be left as it is.
    Newer,
    Damaged,
}

/// No `Debug`: it would print the private key.
#[derive(Clone, Eq, PartialEq)]
pub struct Passkey {
    pub(crate) id: Vec<u8>,
    pub(crate) address: String,
    pub(crate) user: Vec<u8>,
    pub(crate) account: String,
    pub(crate) shown: String,
    pub(crate) name: String,
    pub(crate) made: u64,
    pub(crate) key: Zeroizing<[u8; 32]>,
}

/// The address of a website as WebAuthn uses it: a domain in small letters.
/// Letters outside of ASCII have to come in their `xn--` form.
pub fn is_address(text: &str) -> bool {
    let label = |label: &str| {
        let small = |b: &u8| b.is_ascii_lowercase() || b.is_ascii_digit();
        let bytes = label.as_bytes();
        (1..=63).contains(&bytes.len())
            && bytes.first().is_some_and(small)
            && bytes.last().is_some_and(small)
            && bytes.iter().all(|b| small(b) || *b == b'-')
    };
    let last = text.rsplit('.').next().unwrap_or_default();
    text.len() <= MAX_ADDRESS
        && text.split('.').all(label)
        // A number for a computer is not the address of a website.
        && !last.bytes().all(|b| b.is_ascii_digit())
        && (text.contains('.') || text == "localhost")
}

/// A character that nobody can see, or one that changes how the text around it
/// looks. It could make one account look like another.
pub(crate) fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{feff}')
        || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}')
        || matches!(c, '\u{2060}'..='\u{206f}' | '\u{e0000}'..='\u{e007f}')
}

fn is_name(text: &str) -> bool {
    text.len() <= MAX_NAME && !text.contains(hidden)
}

impl Passkey {
    /// The number by which the website knows this passkey.
    pub fn id(&self) -> &[u8] {
        &self.id
    }

    pub fn address(&self) -> &str {
        &self.address
    }

    /// The account, as the website called it.
    pub fn account(&self) -> &str {
        &self.account
    }

    /// The name of the person, as the website had it. It can be empty.
    pub fn shown(&self) -> &str {
        &self.shown
    }

    /// The name that the person gave. At first it is the address.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Seconds since 1970, by the clock of the device that made it.
    pub fn made(&self) -> u64 {
        self.made
    }

    /// Whether it was changed. An empty name, one that is too long and one with
    /// a hidden character are refused.
    pub fn rename(&mut self, name: &str) -> bool {
        let good = is_name(name) && !name.trim().is_empty();
        if good {
            name.clone_into(&mut self.name);
        }
        good
    }

    pub fn to_bytes(&self) -> Zeroizing<Vec<u8>> {
        let parts: [&[u8]; 7] = [
            &self.id,
            self.address.as_bytes(),
            &self.user,
            self.account.as_bytes(),
            self.shown.as_bytes(),
            self.name.as_bytes(),
            &*self.key,
        ];
        let size = 4 + 1 + 1 + 8 + parts.iter().map(|part| 2 + part.len()).sum::<usize>();
        // Never grows, so that no partial copy is left behind.
        let mut out = Zeroizing::new(Vec::with_capacity(size));
        out.extend_from_slice(MAGIC);
        out.push(VERSION);
        out.push(ES256);
        out.extend_from_slice(&self.made.to_le_bytes());
        for part in parts {
            let length = u16::try_from(part.len()).expect("every part has a limit");
            out.extend_from_slice(&length.to_le_bytes());
            out.extend_from_slice(part);
        }
        out
    }

    /// Accepts exactly what [`Self::to_bytes`] writes.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Unreadable> {
        let rest = bytes.strip_prefix(MAGIC).ok_or(Unreadable::Damaged)?;
        let (&version, rest) = rest.split_first().ok_or(Unreadable::Damaged)?;
        match version {
            VERSION => Self::read(rest).ok_or(Unreadable::Damaged),
            later if later > VERSION => Err(Unreadable::Newer),
            _ => Err(Unreadable::Damaged),
        }
    }

    fn read(rest: &[u8]) -> Option<Self> {
        let rest = rest.strip_prefix(&[ES256])?;
        let (made, mut rest) = rest.split_first_chunk::<8>()?;
        let mut part = || {
            let (length, after) = rest.split_first_chunk::<2>()?;
            let (part, after) = after.split_at_checked(u16::from_le_bytes(*length).into())?;
            rest = after;
            Some(part)
        };
        let text = |part: &[u8]| str::from_utf8(part).ok().map(str::to_owned);
        let passkey = Self {
            id: part()?.to_vec(),
            address: text(part()?)?,
            user: part()?.to_vec(),
            account: text(part()?)?,
            shown: text(part()?)?,
            name: text(part()?)?,
            made: u64::from_le_bytes(*made),
            key: Zeroizing::new(part()?.try_into().ok()?),
        };
        let good = rest.is_empty()
            && (1..=MAX_ID).contains(&passkey.id.len())
            && (1..=MAX_USER).contains(&passkey.user.len())
            && is_address(&passkey.address)
            && [&passkey.account, &passkey.shown, &passkey.name]
                .into_iter()
                .all(|name| is_name(name))
            && !passkey.name.trim().is_empty()
            && SigningKey::from_slice(&*passkey.key).is_ok();
        good.then_some(passkey)
    }
}
