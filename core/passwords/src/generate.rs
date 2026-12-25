// SPDX-License-Identifier: GPL-3.0-only

use zeroize::Zeroizing;

/// Without l, I and O, which look like 1 and 0.
pub const LETTERS: &str = "abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ";
pub const DIGITS: &str = "23456789";
/// On every keyboard, and not a quote, a space or a slash, which some websites
/// refuse.
pub const SYMBOLS: &str = "!#%+-=?@_";
pub const MIN_LENGTH: usize = 12;
pub const MAX_LENGTH: usize = 64;

/// What a new password is made of. One without any kind cannot be made.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Kinds {
    pub letters: bool,
    pub digits: bool,
    pub symbols: bool,
}

impl Kinds {
    pub const ALL: Self = Self {
        letters: true,
        digits: true,
        symbols: true,
    };

    fn sets(self) -> impl Iterator<Item = &'static str> {
        let sets = [
            (self.letters, LETTERS),
            (self.digits, DIGITS),
            (self.symbols, SYMBOLS),
        ];
        sets.into_iter().filter(|set| set.0).map(|set| set.1)
    }

    pub fn any(self) -> bool {
        self.sets().next().is_some()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NoRandomness;

/// A new password from the randomness of the operating system, with at least one
/// character of every kind. A length outside the limits is brought inside.
///
/// Every password that fits is equally likely: a random byte that would favor
/// some characters is thrown away, and so is a whole password without one of the
/// kinds. Putting the missing kind in afterwards would make some more likely.
///
/// # Panics
///
/// If `kinds` is empty.
pub fn generate(length: usize, kinds: Kinds) -> Result<Zeroizing<String>, NoRandomness> {
    assert!(kinds.any(), "a password needs characters");
    let length = length.clamp(MIN_LENGTH, MAX_LENGTH);
    let all: Vec<char> = kinds.sets().flat_map(str::chars).collect();
    let fair = 256 - 256 % all.len();
    let mut bytes = Zeroizing::new([0_u8; 64]);
    loop {
        let mut made = Zeroizing::new(String::with_capacity(length));
        while made.len() < length {
            getrandom::fill(&mut *bytes).map_err(|_| NoRandomness)?;
            let usable = bytes.iter().map(|&b| usize::from(b)).filter(|&b| b < fair);
            let missing = length - made.len();
            made.extend(usable.map(|b| all[b % all.len()]).take(missing));
        }
        if kinds.sets().all(|set| made.contains(|c| set.contains(c))) {
            return Ok(made);
        }
    }
}

/// 2,048 short English words, none of which begins like another one. They are
/// the list of BIP-39; `licenses/words/README.md` says where they come from.
static WORDS: &str = include_str!("words.txt");
const WORD_COUNT: usize = 2_048;
pub const MIN_WORDS: usize = 4;
pub const MAX_WORDS: usize = 10;
pub const MIN_PIN: usize = 4;
pub const MAX_PIN: usize = 12;

/// Every number below `end` is equally likely. `end` is at most 65,536.
fn below(end: usize) -> Result<usize, NoRandomness> {
    let fair = 65_536 - 65_536 % end;
    loop {
        let mut bytes = Zeroizing::new([0_u8; 2]);
        getrandom::fill(&mut *bytes).map_err(|_| NoRandomness)?;
        let number = usize::from(u16::from_le_bytes(*bytes));
        if number < fair {
            return Ok(number % end);
        }
    }
}

fn word() -> Result<&'static str, NoRandomness> {
    let word = WORDS.lines().nth(below(WORD_COUNT)?);
    Ok(word.expect("a test counts them"))
}

fn digit() -> Result<char, NoRandomness> {
    let digit = DIGITS.as_bytes()[below(DIGITS.len())?];
    Ok(char::from(digit))
}

/// Long enough for everything below, so that no partial copy is left behind.
fn empty() -> Zeroizing<String> {
    Zeroizing::new(String::with_capacity(10 * MAX_WORDS))
}

/// Words with a dash between them, such as `harbor-kettle-orbit`. Each word is
/// worth 11 bits. A length outside the limits is brought inside.
pub fn phrase(
    words: usize,
    capitals: bool,
    number: bool,
) -> Result<Zeroizing<String>, NoRandomness> {
    let mut made = empty();
    for at in 0..words.clamp(MIN_WORDS, MAX_WORDS) {
        if at > 0 {
            made.push('-');
        }
        let word = word()?;
        let (first, rest) = word.split_at(1);
        match capitals {
            true => made.push_str(&first.to_uppercase()),
            false => made.push_str(first),
        }
        made.push_str(rest);
    }
    if number {
        made.push(digit()?);
    }
    Ok(made)
}

/// Only digits, with 0 and 1. Good only where a few wrong ones block it.
pub fn pin(length: usize) -> Result<Zeroizing<String>, NoRandomness> {
    let mut made = empty();
    for _ in 0..length.clamp(MIN_PIN, MAX_PIN) {
        let digit = u8::try_from(below(10)?).expect("below ten");
        made.push(char::from(b'0' + digit));
    }
    Ok(made)
}

/// A user name that says nothing about a person, such as `maple-orbit47`. It is
/// no secret.
pub fn user_name() -> Result<Zeroizing<String>, NoRandomness> {
    let mut made = empty();
    made.push_str(word()?);
    made.push('-');
    made.push_str(word()?);
    made.push(digit()?);
    made.push(digit()?);
    Ok(made)
}

