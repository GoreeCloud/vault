// SPDX-License-Identifier: GPL-3.0-only
//! What the bytes of a one-time code mean, and the code of a moment.

use crate::Problem;
use goreecloud_vault_records::hidden;
use std::ops::RangeInclusive;
use totp_rs::{Algorithm, Builder};
use zeroize::Zeroizing;

const MAGIC: &[u8; 4] = b"GCVC";
const VERSION: u8 = 1;
/// By the time, as RFC 6238 says. 2 is set aside for RFC 4226, and 3 for Steam.
const BY_TIME: u8 = 1;
const DIGITS: RangeInclusive<u8> = 6..=8;
const SECONDS: RangeInclusive<u16> = 15..=300;
/// Many websites give 10 bytes, although RFC 4226 asks for 16.
const KEY: RangeInclusive<usize> = 10..=128;
const MAX_NAME: usize = 200;
/// The size of an item ID, see `docs/CHAMBER-FORMAT.md`.
const LOGIN: usize = 24;

/// Why stored bytes are not a one-time code.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Unreadable {
    /// Made by a later version of Vault. It must be left as it is.
    Newer,
    Damaged,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Function {
    #[default]
    Sha1,
    Sha256,
    Sha512,
}

impl Function {
    const ALL: [Self; 3] = [Self::Sha1, Self::Sha256, Self::Sha512];

    /// As websites write it. Some put a dash in it.
    pub fn from_name(name: &str) -> Option<Self> {
        let name = name.to_ascii_uppercase().replacen('-', "", 1);
        Self::ALL.into_iter().find(|f| f.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Sha1 => "SHA1",
            Self::Sha256 => "SHA256",
            Self::Sha512 => "SHA512",
        }
    }

    fn engine(self) -> Algorithm {
        match self {
            Self::Sha1 => Algorithm::SHA1,
            Self::Sha256 => Algorithm::SHA256,
            Self::Sha512 => Algorithm::SHA512,
        }
    }
}

/// The code of one moment. No `Debug`: it is a secret for as long as it lasts.
#[derive(Clone, Eq, PartialEq)]
pub struct Moment {
    pub now: Zeroizing<String>,
    /// The one after it.
    pub next: Zeroizing<String>,
    /// Seconds since 1970 at which `next` counts.
    pub until: u64,
}

/// No `Debug`: it would print the key.
#[derive(Clone, Eq, PartialEq)]
pub struct Code {
    service: String,
    account: String,
    function: Function,
    digits: u8,
    seconds: u16,
    key: Zeroizing<Vec<u8>>,
    /// When it was last changed: seconds since 1970.
    pub changed: u64,
    /// The login that it belongs to, which is in another chamber.
    pub login: Option<[u8; LOGIN]>,
}

fn name(text: &str) -> Result<&str, Problem> {
    let text = text.trim();
    match text.len() <= MAX_NAME && !text.contains(hidden) {
        true => Ok(text),
        false => Err(Problem::Name),
    }
}

impl Code {
    /// If only one of the two names is there, it is the service.
    pub fn new(
        [service, account]: [&str; 2],
        key: Zeroizing<Vec<u8>>,
        function: Function,
        digits: u8,
        seconds: u16,
    ) -> Result<Self, Problem> {
        let (service, account) = match (name(service)?, name(account)?) {
            ("", "") => return Err(Problem::NoName),
            ("", account) => (account, ""),
            both => both,
        };
        if !KEY.contains(&key.len()) {
            return Err(Problem::Key);
        }
        if !DIGITS.contains(&digits) || !SECONDS.contains(&seconds) {
            return Err(Problem::Setting);
        }
        Ok(Self {
            service: service.into(),
            account: account.into(),
            function,
            digits,
            seconds,
            key,
            changed: 0,
            login: None,
        })
    }

    /// Change the names without reading or replacing the key and settings.
    pub fn rename(&mut self, service: &str, account: &str) -> Result<(), Problem> {
        let (service, account) = (name(service)?, name(account)?);
        if service.is_empty() {
            return Err(Problem::NoName);
        }
        self.service = service.into();
        self.account = account.into();
        Ok(())
    }

