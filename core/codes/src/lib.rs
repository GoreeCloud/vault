// SPDX-License-Identifier: GPL-3.0-only
//! One-time codes: what one holds, reading one that a website shows, and the
//! code of a moment.
//!
//! The codes come from TOTP-rs, which is in `engines/mfa`. Everything that is
//! read here is foreign: a link, a typed key, a picture. What breaks a rule is
//! refused and never repaired. The rules and the bytes are in
//! `docs/ONE-TIME-CODES.md`.

#![forbid(unsafe_code)]

mod entry;
mod link;
mod picture;

pub use entry::{Code, Function, Moment, Unreadable};
pub use link::{Typed, read, typed};
pub use picture::{MOST_POINTS, find};

/// Why something is not taken as a one-time code. Nothing of it is repeated here.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Problem {
    /// It is a code for something else.
    Other(Other),
    /// It counts instead of using the time.
    Counts,
    /// It lacks something, says something twice, or cannot be read.
    Unclear,
    /// A function that Vault does not know.
    Function,
    /// Not 6 to 8 digits, or not 15 to 300 seconds.
    Setting,
    /// The key has a character that no key has, or too few or too many of them.
    Key,
    /// Neither a service nor an account.
    NoName,
    /// A name is too long, or has a character that nobody can see.
    Name,
}

/// What other square codes are for, to tell a person.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Other {
    WiFi,
    Website,
    /// Signing in on another device with a passkey.
    Passkey,
    /// Several codes at once, from Google Authenticator.
    Export,
    Unknown,
}
