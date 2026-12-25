// SPDX-License-Identifier: GPL-3.0-only

use zeroize::Zeroizing;

const MAGIC: &[u8; 4] = b"GCVP";
const VERSION: u8 = 1;
const HEAD: usize = MAGIC.len() + 1 + 8;

/// The parts of an entry, in the order in which they are stored.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Field {
    Name,
    User,
    Site,
    Note,
    Password,
}

impl Field {
    pub const ALL: [Self; 5] = [
        Self::Name,
        Self::User,
        Self::Site,
        Self::Note,
        Self::Password,
    ];

    /// In bytes. Together far below what one item of a chamber can hold.
    pub fn limit(self) -> usize {
        match self {
            Self::Name => 200,
            Self::User | Self::Site | Self::Password => 1_000,
            Self::Note => 10_000,
        }
    }

    fn required(self) -> bool {
        matches!(self, Self::Name)
    }
}

/// Why a part cannot be stored.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Problem {
    Missing(Field),
    TooLong(Field),
    /// Has a character that nobody can see, or one that changes how the text
    /// around it looks. It could make one entry look like another.
    Hidden(Field),
}

/// Why stored bytes are not an entry.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Unreadable {
    /// Made by a later version of Vault. It must be left as it is.
    Newer,
    Damaged,
}

/// One password with what a person needs to use it. No `Debug`: it would print
/// the password.
#[derive(Clone, Eq, PartialEq)]
pub struct Entry {
    parts: [Zeroizing<String>; 5],
    /// When it was last changed: seconds since 1970, by the clock of the device
    /// that changed it. Only for showing.
    pub changed: u64,
}

fn hidden(c: char, field: Field) -> bool {
    (c.is_control() && !(c == '\n' && field == Field::Note))
        || matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{feff}')
        || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}')
        || matches!(c, '\u{2060}'..='\u{206f}' | '\u{e0000}'..='\u{e007f}')
}

fn check(field: Field, text: &str) -> Result<(), Problem> {
    if field.required() && text.trim().is_empty() {
        return Err(Problem::Missing(field));
    }
    if text.len() > field.limit() {
        return Err(Problem::TooLong(field));
    }
    match text.contains(|c| hidden(c, field)) {
        true => Err(Problem::Hidden(field)),
        false => Ok(()),
    }
}

impl Entry {
    /// `parts` in the order of [`Field::ALL`]. Nothing is shortened or repaired:
    /// a password that Vault changed on its own would no longer open anything.
    pub fn new(parts: [&str; 5], changed: u64) -> Result<Self, Problem> {
        let [.., password] = parts;
        match password.trim().is_empty() {
            true => Err(Problem::Missing(Field::Password)),
            false => Self::account(parts, changed),
        }
    }

    /// The same for an account that may have no password, because a person signs
    /// in there with a passkey. Leaving it out has to be on purpose.
    pub fn account(parts: [&str; 5], changed: u64) -> Result<Self, Problem> {
        for (field, text) in Field::ALL.into_iter().zip(parts) {
            check(field, text)?;
        }
        Ok(Self {
            parts: parts.map(|text| Zeroizing::new(text.to_owned())),
            changed,
        })
    }

    pub fn get(&self, field: Field) -> &str {
        &self.parts[field as usize]
    }

    pub fn to_bytes(&self) -> Zeroizing<Vec<u8>> {
        let size = HEAD + self.parts.iter().map(|part| 2 + part.len()).sum::<usize>();
        // Never grows, so that no partial copy is left behind.
        let mut out = Zeroizing::new(Vec::with_capacity(size));
        out.extend_from_slice(MAGIC);
        out.push(VERSION);
        out.extend_from_slice(&self.changed.to_le_bytes());
        for part in &self.parts {
            let length = u16::try_from(part.len()).expect("checked by `new`");
            out.extend_from_slice(&length.to_le_bytes());
            out.extend_from_slice(part.as_bytes());
        }
        out
    }

