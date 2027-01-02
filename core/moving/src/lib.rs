// SPDX-License-Identifier: GPL-3.0-only
//! Reads what other password managers export, for moving in.
//!
//! Nothing is lost without a word: what does not fit is named in
//! [`Brought::told`], and fields that an entry of Vault has no room for are kept
//! in a record beside it. Such a file is not protected at all, and nothing here
//! can change that. `docs/MOVING-IN.md` lists the formats.

#![forbid(unsafe_code)]

mod bitwarden;
mod build;
mod notes;
mod onepassword;
mod proton;
mod table;
mod zip;

pub use build::{is_code, is_link};
use goreecloud_vault_records::kinds::Kind;
pub use notes::{Note, listed};
use serde_json::Value;
use std::io::Read;
use zeroize::Zeroizing;

/// More than any export without attachments. Those stay in the archive.
pub const MAX_FILE: usize = 256 * 1024 * 1024;
/// The unpacked text of one export.
const MAX_TEXT: usize = 64 * 1024 * 1024;

/// Ready to be stored: `bytes` is what a chamber keeps for an item of this kind.
/// No `Debug`: it would print the secrets.
pub struct Item {
    pub name: String,
    pub kind: Kind,
    pub folder: Option<String>,
    pub favorite: bool,
    pub bytes: Zeroizing<Vec<u8>>,
}

/// Something that a person should know about one item. Never a secret.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Told {
    pub name: String,
    pub what: String,
    pub why: Why,
    /// How many things of the file this is about.
    pub count: usize,
}

/// What such a sentence is about, so that many of them can be said in one.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Why {
    /// The item was not brought along at all.
    Lost,
    Passkey,
    /// Files that were attached to an item.
    File,
    /// It pointed to another item.
    Pointer,
    /// A kind of item that this version does not know.
    Unknown,
    /// Its line does not fit the first one.
    Line,
    /// It has more than a login of Vault, and the rest is kept beside it.
    Beside,
    /// The same, without a one-time code.
    Extra,
    /// Signs that nobody can see were taken out.
    Cleaned,
    /// Another company forwards the mail of an address.
    Alias,
    Trash,
    Earlier,
    /// All files in an archive.
    Archive,
}

pub struct Brought {
    /// Who made the file, in words.
    pub from: &'static str,
    pub items: Vec<Item>,
    pub told: Vec<Told>,
}

/// Why nothing was read. Nothing of the file is repeated here.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Problem {
    /// Not an export that this version knows.
    Unknown,
    /// It is one, but it needs a passphrase that Vault does not ask for yet.
    Sealed,
    /// A KeePass database, or its XML export.
    KeePass,
    Damaged,
    TooBig,
    /// The file itself could not be read.
    Unread,
}

impl Problem {
    /// What a person can do about it.
    pub fn explain(self) -> &'static str {
        match self {
            Self::Unknown => {
                "Vault does not know this kind of file. It reads exports from 1Password, Bitwarden, Vaultwarden and Proton Pass, and CSV files from other password managers and from browsers."
            }
            Self::Sealed => {
                "This export is protected with a password, and Vault cannot open those yet. Export again without one, and delete the file afterwards."
            }
            Self::KeePass => {
                "Vault cannot read KeePass databases yet. Export them as CSV, and delete the file afterwards."
            }
            Self::Damaged => "This file is damaged, or it was cut off.",
            Self::TooBig => "This file is too big for an export of passwords.",
            Self::Unread => "That file could not be read.",
        }
    }
}

fn json(text: &[u8]) -> Result<Value, Problem> {
    serde_json::from_slice(text).map_err(|_| Problem::Damaged)
}

fn from_json(value: &Value, now: u64) -> Result<Brought, Problem> {
    if value["encrypted"] == true {
        return Err(Problem::Sealed);
    }
    if value["vaults"].is_object() {
        return Ok(proton::read(value, now));
    }
    if value["accounts"].is_array() {
        return Ok(onepassword::read(value, now));
    }
    if value["items"].is_array() {
        return Ok(bitwarden::read(value, now));
    }
    Err(Problem::Unknown)
}

