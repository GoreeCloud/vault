// SPDX-License-Identifier: GPL-3.0-only
//! Cutting a sealed copy into records, and putting it together again.
//!
//! A device has two places on the server, `a` and `b`, named after its store
//! label. A new copy goes to the place that does not hold the latest complete
//! one. An upload that is cut short therefore never costs the earlier copy.
//!
//! Every piece says which save it belongs to and how many there are. That only
//! tells which pieces belong together. Whether the result is genuine is for the
//! chamber to decide, which authenticates all of it.

use goreecloud_vault_chamber::envelope::{Header, MAX_SEALED};
use open_sync_core::{MAX_PAYLOAD, Mutation, Operation};
use std::collections::BTreeMap;

/// Record name to revision and content. Empty content means deleted.
pub type Records = BTreeMap<String, (u64, Vec<u8>)>;

/// The outer save label, the piece's number and how many there are.
const HEAD: usize = 24 + 4 + 4;
const DATA: usize = MAX_PAYLOAD - HEAD;
const MAX_PIECES: usize = MAX_SEALED.div_ceil(DATA);

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn place(header: &Header, side: char) -> String {
    format!("{}.{side}", hex(&header.store))
}

fn piece(copy: &[u8], header: &Header, number: usize) -> Vec<u8> {
    let count = copy.len().div_ceil(DATA) as u32;
    let mut out = Vec::with_capacity(HEAD + DATA);
    out.extend(header.mark.save);
    out.extend((number as u32).to_be_bytes());
    out.extend(count.to_be_bytes());
    out.extend(copy.chunks(DATA).nth(number).unwrap_or_default());
    out
}

/// The copy at one place, if all its pieces are there.
fn assemble(records: &Records, place: &str) -> Option<Vec<u8>> {
    let read = |number: usize| {
        let (_, content) = records.get(&format!("{place}.{number}"))?;
        content.split_at_checked(HEAD)
    };
    let (first, _) = read(0)?;
    let count = u32::from_be_bytes(first[28..].try_into().ok()?) as usize;
    if !(1..=MAX_PIECES).contains(&count) {
        return None;
    }
    let mut copy = Vec::new();
    for number in 0..count {
        let (head, data) = read(number)?;
        let belongs = head[..24] == first[..24]
            && head[24..28] == (number as u32).to_be_bytes()
            && head[28..] == first[28..];
        // Only the final piece can be short. A count bound alone still
        // permits excess bytes in the final record.
        if !belongs
            || data.is_empty()
            || data.len() > DATA
            || (number + 1 < count && data.len() != DATA)
            || data.len() > MAX_SEALED - copy.len()
        {
            return None;
        }
        copy.extend_from_slice(data);
    }
    Some(copy)
}

/// Every complete copy, whoever stored it.
pub fn copies(records: &Records) -> Vec<Vec<u8>> {
    let places = records.keys().filter_map(|name| name.strip_suffix(".0"));
    places
        .filter_map(|place| assemble(records, place))
        .collect()
}

/// What removes these copies from the server. Without its first piece a copy is
/// none, so one change for each is enough.
pub fn removal(records: &Records, unwanted: &[Vec<u8>]) -> Vec<Mutation> {
    let first = records.iter().filter_map(|(name, (revision, _))| {
        let place = name.strip_suffix(".0")?;
        let copy = assemble(records, place)?;
        unwanted.contains(&copy).then(|| Mutation {
            id: format!("{place}.remove.{revision}"),
            record: name.clone(),
            base_revision: *revision,
            schema_version: 1,
            operation: Operation::Delete,
        })
    });
    first.collect()
}

