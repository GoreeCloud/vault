// SPDX-License-Identifier: GPL-3.0-only
//! What Vault shows about a passkey: its card. Never the key.
//!
//! A login is an account, and an account can have any number of passkeys. So
//! each passkey has a card of its own, and a link leads from it to its login.
//! The private key is somewhere else: with Vault's passkeys, in the protected
//! place of one device, or in a security key. That is why a card can go to every
//! device, and a key that belongs to one device never does.
//! The rules are explained in `docs/MANY-PASSKEYS.md`.

mod choose;

pub use choose::{Asked, Choice, Fit, Here, Login, Reach, choose, homes, host, same_account};

use crate::{Field, Problem, Record, hidden};
use goreecloud_vault_catalog::RecordKind;

/// Holds who keeps the key, in a record that is the card of a passkey.
pub const PASSKEY: &str = "vault-passkey";
/// WebAuthn allows no longer ones.
const MAX_ID: usize = 1023;
const MAX_USER: usize = 64;
/// A person reads it in one line.
pub const MAX_LINE: usize = 200;

const ID: &str = "id";
const ADDRESS: &str = "website";
const ACCOUNT: &str = "account";
const USER: &str = "user";
const DEVICE: &str = "device";
const MADE: &str = "made";
const USED: &str = "used";
const ASIDE: &str = "aside";

/// Who holds the private key.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Keeper {
    /// It goes to every device that has the vault, and into backups.
    Vault,
    /// The protected place of one device. It cannot be copied.
    Device,
    /// A key that a person plugs in or holds against the phone.
    SecurityKey,
}

impl Keeper {
    const ALL: [Self; 3] = [Self::Vault, Self::Device, Self::SecurityKey];

    pub fn word(self) -> &'static str {
        match self {
            Self::Vault => "vault",
            Self::Device => "device",
            Self::SecurityKey => "security-key",
        }
    }
}

/// Times are seconds since 1970, by the clock of the device that wrote them.
/// They are only shown and sorted by.
#[derive(Clone, Eq, PartialEq)]
pub struct Card {
    /// The name that a person gave.
    pub name: String,
    pub keeper: Keeper,
    /// The number by which the website knows it. Empty for a security key that a
    /// person wrote down by hand.
    pub id: Vec<u8>,
    /// The address that it was made for.
    pub address: String,
    /// The account, as the website called it.
    pub account: String,
    /// The user's number at the website.
    pub user: Vec<u8>,
    /// The device that it belongs to, in a person's words.
    pub device: String,
    pub made: u64,
    pub used: Option<u64>,
    /// Since when it is put aside. It is not offered any more, and still there.
    pub aside: Option<u64>,
    pub changed: u64,
    /// What a later version of Vault added. It is kept as it is.
    pub rest: Vec<Field>,
}

/// A record that says of itself that it is a card.
#[derive(Clone, Eq, PartialEq)]
pub enum Found {
    Card(Box<Card>),
    /// Damaged, or from a later version. It is left as it is, and never offered.
    Unclear,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Exactly what [`hex`] writes.
fn unhex(text: &str) -> Option<Vec<u8>> {
    let digit = |b: u8| match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    };
    let (pairs, odd) = text.as_bytes().as_chunks::<2>();
    let byte = |pair: &[u8; 2]| Some(digit(pair[0])? << 4 | digit(pair[1])?);
    odd.is_empty().then(|| pairs.iter().map(byte).collect())?
}

fn number(text: &str) -> Option<u64> {
    let number: u64 = text.parse().ok()?;
    (number.to_string() == text).then_some(number)
}

impl Card {
    /// The card of a new passkey. Its name is that of the device.
    pub fn new(keeper: Keeper, device: &str, now: u64) -> Self {
        Self {
            name: device.to_owned(),
            keeper,
            id: Vec::new(),
            address: String::new(),
            account: String::new(),
            user: Vec::new(),
            device: device.to_owned(),
            made: now,
            used: None,
            aside: None,
            changed: now,
            rest: Vec::new(),
        }
    }

