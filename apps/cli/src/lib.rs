// SPDX-License-Identifier: GPL-3.0-only
//! GoreeCloud Vault on the command line, and for assistants.
//!
//! One program keeps the open vaults, and only as long as they are open: the
//! [`keeper`], which [`serve`] connects to the others. Everything that a person
//! types, and the server for assistants in [`mcp`], asks it over a socket that
//! only this user can reach.

#![forbid(unsafe_code)]

pub mod action;
pub mod keeper;
pub mod mcp;
pub mod project;
pub mod serve;
pub mod ssh;
pub mod store;
pub mod terminal;
pub mod users;
pub mod wire;

/// An error is a sentence for a person. It never repeats a secret.
pub type Done<T> = Result<T, String>;