/// What must still be written for this copy to be on the server. Empty if it is
/// there. `None` if this is not a sealed copy.
pub fn missing(records: &Records, copy: &[u8]) -> Option<Vec<Mutation>> {
    if copy.len() > MAX_SEALED {
        return None;
    }
    let header = Header::parse(copy)?;
    let stored = ['a', 'b'].map(|side| assemble(records, &place(&header, side)));
    if stored.iter().flatten().any(|found| found == copy) {
        return Some(Vec::new());
    }
    // Never touch the later of two complete copies. `None` comes first, so an
    // unfinished upload is continued, and a damaged one is written again.
    let generation = stored.map(|found| {
        let found = Header::parse(&found?)?.mark;
        (found != header.mark).then_some(found.generation)
    });
    let side = if generation[0] <= generation[1] {
        'a'
    } else {
        'b'
    };
    let place = place(&header, side);
    let mutations = (0..copy.len().div_ceil(DATA)).filter_map(|number| {
        let record = format!("{place}.{number}");
        let content = piece(copy, &header, number);
        let (base, old) = records
            .get(&record)
            .map_or((0, None), |(r, c)| (*r, Some(c)));
        if old == Some(&content) {
            return None;
        }
        Some(Mutation {
            // The same request again has the same name, and another never does.
            id: format!("{}.{side}{number}.{base}", hex(&header.mark.save)),
            record,
            base_revision: base,
            schema_version: 1,
            operation: Operation::Put(content),
        })
    });
    Some(mutations.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A header that parses, followed by numbered bytes. Not a real copy.
    fn copy(generation: u64, save: u8, len: usize) -> Vec<u8> {
        let mut copy = vec![0; 260];
        copy[..8].copy_from_slice(b"GCVCHMBR");
        copy[8..12].copy_from_slice(&[0, 4, 0, 1]);
        copy[12..28].fill(7);
        copy[35] = 1;
        copy[36..44].copy_from_slice(&generation.to_be_bytes());
        copy[44..68].fill(save);
        copy.extend((260..len).map(|n| (n / 251) as u8));
        copy
    }

    fn write(records: &mut Records, mutations: &[Mutation]) {
        for m in mutations {
            let Operation::Put(content) = &m.operation else {
                panic!("nothing is ever deleted");
            };
            assert!(content.len() <= MAX_PAYLOAD && m.id.len() <= 96);
            let revision = records.get(&m.record).map_or(0, |(r, _)| *r);
            assert_eq!(m.base_revision, revision);
            records.insert(m.record.clone(), (revision + 1, content.clone()));
        }
    }

    #[test]
    fn a_copy_of_any_size_comes_back_whole() {
        for len in [261, DATA - 1, DATA, DATA + 1, 3 * DATA, 3 * DATA + 5] {
            let copy = copy(1, 1, len);
            let mut records = Records::new();
            let mutations = missing(&records, &copy).unwrap();
            assert_eq!(mutations.len(), len.div_ceil(DATA));
            write(&mut records, &mutations);
            assert!(copies(&records) == [copy.clone()], "{len}");
            assert_eq!(missing(&records, &copy), Some(Vec::new()), "only once");
        }
        assert!(missing(&Records::new(), b"something else").is_none());
    }

    /// After every single piece of an upload, the earlier copy is still whole,
    /// and the upload can go on from there.
    #[test]
    fn an_upload_cut_short_anywhere_keeps_the_earlier_copy() {
        let old = copy(5, 5, 4 * DATA);
        let new = copy(6, 6, 3 * DATA + 9);
        let next = copy(7, 7, 2 * DATA);
        let mut start = Records::new();
        let first = missing(&start, &old).unwrap();
        write(&mut start, &first);
        for done in 0..4 {
            let mut records = start.clone();
            let all = missing(&records, &new).unwrap();
            assert_eq!(all.len(), 4);
            write(&mut records, &all[..done]);
            assert!(copies(&records) == [old.clone()]);
            let rest = missing(&records, &new).unwrap();
            assert_eq!(rest, all[done..], "goes on where it stopped");
            // Or the chamber was saved again meanwhile.
            let mut other = records.clone();
            let later = missing(&other, &next).unwrap();
            write(&mut other, &later);
            assert!(copies(&other) == [old.clone(), next.clone()]);
            write(&mut records, &rest);
            assert!(copies(&records) == [old.clone(), new.clone()]);
            // The older of the two makes room for the one after that.
            let later = missing(&records, &next).unwrap();
            write(&mut records, &later);
            assert!(copies(&records) == [next.clone(), new.clone()]);
        }
    }

    /// The server changed the contents of a copy that is still complete.
    #[test]
    fn a_damaged_copy_is_written_again() {
        let (old, new) = (copy(1, 1, 2 * DATA), copy(2, 2, 2 * DATA));
        let mut records = Records::new();
        for copy in [&old, &new] {
            let all = missing(&records, copy).unwrap();
            write(&mut records, &all);
        }
        let place = format!("{}.b", "07".repeat(16));
        records.get_mut(&format!("{place}.1")).unwrap().1[HEAD] ^= 1;
        let repair = missing(&records, &new).unwrap();
        assert_eq!(repair.len(), 1);
        write(&mut records, &repair);
        assert!(copies(&records) == [old, new]);
    }

    #[test]
    fn a_stored_copy_is_left_alone_whatever_the_other_place_holds() {
        let (old, new) = (copy(1, 1, 2 * DATA), copy(2, 2, 2 * DATA));
        let mut records = Records::new();
        for copy in [&old, &new] {
            let all = missing(&records, copy).unwrap();
            write(&mut records, &all);
        }
        records.remove(&format!("{}.a.1", "07".repeat(16)));
        assert!(copies(&records) == [new.clone()], "the older one is broken");
        assert_eq!(missing(&records, &new), Some(Vec::new()));
    }

    #[test]
    fn only_unwanted_copies_are_removed() {
        let (junk, good) = (copy(1, 1, 2 * DATA), copy(2, 2, 2 * DATA));
        let mut records = Records::new();
        for copy in [&junk, &good] {
            let all = missing(&records, copy).unwrap();
            write(&mut records, &all);
        }
        let all = removal(&records, std::slice::from_ref(&junk));
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].operation, Operation::Delete);
        assert_eq!(all[0].base_revision, 1);
        records.insert(all[0].record.clone(), (2, Vec::new()));
        assert!(copies(&records) == [good]);
        assert_eq!(removal(&records, &[junk]), [], "already gone");
    }

    #[test]
    fn pieces_that_do_not_belong_together_are_no_copy() {
        let whole = |records: &Records| !copies(records).is_empty();
        let mut good = Records::new();
        let all = missing(&good, &copy(1, 1, 3 * DATA)).unwrap();
        write(&mut good, &all);
        assert!(whole(&good));
        let place = format!("{}.a", "07".repeat(16));
        let second = format!("{place}.1");
        type Change = fn(&mut Vec<u8>);
        let changes: [Change; 7] = [
            |c| c.clear(),
            |c| c.truncate(HEAD + DATA - 1),
            |c| c.push(0),
            |c| c.truncate(HEAD - 1),
            |c| c[0] ^= 1,
            |c| c[27] ^= 1,
            |c| c[31] ^= 1,
        ];
        for change in changes {
            let mut bad = good.clone();
            change(&mut bad.get_mut(&second).unwrap().1);
            assert!(!whole(&bad));
        }
        for length in [HEAD, HEAD + DATA + 1] {
            let mut bad = good.clone();
            bad.get_mut(&format!("{place}.2"))
                .unwrap()
                .1
                .resize(length, 0);
            assert!(!whole(&bad));
        }
        let mut bad = good.clone();
        bad.remove(&second);
        assert!(!whole(&bad));
        // A count that would never end, or that promises nothing.
        let mut bad = good.clone();
        let first = &mut bad.get_mut(&format!("{place}.0")).unwrap().1;
        first[28..32].fill(0xff);
        assert!(!whole(&bad));
        bad.get_mut(&format!("{place}.0")).unwrap().1[28..32].fill(0);
        assert!(!whole(&bad));
        let mut other = good.clone();
        other.insert("someone.else.0".into(), (1, b"short".to_vec()));
        other.insert("odd".into(), (1, Vec::new()));
        assert!(copies(&other) == copies(&good));
    }
}
