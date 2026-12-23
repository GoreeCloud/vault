// SPDX-License-Identifier: GPL-3.0-only
//! A counter in an ordinary file, for trying things out only.
//!
//! It follows the counter contract, but whoever can put back an old chamber
//! file can put back this file too. Never use it to protect anything.
//!
//! It pretends to wear out after a few changes, so that a person can see what
//! happens then. A real counter lasts for thousands.

use goreecloud_vault_chamber::anchor::{
    Anchor, AnchorError, Mark, StoreId, Wear, advanced, registered,
};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Changes a new counter allows, and how many more each time it is raised.
pub const LIMIT: u64 = 12;
/// Warn when this many changes are left.
pub const WARN: u64 = 4;

pub struct FileCounter(PathBuf);

struct State {
    changes: u64,
    limit: u64,
    marks: BTreeMap<StoreId, Mark>,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let mut out = [0; N];
    if text.len() != 2 * N || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    for (at, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * at..2 * at + 2], 16).ok()?;
    }
    Some(out)
}

/// The first line: `changes 3 of 12`.
fn parse_use(line: &str) -> Option<(u64, u64)> {
    let (changes, limit) = line.strip_prefix("changes ")?.split_once(" of ")?;
    Some((changes.parse().ok()?, limit.parse().ok()?))
}

fn parse(line: &str) -> Option<(StoreId, Mark)> {
    let mut words = line.split(' ');
    let store = unhex(words.next()?)?;
    let generation = words.next()?.parse().ok()?;
    let save = unhex(words.next()?)?;
    words
        .next()
        .is_none()
        .then_some((store, Mark { generation, save }))
}

impl FileCounter {
    /// Start an empty counter in a new file.
    pub fn create(path: &Path) -> io::Result<Self> {
        Self::create_with(path, LIMIT)
    }

    /// As `create`, for another number of changes.
    pub fn create_with(path: &Path, limit: u64) -> io::Result<Self> {
        let mut file = File::create_new(path)?;
        writeln!(file, "changes 0 of {limit}")?;
        file.sync_all()?;
        Ok(Self(path.to_owned()))
    }

    /// A missing or damaged file is noticed on first use.
    pub fn at(path: &Path) -> Self {
        Self(path.to_owned())
    }

    /// Allow more changes. With a real counter this is a decision about how
    /// much to trust the hardware.
    pub fn raise(&mut self) -> Result<(), AnchorError> {
        let mut state = self.load()?;
        state.limit = state.limit.saturating_add(LIMIT);
        self.replace(&state).map_err(|_| AnchorError::Unavailable)
    }

    /// Start again without knowing any store, as after a hardware counter was
    /// cleared. No chamber opens by itself then.
    pub fn lose(&mut self) -> io::Result<()> {
        self.replace(&State {
            changes: 0,
            limit: LIMIT,
            marks: BTreeMap::new(),
        })
    }

    fn load(&self) -> Result<State, AnchorError> {
        let text = std::fs::read_to_string(&self.0).map_err(|_| AnchorError::Unavailable)?;
        let mut lines = text.lines();
        let read = || {
            let (changes, limit) = parse_use(lines.next()?)?;
            let marks = lines.map(parse).collect::<Option<_>>()?;
            Some(State {
                changes,
                limit,
                marks,
            })
        };
        read().ok_or(AnchorError::Unavailable)
    }

    fn change(
        &mut self,
        store: &StoreId,
        rule: impl FnOnce(Option<Mark>) -> Result<Mark, AnchorError>,
    ) -> Result<(), AnchorError> {
        let mut state = self.load()?;
        let mark = rule(state.marks.get(store).copied())?;
        if state.changes >= state.limit {
            return Err(AnchorError::Exhausted);
        }
        state.changes += 1;
        state.marks.insert(*store, mark);
        self.replace(&state).map_err(|_| AnchorError::Unavailable)
    }

    fn replace(&self, state: &State) -> io::Result<()> {
        let next = self.0.with_extension("next");
        let mut file = File::create(&next)?;
        writeln!(file, "changes {} of {}", state.changes, state.limit)?;
        for (store, mark) in &state.marks {
            let (store, save) = (hex(store), hex(&mark.save));
            writeln!(file, "{store} {} {save}", mark.generation)?;
        }
        file.sync_all()?;
        std::fs::rename(&next, &self.0)?;
        if let (true, Some(folder)) = (cfg!(unix), self.0.parent()) {
            File::open(folder)?.sync_all()?;
        }
        Ok(())
    }
}

impl Anchor for FileCounter {
    fn read(&self, store: &StoreId) -> Result<Option<Mark>, AnchorError> {
        Ok(self.load()?.marks.get(store).copied())
    }

    fn register(&mut self, store: &StoreId, first: Mark) -> Result<(), AnchorError> {
        self.change(store, |recorded| registered(recorded, first))
    }

    fn advance(&mut self, store: &StoreId, current: Mark, next: Mark) -> Result<(), AnchorError> {
        self.change(store, |recorded| advanced(recorded, current, next))
    }

    fn wear(&self) -> Result<Option<Wear>, AnchorError> {
        let state = self.load()?;
        let left = state.limit.saturating_sub(state.changes);
        Ok(Some(Wear {
            left,
            warn: left <= WARN,
        }))
    }
}
