// SPDX-License-Identifier: GPL-3.0-only
//! The window. Vault itself works on a thread of its own, because checking a
//! passphrase takes about a second and the window must not freeze meanwhile.

// Not `forbid`: the code that Slint makes from `ui/` has its own exceptions.
#![deny(unsafe_code)]

mod clipboard;
mod codes;
mod desk;
mod export;
mod guide;
mod picture;
mod places;
mod window;

use goreecloud_vault_app::folder::Folder;
use goreecloud_vault_app::vault::{Device, Vault};
use rustix::process::{DumpableBehavior, set_dumpable_behavior};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

fn default_folder() -> Option<PathBuf> {
    let absolute = |name| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let data =
        absolute("XDG_DATA_HOME").or_else(|| Some(absolute("HOME")?.join(".local/share")))?;
    Some(data.join("goreecloud-vault-preview"))
}

fn start() -> Result<(), String> {
    // Before there is any secret: no other program of this user may look into this
    // memory, and a crash leaves no copy of it.
    set_dumpable_behavior(DumpableBehavior::NotDumpable)
        .map_err(|error| format!("Vault cannot protect its memory: {error}."))?;
    let mut words = std::env::args_os().skip(1);
    let (folder, more) = (words.next().map(PathBuf::from), words.next());
    if more.is_some()
        || folder
            .as_ref()
            .is_some_and(|f| f.as_os_str().as_encoded_bytes().starts_with(b"-"))
    {
        return Err("Usage: goreecloud-vault [folder for made-up data]".into());
    }
    let folder = folder
        .or_else(default_folder)
        .ok_or("There is no home folder.")?;
    let clock = || {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |t| t.as_secs())
    };
    let vault = Vault::new(Folder::open(&folder)?, Arc::new(clock), Device::Computer);
    let vault = vault.with_codes();
    window::run(vault, guide::Memory(folder.join("guide.txt")))
}

fn main() -> ExitCode {
    match start() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}
