// SPDX-License-Identifier: GPL-3.0-only
//! What Vault needs from a trusted counter kept outside the chamber file.
//!
//! The counter remembers one current save for each store. Vault first stores a
//! new save beside the current one, and then calls `advance`. That single step
//! is the moment the new save becomes current, so nothing is ever half done:
//! whichever save the counter names is complete and already on disk.
//!
//! An implementation must make each change atomic and durable before replying,
//! must keep its state where someone who can replace the chamber file cannot
//! also roll it back, must never go backwards, and must never let a request
//! take effect after it has answered a later one.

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
    /// The request does not follow from the recorded save. Nothing changed.
    Conflict,
    /// The counter reached its write limit and accepts no more changes. Nothing
    /// changed, and reading still works.
    Exhausted,
    /// Too many changes in a short time. Nothing changed, and the same request
    /// will be accepted after a while.
    Later,
    /// The counter has no room for another store. Nothing changed, and the
    /// stores that it knows are not affected.
    Full,
}

/// How much use a counter has left. Hardware survives only so many changes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Wear {
    /// Changes left before the counter answers `Exhausted`. Every store that
    /// uses the same counter draws on them.
    pub left: u64,
    /// The end is near enough that a person should be told.
    pub warn: bool,
}

pub trait Anchor {
    fn read(&self, store: &StoreId) -> Result<Option<Mark>, AnchorError>;
    /// Start an unknown store at generation 1.
    fn register(&mut self, store: &StoreId, first: Mark) -> Result<(), AnchorError>;
    /// Replace exactly `current` with `next`, one generation higher.
    fn advance(&mut self, store: &StoreId, current: Mark, next: Mark) -> Result<(), AnchorError>;
    /// `None` if changes do not wear this counter out. Asking must cost nothing.
    /// Without an answer this is an error and never a guess: a person who is
    /// told nothing would believe that all is well.
    fn wear(&self) -> Result<Option<Wear>, AnchorError>;
}

/// The complete rules, for implementations and tests: the save recorded after
/// a request, or why it is refused.
pub fn registered(recorded: Option<Mark>, first: Mark) -> Result<Mark, AnchorError> {
    match recorded {
        Some(_) => Err(AnchorError::AlreadyRegistered),
        None if first.generation != 1 => Err(AnchorError::Conflict),
        None => Ok(first),
    }
}

/// See [`registered`].
pub fn advanced(recorded: Option<Mark>, current: Mark, next: Mark) -> Result<Mark, AnchorError> {
    let recorded = recorded.ok_or(AnchorError::Unknown)?;
    let follows = current.generation.checked_add(1) == Some(next.generation);
    if recorded != current || !follows {
        return Err(AnchorError::Conflict);
    }
    Ok(next)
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
        let cases = include_str!("../tests/fixtures/counter-contract-v2.txt");
        let mut recorded: Option<Mark> = None;
        let mut checked = 0;
        for line in cases.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with("store ") {
                recorded = None;
                continue;
            }
            let (call, expected) = line.split_once(" => ").unwrap();
            let words: Vec<&str> = call.split(' ').collect();
            let outcome = match words[0] {
                "read" => recorded.ok_or(AnchorError::Unknown),
                "register" => registered(recorded, parse(words[1])),
                "advance" => advanced(recorded, parse(words[1]), parse(words[2])),
                _ => panic!("unknown call: {line}"),
            };
            let shown = match outcome {
                Ok(m) if words[0] == "read" => format!("{}:{}", m.generation, m.save[0]),
                Ok(next) => {
                    recorded = Some(next);
                    "ok".into()
                }
                Err(AnchorError::Conflict) => "conflict".into(),
                Err(AnchorError::AlreadyRegistered) => "exists".into(),
                Err(AnchorError::Unknown) => "unknown".into(),
                Err(AnchorError::Unavailable) => "unavailable".into(),
                Err(AnchorError::Exhausted) => "exhausted".into(),
                Err(AnchorError::Later) => "later".into(),
                Err(AnchorError::Full) => "full".into(),
            };
            assert_eq!(shown, expected, "{line}");
            checked += 1;
        }
        assert_eq!(checked, 33);
    }

    #[test]
    fn the_last_generation_cannot_wrap() {
        let last = mark(u64::MAX, 1);
        let wrapped = advanced(Some(last), last, mark(0, 2));
        assert_eq!(wrapped, Err(AnchorError::Conflict));
    }
}
