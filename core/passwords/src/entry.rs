// SPDX-License-Identifier: GPL-3.0-only

use zeroize::Zeroizing;

const MAGIC: &[u8; 4] = b"GCVP";
/// Without fields of a person's own, as it was before there were any. So an
/// entry can still be written in one way only.
const PLAIN: u8 = 1;
/// With at least one.
const WITH_OWN: u8 = 2;
/// How many fields of their own a person can add to one entry.
pub const MAX_OWN: usize = 30;
/// In bytes.
pub const MAX_OWN_NAME: usize = 100;
pub const MAX_OWN_TEXT: usize = 2_000;
/// All of an entry together. A chamber takes at most 65,536 bytes for one item.
pub const MAX_BYTES: usize = 60_000;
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

/// A field that a person added and named. No `Debug`: it would print the text.
#[derive(Clone, Eq, PartialEq)]
pub struct Own {
    pub name: String,
    pub text: Zeroizing<String>,
    /// Whether it may only be shown on purpose, like a password.
    pub covered: bool,
}

/// Why fields of a person's own cannot be stored. The number says which one.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OwnProblem {
    NoName(usize),
    /// Too long, or with a character that nobody can see.
    BadName(usize),
    /// An earlier one has this name. Capital letters make no difference.
    Twice(usize),
    TooLong(usize),
    /// The text has a character that nobody can see.
    Hidden(usize),
    /// Too many of them, or too much in all.
    TooMuch,
}

/// One password with what a person needs to use it. No `Debug`: it would print
/// the password.
#[derive(Clone, Eq, PartialEq)]
pub struct Entry {
    parts: [Zeroizing<String>; 5],
    own: Vec<Own>,
    /// When it was last changed: seconds since 1970, by the clock of the device
    /// that changed it. Only for showing.
    pub changed: u64,
}