/// For a network at home, which people type on televisions: small letters and
/// digits only, such as `harbor4kettle8orbit3maple5`. Worth 56 bits, and each
/// guess at such a network is slow.
pub fn network_password() -> Result<Zeroizing<String>, NoRandomness> {
    let mut made = empty();
    for _ in 0..4 {
        made.push_str(word()?);
        made.push(digit()?);
    }
    Ok(made)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    fn every_choice() -> impl Iterator<Item = Kinds> {
        (1..8).map(|n| Kinds {
            letters: n & 1 != 0,
            digits: n & 2 != 0,
            symbols: n & 4 != 0,
        })
    }

    #[test]
    fn has_the_length_and_every_kind_and_nothing_else() {
        for kinds in every_choice() {
            for length in MIN_LENGTH..=MAX_LENGTH {
                let made = generate(length, kinds).unwrap();
                assert_eq!(made.chars().count(), length);
                assert!(kinds.sets().all(|set| made.contains(|c| set.contains(c))));
                assert!(
                    made.chars()
                        .all(|c| kinds.sets().any(|set| set.contains(c)))
                );
            }
        }
        assert_eq!(generate(0, Kinds::ALL).unwrap().len(), MIN_LENGTH);
        assert_eq!(generate(9_999, Kinds::ALL).unwrap().len(), MAX_LENGTH);
    }

    #[test]
    fn no_character_twice_in_the_sets() {
        let all = [LETTERS, DIGITS, SYMBOLS].concat();
        let unique: BTreeSet<char> = all.chars().collect();
        assert_eq!(unique.len(), all.len());
        assert!(all.is_ascii() && !all.contains(['l', 'I', 'O', '0', '1']));
    }

    #[test]
    fn never_the_same_twice() {
        let mut seen = BTreeSet::new();
        for _ in 0..2_000 {
            assert!(seen.insert(generate(MIN_LENGTH, Kinds::ALL).unwrap().to_string()));
        }
    }

    /// One kind only, so that every character should be equally common. The
    /// limit is so far out that chance reaches it less than once in a billion runs.
    #[test]
    fn no_character_is_more_likely() {
        for (kinds, set) in [(1, LETTERS), (2, DIGITS), (3, SYMBOLS)].map(|(n, set)| {
            let kinds = Kinds {
                letters: n == 1,
                digits: n == 2,
                symbols: n == 3,
            };
            (kinds, set)
        }) {
            let mut count: BTreeMap<char, f64> = set.chars().map(|c| (c, 0.0)).collect();
            for _ in 0..3_000 {
                for c in generate(MAX_LENGTH, kinds).unwrap().chars() {
                    *count.get_mut(&c).unwrap() += 1.0;
                }
            }
            let expected = (3_000 * MAX_LENGTH) as f64 / set.len() as f64;
            let off: f64 = count
                .values()
                .map(|n| (n - expected).powi(2) / expected)
                .sum();
            let free = (set.len() - 1) as f64;
            assert!(off < free + 14.0 * (2.0 * free).sqrt(), "{off} for {free}");
        }
    }

    #[test]
    #[should_panic = "needs characters"]
    fn nothing_to_choose_from() {
        let none = Kinds {
            letters: false,
            digits: false,
            symbols: false,
        };
        let _ = generate(20, none);
    }

    #[test]
    fn the_words_are_the_known_list() {
        let words: Vec<_> = WORDS.lines().collect();
        assert_eq!(words.len(), WORD_COUNT);
        assert_eq!((words[0], words[WORD_COUNT - 1]), ("abandon", "zoo"));
        let small = |word: &&str| word.bytes().all(|b| b.is_ascii_lowercase());
        assert!(words.iter().all(|word| small(word) && word.len() <= 8));
        let starts: BTreeSet<_> = words.iter().map(|w| &w[..w.len().min(4)]).collect();
        assert_eq!(starts.len(), WORD_COUNT, "none begins like another");
    }

    #[test]
    fn a_phrase_has_what_was_asked_for() {
        let known: BTreeSet<_> = WORDS.lines().collect();
        for (asked, given) in [(0, MIN_WORDS), (6, 6), (99, MAX_WORDS)] {
            let made = phrase(asked, false, false).unwrap();
            let words: Vec<_> = made.split('-').collect();
            assert_eq!(words.len(), given);
            assert!(words.iter().all(|word| known.contains(word)));
        }
        let made = phrase(5, true, true).unwrap();
        assert!(made.ends_with(|c| DIGITS.contains(c)));
        let capital = |word: &str| word.starts_with(|c: char| c.is_ascii_uppercase());
        assert!(made.split('-').all(capital));
        assert!(phrase(5, false, false) != phrase(5, false, false));
        let longest = phrase(MAX_WORDS, true, true).unwrap();
        assert!(longest.capacity() == empty().capacity(), "it never grew");
    }

    #[test]
    fn a_pin_a_name_and_a_network_password_have_their_form() {
        for (asked, given) in [(0, MIN_PIN), (6, 6), (99, MAX_PIN)] {
            let made = pin(asked).unwrap();
            assert!(made.len() == given && made.bytes().all(|b| b.is_ascii_digit()));
        }
        let many: String = (0..60).map(|_| pin(12).unwrap().to_string()).collect();
        assert_eq!(many.chars().collect::<BTreeSet<_>>().len(), 10);
        let name = user_name().unwrap();
        assert!(name.split('-').count() == 2 && name.ends_with(|c| DIGITS.contains(c)));
        let made = network_password().unwrap();
        assert!((16..=36).contains(&made.len()), "a network takes 8 to 63");
        assert_eq!(made.chars().filter(|&c| DIGITS.contains(c)).count(), 4);
    }

    #[test]
    fn every_number_below_is_possible() {
        let seen: BTreeSet<_> = (0..500).map(|_| below(7).unwrap()).collect();
        assert_eq!(seen, (0..7).collect());
        assert!((0..500).all(|_| below(WORD_COUNT).unwrap() < WORD_COUNT));
    }
}
