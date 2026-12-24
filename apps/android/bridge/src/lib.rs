// SPDX-License-Identifier: GPL-3.0-only
//! What Android calls: one message in, everything to show out, both as JSON.
//!
//! `message` holds the words that both sides agree on. `calls` is the only place
//! that touches Java, and does nothing else.

#![deny(unsafe_code)]

mod calls;
pub mod message;
