// SPDX-License-Identifier: GPL-3.0-only
//! The export of another password manager: choosing the file, and deleting it.
//!
//! The desktop shows its own window for choosing. Vault only gets the file that
//! somebody chose.

use percent_encoding::percent_decode_str;
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::{self, File, Metadata};
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

const DESKTOP: &str = "org.freedesktop.portal.Desktop";
const NO_CHOOSER: &str = "This desktop has no window for choosing a file. On the command line, gc-vault import reads the same files.";
const CHANGED: &str =
    "There is another file with this name now, so Vault left it alone. Delete it yourself.";

/// The file that was looked into, so that no other one is deleted in its place.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Export {
    path: PathBuf,
    which: Which,
}

/// Where it is stored, when it was written and how long it is.
type Which = (u64, u64, i64, i64, u64);

fn which(about: &Metadata) -> Which {
    let (seconds, rest) = (about.mtime(), about.mtime_nsec());
    (about.dev(), about.ino(), seconds, rest, about.len())
}

impl Export {
    pub fn open(path: &Path) -> Result<(Self, File), &'static str> {
        const CLOSED: &str = "Vault cannot open that file.";
        // Opening something else, such as a pipe, could wait forever.
        let about = fs::metadata(path).map_err(|_| CLOSED)?;
        if !about.is_file() {
            return Err("That is not a file.");
        }
        let file = File::open(path).map_err(|_| CLOSED)?;
        let about = file.metadata().map_err(|_| CLOSED)?;
        // The file itself, and not a link that leads to it.
        let path = fs::canonicalize(path).map_err(|_| CLOSED)?;
        let which = which(&about);
        Ok((Self { path, which }, file))
    }

    pub fn name(&self) -> String {
        let name = self.path.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    }

    pub fn delete(&self) -> Result<(), &'static str> {
        const STAYS: &str = "Vault could not delete it. Delete it yourself.";
        let about = fs::symlink_metadata(&self.path).map_err(|_| STAYS)?;
        if which(&about) != self.which {
            return Err(CHANGED);
        }
        fs::remove_file(&self.path).map_err(|_| STAYS)
    }
}

/// Only a file of this computer.
fn path(address: &str) -> Option<PathBuf> {
    let path = address.strip_prefix("file://")?;
    let bytes: Vec<u8> = percent_decode_str(path).collect();
    let path = PathBuf::from(OsString::from_vec(bytes));
    path.is_absolute().then_some(path)
}

/// Wait until somebody chose a file, or `None` if they changed their mind.
pub fn choose(what: &str) -> Result<Option<PathBuf>, &'static str> {
    ask(what).map_err(|_| NO_CHOOSER)
}

fn ask(what: &str) -> zbus::Result<Option<PathBuf>> {
    static NUMBER: AtomicU32 = AtomicU32::new(0);
    let bus = Connection::session()?;
    let number = NUMBER.fetch_add(1, Ordering::Relaxed);
    let token = format!("vault_{}_{number}", std::process::id());
    let me = bus.unique_name().map(|name| name.trim_start_matches(':'));
    let me = me.unwrap_or_default().replace('.', "_");
    // Listen before asking, because the answer can come at once.
    let answer = format!("/org/freedesktop/portal/desktop/request/{me}/{token}");
    let request = Proxy::new(&bus, DESKTOP, answer, "org.freedesktop.portal.Request")?;
    let mut answers = request.receive_signal("Response")?;
    let chooser = Proxy::new(
        &bus,
        DESKTOP,
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.FileChooser",
    )?;
    let options = HashMap::from([
        ("handle_token", Value::from(token.as_str())),
        ("modal", Value::from(true)),
    ]);
    let _: OwnedObjectPath = chooser.call("OpenFile", &("", what, options))?;
    let Some(answer) = answers.next() else {
        return Ok(None);
    };
    let body = answer.body();
    let (code, mut told): (u32, HashMap<String, OwnedValue>) = body.deserialize()?;
    if code != 0 {
        return Ok(None);
    }
    let files = told.remove("uris").map(Vec::<String>::try_from);
    let files = files.transpose()?.unwrap_or_default();
    Ok(files.first().and_then(|address| path(address)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::os::unix::fs::symlink;

    fn folder(name: &str) -> PathBuf {
        let name = format!("vault-export-test-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir(&folder).unwrap();
        folder
    }

    #[test]
    fn an_address_becomes_a_path() {
        let read = |address| path(address);
        assert_eq!(read("file:///tmp/a.json"), Some("/tmp/a.json".into()));
        assert_eq!(
            read("file:///tmp/My%20vault%C3%A9.csv"),
            Some("/tmp/My vaulté.csv".into())
        );
        for other in [
            "https://site.example/a.json",
            "file://other/a",
            "/tmp/a",
            "",
        ] {
            assert_eq!(read(other), None, "{other}");
        }
    }

    #[test]
    fn only_the_file_that_was_read_is_deleted() {
        let folder = folder("delete");
        let there = folder.join("export.json");
        fs::write(&there, "made up").unwrap();
        let link = folder.join("link.json");
        symlink(&there, &link).unwrap();
        let (export, mut file) = Export::open(&link).unwrap();
        assert_eq!(export.name(), "export.json");
        let mut text = String::new();
        file.read_to_string(&mut text).unwrap();
        assert_eq!(text, "made up");

        // Somebody puts another file in its place while Vault is open.
        fs::rename(&there, folder.join("moved.json")).unwrap();
        fs::write(&there, "something else").unwrap();
        assert_eq!(export.delete(), Err(CHANGED));
        assert!(there.exists());

        fs::rename(folder.join("moved.json"), &there).unwrap();
        assert_eq!(export.delete(), Ok(()));
        assert!(!there.exists());
        assert!(export.delete().is_err());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_folder_is_no_export() {
        let folder = folder("kind");
        assert_eq!(Export::open(&folder).err(), Some("That is not a file."));
        assert!(Export::open(&folder.join("missing")).is_err());
        fs::remove_dir_all(folder).unwrap();
    }
}
