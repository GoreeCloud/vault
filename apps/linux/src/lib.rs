// SPDX-License-Identifier: GPL-3.0-only
//! What the Linux app does, without its window.
//!
//! The window sends an [`vault::Ask`] and shows the [`vault::View`] that comes
//! back. It decides nothing, so everything that matters can be tested here.

#![forbid(unsafe_code)]

pub mod folder;
pub mod vault;
pub mod when;
