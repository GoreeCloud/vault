// SPDX-License-Identifier: GPL-3.0-only
//! Every version of Vault opens what the earlier ones wrote.
//!
//! `tests/files` has one folder for each version of the format. They are never
//! made again and never changed: if a test here fails, the new code is wrong.

use goreecloud_vault_app::folder::Folder;
use goreecloud_vault_app::vault::{Ask, Device, Place, Secret, Vault};
use std::path::{Path, PathBuf};
use std::sync::Arc;

mod told;

struct Copied(PathBuf);

impl Drop for Copied {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Opening a vault can change its file, so use a copy.
fn copied(from: &Path, what: &str) -> Copied {
    let version = from.file_name().unwrap().to_str().unwrap();
    let name = format!("vault-old-{what}-{version}-{}", std::process::id());
    let to = Copied(std::env::temp_dir().join(name));
    std::fs::create_dir_all(to.0.join("backups")).unwrap();
    for file in [
        "PREVIEW-ONLY.txt",
        "chamber.db",
        "counter.txt",
        "backups/backup-1.db",
    ] {
        std::fs::copy(from.join(file), to.0.join(file)).unwrap();
    }
    to
}

fn versions() -> Vec<PathBuf> {
    let files = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/files");
    let entries = std::fs::read_dir(files).unwrap().map(|e| e.unwrap().path());
    let versions: Vec<_> = entries.filter(|path| path.is_dir()).collect();
    assert!(!versions.is_empty());
    versions
}

fn start(path: &Path) -> Vault {
    Vault::new(
        Folder::open(path).unwrap(),
        Arc::new(|| told::NOON),
        Device::Phone,
    )
}

fn phrase() -> Ask {
    Ask::Unlock(Secret::new(told::PHRASE.into()), false)
}

#[test]
fn everything_is_still_there() {
    for version in versions() {
        let copy = copied(&version, "opened");
        let mut vault = start(&copy.0);
        vault.handle(phrase());
        let view = vault.view();
        assert_eq!(view.place, Place::Open, "{version:?}: {:?}", view.note);
        let expected = std::fs::read_to_string(version.join("expected.txt")).unwrap();
        assert_eq!(told::everything(&mut vault), expected, "{version:?}");
        // It can be changed, and opened again after that.
        vault.handle(Ask::Edit(false));
        vault.handle(Ask::Save(["New", "", "", ""].map(str::to_owned)));
        assert_eq!(vault.view().note.text, "Saved.");
        drop(vault);
        let mut vault = start(&copy.0);
        vault.handle(phrase());
        assert!(vault.view().rows.iter().any(|row| row.name == "New"));
    }
}

#[test]
fn a_new_device_opens_the_old_backup() {
    for version in versions() {
        let path = std::env::temp_dir().join(format!("vault-old-new-{}", std::process::id()));
        let new = Copied(path);
        let mut vault = start(&new.0);
        vault.handle(Ask::Bring(version.join("backups/backup-1.db")));
        vault.handle(phrase());
        let view = vault.view();
        assert_eq!(view.place, Place::Open, "{version:?}: {:?}", view.note);
        let expected = std::fs::read_to_string(version.join("expected.txt")).unwrap();
        assert_eq!(told::everything(&mut vault), expected, "{version:?}");
    }
}