fn from_archive(file: &[u8], now: u64) -> Result<Brought, Problem> {
    let archive = zip::Archive::open(file)?;
    let ends = |end: &str| archive.names().any(|name| name.ends_with(end));
    if ends("data.pgp") {
        return Err(Problem::Sealed);
    }
    let text = match archive.names().find(|name| {
        let file = name.rsplit('/').next();
        matches!(file, Some("export.data" | "data.json"))
    }) {
        Some(name) => archive.read(name, MAX_TEXT)?,
        None => return Err(Problem::Unknown),
    };
    let mut brought = from_json(&json(&text)?, now)?;
    let files = archive.names().filter(|name| {
        let inside = name.starts_with("files/") || name.contains("attachments/");
        inside && !name.ends_with('/')
    });
    let files = files.count();
    if files > 0 {
        brought.told.push(Told {
            name: "Attached files".into(),
            what: format!(
                "Vault cannot keep files yet, so {files} stay in the export. Save them somewhere else before you delete it."
            ),
            why: Why::Archive,
            count: files,
        });
    }
    Ok(brought)
}

/// The whole file, with nothing of it left in memory that was given back.
pub fn load(from: impl Read) -> Result<Zeroizing<Vec<u8>>, Problem> {
    load_up_to(from, MAX_FILE)
}

fn load_up_to(mut from: impl Read, most: usize) -> Result<Zeroizing<Vec<u8>>, Problem> {
    let mut file = Zeroizing::new(vec![0; 64 * 1024]);
    let mut length = 0;
    loop {
        if length > most {
            return Err(Problem::TooBig);
        }
        if length == file.len() {
            // A buffer that grows by itself would leave copies.
            let mut bigger = Zeroizing::new(vec![0; length * 2]);
            bigger[..length].copy_from_slice(&file);
            file = bigger;
        }
        match from.read(&mut file[length..]) {
            Ok(0) => break,
            Ok(more) => length += more,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return Err(Problem::Unread),
        }
    }
    file.truncate(length);
    Ok(file)
}

/// Read an export. `now` is for items whose file does not say when they were
/// changed.
pub fn read(file: &[u8], now: u64) -> Result<Brought, Problem> {
    if file.len() > MAX_FILE {
        return Err(Problem::TooBig);
    }
    let file = file.strip_prefix(b"\xef\xbb\xbf").unwrap_or(file);
    if file.starts_with(b"PK\x03\x04") {
        return from_archive(file, now);
    }
    if file.starts_with(&[0x03, 0xd9, 0xa2, 0x9a]) {
        return Err(Problem::KeePass);
    }
    if file.starts_with(b"-----BEGIN PGP") {
        return Err(Problem::Sealed);
    }
    if file.len() > MAX_TEXT {
        return Err(Problem::TooBig);
    }
    let text = std::str::from_utf8(file).map_err(|_| Problem::Unknown)?;
    match text.trim_start().chars().next() {
        Some('{') => from_json(&json(file)?, now),
        Some('<') if text.contains("<KeePassFile>") => Err(Problem::KeePass),
        Some('<' | '[') | None => Err(Problem::Unknown),
        Some(_) => table::read(text, now),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_without_an_end_is_given_up() {
        let endless = || std::io::repeat(b'x');
        for most in [0, 1, 100_000] {
            assert_eq!(load_up_to(endless(), most), Err(Problem::TooBig));
            let one_more = endless().take(most as u64 + 1);
            assert_eq!(load_up_to(one_more, most), Err(Problem::TooBig));
        }
        let whole = load_up_to(endless().take(100_000), 100_000);
        assert_eq!(whole.map(|file| file.len()), Ok(100_000));
    }
}
