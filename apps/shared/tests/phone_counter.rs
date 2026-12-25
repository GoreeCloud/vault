// SPDX-License-Identifier: GPL-3.0-only
//! A vault whose counter is not in its folder, as on a phone: somebody puts back
//! the whole folder, and the phone goes off at the worst moment. Made-up data
//! only, and the phone's place for keys is a list in memory.

use goreecloud_vault_app::folder::Folder;
use goreecloud_vault_app::names::Names;
use goreecloud_vault_app::vault::{Ask, Device, Place, Secret, Vault, View};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const PHRASE: &str = "made-up words for a test";

#[derive(Default)]
struct Keys {
    names: Mutex<BTreeSet<String>>,
    /// The phone goes off after so many more changes. Zero: it stays on.
    left: AtomicUsize,
}

impl Keys {
    /// Whether the phone is on, and whether it still is after this change.
    fn change(&self, act: impl FnOnce(&mut BTreeSet<String>)) -> bool {
        let left = self.left.load(Ordering::Relaxed);
        if left == usize::MAX {
            return false; // it is off
        }
        act(&mut self.names.lock().unwrap());
        let off = left == 1;
        let next = if off {
            usize::MAX
        } else {
            left.saturating_sub(1)
        };
        self.left.store(next, Ordering::Relaxed);
        !off
    }
}

impl Names for Keys {
    fn all(&self) -> Option<Vec<String>> {
        let on = self.left.load(Ordering::Relaxed) != usize::MAX;
        on.then(|| self.names.lock().unwrap().iter().cloned().collect())
    }

    fn make(&self, name: &str) -> bool {
        self.change(|names| {
            names.insert(name.into());
        })
    }

    fn remove(&self, name: &str) -> bool {
        self.change(|names| {
            names.remove(name);
        })
    }
}

struct Phone {
    path: PathBuf,
    keys: Option<Arc<Keys>>,
    vault: Option<Vault>,
}

impl Drop for Phone {
    fn drop(&mut self) {
        self.vault = None;
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        match entry.file_type().unwrap().is_dir() {
            true => copy(&entry.path(), &to),
            false => drop(std::fs::copy(entry.path(), to).unwrap()),
        }
    }
}

impl Phone {
    fn ready(own_place: bool) -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let name = format!("vault-counter-test-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir(&path).unwrap();
        let mut phone = Self {
            path,
            keys: own_place.then(Arc::default),
            vault: None,
        };
        phone.start();
        phone.ask(Ask::Choose(secret(PHRASE)));
        let groups: Vec<_> = phone.view().groups.iter().map(|g| g.to_string()).collect();
        phone.ask(Ask::WroteItDown);
        phone.ask(Ask::Confirm(secret(&groups.join("-"))));
        assert_eq!(phone.unlock(), Place::Open);
        phone
    }

    fn folder(&self) -> PathBuf {
        self.path.join("vault")
    }

    fn start(&mut self) {
        self.vault = None;
        let keys = self.keys.clone().map(|keys| keys as Arc<dyn Names>);
        let folder = Folder::open_with(&self.folder(), keys).unwrap();
        let clock = Arc::new(|| 1_798_027_200);
        self.vault = Some(Vault::new(folder, clock, Device::Phone));
    }

    fn unlock(&mut self) -> Place {
        self.ask(Ask::Unlock(secret(PHRASE), false));
        self.view().place
    }

    fn ask(&mut self, ask: Ask) {
        self.vault.as_mut().unwrap().handle(ask);
    }

    fn view(&self) -> &View {
        self.vault.as_ref().unwrap().view()
    }

    fn add(&mut self, name: &str) {
        self.ask(Ask::Edit(false));
        self.ask(Ask::Save([name, "", "", ""].map(str::to_owned)));
    }

    fn names(&self) -> Vec<&str> {
        self.view().rows.iter().map(|row| &*row.name).collect()
    }

