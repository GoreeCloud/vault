// SPDX-License-Identifier: GPL-3.0-only
//! Backups and settings.

use super::words::{bad, count, explain, good};
use super::{Capture, Line, Setting, Vault, View, chamber};
use crate::places::Places;
use crate::when;
use goreecloud_vault_chamber::review::Reviewed;
use goreecloud_vault_chamber::store::review_backup;
use goreecloud_vault_chamber::unlock::Unlock;
use std::path::{Path, PathBuf};

const LOCK_AFTER: [u64; 3] = [1, 5, 15];
const CLEAR_AFTER: [u64; 3] = [15, 30, 60];
const ALWAYS: &str = "always";

/// The next choice in a round of three.
fn next(choices: [u64; 3], now: u64) -> u64 {
    let at = choices.iter().position(|&choice| choice == now);
    choices[at.map_or(0, |at| (at + 1) % 3)]
}

impl Vault {
    pub(super) fn back_up(&mut self) {
        let Some(live) = self.live.take() else {
            return;
        };
        let key = live.key().clone();
        let codes = self.apart.as_mut().and_then(|apart| apart.live.take());
        let other = codes.as_ref().map(|codes| codes.key().clone());
        drop((live, codes)); // see `Folder::back_up`
        let made = self.folder.back_up();
        let page = self.view.page;
        if let Err(error) = self.open(&Unlock::Key(&key)) {
            self.lock();
            self.view.note = bad(explain(error));
            return;
        }
        self.view.page = page;
        if let Some(key) = other
            && self.open_codes(&Unlock::Key(&key)).is_ok()
        {
            self.list_backups();
            self.list();
        }
        self.view.note = match made {
            Ok(()) => good("Backup made."),
            Err(_) => bad("The backup could not be made. Your vault is not affected."),
        };
    }

    /// The latest one, as one file.
    pub(super) fn pack(&mut self, to: &Path) {
        self.view.note = match self.folder.pack(to) {
            Ok(()) => good("Backup made."),
            Err(_) => bad("The backup could not be made into one file."),
        };
    }

    pub(super) fn list_backups(&mut self) {
        let Some(live) = &self.live else {
            return;
        };
        let now = (self.clock)();
        let line = |(number, path): (u32, PathBuf)| {
            let saves = review_backup(&path, &Unlock::Key(live.key()), chamber());
            let text = match saves.as_ref().ok().and_then(|saves| saves.first()) {
                Some(save) => {
                    let when = save.last_saved().map(|seen| when::minute(seen.at, now));
                    let when = when.unwrap_or_else(|| "at a time that it does not say".into());
                    let items = count(Places::read(save.contents()).seen(save.contents()));
                    match self.folder.codes_of(number) {
                        Some(_) => format!("Last change {when}. {items}, and the codes."),
                        None => format!("Last change {when}. {items}."),
                    }
                }
                None => "Opens only with an earlier passphrase, or it is damaged.".into(),
            };
            Line {
                title: format!("Backup {number}"),
                text,
            }
        };
        let backups = self.folder.backups();
        let latest = backups.first().and_then(|(_, path)| {
            let saves = review_backup(path, &Unlock::Key(live.key()), chamber());
            saves.ok()?.into_iter().next()
        });
        let all = |save: Reviewed| save.contents().includes(live.contents());
        self.backed_up = latest.is_some_and(all);
        self.view.backups = backups.into_iter().map(line).collect();
        self.compare_codes();
    }

    pub(super) fn set(&mut self, setting: Setting) {
        let view = &mut self.view;
        match setting {
            Setting::LockAfter => view.lock_after = next(LOCK_AFTER, view.lock_after),
            Setting::Lock(minutes) if LOCK_AFTER.contains(&minutes) => view.lock_after = minutes,
            Setting::Lock(_) => {} // nobody offers another one
            Setting::ClearAfter => view.clear_after = next(CLEAR_AFTER, view.clear_after),
            Setting::Appearance => view.dark = !view.dark,
            Setting::Screenshots(capture) => view.screenshots = capture,
            Setting::SecretScreenshots(capture) => view.secret_screenshots = capture,
            Setting::Recents => view.hidden_in_recents = !view.hidden_in_recents,
            Setting::LabsDot => view.labs_dot = !view.labs_dot,
        }
        let word = |capture| match capture {
            Capture::Always => ALWAYS,
            Capture::Block | Capture::UntilLocked => "block",
        };
        let (all, secrets) = (word(view.screenshots), word(view.secret_screenshots));
        let View {
            lock_after,
            clear_after,
            dark,
            hidden_in_recents,
            labs_dot,
            ..
        } = view;
        let text = format!(
            "lock {lock_after}\nclear {clear_after}\ndark {dark}\n\
             screenshots {all}\nsecret-screenshots {secrets}\n\
             hidden-in-recents {hidden_in_recents}\nlabs-dot {labs_dot}\n"
        );
        if std::fs::write(self.folder.settings(), text).is_err() {
            self.view.note = bad("The setting works now, but it could not be stored.");
        }
    }

    /// They are not secret, and a wrong file only means the usual ones.
    pub(super) fn read_settings(&mut self) {
        let text = std::fs::read_to_string(self.folder.settings()).unwrap_or_default();
        let allowed = |value: &str, choices: [u64; 3]| {
            let value = value.parse().ok()?;
            choices.contains(&value).then_some(value)
        };
        // Whatever cannot be read means that nothing was allowed.
        let capture = |value| match value {
            ALWAYS => Capture::Always,
            _ => Capture::Block,
        };
        let usual = self.device.lock_after();
        let view = &mut self.view;
        for (name, value) in text.lines().filter_map(|line| line.split_once(' ')) {
            match name {
                "lock" => view.lock_after = allowed(value, LOCK_AFTER).unwrap_or(usual),
                "clear" => view.clear_after = allowed(value, CLEAR_AFTER).unwrap_or(30),
                "dark" => view.dark = value == "true",
                "screenshots" => view.screenshots = capture(value),
                "hidden-in-recents" => view.hidden_in_recents = value != "false",
                "labs-dot" => view.labs_dot = value != "false",
                "secret-screenshots" => view.secret_screenshots = capture(value),
                _ => {}
            }
        }
    }
}
