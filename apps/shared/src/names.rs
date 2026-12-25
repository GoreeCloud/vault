// SPDX-License-Identifier: GPL-3.0-only
//! A counter that lives in the names of keys.
//!
//! Android gives apps no counter, but it keeps keys for them in a place of its
//! own, outside of every folder of the app. A key has a name, and making one
//! either happens or does not. So for each save there is a key whose name says
//! which save that is. What the key could do does not matter, and nobody uses it.
//! `docs/PHONE-COUNTER.md` explains this, and what it does not protect against.

use goreecloud_vault_chamber::anchor::{
    Anchor, AnchorError, Mark, StoreId, Wear, advanced, registered,
};
use std::sync::Arc;

/// The place outside of the vault's folder.
pub trait Names: Send + Sync {
    /// Every name that is there, or `None` if nobody can say.
    fn all(&self) -> Option<Vec<String>>;
    /// Whether it is there now, and will be after the device was switched off.
    fn make(&self, name: &str) -> bool;
    fn remove(&self, name: &str) -> bool;
}

/// Begins every name that belongs to the counter.
const MARK: &str = "mark.";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Only [`parse`] uses this, and it accepts nothing that [`name`] would write
/// differently.
fn unhex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let mut out = [0; N];
    if text.len() != 2 * N {
        return None;
    }
    for (byte, pair) in out.iter_mut().zip(text.as_bytes().chunks(2)) {
        *byte = u8::from_str_radix(str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}

fn name(store: &StoreId, mark: Mark) -> String {
    let (store, save) = (hex(store), hex(&mark.save));
    format!("{MARK}{store}.{}.{save}", mark.generation)
}

fn parse(text: &str) -> Option<(StoreId, Mark)> {
    let mut words = text.strip_prefix(MARK)?.split('.');
    let store = unhex(words.next()?)?;
    let generation = words.next()?.parse().ok()?;
    let save = unhex(words.next()?)?;
    let mark = Mark { generation, save };
    // One mark has one name.
    (name(&store, mark) == text).then_some((store, mark))
}

#[derive(Clone)]
pub struct NameCounter(Arc<dyn Names>);

impl NameCounter {
    pub fn new(names: Arc<dyn Names>) -> Self {
        Self(names)
    }

    /// Every mark. Names of other things are none of its business, but one that
    /// looks like a mark and is none makes the whole answer worthless.
    fn marks(&self) -> Result<Vec<(StoreId, Mark)>, AnchorError> {
        let names = self.0.all().ok_or(AnchorError::Unavailable)?;
        let marks = names.iter().filter(|name| name.starts_with(MARK));
        let marks: Option<_> = marks.map(|name| parse(name)).collect();
        marks.ok_or(AnchorError::Unavailable)
    }

    /// Whether it never knew any vault.
    pub fn is_empty(&self) -> bool {
        self.marks().is_ok_and(|marks| marks.is_empty())
    }

    /// The newest mark counts. An older one beside it was left when the phone
    /// went off between making the one and removing the other.
    fn change(
        &mut self,
        store: &StoreId,
        rule: impl FnOnce(Option<Mark>) -> Result<Mark, AnchorError>,
    ) -> Result<(), AnchorError> {
        let next = rule(self.read(store)?)?;
        // From this moment on the new save is the newest.
        let made = self.0.make(&name(store, next));
        if !made || self.read(store)? != Some(next) {
            return Err(AnchorError::Unavailable);
        }
        for (other, mark) in self.marks()? {
            if other == *store && mark.generation < next.generation {
                // If it stays, it says nothing: the new one counts.
                self.0.remove(&name(store, mark));
            }
        }
        Ok(())
    }
}

impl Anchor for NameCounter {
    fn read(&self, store: &StoreId) -> Result<Option<Mark>, AnchorError> {
        let marks = self.marks()?;
        let mine = marks.iter().filter(|(other, _)| other == store);
        let mine: Vec<Mark> = mine.map(|(_, mark)| *mark).collect();
        let Some(newest) = mine.iter().map(|mark| mark.generation).max() else {
            return Ok(None);
        };
        let mut newest = mine.iter().filter(|mark| mark.generation == newest);
        match (newest.next(), newest.next()) {
            (Some(mark), None) => Ok(Some(*mark)),
            // Two saves with one number. Nobody guesses which is right.
            _ => Err(AnchorError::Unavailable),
        }
    }

    fn register(&mut self, store: &StoreId, first: Mark) -> Result<(), AnchorError> {
        self.change(store, |recorded| registered(recorded, first))
    }

    fn advance(&mut self, store: &StoreId, current: Mark, next: Mark) -> Result<(), AnchorError> {
        self.change(store, |recorded| advanced(recorded, current, next))
    }

    /// It does not wear out.
    fn wear(&self) -> Result<Option<Wear>, AnchorError> {
        self.marks().map(|_| None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::sync::Mutex;

    /// What goes wrong the next time that something is changed.
    #[derive(Clone, Copy, Default, Eq, PartialEq)]
    enum Fault {
        #[default]
        None,
        /// The key is not made, and the phone says so.
        NotMade,
        /// It is made, and the phone goes off before it says so.
        NoAnswer,
        /// The phone says that it is made, and it is not.
        Lie,
        /// The older one stays.
        NotRemoved,
        /// Nobody can say which names there are.
        Silent,
    }

    #[derive(Default)]
    struct Pretend {
        names: Mutex<BTreeSet<String>>,
        fault: Mutex<Fault>,
    }

    impl Pretend {
        fn fault(&self) -> Fault {
            *self.fault.lock().unwrap()
        }
    }

    impl Names for Pretend {
        fn all(&self) -> Option<Vec<String>> {
            let names = self.names.lock().unwrap().iter().cloned().collect();
            (self.fault() != Fault::Silent).then_some(names)
        }

        fn make(&self, name: &str) -> bool {
            let fault = self.fault();
            if !matches!(fault, Fault::NotMade | Fault::Lie) {
                self.names.lock().unwrap().insert(name.into());
            }
            !matches!(fault, Fault::NotMade | Fault::NoAnswer)
        }

        fn remove(&self, name: &str) -> bool {
            let removes = self.fault() != Fault::NotRemoved;
            removes && self.names.lock().unwrap().remove(name)
        }
    }

    fn mark(generation: u64, save: u8) -> Mark {
        let save = [save; 24];
        Mark { generation, save }
    }

    fn counter() -> (Arc<Pretend>, NameCounter) {
        let names = Arc::new(Pretend::default());
        (names.clone(), NameCounter::new(names))
    }

    #[test]
    fn follows_the_shared_contract_cases() {
        let cases = include_str!("../../../core/chamber/tests/fixtures/counter-contract-v2.txt");
        let read = |text: &str| {
            let (generation, save) = text.split_once(':').unwrap();
            mark(generation.parse().unwrap(), save.parse().unwrap())
        };
        let (names, mut counter) = counter();
        let (mut store, mut checked) = ([0; 16], 0);
        for line in cases.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with("store ") {
                store[0] += 1;
                continue;
            }
            let (call, expected) = line.split_once(" => ").unwrap();
            let words: Vec<&str> = call.split(' ').collect();
            let outcome = match words[0] {
                "read" => counter.read(&store).map(|found| match found {
                    Some(mark) => format!("{}:{}", mark.generation, mark.save[0]),
                    None => "unknown".into(),
                }),
                "register" => counter
                    .register(&store, read(words[1]))
                    .map(|()| "ok".into()),
                "advance" => counter
                    .advance(&store, read(words[1]), read(words[2]))
                    .map(|()| "ok".into()),
                _ => panic!("unknown call: {line}"),
            };
            let shown = outcome.unwrap_or_else(|error| match error {
                AnchorError::Conflict => "conflict".into(),
                AnchorError::AlreadyRegistered => "exists".into(),
                AnchorError::Unknown => "unknown".into(),
                other => format!("{other:?}"),
            });
            assert_eq!(shown, expected, "{line}");
            checked += 1;
            // Never more than one for each vault once a change is through.
            assert!(names.names.lock().unwrap().len() <= store[0].into());
        }
        assert_eq!(checked, 33);
    }

    #[test]
    fn every_way_to_be_interrupted_leaves_one_clear_answer() {
        let store = [1; 16];
        for (fault, says, after) in [
            (Fault::NotMade, Err(AnchorError::Unavailable), mark(1, 1)),
            (Fault::NoAnswer, Err(AnchorError::Unavailable), mark(2, 2)),
            (Fault::Lie, Err(AnchorError::Unavailable), mark(1, 1)),
            (Fault::NotRemoved, Ok(()), mark(2, 2)),
            (Fault::Silent, Err(AnchorError::Unavailable), mark(1, 1)),
        ] {
            let (names, mut counter) = counter();
            counter.register(&store, mark(1, 1)).unwrap();
            *names.fault.lock().unwrap() = fault;
            assert_eq!(counter.advance(&store, mark(1, 1), mark(2, 2)), says);
            *names.fault.lock().unwrap() = Fault::None;
            assert_eq!(counter.read(&store), Ok(Some(after)));
            // It goes on from there, and what was left behind goes away.
            let next = mark(after.generation + 1, 9);
            counter.advance(&store, after, next).unwrap();
            assert_eq!(counter.read(&store), Ok(Some(next)));
            assert_eq!(names.names.lock().unwrap().len(), 1);
        }
    }

    #[test]
    fn two_vaults_do_not_disturb_each_other() {
        let (_, mut counter) = counter();
        let (one, two) = ([1; 16], [2; 16]);
        counter.register(&one, mark(1, 1)).unwrap();
        counter.register(&two, mark(1, 5)).unwrap();
        counter.advance(&two, mark(1, 5), mark(2, 6)).unwrap();
        counter.advance(&two, mark(2, 6), mark(3, 7)).unwrap();
        assert_eq!(counter.read(&one), Ok(Some(mark(1, 1))));
        assert_eq!(counter.read(&two), Ok(Some(mark(3, 7))));
    }

    #[test]
    fn a_silent_one_is_not_an_empty_one() {
        let (names, counter) = counter();
        assert!(counter.is_empty());
        assert_eq!(counter.wear(), Ok(None));
        *names.fault.lock().unwrap() = Fault::Silent;
        assert!(!counter.is_empty());
        assert_eq!(counter.read(&[1; 16]), Err(AnchorError::Unavailable));
        assert_eq!(counter.wear(), Err(AnchorError::Unavailable));
    }

    #[test]
    fn what_nobody_understands_is_never_guessed() {
        let store = [1; 16];
        let good = name(&store, mark(7, 7));
        for wrong in [
            "mark.".to_owned(),
            good.replace(".7.", ".07."),
            good.replace(".7.", ".+7."),
            good.replace(".7.", ".-7."),
            good.replace(".0707", ".07"),
            good.replace("01.7", "0G.7"),
            format!("{good}.1"),
            // The same number for another save.
            name(&store, mark(7, 8)),
        ] {
            let (names, counter) = counter();
            names.names.lock().unwrap().insert(wrong.clone());
            if wrong != name(&store, mark(7, 8)) {
                let alone = counter.read(&store);
                assert_eq!(alone, Err(AnchorError::Unavailable), "{wrong}");
            }
            names.names.lock().unwrap().insert(good.clone());
            assert_eq!(
                counter.read(&store),
                Err(AnchorError::Unavailable),
                "{wrong}"
            );
        }
        // The key for the finger is there too.
        let (names, counter) = counter();
        names.names.lock().unwrap().extend([good, "finger".into()]);
        assert_eq!(counter.read(&store), Ok(Some(mark(7, 7))));
        assert_eq!(counter.read(&[2; 16]), Ok(None));
    }

    #[test]
    fn a_name_is_short_enough_for_a_phone() {
        assert_eq!(name(&[255; 16], mark(u64::MAX, 255)).len(), 107);
    }
}