    /// `None` if this is no card at all.
    pub fn read(stored: RecordKind, record: &Record) -> Option<Found> {
        let marks = record.fields().iter().any(|field| field.label == PASSKEY);
        (stored == RecordKind::CustomRecord && marks)
            .then(|| Self::parts(record).map_or(Found::Unclear, |card| Found::Card(Box::new(card))))
    }

    fn parts(record: &Record) -> Option<Self> {
        let mut card = Self::new(Keeper::Vault, "", 0);
        record.name().clone_into(&mut card.name);
        card.changed = record.changed;
        for field in record.fields() {
            let text = &**field.text;
            match &*field.label {
                PASSKEY => {
                    let mut all = Keeper::ALL.into_iter();
                    card.keeper = all.find(|keeper| keeper.word() == text)?;
                }
                ID => card.id = unhex(text)?,
                USER => card.user = unhex(text)?,
                ADDRESS => text.clone_into(&mut card.address),
                ACCOUNT => text.clone_into(&mut card.account),
                DEVICE => text.clone_into(&mut card.device),
                MADE => card.made = number(text)?,
                USED => card.used = Some(number(text)?),
                ASIDE => card.aside = Some(number(text)?),
                _ => card.rest.push(field.clone()),
            }
        }
        card.is_sound().then_some(card)
    }

    fn is_sound(&self) -> bool {
        let line = |text: &str| text.len() <= MAX_LINE && !text.contains(hidden);
        let known = !self.id.is_empty() && !self.user.is_empty();
        self.id.len() <= MAX_ID
            && self.user.len() <= MAX_USER
            && (known || self.keeper == Keeper::SecurityKey)
            && !self.address.is_empty()
            && [&self.address, &self.account, &self.device]
                .into_iter()
                .all(|text| line(text))
    }

    /// It is stored as a `CustomRecord`, so that a version of Vault that knows
    /// no cards shows a record with a name and loses nothing.
    pub fn record(&self) -> Result<Record, Problem> {
        if !self.is_sound() {
            return Err(Problem::BadName);
        }
        let time = |at: Option<u64>| at.map_or_else(String::new, |at| at.to_string());
        let parts = [
            (PASSKEY, self.keeper.word().into()),
            (ID, hex(&self.id)),
            (ADDRESS, self.address.clone()),
            (ACCOUNT, self.account.clone()),
            (USER, hex(&self.user)),
            (DEVICE, self.device.clone()),
            (MADE, self.made.to_string()),
            (USED, time(self.used)),
            (ASIDE, time(self.aside)),
        ];
        let field = |(label, text): (&str, String)| Field {
            label: label.into(),
            text: text.into(),
            secret: false,
        };
        let filled = parts.into_iter().filter(|(_, text)| !text.is_empty());
        let fields = filled.map(field).chain(self.rest.iter().cloned());
        Record::new(&self.name, fields.collect(), self.changed)
    }

    /// One card from what several devices wrote on it while apart. The latest
    /// change counts, but a use is never forgotten, and it is put aside only if
    /// every device put it aside.
    pub fn together(all: Vec<Found>) -> Found {
        let mut cards = Vec::new();
        for found in all {
            match found {
                Found::Card(card) => cards.push(card),
                Found::Unclear => return Found::Unclear,
            }
        }
        let used = cards.iter().filter_map(|card| card.used).max();
        let aside = match cards.iter().all(|card| card.aside.is_some()) {
            true => cards.iter().filter_map(|card| card.aside).max(),
            false => None,
        };
        let who = |card: &Card| (card.keeper.word(), card.id.clone(), card.address.clone());
        if !cards.iter().all(|card| who(card) == who(&cards[0])) {
            return Found::Unclear;
        }
        // Two changes in the same second: any order will do that every device
        // finds in the same way.
        let order = |card: &Card| (card.changed, card.name.clone(), card.device.clone());
        let latest = cards.into_iter().max_by_key(|card| order(card));
        latest.map_or(Found::Unclear, |card| {
            Found::Card(Box::new(Card {
                used,
                aside,
                ..*card
            }))
        })
    }
}

#[cfg(test)]
mod tests;
