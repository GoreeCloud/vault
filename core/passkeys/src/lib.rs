// SPDX-License-Identifier: GPL-3.0-only
//! Passkeys: what one holds, making one, and signing in with one.
//!
//! This is the part of WebAuthn that keeps the key. It believes what it is told
//! about the page that is open, and does not ask the person. Whoever calls it has
//! made sure of both.
//! The rules and the bytes are in `docs/PASSKEYS.md`.

#![forbid(unsafe_code)]

mod answer;
mod entry;
mod request;
#[cfg(test)]
mod tests;

pub use answer::{
    DeviceKey, OnDevice, Page, Truth, make, make_on_device, new_number, sign, sign_on_device,
};
pub use entry::{Passkey, Unreadable, is_address};
pub use request::{Making, SigningIn, address_of};

/// Why a website gets no answer. Nothing that the website sent is repeated here.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    /// It is too long, is no JSON, or lacks something that it needs.
    Unclear,
    /// The address is none of a website, or not one that this page may name.
    Address,
    /// It accepts only kinds of keys that Vault cannot make.
    Algorithm,
    /// The vault already has a passkey for this account.
    Exists,
    /// The passkey belongs to another website.
    OtherWebsite,
    /// The website asks for other passkeys than this one.
    NotAsked,
    /// The website wants the person to be checked, and that did not happen.
    NotChecked,
    /// The protected place of this device did not do its part.
    Device,
    /// The system gave no random numbers.
    NoRandomness,
}

impl Refusal {
    /// What the website is told, as a name that WebAuthn defines.
    pub fn website_name(self) -> &'static str {
        match self {
            Self::Unclear => "EncodingError",
            Self::Address | Self::OtherWebsite => "SecurityError",
            Self::Algorithm => "NotSupportedError",
            Self::Exists => "InvalidStateError",
            Self::NotAsked | Self::NotChecked | Self::Device => "NotAllowedError",
            Self::NoRandomness => "UnknownError",
        }
    }
}
