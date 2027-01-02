// SPDX-License-Identifier: GPL-3.0-only
//! What an item holds that is not a password: a name and any number of labeled
//! fields. Secure notes, SSH keys, tokens and records of your own use it.
//!
//! A chamber stores bytes and does not look into them. The format is specified
//! in `docs/RECORDS.md`. Passwords have a format of their own, in `core/passwords`.

#![forbid(unsafe_code)]

pub mod kinds;
pub mod passkeys;
pub mod places;

use zeroize::Zeroizing;

const MAGIC: &[u8; 4] = b"GCVR";
const VERSION: u8 = 1;
/// In bytes.
pub const MAX_NAME: usize = 200;
pub const MAX_LABEL: usize = 48;
pub const MAX_FIELDS: usize = 32;
/// All of a record together. A chamber takes at most 65,536 bytes for one item.
pub const MAX_BYTES: usize = 60_000;

/// Why something cannot be stored. No secret is repeated here.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Problem {
    NoName,
    /// The name is too long or has a character that nobody can see.
    BadName,
    /// Small letters, digits and single dashes, beginning with a letter.
    BadLabel,
    /// Two fields with one label.
    Twice(String),
    /// Has a character that nobody can see, apart from a new line or a tab.
    Hidden(String),
    TooMuch,
}

/// Why stored bytes are not a record.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Unreadable {
    /// Made by a later version of Vault. It must be left as it is.
    Newer,
    Damaged,
}

/// No `Debug`: it would print the secrets.
#[derive(Clone, Eq, PartialEq)]
pub struct Field {
    pub label: String,
    pub text: Zeroizing<String>,
    /// Whether it may only be shown on purpose.
    pub secret: bool,
}

#[derive(Clone, Eq, PartialEq)]
pub struct Record {
    name: String,
    fields: Vec<Field>,
    /// Seconds since 1970, by the clock of the device that changed it.
    pub changed: u64,
}

/// A label from any text: `Security question 1` becomes `security-question-1`.
pub fn label_of(text: &str) -> Option<String> {
    let mut label = String::new();
    for c in text.to_lowercase().chars() {
        match c {
            'a'..='z' | '0'..='9' => label.push(c),
            _ if !label.is_empty() && !label.ends_with('-') => label.push('-'),
            _ => {}
        }
    }
    label.truncate(40);
    let label = label.trim_matches('-');
    // The first sign has to be a letter.
    let label = match label.starts_with(|c: char| c.is_ascii_digit()) {
        true => format!("field-{label}"),
        false => label.to_owned(),
    };
    is_label(&label).then_some(label)
}

/// The form of a label, and of each part of a `vault://` name.
pub fn is_label(text: &str) -> bool {
    let bytes = text.as_bytes();
    let small = |b: &u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    bytes.len() <= MAX_LABEL
        && bytes.first().is_some_and(u8::is_ascii_lowercase)
        && bytes.last().is_some_and(small)
        && bytes.iter().all(|b| small(b) || *b == b'-')
        && !text.contains("--")
}

/// A character that nobody can see, or one that changes how the text around it
/// looks. It could make one thing look like another.
pub fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{feff}')
        || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}')
        || matches!(c, '\u{2060}'..='\u{206f}' | '\u{e0000}'..='\u{e007f}')
}

