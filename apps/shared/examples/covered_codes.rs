// SPDX-License-Identifier: GPL-3.0-only
//! Makes a folder with a vault from before there were codes. It brought some in
//! from another password manager, so they lie covered beside their logins. The
//! tests of the apps open it. Everything in it is made up. It prints the recovery
//! key of this vault: `cargo run --example covered_codes <new folder>`

use goreecloud_vault_app::folder::Folder;
use goreecloud_vault_app::vault::{Ask, Device, Page, Place, Secret, Vault};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

const PHRASE: &str = "made-up words for a test";
const FILE: &[u8] = include_bytes!("../../../core/moving/tests/files/codes.csv");

fn main() {
    let path = std::env::args_os().nth(1).map(PathBuf::from);
    let path = path.expect("Say where the new folder goes.");
    let folder = Folder::open(&path).expect("a new folder");
    let clock = Arc::new(|| {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        now.map_or(0, |time| time.as_secs())
    });
    let secret = |text: &str| Secret::new(text.into());
    let mut vault = Vault::new(folder, clock, Device::Phone);
    vault.handle(Ask::Choose(secret(PHRASE)));
    let paper: Vec<_> = vault.view().groups.iter().map(|g| g.to_string()).collect();
    let paper = paper.join("-");
    vault.handle(Ask::WroteItDown);
    vault.handle(Ask::Confirm(secret(&paper)));
    vault.handle(Ask::Unlock(secret(PHRASE), false));
    assert_eq!(vault.view().place, Place::Open);
    vault.handle(Ask::LookInto(Box::new(FILE)));
    vault.handle(Ask::BringIn(true));
    assert_eq!(vault.view().page, Page::Moved, "{:?}", vault.view().note);
    println!("{paper}");
}
