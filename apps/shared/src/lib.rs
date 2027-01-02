// SPDX-License-Identifier: GPL-3.0-only
//! What the apps for Linux and Android do, without a window.
//!
//! A window sends an [`vault::Ask`] and shows the [`vault::View`] that comes
//! back. It decides nothing, so everything that matters can be tested here.

#![forbid(unsafe_code)]

mod bundle;
mod covered;
pub mod folder;
pub mod moving;
pub mod names;
pub mod places;
pub mod ssh;
pub mod vault;
pub mod when;

pub use goreecloud_vault_codes as codes;