impl Record {
    pub fn new(name: &str, fields: Vec<Field>, changed: u64) -> Result<Self, Problem> {
        if name.trim().is_empty() {
            return Err(Problem::NoName);
        }
        if name.len() > MAX_NAME || name.contains(hidden) {
            return Err(Problem::BadName);
        }
        for (at, field) in fields.iter().enumerate() {
            if !is_label(&field.label) {
                return Err(Problem::BadLabel);
            }
            if fields[..at].iter().any(|other| other.label == field.label) {
                return Err(Problem::Twice(field.label.clone()));
            }
            let seen = |c| hidden(c) && c != '\n' && c != '\t';
            if field.text.contains(seen) {
                return Err(Problem::Hidden(field.label.clone()));
            }
        }
        let record = Self {
            name: name.to_owned(),
            fields,
            changed,
        };
        match record.fields.len() > MAX_FIELDS || record.size() > MAX_BYTES {
            true => Err(Problem::TooMuch),
            false => Ok(record),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn fields(&self) -> &[Field] {
        &self.fields
    }

    fn size(&self) -> usize {
        let field = |f: &Field| 1 + 2 + f.label.len() + 2 + f.text.len();
        4 + 1 + 8 + 2 + self.name.len() + 1 + self.fields.iter().map(field).sum::<usize>()
    }

    pub fn to_bytes(&self) -> Zeroizing<Vec<u8>> {
        // Never grows, so that no partial copy is left behind.
        let mut out = Zeroizing::new(Vec::with_capacity(self.size()));
        out.extend_from_slice(MAGIC);
        out.push(VERSION);
        out.extend_from_slice(&self.changed.to_le_bytes());
        let text = |out: &mut Vec<u8>, text: &str| {
            let length = u16::try_from(text.len()).expect("checked by `new`");
            out.extend_from_slice(&length.to_le_bytes());
            out.extend_from_slice(text.as_bytes());
        };
        text(&mut out, &self.name);
        out.push(u8::try_from(self.fields.len()).expect("checked by `new`"));
        for field in &self.fields {
            out.push(u8::from(field.secret));
            text(&mut out, &field.label);
            text(&mut out, &field.text);
        }
        out
    }

    /// Accepts exactly what [`Self::to_bytes`] writes.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Unreadable> {
        let rest = bytes.strip_prefix(MAGIC).ok_or(Unreadable::Damaged)?;
        let (&version, rest) = rest.split_first().ok_or(Unreadable::Damaged)?;
        match version {
            VERSION => Self::parts(rest).ok_or(Unreadable::Damaged),
            0 => Err(Unreadable::Damaged),
            _ => Err(Unreadable::Newer),
        }
    }

    fn parts(rest: &[u8]) -> Option<Self> {
        fn text(rest: &mut &[u8]) -> Option<String> {
            let (length, after) = rest.split_first_chunk::<2>()?;
            let (text, after) = after.split_at_checked(u16::from_le_bytes(*length).into())?;
            *rest = after;
            Some(std::str::from_utf8(text).ok()?.to_owned())
        }
        let (changed, mut rest) = rest.split_first_chunk::<8>()?;
        let name = text(&mut rest)?;
        let (&count, mut rest) = rest.split_first()?;
        let mut fields = Vec::new();
        for _ in 0..count {
            let (&secret, after) = rest.split_first()?;
            rest = after;
            let label = text(&mut rest)?;
            fields.push(Field {
                label,
                text: text(&mut rest)?.into(),
                secret: match secret {
                    0 => false,
                    1 => true,
                    _ => return None,
                },
            });
        }
        let record = Self::new(&name, fields, u64::from_le_bytes(*changed)).ok()?;
        rest.is_empty().then_some(record)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(label: &str, text: &str, secret: bool) -> Field {
        Field {
            label: label.into(),
            text: String::from(text).into(),
            secret,
        }
    }

    fn sample() -> Record {
        let fields = vec![field("text", "one\n\ttwo", true), field("site", "", false)];
        Record::new("Made up", fields, 258).ok().unwrap()
    }

    fn problem(name: &str, fields: Vec<Field>) -> Option<Problem> {
        Record::new(name, fields, 0).err()
    }

    /// The same bytes are written out in docs/RECORDS.md.
    #[test]
    fn the_bytes_are_those_of_the_document() {
        let record = Record::new("A", vec![field("pin", "42", true)], 258);
        let bytes = record.ok().unwrap().to_bytes();
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            "474356520102010000000000000100410101030070696e02003432"
        );
        assert!(include_str!("../../../docs/RECORDS.md").contains(&hex));
        assert_eq!(bytes.len(), bytes.capacity());
    }

    #[test]
    fn says_what_cannot_be_stored() {
        let fine = || vec![field("a", "b", false)];
        assert_eq!(problem(" ", fine()), Some(Problem::NoName));
        assert_eq!(problem("a\nb", fine()), Some(Problem::BadName));
        assert_eq!(problem(&"x".repeat(201), fine()), Some(Problem::BadName));
        let long = "a".repeat(49);
        for label in ["", "A", "1a", "a-", "-a", "a--b", "a b", "a_b", "ä", &long] {
            let fields = vec![field(label, "", false)];
            assert_eq!(problem("x", fields), Some(Problem::BadLabel), "{label}");
        }
        let twice = vec![field("a", "1", false), field("a", "2", true)];
        assert_eq!(problem("x", twice), Some(Problem::Twice("a".into())));
        for c in ['\0', '\r', '\u{202e}', '\u{200b}'] {
            let fields = vec![field("a", &format!("b{c}"), true)];
            assert_eq!(problem("x", fields), Some(Problem::Hidden("a".into())));
        }
        let many = |n| (0..n).map(|n| field(&format!("a{n}"), "", false)).collect();
        assert_eq!(problem("x", many(MAX_FIELDS)), None);
        assert_eq!(problem("x", many(MAX_FIELDS + 1)), Some(Problem::TooMuch));
        let big = |n| vec![field("a", &"x".repeat(n), true)];
        let room = MAX_BYTES - Record::new("x", big(0), 0).ok().unwrap().size();
        assert_eq!(problem("x", big(room)), None);
        assert_eq!(problem("x", big(room + 1)), Some(Problem::TooMuch));
        assert_eq!(problem("Größe 日本", fine()), None);
    }

    #[test]
    fn refuses_everything_else() {
        let bytes = sample().to_bytes();
        assert!(Record::from_bytes(&bytes).ok().unwrap() == sample());
        for end in 0..bytes.len() {
            let cut = Record::from_bytes(&bytes[..end]);
            assert_eq!(cut.err(), Some(Unreadable::Damaged));
        }
        let mut longer = bytes.to_vec();
        longer.push(0);
        assert_eq!(Record::from_bytes(&longer).err(), Some(Unreadable::Damaged));
        let mut newer = bytes.to_vec();
        newer[4] = 2;
        assert_eq!(Record::from_bytes(&newer).err(), Some(Unreadable::Newer));
        // Whatever is accepted is stored in exactly one way.
        for at in 0..bytes.len() {
            for bit in 0..8 {
                let mut other = bytes.to_vec();
                other[at] ^= 1 << bit;
                if let Ok(record) = Record::from_bytes(&other) {
                    assert_eq!(*record.to_bytes(), other);
                    assert!(record != sample());
                }
            }
        }
    }

    #[test]
    fn makes_a_label_of_any_text() {
        for (text, made) in [
            ("Security question 1", Some("security-question-1")),
            ("  PIN!! ", Some("pin")),
            ("2FA", Some("field-2fa")),
            ("a--b", Some("a-b")),
            ("\u{41f}\u{430}\u{440}\u{43e}\u{43b}\u{44c}", None),
            ("", None),
        ] {
            assert_eq!(label_of(text).as_deref(), made, "{text}");
        }
        let long = label_of(&"x ".repeat(80)).unwrap();
        assert!(is_label(&long));
    }
}