    pub fn service(&self) -> &str {
        &self.service
    }

    /// Often an address for mail. It can be empty.
    pub fn account(&self) -> &str {
        &self.account
    }

    pub fn function(&self) -> Function {
        self.function
    }

    pub fn digits(&self) -> u8 {
        self.digits
    }

    pub fn seconds(&self) -> u16 {
        self.seconds
    }

    /// Whether both make the same codes, whatever they are called.
    pub fn same_as(&self, other: &Self) -> bool {
        (self.function, self.digits, self.seconds) == (other.function, other.digits, other.seconds)
            && self.key == other.key
    }

    pub fn at(&self, time: u64) -> Moment {
        // The rules above are looser than those of the engine: its key has to
        // have 16 bytes, and nobody can choose that.
        let engine = Builder::new()
            .with_algorithm(self.function.engine())
            .with_digits(self.digits)
            .with_step_duration(self.seconds.into())
            .with_secret(self.key.to_vec())
            .build_noncompliant();
        let until = engine.next_step(time);
        let text = |time| {
            let mut text = Zeroizing::new(String::with_capacity(16));
            text.push_str(&Zeroizing::new(engine.generate(time).to_string()));
            text
        };
        Moment {
            now: text(time),
            next: text(until),
            until,
        }
    }

    pub fn to_bytes(&self) -> Zeroizing<Vec<u8>> {
        let login = self.login.as_ref().map_or(&[][..], |login| &login[..]);
        let parts = [
            self.service.as_bytes(),
            self.account.as_bytes(),
            &self.key,
            login,
        ];
        let size = 18 + parts.iter().map(|part| 2 + part.len()).sum::<usize>();
        // Never grows, so that no partial copy is left behind.
        let mut out = Zeroizing::new(Vec::with_capacity(size));
        out.extend_from_slice(MAGIC);
        let function = match self.function {
            Function::Sha1 => 1,
            Function::Sha256 => 2,
            Function::Sha512 => 3,
        };
        out.extend_from_slice(&[VERSION, BY_TIME, function, self.digits]);
        out.extend_from_slice(&self.seconds.to_le_bytes());
        out.extend_from_slice(&self.changed.to_le_bytes());
        for part in parts {
            let length = u16::try_from(part.len()).expect("every part has a limit");
            out.extend_from_slice(&length.to_le_bytes());
            out.extend_from_slice(part);
        }
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Unreadable> {
        let rest = bytes.strip_prefix(MAGIC).ok_or(Unreadable::Damaged)?;
        let (&version, rest) = rest.split_first().ok_or(Unreadable::Damaged)?;
        if version > VERSION {
            return Err(Unreadable::Newer);
        }
        let found = Self::parse(version, rest).ok_or(Unreadable::Damaged)?;
        // One code has one form.
        match *found.to_bytes() == bytes {
            true => Ok(found),
            false => Err(Unreadable::Damaged),
        }
    }

    fn parse(version: u8, bytes: &[u8]) -> Option<Self> {
        let (&[way, function, digits], rest) = bytes.split_first_chunk()?;
        let (seconds, rest) = rest.split_first_chunk()?;
        let (changed, mut rest) = rest.split_first_chunk()?;
        if (version, way) != (VERSION, BY_TIME) {
            return None;
        }
        let mut part = || {
            let (length, after) = rest.split_first_chunk()?;
            let (part, after) = after.split_at_checked(u16::from_le_bytes(*length).into())?;
            rest = after;
            Some(part)
        };
        let [service, account, key, login] = [part()?, part()?, part()?, part()?];
        let function = Function::ALL.get(usize::from(function).checked_sub(1)?)?;
        let names = [str::from_utf8(service).ok()?, str::from_utf8(account).ok()?];
        let seconds = u16::from_le_bytes(*seconds);
        let key = Zeroizing::new(key.to_vec());
        let mut code = Self::new(names, key, *function, digits, seconds).ok()?;
        code.changed = u64::from_le_bytes(*changed);
        code.login = match login {
            [] => None,
            login => Some(login.try_into().ok()?),
        };
        Some(code)
    }
}
