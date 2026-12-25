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