    /// Accepts exactly what [`Self::to_bytes`] writes.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Unreadable> {
        let rest = bytes.strip_prefix(MAGIC).ok_or(Unreadable::Damaged)?;
        let (&version, rest) = rest.split_first().ok_or(Unreadable::Damaged)?;
        if version > VERSION {
            return Err(Unreadable::Newer);
        }
        if version != VERSION {
            return Err(Unreadable::Damaged);
        }
        Self::parts(rest).ok_or(Unreadable::Damaged)
    }

    fn parts(rest: &[u8]) -> Option<Self> {
        let (changed, mut rest) = rest.split_first_chunk::<8>()?;
        let mut parts = [""; 5];
        for part in &mut parts {
            let (length, after) = rest.split_first_chunk::<2>()?;
            let (text, after) = after.split_at_checked(u16::from_le_bytes(*length).into())?;
            *part = std::str::from_utf8(text).ok()?;
            rest = after;
        }
        let entry = Self::account(parts, u64::from_le_bytes(*changed)).ok()?;
        rest.is_empty().then_some(entry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: [&str; 5] = [
        "Home router",
        "admin",
        "router.example",
        "On\ntwo",
        "made-up",
    ];

    fn sample() -> Entry {
        Entry::new(SAMPLE, 1_798_044_332).ok().unwrap()
    }

    fn problem(field: Field, text: &str) -> Option<Problem> {
        let mut parts = SAMPLE;
        parts[field as usize] = text;
        Entry::new(parts, 0).err()
    }

    #[test]
    fn comes_back_as_it_was_stored() {
        let entry = sample();
        let back = Entry::from_bytes(&entry.to_bytes()).ok().unwrap();
        assert!(back == entry);
        for (field, text) in Field::ALL.into_iter().zip(SAMPLE) {
            assert_eq!(back.get(field), text);
        }
        assert_eq!(back.changed, 1_798_044_332);
        // Nothing is trimmed, joined or put in another form.
        let odd = [" a ", "", "", "", " e\u{301} \u{e9} "];
        let back = Entry::from_bytes(&Entry::new(odd, u64::MAX).ok().unwrap().to_bytes());
        assert_eq!(back.ok().unwrap().get(Field::Password), odd[4]);
    }

    /// The same bytes are written out in docs/PASSWORD-ENTRY.md.
    #[test]
    fn the_bytes_are_those_of_the_document() {
        let entry = Entry::new(["A", "b", "", "", "c1"], 258).ok().unwrap();
        let bytes = entry.to_bytes();
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            "474356500102010000000000000100410100620000000002006331"
        );
        let document = include_str!("../../../docs/PASSWORD-ENTRY.md");
        assert!(document.contains(&hex));
    }

    #[test]
    fn says_what_cannot_be_stored() {
        use Problem::*;
        assert_eq!(problem(Field::Name, " "), Some(Missing(Field::Name)));
        assert_eq!(problem(Field::Password, ""), Some(Missing(Field::Password)));
        for field in [Field::User, Field::Site, Field::Note] {
            assert_eq!(problem(field, ""), None);
        }
        for field in Field::ALL {
            assert_eq!(problem(field, &"x".repeat(field.limit())), None);
            let long = "x".repeat(field.limit() + 1);
            assert_eq!(problem(field, &long), Some(TooLong(field)));
            for hidden in [
                '\0',
                '\u{7f}',
                '\u{202e}',
                '\u{200b}',
                '\u{feff}',
                '\u{e0041}',
            ] {
                let text = format!("a{hidden}b");
                assert_eq!(problem(field, &text), Some(Hidden(field)), "{hidden:?}");
            }
            let two_lines = (field != Field::Note).then_some(Hidden(field));
            assert_eq!(problem(field, "a\nb"), two_lines);
        }
        assert_eq!(problem(Field::Name, "Größe 日本 שלום"), None);
    }

    #[test]
    fn an_account_can_do_without_a_password_on_purpose() {
        let parts = ["Example", "ada", "example.org", "", ""];
        let missing = Entry::new(parts, 7).err();
        assert_eq!(missing, Some(Problem::Missing(Field::Password)));
        let entry = Entry::account(parts, 7).ok().unwrap();
        assert!(Entry::from_bytes(&entry.to_bytes()).ok().unwrap() == entry);
        let nameless = Entry::account(["", "ada", "", "", ""], 7).err();
        assert_eq!(nameless, Some(Problem::Missing(Field::Name)));
    }

    #[test]
    fn refuses_everything_else() {
        let bytes = sample().to_bytes();
        for end in 0..bytes.len() {
            let cut = Entry::from_bytes(&bytes[..end]);
            assert_eq!(cut.err(), Some(Unreadable::Damaged));
        }
        let mut longer = bytes.to_vec();
        longer.push(0);
        assert_eq!(Entry::from_bytes(&longer).err(), Some(Unreadable::Damaged));
        for (version, expected) in [(0, Unreadable::Damaged), (2, Unreadable::Newer)] {
            let mut other = bytes.to_vec();
            other[4] = version;
            assert_eq!(Entry::from_bytes(&other).err(), Some(expected));
        }
        // Whatever is accepted is stored in exactly one way.
        for at in 0..bytes.len() {
            for bit in 0..8 {
                let mut other = bytes.to_vec();
                other[at] ^= 1 << bit;
                if let Ok(entry) = Entry::from_bytes(&other) {
                    assert_eq!(*entry.to_bytes(), other);
                    assert!(entry != sample());
                }
            }
        }
    }

    #[test]
    fn the_longest_entry_fits_in_a_chamber() {
        let longest = Field::ALL.map(|field| "x".repeat(field.limit()));
        let entry = Entry::new(longest.each_ref().map(|text| &**text), 0);
        assert!(entry.ok().unwrap().to_bytes().len() < 1 << 16);
    }
}
