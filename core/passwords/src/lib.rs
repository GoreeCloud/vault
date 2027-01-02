// SPDX-License-Identifier: GPL-3.0-only
//! What a password entry holds, and making new passwords.
//!
//! A chamber stores bytes and does not look into them. This is what those bytes
//! mean for an item of the kind `Password`, the same for every app. The format
//! is specified in `docs/PASSWORD-ENTRY.md`.

#![forbid(unsafe_code)]

mod entry;
mod generate;

pub use entry::{
    Entry, Field, MAX_BYTES, MAX_OWN, MAX_OWN_NAME, MAX_OWN_TEXT, Own, OwnProblem, Problem,
    Unreadable,
};
pub use generate::{
    DIGITS, Kinds, LETTERS, MAX_LENGTH, MAX_PIN, MAX_WORDS, MIN_LENGTH, MIN_PIN, MIN_WORDS,
    NoRandomness, SYMBOLS, generate, network_password, phrase, pin, user_name,
};
