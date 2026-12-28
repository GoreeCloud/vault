// SPDX-License-Identifier: GPL-3.0-only
//! Setting up a vault, and giving an open one a new passphrase.

use super::codes::which;
use super::words::{bad, explain, good, plain, uncertain};
use super::{Live, Page, Vault, chamber};
use goreecloud_vault_chamber::live::LiveError;
use goreecloud_vault_chamber::store::StoreError;
use goreecloud_vault_chamber::unlock::{
    ChamberKey, MIN_PASSPHRASE_CHARS, Passphrase, PassphraseError, Proposal, UnlockError,
};

const FORGIVING: &str = "Spaces, dashes and small letters do not matter.";

fn no_key(error: UnlockError) -> LiveError {
    LiveError::Store(match error {
        UnlockError::NoMemory => StoreError::NoMemory,
        _ => StoreError::Refused,
    })
}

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

/// The codes are ready first, then the vault changes, then the codes do. If
/// this stops in between, the next opening with the new secret does the rest.
fn change_both(
    vault: &mut Live,
    key: ChamberKey,
    codes: &mut Live,
    other: ChamberKey,
) -> Result<(), LiveError> {
    let next = codes.prepare_key(other)?;
    if let Err(error) = vault.change_key(key) {
        // If nobody knows whether it changed, then what is ready has to stay.
        if !uncertain(error) {
            codes.forget_key(next);
        }
        return Err(error);
    }
    // Whatever happens here, the secrets on the paper are the right ones now.
    let _ = codes.finish_key(next);
    Ok(())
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
            None => Proposal::new(&phrase).map_err(no_key),
        };
        // The codes get the same secrets.
        let open = self.live.is_some();
        let codes = self.apart.as_ref().and_then(|apart| match &apart.live {
            Some(codes) => Some(Ok(codes)),
            None if open => None, // there are none, or they stay as they are
            None => Some(Err(())),
        });
        let both = proposal.and_then(|proposal| {
            let beside = match codes {
                Some(Ok(codes)) => Some(codes.propose_beside(&phrase, &proposal)?),
                Some(Err(())) => Some(proposal.beside(&phrase).map_err(no_key)?),
                None => None,
            };
            Ok((proposal, beside))
        });
        match both {
            Ok((proposal, beside)) => {
                if let Some(apart) = &mut self.apart {
                    apart.proposal = beside;
                }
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
        let beside = self.apart.as_mut().and_then(|apart| {
            let key = apart.proposal.take()?.confirm(typed)?;
            Some((key, apart.live.as_mut()))
        });
        let done = match (&mut self.live, beside) {
            (Some(live), Some((other, Some(codes)))) => change_both(live, key, codes, other),
            (Some(live), _) => live.change_key(key),
            (None, beside) => {
                let (path, counter) = (self.folder.chamber(), self.folder.counter());
                let made = Live::create(&path, key, counter, chamber()).map(drop);
                // Without the second file, this is a vault from before there were
                // codes. Vault makes the file with the first code then.
                if let (Ok(()), Some((key, _))) = (&made, beside) {
                    let _ = Live::create(
                        &self.folder.codes(),
                        key,
                        self.folder.counter(),
                        which(true),
                    );
                }
                made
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
                if let Some(apart) = &mut self.apart {
                    apart.proposal = None;
                }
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
