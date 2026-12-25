// SPDX-License-Identifier: GPL-3.0-only
//! The generator.

use super::words::{bad, good, plain};
use super::{Effect, Made, Note, Page, Recipe, Secret, Vault};
use crate::ssh;
use goreecloud_vault_passwords::{
    Kinds, MAX_LENGTH, MAX_WORDS, MIN_LENGTH, MIN_WORDS, NoRandomness, generate, network_password,
    phrase, pin, user_name,
};
use goreecloud_vault_records::kinds::Kind;

/// How hard something is to guess that was picked from so many. `bits` is the
/// logarithm of that number.
fn strength(bits: usize) -> Note {
    match bits {
        90.. => good("Nobody can guess this."),
        60..90 => good("Very hard to guess."),
        _ => bad("Too easy to guess for a login."),
    }
}

/// As few bits as such a password can have, so that nothing is promised.
fn bits(length: usize, kinds: Kinds) -> usize {
    let signs = [(kinds.letters, 49), (kinds.digits, 8), (kinds.symbols, 9)];
    let signs: usize = signs.iter().filter(|set| set.0).map(|set| set.1).sum();
    let length = length.clamp(MIN_LENGTH, MAX_LENGTH);
    // The hundredth part of a bit, without a number that is not exact.
    let each = match signs {
        66 => 604,
        58 => 585,
        57 => 583,
        49 => 561,
        17 => 408,
        9 => 316,
        _ => 300,
    };
    length * each / 100
}

fn made(recipe: Recipe) -> Result<(Secret, Note), NoRandomness> {
    Ok(match recipe {
        Recipe::Password(length, kinds) => {
            (generate(length, kinds)?, strength(bits(length, kinds)))
        }
        Recipe::Phrase {
            words,
            capitals,
            number,
        } => {
            let bits = 11 * words.clamp(MIN_WORDS, MAX_WORDS) + if number { 3 } else { 0 };
            (phrase(words, capitals, number)?, strength(bits))
        }
        Recipe::Pin(length) => (
            pin(length)?,
            plain("Only for places that block after a few wrong ones."),
        ),
        Recipe::UserName => (
            user_name()?,
            plain("Says nothing about you. Use another one on every website."),
        ),
        Recipe::Network => (
            network_password()?,
            good("Hard to guess, and easy to type on a television."),
        ),
        Recipe::Token => (
            generate(
                44,
                Kinds {
                    symbols: false,
                    ..Kinds::ALL
                },
            )?,
            good("As hard to guess as a key of 256 bits."),
        ),
        Recipe::SshKey => unreachable!("made apart from the others"),
    })
}

impl Recipe {
    /// What is copied, in words.
    fn name(self) -> &'static str {
        match self {
            Self::Password(..) | Self::Network => "Password",
            Self::Phrase { .. } => "Passphrase",
            Self::Pin(_) => "PIN",
            Self::UserName => "User name",
            Self::SshKey => "Public key",
            Self::Token => "Token",
        }
    }
}

impl Vault {
    pub(super) fn generate(&mut self, recipe: Recipe) {
        if matches!(recipe, Recipe::Password(_, kinds) if !kinds.any()) {
            self.view.note = bad("A password needs at least one kind of character.");
            return;
        }
        if recipe == Recipe::SshKey {
            match ssh::make("") {
                Ok((private, public)) => {
                    self.view.made = Some(Made {
                        recipe,
                        text: public.trim().to_owned().into(),
                        private: Some(private),
                        note: plain(
                            "The private half stays in Vault. A server gets this public half.",
                        ),
                    });
                }
                Err(why) => self.view.note = bad(why),
            }
            return;
        }
        match made(recipe) {
            Ok((text, note)) => {
                self.view.made = Some(Made {
                    recipe,
                    text,
                    private: None,
                    note,
                });
            }
            Err(NoRandomness) => {
                self.view.note = bad("There is no randomness to be had now. Nothing was made.");
            }
        }
    }

    pub(super) fn copy_made(&mut self) -> Effect {
        match self.view.made.clone() {
            Some(made) => self.copy(made.recipe.name(), made.text),
            None => Effect::None,
        }
    }

    /// Open the form for it, already filled in. Nothing is stored yet.
    pub(super) fn keep_made(&mut self) {
        let Some(made) = self.view.made.take() else {
            return;
        };
        let (kind, label) = match made.recipe {
            Recipe::Password(..) | Recipe::Phrase { .. } | Recipe::Pin(_) => {
                self.edit(false);
                self.view.fresh = Some(made.text);
                return;
            }
            Recipe::UserName => return, // it belongs into a login of a person's own
            Recipe::Network => (Kind::Wifi, "password"),
            Recipe::Token => (Kind::Token, "token"),
            Recipe::SshKey => (Kind::SshKey, "public"),
        };
        self.form(kind, None);
        debug_assert_eq!(self.view.page, Page::Edit);
        if let Some(private) = &made.private {
            let half = |label: &str, text: &Secret, secret| super::Blank {
                label: label.into(),
                name: kind.part(label).map_or("", |part| part.name).into(),
                text: text.clone(),
                form: goreecloud_vault_records::kinds::Form::Lines,
                secret,
            };
            let halves = [
                half("private", private, true),
                half("public", &made.text, false),
            ];
            self.view.blanks.splice(0..0, halves);
        }
        for blank in &mut self.view.blanks {
            if blank.label == label {
                blank.text = made.text.clone();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn promises_no_more_bits_than_there_are() {
        for n in 1..8_u8 {
            let kinds = Kinds {
                letters: n & 1 != 0,
                digits: n & 2 != 0,
                symbols: n & 4 != 0,
            };
            let sets = [
                (kinds.letters, 49.0),
                (kinds.digits, 8.0),
                (kinds.symbols, 9.0),
            ];
            let signs: f64 = sets.iter().filter(|set| set.0).map(|set| set.1).sum();
            for length in [12, 20, 40] {
                let most = f64::from(length).mul_add(signs.log2(), 0.0);
                let told = bits(usize::try_from(length).unwrap(), kinds);
                assert!(
                    told as f64 <= most && most - told as f64 <= 2.0,
                    "{n} {length}"
                );
            }
        }
    }
}
