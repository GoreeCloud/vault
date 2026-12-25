// SPDX-License-Identifier: GPL-3.0-only
//! Moving in from another password manager: first look, then store.

use super::words::{bad, good};
use super::{Page, Vault};
use crate::moving::Moving;
use std::io::Read;

impl Vault {
    /// Nothing is stored. What is found is gone when a person goes elsewhere.
    pub(super) fn look_into(&mut self, file: Box<dyn Read + Send>) {
        self.leave_page();
        self.cover();
        self.view.page = Page::Settings;
        let Some(live) = &self.live else {
            return;
        };
        match Moving::look(file, live.contents(), (self.clock)()) {
            Ok(moving) => {
                self.view.found = Some(moving.found());
                self.moving = Some(moving);
                self.view.page = Page::Found;
            }
            Err(why) => self.view.note = bad(why.explain()),
        }
    }

    /// All of it, or nothing.
    pub(super) fn bring_in(&mut self, folders: bool) {
        let (Some(live), Some(moving)) = (&mut self.live, &self.moving) else {
            return;
        };
        if moving.found().new == 0 {
            return;
        }
        match moving.store(live, folders, (self.clock)()) {
            Ok(count) => {
                self.backed_up = false;
                self.leave_page();
                self.query.clear();
                self.list();
                self.view.page = Page::Moved;
                self.view.moved = Some(count);
                self.view.note = good("");
                self.warn();
            }
            Err(error) => self.failed(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder::Folder;
    use crate::vault::{Ask, Device, Secret};
    use std::sync::Arc;

    /// It holds every password of the file, so it must not stay in memory.
    #[test]
    fn what_was_read_does_not_stay_in_memory() {
        let name = format!("vault-coming-test-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let secret = |text: &str| Secret::new(text.to_owned());
        let phrase = || secret("made-up words for a test");
        let clock = Arc::new(|| 1_798_027_200);
        let mut vault = Vault::new(Folder::open(&path).unwrap(), clock, Device::Phone);
        vault.handle(Ask::Choose(phrase()));
        let groups: Vec<_> = vault.view().groups.iter().map(|g| g.to_string()).collect();
        vault.handle(Ask::WroteItDown);
        vault.handle(Ask::Confirm(secret(&groups.join("-"))));
        vault.handle(Ask::Unlock(phrase(), false));
        let ways: [fn() -> Ask; 4] = [
            || Ask::Go(Page::Settings),
            || Ask::BringIn(true),
            || Ask::Edit(false),
            || Ask::Lock,
        ];
        for way in ways {
            let table: &[u8] = b"title,password\nMade up,made-Up-1";
            vault.handle(Ask::LookInto(Box::new(table)));
            assert!(vault.moving.is_some());
            vault.handle(way());
            assert!(vault.moving.is_none());
        }
        drop(vault);
        let _ = std::fs::remove_dir_all(&path);
    }
}
