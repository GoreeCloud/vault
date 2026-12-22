// SPDX-License-Identifier: GPL-3.0-only
//! A counter in an ordinary file, for trying things out only.
//!
//! It follows the counter contract, but whoever can put back an old chamber
//! file can put back this file too. Never use it to protect anything.

use goreecloud_vault_chamber::anchor::{Anchor, AnchorError, Mark, StoreId, advanced, registered};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub struct FileCounter(PathBuf);

type Marks = BTreeMap<StoreId, Mark>;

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
        File::create_new(path)?.sync_all()?;
        Ok(Self(path.to_owned()))
    }

    /// A missing or damaged file is noticed on first use.
    pub fn at(path: &Path) -> Self {
        Self(path.to_owned())
    }

    fn load(&self) -> Result<Marks, AnchorError> {
        let text = std::fs::read_to_string(&self.0).map_err(|_| AnchorError::Unavailable)?;
        text.lines()
            .map(parse)
            .collect::<Option<_>>()
            .ok_or(AnchorError::Unavailable)
    }

    fn change(
        &mut self,
        store: &StoreId,
        rule: impl FnOnce(Option<Mark>) -> Result<Mark, AnchorError>,
    ) -> Result<(), AnchorError> {
        let mut marks = self.load()?;
        marks.insert(*store, rule(marks.get(store).copied())?);
        self.replace(&marks).map_err(|_| AnchorError::Unavailable)
    }

    fn replace(&self, marks: &Marks) -> io::Result<()> {
        let next = self.0.with_extension("next");
        let mut file = File::create(&next)?;
        for (store, mark) in marks {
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
        Ok(self.load()?.get(store).copied())
    }

    fn register(&mut self, store: &StoreId, first: Mark) -> Result<(), AnchorError> {
        self.change(store, |recorded| registered(recorded, first))
    }

    fn advance(&mut self, store: &StoreId, current: Mark, next: Mark) -> Result<(), AnchorError> {
        self.change(store, |recorded| advanced(recorded, current, next))
    }
}
