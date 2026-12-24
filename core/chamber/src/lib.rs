// SPDX-License-Identifier: GPL-3.0-only
//! Sealed chamber storage candidate.
//!
//! One chamber is one authenticated value, replaced as a whole. A separate
//! trusted counter, the [`anchor`], says which save is current, so an older
//! file is refused even though it is authentic. Copies from other devices are
//! combined with it. The byte format is specified in `docs/CHAMBER-FORMAT.md`.
//!
//! Synthetic data only. Protected key custody, authorization and a real anchor
//! do not exist yet, so nothing here may hold a real credential.

#![forbid(unsafe_code)]

pub mod anchor;
pub mod arrival;
pub mod body;
pub mod contents;
mod device;
pub mod envelope;
pub mod live;
pub mod quick;
pub mod review;
pub mod roster;
pub mod store;
#[cfg(test)]
mod testing;
pub mod unlock;
mod written;
