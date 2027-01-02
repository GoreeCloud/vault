// SPDX-License-Identifier: GPL-3.0-only
//! A backup as one file, although a vault is two. Both parts are sealed, and this
//! says only where each of them begins. `docs/ONE-TIME-CODES.md` has the bytes.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};

const MAGIC: &[u8; 7] = b"GCVBACK";
const VERSION: u8 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Part {
    Vault,
    Codes,
}

impl Part {
    /// In the order in which they come.
    const ALL: [Self; 2] = [Self::Vault, Self::Codes];

    fn kind(self) -> u8 {
        match self {
            Self::Vault => 1,
            Self::Codes => 2,
        }
    }
}

fn wrong() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

pub fn make(parts: Vec<(Part, File)>, to: &mut File) -> io::Result<()> {
    let count = u8::try_from(parts.len()).map_err(|_| wrong())?;
    to.write_all(MAGIC)?;
    to.write_all(&[VERSION, count])?;
    for (part, file) in &parts {
        to.write_all(&[part.kind()])?;
        to.write_all(&file.metadata()?.len().to_le_bytes())?;
    }
    for (_, mut file) in parts {
        io::copy(&mut file, to)?;
    }
    to.sync_all()
}

/// Take it apart. A file from before there were codes is the vault as it is.
/// Whatever does not fit exactly is refused.
pub fn open(mut from: File, place: impl Fn(Part) -> io::Result<File>) -> io::Result<()> {
    let mut start = Vec::new();
    (&from).take(9).read_to_end(&mut start)?;
    if start.is_empty()
        || (start.len() < 9 && (MAGIC.starts_with(&start) || start.starts_with(MAGIC)))
    {
        return Err(wrong());
    }
    let Some(&[version, count]) = start.strip_prefix(MAGIC) else {
        from.seek(SeekFrom::Start(0))?;
        return io::copy(&mut from, &mut place(Part::Vault)?).map(drop);
    };
    let known = Part::ALL.iter().take(count.into());
    if version != VERSION || !(1..=Part::ALL.len()).contains(&count.into()) {
        return Err(wrong());
    }
    let mut parts = Vec::new();
    for &part in known {
        let (mut kind, mut length) = ([0; 1], [0; 8]);
        from.read_exact(&mut kind)?;
        from.read_exact(&mut length)?;
        if kind != [part.kind()] {
            return Err(wrong());
        }
        let size = u64::from_le_bytes(length);
        if size == 0 {
            return Err(wrong());
        }
        parts.push((part, size));
    }
    // Reject a bad table before creating either restore file.
    let end = parts
        .iter()
        .try_fold(from.stream_position()?, |offset, (_, size)| {
            offset.checked_add(*size)
        })
        .ok_or_else(wrong)?;
    if end != from.metadata()?.len() {
        return Err(wrong());
    }
    for (part, length) in parts {
        let copied = io::copy(&mut (&from).take(length), &mut place(part)?)?;
        if copied != length {
            return Err(wrong());
        }
    }
    match from.read(&mut [0; 1])? {
        0 => Ok(()),
        _ => Err(wrong()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    impl Scratch {
        fn file(&self, name: &str, bytes: &[u8]) -> File {
            std::fs::write(self.0.join(name), bytes).unwrap();
            File::open(self.0.join(name)).unwrap()
        }

        /// What comes out of these bytes: the vault, and the codes.
        fn open(&self, bytes: &[u8]) -> Option<(Vec<u8>, Option<Vec<u8>>)> {
            let name = |part| match part {
                Part::Vault => self.0.join("a"),
                Part::Codes => self.0.join("b"),
            };
            for part in Part::ALL {
                let _ = std::fs::remove_file(name(part));
            }
            open(self.file("all", bytes), |part| File::create(name(part))).ok()?;
            let read = |part| std::fs::read(name(part)).ok();
            Some((read(Part::Vault)?, read(Part::Codes)))
        }

        fn make(&self, parts: &[(Part, &[u8])]) -> Vec<u8> {
            let parts = parts.iter().map(|(part, bytes)| {
                let name = format!("from-{}", part.kind());
                (*part, self.file(&name, bytes))
            });
            let mut to = File::create(self.0.join("made")).unwrap();
            make(parts.collect(), &mut to).unwrap();
            std::fs::read(self.0.join("made")).unwrap()
        }
    }

    #[test]
    fn everything_fits_exactly_or_is_refused() {
        let scratch =
            Scratch(std::env::temp_dir().join(format!("vault-bundle-{}", std::process::id())));
        std::fs::create_dir(&scratch.0).unwrap();
        let (vault, codes) = (b"SQLite made up".as_slice(), b"another".as_slice());
        let one = scratch.make(&[(Part::Vault, vault)]);
        assert_eq!(scratch.open(&one), Some((vault.to_vec(), None)));
        let both = scratch.make(&[(Part::Vault, vault), (Part::Codes, codes)]);
        assert_eq!(both[..10], *b"GCVBACK\x01\x02\x01");
        assert_eq!(both.len(), 9 + 2 * 9 + vault.len() + codes.len());
        let whole = Some((vault.to_vec(), Some(codes.to_vec())));
        assert_eq!(scratch.open(&both), whole);
        // One from before is nothing but the vault.
        assert_eq!(scratch.open(vault), Some((vault.to_vec(), None)));
        assert_eq!(scratch.open(b""), None);
        for invalid in [
            scratch.make(&[(Part::Vault, b"")]),
            scratch.make(&[(Part::Vault, vault), (Part::Codes, b"")]),
            both[..both.len() - 1].to_vec(),
            [one.as_slice(), b"x"].concat(),
        ] {
            assert!(
                open(scratch.file("invalid", &invalid), |_| panic!(
                    "created output for invalid table"
                ))
                .is_err()
            );
        }
        for length in 0..both.len() {
            let short = scratch.open(&both[..length]);
            assert!(short.is_none(), "{length}");
        }
        assert_eq!(scratch.open(&[&both[..], b"x"].concat()), None);
        for (at, byte) in [
            (7, 2),
            (7, 0),
            (8, 0),
            (8, 1),
            (8, 3),
            (9, 2),
            (10, 1),
            (17, 1),
            (18, 1),
            (26, 255),
        ] {
            let mut other = both.clone();
            other[at] = byte;
            assert_eq!(scratch.open(&other), None, "byte {at} as {byte}");
        }
        let turned = scratch.make(&[(Part::Codes, codes), (Part::Vault, vault)]);
        assert_eq!(scratch.open(&turned), None);
    }
}