fn hidden(c: char, lines: bool) -> bool {
    (c.is_control() && !(c == '\n' && lines))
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
    match text.contains(|c| hidden(c, field == Field::Note)) {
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
            own: Vec::new(),
            changed,
        })
    }

    /// The same entry with these fields of a person's own, in this order.
    /// Nothing is trimmed or repaired.
    pub fn with_own(mut self, own: Vec<Own>) -> Result<Self, OwnProblem> {
        for (at, field) in own.iter().enumerate() {
            let name = field.name.trim();
            if name.is_empty() {
                return Err(OwnProblem::NoName(at));
            }
            if name != field.name
                || name.len() > MAX_OWN_NAME
                || name.contains(|c| hidden(c, false))
            {
                return Err(OwnProblem::BadName(at));
            }
            let same = |other: &Own| other.name.to_lowercase() == name.to_lowercase();
            if own[..at].iter().any(same) {
                return Err(OwnProblem::Twice(at));
            }
            if field.text.len() > MAX_OWN_TEXT {
                return Err(OwnProblem::TooLong(at));
            }
            if field.text.contains(|c| hidden(c, true)) {
                return Err(OwnProblem::Hidden(at));
            }
        }
        self.own = own;
        match self.own.len() > MAX_OWN || self.size() > MAX_BYTES {
            true => Err(OwnProblem::TooMuch),
            false => Ok(self),
        }
    }

    pub fn own(&self) -> &[Own] {
        &self.own
    }

    fn size(&self) -> usize {
        let own = |own: &Own| 1 + 2 + own.name.len() + 2 + own.text.len();
        let own = self.own.iter().map(own).sum::<usize>();
        let parts = self.parts.iter().map(|part| 2 + part.len()).sum::<usize>();
        HEAD + parts + own + usize::from(!self.own.is_empty())
    }

    pub fn get(&self, field: Field) -> &str {
        &self.parts[field as usize]
    }

    pub fn to_bytes(&self) -> Zeroizing<Vec<u8>> {
        // Never grows, so that no partial copy is left behind.
        let mut out = Zeroizing::new(Vec::with_capacity(self.size()));
        out.extend_from_slice(MAGIC);
        out.push(match self.own.is_empty() {
            true => PLAIN,
            false => WITH_OWN,
        });
        out.extend_from_slice(&self.changed.to_le_bytes());
        let text = |out: &mut Vec<u8>, text: &str| {
            let length = u16::try_from(text.len()).expect("checked before");
            out.extend_from_slice(&length.to_le_bytes());
            out.extend_from_slice(text.as_bytes());
        };
        for part in &self.parts {
            text(&mut out, part);
        }
        if !self.own.is_empty() {
            out.push(u8::try_from(self.own.len()).expect("checked before"));
        }
        for own in &self.own {
            out.push(u8::from(own.covered));
            text(&mut out, &own.name);
            text(&mut out, &own.text);
        }
        out
    }

    /// Accepts exactly what [`Self::to_bytes`] writes.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Unreadable> {
        let rest = bytes.strip_prefix(MAGIC).ok_or(Unreadable::Damaged)?;
        let (&version, rest) = rest.split_first().ok_or(Unreadable::Damaged)?;
        match version {
            PLAIN | WITH_OWN => Self::parts(rest, version == WITH_OWN).ok_or(Unreadable::Damaged),
            0 => Err(Unreadable::Damaged),
            _ => Err(Unreadable::Newer),
        }
    }

    fn parts(rest: &[u8], with_own: bool) -> Option<Self> {
        fn text<'a>(rest: &mut &'a [u8]) -> Option<&'a str> {
            let (length, after) = rest.split_first_chunk::<2>()?;
            let (text, after) = after.split_at_checked(u16::from_le_bytes(*length).into())?;
            *rest = after;
            std::str::from_utf8(text).ok()
        }
        fn byte(rest: &mut &[u8]) -> Option<u8> {
            let (&byte, after) = rest.split_first()?;
            *rest = after;
            Some(byte)
        }
        let (changed, mut rest) = rest.split_first_chunk::<8>()?;
        let mut parts = [""; 5];
        for part in &mut parts {
            *part = text(&mut rest)?;
        }
        let mut entry = Self::account(parts, u64::from_le_bytes(*changed)).ok()?;
        if with_own {
            let count = byte(&mut rest).filter(|count| *count > 0)?;
            let mut own = Vec::new();
            for _ in 0..count {
                let covered = match byte(&mut rest)? {
                    0 => false,
                    1 => true,
                    _ => return None,
                };
                own.push(Own {
                    covered,
                    name: text(&mut rest)?.to_owned(),
                    text: Zeroizing::new(text(&mut rest)?.to_owned()),
                });
            }
            entry = entry.with_own(own).ok()?;
        }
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

    fn own(name: &str, text: &str, covered: bool) -> Own {
        Own {
            name: name.into(),
            text: Zeroizing::new(text.into()),
            covered,
        }
    }

    fn with_own() -> Entry {
        let fields = vec![own("Größe", "", false), own("PIN", "00\n11", true)];
        sample().with_own(fields).ok().unwrap()
    }

    #[test]
    fn fields_of_ones_own_come_back_in_their_order() {
        let entry = with_own();
        let back = Entry::from_bytes(&entry.to_bytes()).ok().unwrap();
        assert!(back == entry);
        let names: Vec<_> = back.own().iter().map(|own| &*own.name).collect();
        assert_eq!(names, ["Größe", "PIN"]);
        assert_eq!(&*back.own()[1].text, "00\n11");
        assert!(back.own()[1].covered && !back.own()[0].covered);
        for (field, text) in Field::ALL.into_iter().zip(SAMPLE) {
            assert_eq!(back.get(field), text);
        }
        // Without them it is stored as it always was.
        let none = back.with_own(Vec::new()).ok().unwrap();
        assert_eq!(*none.to_bytes(), *sample().to_bytes());
        // And the later form is refused if it has none.
        let mut empty = sample().to_bytes().to_vec();
        empty[4] = WITH_OWN;
        empty.push(0);
        assert_eq!(Entry::from_bytes(&empty).err(), Some(Unreadable::Damaged));
    }

    /// The same bytes are written out in docs/PASSWORD-ENTRY.md.
    #[test]
    fn the_bytes_with_a_field_are_those_of_the_document() {
        let entry = Entry::new(["A", "b", "", "", "c1"], 258).ok().unwrap();
        let entry = entry.with_own(vec![own("PIN", "42", true)]).ok().unwrap();
        let bytes = entry.to_bytes();
        assert_eq!(bytes.len(), bytes.capacity());
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            "4743565002020100000000000001004101006200000000020063310101030050494e02003432"
        );
        assert!(include_str!("../../../docs/PASSWORD-ENTRY.md").contains(&hex));
    }

    #[test]
    fn says_which_field_of_ones_own_cannot_be_stored() {
        use OwnProblem::*;
        let fine = || own("PIN", "1", true);
        let why = |fields| sample().with_own(fields).err();
        assert_eq!(why(vec![fine(), own(" ", "1", false)]), Some(NoName(1)));
        assert_eq!(why(vec![own("a ", "", false)]), Some(BadName(0)));
        assert_eq!(why(vec![own("a\nb", "", false)]), Some(BadName(0)));
        assert_eq!(why(vec![own("a\u{200b}b", "", false)]), Some(BadName(0)));
        let long = "x".repeat(MAX_OWN_NAME + 1);
        assert_eq!(why(vec![own(&long[1..], "", false)]), None);
        assert_eq!(why(vec![own(&long, "", false)]), Some(BadName(0)));
        assert_eq!(why(vec![fine(), own("pin", "", false)]), Some(Twice(1)));
        let long = "x".repeat(MAX_OWN_TEXT + 1);
        assert_eq!(why(vec![own("a", &long[1..], false)]), None);
        assert_eq!(why(vec![own("a", &long, false)]), Some(TooLong(0)));
        assert_eq!(why(vec![own("a", "b\u{202e}", true)]), Some(Hidden(0)));
        let many = |n| (0..n).map(|n| own(&format!("{n}"), "", false)).collect();
        assert_eq!(why(many(MAX_OWN)), None);
        assert_eq!(why(many(MAX_OWN + 1)), Some(TooMuch));
    }

    #[test]
    fn refuses_everything_else() {
        refuses_all_but(&sample());
        refuses_all_but(&with_own());
    }

    fn refuses_all_but(entry: &Entry) {
        let bytes = entry.to_bytes();
        for end in 0..bytes.len() {
            let cut = Entry::from_bytes(&bytes[..end]);
            assert_eq!(cut.err(), Some(Unreadable::Damaged));
        }
        let mut longer = bytes.to_vec();
        longer.push(0);
        assert_eq!(Entry::from_bytes(&longer).err(), Some(Unreadable::Damaged));
        for (version, expected) in [(0, Unreadable::Damaged), (3, Unreadable::Newer)] {
            let mut other = bytes.to_vec();
            other[4] = version;
            assert_eq!(Entry::from_bytes(&other).err(), Some(expected));
        }
        // Whatever is accepted is stored in exactly one way.
        for at in 0..bytes.len() {
            for bit in 0..8 {
                let mut other = bytes.to_vec();
                other[at] ^= 1 << bit;
                if let Ok(read) = Entry::from_bytes(&other) {
                    assert_eq!(*read.to_bytes(), other);
                    assert!(other != *bytes);
                }
            }
        }
    }

    #[test]
    fn the_longest_entry_fits_in_a_chamber() {
        let longest = Field::ALL.map(|field| "x".repeat(field.limit()));
        let entry = Entry::new(longest.each_ref().map(|text| &**text), 0);
        let entry = entry.ok().unwrap();
        assert!(entry.to_bytes().len() < MAX_BYTES);
        // With all that fits, and one field more.
        let text = "x".repeat(MAX_OWN_TEXT);
        let fields = |n| (0..n).map(|n| own(&format!("{n}"), &text, true)).collect();
        let full = entry.clone().with_own(fields(23)).ok().unwrap();
        assert!(full.to_bytes().len() <= MAX_BYTES);
        assert!(Entry::from_bytes(&full.to_bytes()).ok().unwrap() == full);
        let more = entry.with_own(fields(24)).err();
        assert_eq!(more, Some(OwnProblem::TooMuch));
    }
}
