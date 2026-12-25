// SPDX-License-Identifier: GPL-3.0-only
//! As much of the ZIP format as exports need: finding a file in an archive and
//! unpacking it, with a limit. The archive comes from somewhere else, so every
//! number in it is checked.

use crate::Problem;
use miniz_oxide::inflate::decompress_to_vec_with_limit;
use zeroize::Zeroizing;

const END: &[u8] = b"PK\x05\x06";
const ENTRY: &[u8] = b"PK\x01\x02";
const FILE: &[u8] = b"PK\x03\x04";
/// After its fixed part, the end can have a comment of this length.
const MAX_COMMENT: usize = 0xffff;

struct Entry<'a> {
    name: &'a str,
    method: u16,
    packed: usize,
    size: usize,
    at: usize,
    sealed: bool,
}

pub struct Archive<'a> {
    file: &'a [u8],
    entries: Vec<Entry<'a>>,
}

fn short(bytes: &[u8], at: usize) -> Option<usize> {
    let two = bytes.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes(two.try_into().ok()?).into())
}

fn long(bytes: &[u8], at: usize) -> Option<usize> {
    let four = bytes.get(at..at.checked_add(4)?)?;
    usize::try_from(u32::from_le_bytes(four.try_into().ok()?)).ok()
}

fn entries(file: &[u8]) -> Option<Vec<Entry<'_>>> {
    let start = file.len().saturating_sub(22 + MAX_COMMENT);
    let mut ends = file[start..].windows(4).enumerate().rev();
    let end = start + ends.find(|(_, part)| *part == END)?.0;
    let (count, mut at) = (short(file, end + 10)?, long(file, end + 16)?);
    let mut entries = Vec::new();
    for _ in 0..count {
        let rest = file.get(at..)?;
        rest.starts_with(ENTRY).then_some(())?;
        let (name, extra, comment) = (short(rest, 28)?, short(rest, 30)?, short(rest, 32)?);
        entries.push(Entry {
            name: std::str::from_utf8(rest.get(46..46 + name)?).ok()?,
            sealed: short(rest, 8)? & 1 != 0,
            method: u16::try_from(short(rest, 10)?).ok()?,
            packed: long(rest, 20)?,
            size: long(rest, 24)?,
            at: long(rest, 42)?,
        });
        at += 46 + name + extra + comment;
    }
    Some(entries)
}

impl<'a> Archive<'a> {
    pub fn open(file: &'a [u8]) -> Result<Self, Problem> {
        let entries = entries(file).ok_or(Problem::Damaged)?;
        Ok(Self { file, entries })
    }

    pub fn names(&self) -> impl Iterator<Item = &'a str> + '_ {
        self.entries.iter().map(|entry| entry.name)
    }

    pub fn read(&self, name: &str, limit: usize) -> Result<Zeroizing<Vec<u8>>, Problem> {
        let mut entries = self.entries.iter();
        let entry = entries.find(|entry| entry.name == name);
        let entry = entry.ok_or(Problem::Damaged)?;
        if entry.sealed {
            return Err(Problem::Sealed);
        }
        if entry.size > limit {
            return Err(Problem::TooBig);
        }
        let packed = || {
            let rest = self.file.get(entry.at..)?;
            rest.starts_with(FILE).then_some(())?;
            let start = 30 + short(rest, 26)? + short(rest, 28)?;
            rest.get(start..start.checked_add(entry.packed)?)
        };
        let packed = packed().ok_or(Problem::Damaged)?;
        let text = match entry.method {
            0 => packed.to_vec(),
            8 => decompress_to_vec_with_limit(packed, entry.size).map_err(|_| Problem::Damaged)?,
            _ => return Err(Problem::Unknown),
        };
        match text.len() == entry.size {
            true => Ok(Zeroizing::new(text)),
            false => Err(Problem::Damaged),
        }
    }
}