    /// Everything in the folder goes back to how it was.
    fn keep_aside(&mut self) {
        self.vault = None;
        copy(&self.folder(), &self.path.join("aside"));
        self.start();
        assert_eq!(self.unlock(), Place::Open);
    }

    fn put_back(&mut self) {
        self.vault = None;
        std::fs::remove_dir_all(self.folder()).unwrap();
        std::fs::rename(self.path.join("aside"), self.folder()).unwrap();
        self.start();
    }
}

fn secret(text: &str) -> Secret {
    Secret::new(text.to_owned())
}

#[test]
fn putting_back_the_whole_folder_is_noticed() {
    let mut phone = Phone::ready(true);
    assert!(!phone.folder().join("counter.txt").exists());
    phone.add("Before");
    phone.keep_aside();
    phone.add("After");
    phone.put_back();
    assert_eq!(phone.unlock(), Place::OldFile);
    phone.ask(Ask::PickCopy(0));
    phone.ask(Ask::Restore);
    assert_eq!(
        (phone.view().place, phone.names()),
        (Place::Open, vec!["Before"])
    );
    phone.add("Again");
    phone.start();
    assert_eq!(phone.unlock(), Place::Open);
    assert_eq!(phone.names(), ["Again", "Before"]);
}

/// This is why the preview for computers is none for real passwords.
#[test]
fn with_a_counter_in_the_folder_nobody_notices() {
    let mut desk = Phone::ready(false);
    desk.add("Before");
    desk.keep_aside();
    desk.add("After");
    desk.put_back();
    assert_eq!((desk.unlock(), desk.names()), (Place::Open, vec!["Before"]));
}

#[test]
fn a_folder_without_its_vault_is_no_new_one() {
    let mut phone = Phone::ready(true);
    phone.vault = None;
    std::fs::remove_dir_all(phone.folder()).unwrap();
    phone.start();
    // The keys say that there was one, so nobody is asked to start over.
    assert_eq!(phone.view().place, Place::Locked);
}

#[test]
fn a_phone_that_goes_off_while_saving_loses_nothing_that_was_confirmed() {
    let mut phone = Phone::ready(true);
    phone.add("First");
    let keys = phone.keys.clone().unwrap();
    // The new key is made and nothing after that, or both changes are through.
    for (left, name) in [(1, "Second"), (2, "Third")] {
        keys.left.store(left, Ordering::Relaxed);
        phone.add(name);
        let sure = phone.view().place == Place::Open && phone.view().note.text == "Saved.";
        keys.left.store(0, Ordering::Relaxed);
        phone.start();
        assert_eq!(
            phone.unlock(),
            Place::Open,
            "{name}: {:?}",
            phone.view().note
        );
        let there = phone.names().contains(&name);
        assert!(there || !sure, "{name} was confirmed and is gone");
        assert!(there, "the key was made, so {name} counts");
    }
    assert_eq!(phone.names(), ["First", "Second", "Third"]);
}

#[test]
fn keys_that_cannot_be_read_stop_everything() {
    let mut phone = Phone::ready(true);
    phone.add("First");
    let keys = phone.keys.clone().unwrap();
    phone.start();
    keys.left.store(usize::MAX, Ordering::Relaxed);
    assert_eq!(phone.unlock(), Place::Locked);
    assert!(
        phone
            .view()
            .note
            .text
            .starts_with("The counter does not answer")
    );
    keys.left.store(0, Ordering::Relaxed);
    assert_eq!(
        (phone.unlock(), phone.names()),
        (Place::Open, vec!["First"])
    );
}

#[test]
fn a_phone_that_lost_its_keys_asks_which_copy_counts() {
    let mut phone = Phone::ready(true);
    phone.add("First");
    phone.keys.clone().unwrap().names.lock().unwrap().clear();
    phone.start();
    assert_eq!(phone.unlock(), Place::OldFile);
    phone.ask(Ask::PickCopy(0));
    phone.ask(Ask::Restore);
    assert_eq!(
        (phone.view().place, phone.names()),
        (Place::Open, vec!["First"])
    );
}
