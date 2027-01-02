// SPDX-License-Identifier: GPL-3.0-only
//! Moving in from another password manager: first look, then store.

use super::words::{bad, good, plain};
use super::{Page, Vault, Waiting};
use crate::covered::{UNRESOLVED_IMPORT, known};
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
        let (contents, now) = (live.contents(), (self.clock)());
        let moving = match &self.apart {
            Some(_) => Moving::look_for_codes(file, contents, now),
            None => Moving::look(file, contents, now),
        };
        match moving {
            Ok(mut moving) => {
                let codes = self.apart.as_ref().and_then(|apart| apart.live.as_ref());
                moving.compare(codes.map(|live| known(live.contents())).unwrap_or_default());
                self.view.found = Some(moving.found());
                self.moving = Some(moving);
                self.view.page = Page::Found;
            }
            Err(why) => self.view.note = bad(why.explain()),
        }
    }

    /// All of it, or nothing. If there are codes in it, their lock comes first.
    pub(super) fn bring_in(&mut self, folders: bool) {
        let Some(found) = self.moving.as_ref().map(Moving::found) else {
            return;
        };
        if found.new == 0 {
            return;
        }
        let shut = self
            .apart
            .as_ref()
            .is_some_and(|apart| apart.live.is_none());
        if found.new_codes > 0 && shut {
            self.view.waiting = Some(Waiting::File {
                things: found.new,
                codes: found.new_codes,
                folders,
            });
            self.view.page = Page::CodesFirst;
            return;
        }
        let codes = self.apart.as_ref().and_then(|apart| apart.live.as_ref());
        if codes.is_some_and(|live| {
            self.moving
                .as_ref()
                .is_some_and(|moving| moving.has_unresolved_codes(live.contents()))
        }) {
            self.view.note = bad(UNRESOLVED_IMPORT);
            return;
        }
        let now = (self.clock)();
        let (Some(live), Some(moving)) = (&mut self.live, &self.moving) else {
            return;
        };
        let codes = self.apart.as_mut().and_then(|apart| apart.live.as_mut());
        let stored = match codes.filter(|_| found.codes > 0) {
            Some(codes) => moving.store_both(live, codes, folders, now),
            None => moving.store(live, folders, now).map(|count| (count, 0)),
        };
        match stored {
            Ok((things, codes)) => {
                self.backed_up = false;
                self.leave_page();
                self.query.clear();
                self.compare_codes();
                self.list();
                self.view.page = Page::Moved;
                self.view.moved = Some(things + codes);
                self.view.moved_codes = codes;
                self.view.note = good("");
                if found.codes > 0 && !self.mark_logins() {
                    return; // it says why, and the next opening does it
                }
                self.warn();
            }
            Err(error) => self.failed(error),
        }
    }

    /// The codes are open, so Vault can tell now which of them are there already.
    pub(super) fn bring_in_after_all(&mut self, folders: bool) {
        let codes = self.apart.as_ref().and_then(|apart| apart.live.as_ref());
        let known = codes.map(|live| known(live.contents())).unwrap_or_default();
        let Some(moving) = &mut self.moving else {
            return;
        };
        moving.compare(known);
        let found = moving.found();
        let new = found.new;
        self.view.found = Some(found);
        self.view.page = Page::Found;
        self.view.note = plain("");
        match new {
            0 => self.view.note = plain("All of it is here already."),
            _ => self.bring_in(folders),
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
