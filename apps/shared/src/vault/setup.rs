// SPDX-License-Identifier: GPL-3.0-only
//! Setting up a vault, and giving an open one a new passphrase.

use super::words::{bad, explain, good, plain};
use super::{Live, Page, Vault, chamber};
use goreecloud_vault_chamber::live::LiveError;
use goreecloud_vault_chamber::store::StoreError;
use goreecloud_vault_chamber::unlock::{
    MIN_PASSPHRASE_CHARS, Passphrase, PassphraseError, Proposal, UnlockError,
};

const FORGIVING: &str = "Spaces, dashes and small letters do not matter.";

fn refused(why: PassphraseError) -> String {
    match why {
        PassphraseError::TooShort => {
            format!("Use at least {MIN_PASSPHRASE_CHARS} characters. Spaces count.")
        }
        PassphraseError::TooLong => "That is too long.".into(),
        PassphraseError::UnsupportedCharacter => {
            "One of those characters may not work everywhere. Use another.".into()
        }
    }
}

impl Vault {
    pub(super) fn choose(&mut self, phrase: &str) {
        if self.view.step != 1 {
            return;
        }
        let phrase = match Passphrase::new(phrase) {
            Ok(phrase) => phrase,
            Err(why) => {
                self.view.note = bad(refused(why));
                return;
            }
        };
        let proposal = match &self.live {
            Some(live) => live.propose(&phrase, false),
            None => Proposal::new(&phrase).map_err(|error| {
                LiveError::Store(match error {
                    UnlockError::NoMemory => StoreError::NoMemory,
                    _ => StoreError::Refused,
                })
            }),
        };
        match proposal {
            Ok(proposal) => {
                let text = proposal.recovery_text();
                let groups = text.split('-').map(|group| group.to_owned().into());
                self.view.groups = groups.collect();
                self.proposal = Some(proposal);
                self.view.step = 2;
            }
            Err(error) => self.view.note = bad(explain(error)),
        }
    }

    pub(super) fn wrote_it_down(&mut self) {
        if self.view.step == 2 {
            self.view.groups.clear();
            self.view.step = 3;
            self.view.note = plain(FORGIVING);
        }
    }

    /// Help to find a slip while typing. Only `confirm` decides.
    pub(super) fn typed(&mut self, typed: &str) {
        let Some(proposal) = self.proposal.as_ref().filter(|_| self.view.step == 3) else {
            return;
        };
        let text = proposal.recovery_text();
        let mut right = text.chars().filter(|c| *c != '-');
        let typed = typed.chars().filter(|c| !matches!(c, '-' | ' '));
        let typed = typed.map(|c| match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            other => other,
        });
        let (mut same, mut wrong) = (0, None);
        for (at, c) in typed.enumerate() {
            if right.next() != Some(c) {
                wrong = Some(at / 4 + 1);
                break;
            }
            same += 1;
        }
        self.view.note = match (wrong, same) {
            (Some(9..), _) => bad("That is more than eight groups."),
            (Some(group), _) => bad(format!("Something does not match in group {group}.")),
            (None, 32) => good("It matches."),
            (None, 0) => plain(FORGIVING),
            (None, same) => plain(format!("Right so far, {} of 8 groups.", same / 4)),
        };
    }

    pub(super) fn confirm(&mut self, typed: &str) {
        if self.view.step != 3 {
            return;
        }
        let Some(key) = self.proposal.as_ref().and_then(|p| p.confirm(typed)) else {
            self.view.note =
                bad("That is not the recovery key from your paper. Look at each group again.");
            return;
        };
        let done = match &mut self.live {
            Some(live) => live.change_key(key),
            None => {
                let (path, counter) = (self.folder.chamber(), self.folder.counter());
                Live::create(&path, key, counter, chamber()).map(drop)
            }
        };
        let ready = match self.view.replacing {
            true => "Done. From now on only the new passphrase and recovery key open your vault.",
            false => "Your vault is ready. Open it with your passphrase.",
        };
        match done {
            Ok(()) => {
                self.forget_finger(); // it belongs to the key from before
                let new = !self.view.replacing;
                self.lock();
                self.made = self.boot.as_ref().filter(|_| new).map(|boot| (boot.up)());
                self.view.note = good(ready);
            }
            Err(error) => self.failed(error),
        }
    }

    pub(super) fn back_a_step(&mut self) {
        match self.view.step {
            // The key on the paper is no longer valid: another one is made.
            2 | 3 => {
                self.proposal = None;
                self.view.groups.clear();
                self.view.step = 1;
            }
            1 if self.view.replacing => {
                self.view.replacing = false;
                self.view.step = 0;
                self.view.page = Page::Settings;
            }
            _ => {}
        }
    }
}
