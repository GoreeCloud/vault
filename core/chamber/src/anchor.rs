// SPDX-License-Identifier: GPL-3.0-only
//! What Vault needs from a trusted counter kept outside the chamber file.
//!
//! Saving takes two steps around the file write: `prepare` names the save that
//! is about to be written, and `settle` confirms the one that landed. After an
//! interruption the file holds exactly one of the two, so reopening can finish
//! or abandon the save without guessing.
//!
//! An implementation must make each call atomic and durable before returning,
//! must keep its state where someone who can replace the chamber file cannot
//! also roll it back, and must never move a generation backwards.

/// Random label of one store. Restoring a backup always creates a new label.
pub type StoreId = [u8; 16];

/// One exact save. The random part separates two saves that share a number.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Mark {
    pub generation: u64,
    pub save: [u8; 24],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AnchorError {
    /// No trustworthy answer. A requested change may or may not have happened.
    Unavailable,
    AlreadyRegistered,
    Unknown,
    /// The request does not follow from the recorded state. Nothing changed.
    Conflict,
}

/// Recorded state of one store, and the only permitted changes to it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Anchored {
    pub current: Mark,
    pub pending: Option<Mark>,
}

impl Anchored {
    pub fn first(mark: Mark) -> Result<Self, AnchorError> {
        if mark.generation != 1 {
            return Err(AnchorError::Conflict);
        }
        Ok(Self {
            current: mark,
            pending: None,
        })
    }

    /// Announce the next save. Refused while another one is unresolved.
    pub fn prepare(self, current: Mark, next: Mark) -> Result<Self, AnchorError> {
        let follows = current.generation.checked_add(1) == Some(next.generation);
        if self.current != current || self.pending.is_some() || !follows {
            return Err(AnchorError::Conflict);
        }
        Ok(Self {
            current,
            pending: Some(next),
        })
    }

    /// Record which save the file holds. Repeating the same call is harmless.
    pub fn settle(self, landed: Mark) -> Result<Self, AnchorError> {
        if landed != self.current && Some(landed) != self.pending {
            return Err(AnchorError::Conflict);
        }
        Ok(Self {
            current: landed,
            pending: None,
        })
    }
}

pub trait Anchor {
    fn read(&self, store: &StoreId) -> Result<Option<Anchored>, AnchorError>;
    fn register(&mut self, store: &StoreId, first: Mark) -> Result<(), AnchorError>;
    fn prepare(&mut self, store: &StoreId, current: Mark, next: Mark) -> Result<(), AnchorError>;
    fn settle(&mut self, store: &StoreId, landed: Mark) -> Result<(), AnchorError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(generation: u64, save: u8) -> Mark {
        Mark {
            generation,
            save: [save; 24],
        }
    }

    fn parse(text: &str) -> Mark {
        let (generation, save) = text.split_once(':').unwrap();
        mark(generation.parse().unwrap(), save.parse().unwrap())
    }

    /// The same file is run by the Keyring counter.
    #[test]
    fn follows_the_shared_contract_cases() {
        let cases = include_str!("../tests/fixtures/counter-contract-v1.txt");
        let mut state: Option<Anchored> = None;
        let mut checked = 0;
        for line in cases.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with("store ") {
                state = None;
                continue;
            }
            let (call, expected) = line.split_once(" => ").unwrap();
            let words: Vec<&str> = call.split(' ').collect();
            let outcome = match (words[0], state) {
                ("read", Some(known)) => {
                    let show = |m: Mark| format!("{}:{}", m.generation, m.save[0]);
                    let pending = known.pending.map_or("-".into(), show);
                    assert_eq!(format!("{} {pending}", show(known.current)), expected);
                    checked += 1;
                    continue;
                }
                ("register", None) => Anchored::first(parse(words[1])),
                ("register", Some(_)) => Err(AnchorError::AlreadyRegistered),
                (_, None) => Err(AnchorError::Unknown),
                ("prepare", Some(known)) => known.prepare(parse(words[1]), parse(words[2])),
                ("settle", Some(known)) => known.settle(parse(words[1])),
                _ => panic!("unknown call: {line}"),
            };
            let word = match outcome {
                Ok(next) => {
                    state = Some(next);
                    "ok"
                }
                Err(AnchorError::Conflict) => "conflict",
                Err(AnchorError::AlreadyRegistered) => "exists",
                Err(AnchorError::Unknown) => "unknown",
                Err(AnchorError::Unavailable) => "unavailable",
            };
            assert_eq!(word, expected, "{line}");
            checked += 1;
        }
        assert_eq!(checked, 51);
    }

    #[test]
    fn the_last_generation_cannot_wrap() {
        let last = Anchored {
            current: mark(u64::MAX, 1),
            pending: None,
        };
        let wrapped = last.prepare(mark(u64::MAX, 1), mark(0, 2));
        assert_eq!(wrapped, Err(AnchorError::Conflict));
    }
}
