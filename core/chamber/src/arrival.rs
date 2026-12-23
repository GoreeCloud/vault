// SPDX-License-Identifier: GPL-3.0-only
//! Letting a new device in, and nobody else's.
//!
//! The new device makes a secret of its own for the server and shows a code that
//! belongs to it. A person reads the code there and types it on a device that
//! already shares the chamber. The person carries it, so a server in between
//! cannot put another device in its place: that one has another code. Only then
//! may the new device fetch a sealed copy, and it opens that with the passphrase.
//! Another chamber would not open.
//!
//! The code is no secret. It is long because somebody in between could make one
//! device after another until its code is the same, if it were short. See
//! `docs/ADDING-DEVICES.md`.

use crate::roster::DeviceName;
use crate::written;
use blake2::{Blake2b512, Digest};

const KIND: &[u8; 8] = b"GCVDEVIC";
/// How long a person has to type the code, in seconds.
pub const WELCOME_LASTS: u64 = 600;

/// What a new device asks for. The server carries it and can change it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Request {
    pub name: DeviceName,
    /// What the server will know the device by: the digest of a random secret
    /// that never leaves the device.
    pub proof: [u8; 32],
}

/// 128 bits that stand for one request, written like a recovery key.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DeviceCode([u8; 16]);

impl DeviceCode {
    pub fn to_text(self) -> String {
        written::write(KIND, &self.0).to_string()
    }

    /// `None` means a typing mistake, or something else such as a recovery key.
    pub fn parse(text: &str) -> Option<Self> {
        written::read(KIND, text).map(|bytes| Self(*bytes))
    }
}

impl Request {
    pub fn to_bytes(&self) -> Vec<u8> {
        [KIND, &self.proof[..], self.name.as_str().as_bytes()].concat()
    }

    /// Only bytes that [`Request::to_bytes`] could have made.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let (proof, name) = bytes.strip_prefix(KIND)?.split_first_chunk()?;
        Some(Self {
            name: DeviceName::new(str::from_utf8(name).ok()?)?,
            proof: *proof,
        })
    }

    /// The name counts too, so that nobody can change what the person reads.
    pub fn code(&self) -> DeviceCode {
        let hash = Blake2b512::digest(self.to_bytes());
        let mut code = [0; 16];
        code.copy_from_slice(&hash[..16]);
        DeviceCode(code)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NotWelcome {
    /// No request has this code. It has not arrived, or somebody changed it.
    Unknown,
    /// The person took too long, or the clock was changed. Start again.
    TooLate,
}

/// A person said on this device that they want to add another one. Without that
/// no request is shown, so nobody can surprise a person with one.
#[derive(Debug)]
pub struct Welcome {
    since: u64,
}

impl Welcome {
    /// `now` in seconds, by any clock that this device keeps using.
    pub fn start(now: u64) -> Self {
        Self { since: now }
    }

    /// The one request that the typed code belongs to. A welcome lets one device
    /// in: this uses it up, whatever the answer is.
    pub fn admit(
        self,
        requests: &[Request],
        typed: DeviceCode,
        now: u64,
    ) -> Result<Request, NotWelcome> {
        let waited = now.checked_sub(self.since).ok_or(NotWelcome::TooLate)?;
        if waited >= WELCOME_LASTS {
            return Err(NotWelcome::TooLate);
        }
        let mut found = requests.iter().filter(|request| request.code() == typed);
        found.next().cloned().ok_or(NotWelcome::Unknown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(name: &str, proof: u8) -> Request {
        Request {
            name: DeviceName::new(name).unwrap(),
            proof: [proof; 32],
        }
    }

    #[test]
    fn a_code_has_one_fixed_meaning() {
        let code = request("phone", 7).code();
        let text = code.to_text();
        // Worked out separately, in Python.
        assert_eq!(text, "TA95-753H-XXXT-G9A1-6HT1-ENHT-VPMS-YVDY");
        assert_eq!(DeviceCode::parse(&text), Some(code));
        let sloppy = text.to_lowercase().replace('-', " ").replace('0', "o");
        assert_eq!(DeviceCode::parse(&sloppy.replace('1', "l")), Some(code));
        assert_eq!(DeviceCode::parse(&text[..38]), None);
    }

    /// Whatever somebody changes on the way, the code is another one.
    #[test]
    fn every_part_of_a_request_counts() {
        let good = request("phone", 7);
        let mut changed = vec![request("phone 2", 7), request("Phone", 7)];
        changed.extend((0..256).map(|bit| {
            let mut other = good.clone();
            other.proof[bit / 8] ^= 1 << (bit % 8);
            other
        }));
        for other in changed {
            assert_ne!(other.code(), good.code());
            let answer = Welcome::start(0).admit(&[other], good.code(), 0);
            assert_eq!(answer, Err(NotWelcome::Unknown));
        }
    }

    #[test]
    fn only_the_device_with_the_code_is_let_in() {
        let (mine, other) = (request("phone", 7), request("phone", 8));
        let both = [other.clone(), mine.clone(), other.clone()];
        let admit =
            |requests: &[Request], now| Welcome::start(1_000).admit(requests, mine.code(), now);
        assert_eq!(admit(&both, 1_000), Ok(mine.clone()));
        assert_eq!(admit(&both, 1_000 + WELCOME_LASTS - 1), Ok(mine.clone()));
        assert_eq!(
            admit(&both, 1_000 + WELCOME_LASTS),
            Err(NotWelcome::TooLate)
        );
        assert_eq!(admit(&both, 999), Err(NotWelcome::TooLate));
        assert_eq!(admit(&[other], 1_000), Err(NotWelcome::Unknown));
        assert_eq!(admit(&[], 1_000), Err(NotWelcome::Unknown));
    }

    #[test]
    fn requests_have_one_accepted_form() {
        let good = request("phone", 7);
        assert_eq!(Request::parse(&good.to_bytes()), Some(good.clone()));
        let bytes = good.to_bytes();
        for length in 0..=40 {
            assert_eq!(Request::parse(&bytes[..length]), None, "{length}");
        }
        for name in [&b"\x1b[2J"[..], b" phone", b"\xff", &[b'x'; 65]] {
            let bad = [&bytes[..40], name].concat();
            assert_eq!(Request::parse(&bad), None, "{name:?}");
        }
        let mut bad = bytes;
        bad[0] ^= 1;
        assert_eq!(Request::parse(&bad), None);
    }
}
