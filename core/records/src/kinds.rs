// SPDX-License-Identifier: GPL-3.0-only
//! The kinds of items, and the fields that each one usually has.
//!
//! This only helps to make and show a record. It decides nothing about what a
//! record may hold: a person can leave fields out and add others. What it does
//! decide is that a field which is secret here is never stored as an open one.
//! `docs/ITEM-KINDS.md` explains the choices.

use goreecloud_vault_catalog::RecordKind;

/// Holds the word of a kind that has no number of its own in a chamber. Such an
/// item is stored as a record of a person's own, so that a version which does
/// not know the kind still shows everything in it.
pub const KIND: &str = "vault-kind";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Password,
    Card,
    Bank,
    Person,
    Wifi,
    Note,
    Document,
    Insurance,
    Membership,
    Medical,
    License,
    SshKey,
    Token,
    Server,
    Database,
    Email,
    Vpn,
    Certificate,
    Codes,
    Wallet,
    Other,
}

/// How a field is typed and shown.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Form {
    Line,
    Lines,
    /// A number that is typed and never counted with.
    Digits,
    /// Year, month and day: `2026-12-24`.
    Date,
    /// Year and month: `2026-12`.
    Month,
    Phone,
    Email,
    Web,
    /// One of these. Another text is kept as it is.
    Choice(&'static [&'static str]),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Part {
    pub label: &'static str,
    /// What a person reads.
    pub name: &'static str,
    pub form: Form,
    pub secret: bool,
    /// The last four characters may be shown, to tell two of them apart.
    pub ending: bool,
    /// Which field of a form this belongs in, in the words that websites use
    /// for their `autocomplete`.
    pub fills: Option<&'static str>,
}

pub struct Facts {
    /// What is typed on the command line.
    pub word: &'static str,
    /// What a person reads.
    pub name: &'static str,
    /// The field that is meant if somebody names only the item.
    pub main: Option<&'static str>,
    pub parts: &'static [Part],
    /// About a person or their money. Assistants are told only that it exists.
    pub personal: bool,
    /// Vault wants to know again who is there, unless that is turned off.
    pub careful: bool,
}

const fn part(label: &'static str, name: &'static str, form: Form) -> Part {
    Part {
        label,
        name,
        form,
        secret: false,
        ending: false,
        fills: None,
    }
}

impl Part {
    const fn secret(self) -> Self {
        Self {
            secret: true,
            ..self
        }
    }

    const fn ending(self) -> Self {
        Self {
            ending: true,
            ..self
        }
    }

    const fn fills(self, field: &'static str) -> Self {
        Self {
            fills: Some(field),
            ..self
        }
    }
}

use Form::{Choice, Date, Digits, Email, Line, Lines, Month, Phone, Web};

const NOTE: Part = part("note", "Note", Lines).secret();

const fn facts(word: &'static str, name: &'static str, parts: &'static [Part]) -> Facts {
    Facts {
        word,
        name,
        main: None,
        parts,
        personal: false,
        careful: false,
    }
}

impl Facts {
    const fn main(self, label: &'static str) -> Self {
        Self {
            main: Some(label),
            ..self
        }
    }

    const fn personal(self) -> Self {
        Self {
            personal: true,
            ..self
        }
    }

    const fn careful(self) -> Self {
        Self {
            careful: true,
            ..self
        }
    }
}

static PASSWORD: Facts = facts(
    "password",
    "Password",
    &[
        part("login", "User name", Line).fills("username"),
        part("password", "Password", Line)
            .secret()
            .fills("current-password"),
        part("site", "Website", Web),
        NOTE,
    ],
)
.main("password");

static CARD: Facts = facts(
    "card",
    "Card",
    &[
        part("holder", "Name on the card", Line).fills("cc-name"),
        part("number", "Card number", Digits)
            .secret()
            .ending()
            .fills("cc-number"),
        part("expires", "Valid until", Month).fills("cc-exp"),
        part("code", "Security code", Digits)
            .secret()
            .fills("cc-csc"),
        part("pin", "PIN", Digits).secret(),
        part("bank", "Bank", Line),
        part("phone", "Phone number to block it", Phone),
        NOTE,
    ],
)
.main("number")
.personal()
.careful();

static BANK: Facts = facts(
    "bank",
    "Bank account",
    &[
        part("bank", "Bank", Line),
        part("holder", "Owner", Line),
        part("type", "Kind of account", Choice(&["Checking", "Savings"])),
        part("account", "Account number", Digits).secret().ending(),
        part("routing", "Routing number", Digits),
        part("iban", "IBAN", Line).secret().ending(),
        part("bic", "BIC", Line),
        part("pin", "PIN", Digits).secret(),
        part("phone", "Phone number", Phone),
        NOTE,
    ],
)
.main("account")
.personal()
.careful();

static PERSON: Facts = facts(
    "person",
    "Personal details",
    &[
        part("first-name", "First name", Line).fills("given-name"),
        part("last-name", "Last name", Line).fills("family-name"),
        part("birthday", "Birthday", Date).fills("bday"),
        part("email", "Email", Email).fills("email"),
        part("phone", "Phone number", Phone).fills("tel"),
        part("street", "Street and number", Lines).fills("street-address"),
        part("city", "City", Line).fills("address-level2"),
        part("state", "State or region", Line).fills("address-level1"),
        part("zip", "ZIP or postal code", Line).fills("postal-code"),
        part("country", "Country", Line).fills("country-name"),
        part("employer", "Employer", Line).fills("organization"),
        NOTE,
    ],
)
.personal();

/// The word for a network that anybody can join.
const OPEN_NETWORK: &str = "None";
const ONLY_WPA3: &str = "WPA3 only";

static WIFI: Facts = facts(
    "wifi",
    "Wi-Fi",
    &[
        part("network", "Name of the network", Line),
        part("password", "Password", Line).secret(),
        part(
            "protection",
            "Protection",
            Choice(&["WPA2 or WPA3", ONLY_WPA3, OPEN_NETWORK]),
        ),
        part("hidden", "Hidden network", Choice(&["No", "Yes"])),
        part("router", "Address of the router", Web),
        part("router-password", "Password of the router", Line).secret(),
        NOTE,
    ],
)
.main("password");

static SECURE_NOTE: Facts = facts(
    "note",
    "Secure note",
    &[part("text", "Text", Lines).secret()],
)
.main("text");

static DOCUMENT: Facts = facts(
    "document",
    "Document",
    &[
        part(
            "type",
            "Which one",
            Choice(&[
                "Passport",
                "Driver's license",
                "Identity card",
                "Residence permit",
                "Social security number",
                "Birth certificate",
            ]),
        ),
        part("holder", "Name on it", Line),
        part("number", "Number", Line).secret().ending(),
        part("country", "Country or state", Line),
        part("issued", "Issued", Date),
        part("expires", "Valid until", Date),
        part("classes", "Classes", Line),
        NOTE,
    ],
)
.main("number")
.personal()
.careful();

static INSURANCE: Facts = facts(
    "insurance",
    "Insurance",
    &[
        part("company", "Company", Line),
        part("type", "What for", Line),
        part("number", "Policy number", Line).secret().ending(),
        part("group", "Group number", Line),
        part("people", "Who is insured", Lines),
        part("phone", "Phone number", Phone),
        part("expires", "Valid until", Date),
        NOTE,
    ],
)
.main("number")
.personal();

static MEMBERSHIP: Facts = facts(
    "membership",
    "Membership",
    &[
        part("organization", "Organization", Line),
        part("number", "Number", Line),
        part("holder", "Name on it", Line),
        part("expires", "Valid until", Date),
        part("barcode", "Barcode", Line),
        NOTE,
    ],
)
.main("number")
.personal();

static MEDICAL: Facts = facts(
    "medical",
    "Medical card",
    &[
        part("blood-type", "Blood type", Line).secret(),
        part("allergies", "Allergies", Lines).secret(),
        part("medicine", "Medicine", Lines).secret(),
        part("doctor", "Doctor", Lines).secret(),
        part("contact", "Emergency contact", Lines).secret(),
        NOTE,
    ],
)
.personal();

static LICENSE: Facts = facts(
    "license",
    "Software license",
    &[
        part("product", "Product", Line),
        part("version", "Version", Line),
        part("key", "License key", Lines).secret(),
        part("holder", "Licensed to", Line),
        part("bought", "Bought", Date),
        part("expires", "Valid until", Date),
        NOTE,
    ],
)
.main("key");

static SSH_KEY: Facts = facts(
    "ssh-key",
    "SSH key",
    &[
        part("private", "Private key", Lines).secret(),
        part("public", "Public key", Lines),
        part("used", "Where it is used", Lines),
        NOTE,
    ],
)
.main("private");

static TOKEN: Facts = facts(
    "token",
    "Token",
    &[
        part("token", "Token or API key", Line).secret(),
        part("site", "Service", Web),
        part("expires", "Valid until", Date),
        part("allows", "What it may do", Lines),
        NOTE,
    ],
)
.main("token");

static SERVER: Facts = facts(
    "server",
    "Server",
    &[
        part("address", "Address", Line),
        part("port", "Port", Digits),
        part("login", "User name", Line),
        part("password", "Password", Line).secret(),
        part("console", "Console", Web),
        part("key", "SSH key in this vault", Line),
        NOTE,
    ],
)
.main("password");

static DATABASE: Facts = facts(
    "database",
    "Database",
    &[
        part("type", "Type", Line),
        part("address", "Address", Line),
        part("port", "Port", Digits),
        part("database", "Name of the database", Line),
        part("login", "User name", Line),
        part("password", "Password", Line).secret(),
        NOTE,
    ],
)
.main("password");

static EMAIL: Facts = facts(
    "email",
    "Email account",
    &[
        part("address", "Address", Email).fills("username"),
        part("password", "Password", Line)
            .secret()
            .fills("current-password"),
        part("incoming", "Server for receiving", Line),
        part("outgoing", "Server for sending", Line),
        NOTE,
    ],
)
.main("password");

static VPN: Facts = facts(
    "vpn",
    "VPN",
    &[
        part("service", "Service", Line),
        part("address", "Address", Line),
        part("login", "User name", Line),
        part("password", "Password", Line).secret(),
        part("configuration", "Configuration", Lines).secret(),
        NOTE,
    ],
);

static CERTIFICATE: Facts = facts(
    "certificate",
    "Certificate",
    &[
        part("certificate", "Certificate", Lines),
        part("private", "Private key", Lines).secret(),
        part("names", "Names it is for", Lines),
        part("expires", "Valid until", Date),
        NOTE,
    ],
)
.main("private");

static CODES: Facts = facts(
    "codes",
    "Recovery codes",
    &[
        part("service", "Service", Line),
        part("codes", "Codes", Lines).secret(),
        part("used", "Used up", Lines).secret(),
        NOTE,
    ],
)
.main("codes");

static WALLET: Facts = facts(
    "wallet",
    "Crypto wallet",
    &[
        part("words", "Recovery words", Lines).secret(),
        part("address", "Address", Line),
        part("pin", "PIN", Digits).secret(),
        NOTE,
    ],
)
.main("words")
.personal()
.careful();

static OTHER: Facts = facts("other", "Record of your own", &[]);

impl Kind {
    /// In the order in which a person is offered them.
    pub const ALL: [Self; 21] = [
        Self::Password,
        Self::Card,
        Self::Bank,
        Self::Person,
        Self::Wifi,
        Self::Note,
        Self::Document,
        Self::Insurance,
        Self::Membership,
        Self::Medical,
        Self::License,
        Self::SshKey,
        Self::Token,
        Self::Server,
        Self::Database,
        Self::Email,
        Self::Vpn,
        Self::Certificate,
        Self::Codes,
        Self::Wallet,
        Self::Other,
    ];

    pub fn facts(self) -> &'static Facts {
        match self {
            Self::Password => &PASSWORD,
            Self::Card => &CARD,
            Self::Bank => &BANK,
            Self::Person => &PERSON,
            Self::Wifi => &WIFI,
            Self::Note => &SECURE_NOTE,
            Self::Document => &DOCUMENT,
            Self::Insurance => &INSURANCE,
            Self::Membership => &MEMBERSHIP,
            Self::Medical => &MEDICAL,
            Self::License => &LICENSE,
            Self::SshKey => &SSH_KEY,
            Self::Token => &TOKEN,
            Self::Server => &SERVER,
            Self::Database => &DATABASE,
            Self::Email => &EMAIL,
            Self::Vpn => &VPN,
            Self::Certificate => &CERTIFICATE,
            Self::Codes => &CODES,
            Self::Wallet => &WALLET,
            Self::Other => &OTHER,
        }
    }

    /// Its name inside of a sentence.
    pub fn called(self) -> String {
        match self {
            Self::Note => "note".into(),
            Self::Other => "record".into(),
            Self::Wifi | Self::SshKey | Self::Vpn => self.facts().name.into(),
            _ => self.facts().name.to_lowercase(),
        }
    }

    pub fn of_word(word: &str) -> Option<Self> {
        let mut all = Self::ALL.into_iter();
        all.find(|kind| kind.facts().word == word)
    }

    pub fn part(self, label: &str) -> Option<&'static Part> {
        self.facts().parts.iter().find(|part| part.label == label)
    }

    /// The number of this kind in a chamber.
    pub fn stored(self) -> RecordKind {
        match self {
            Self::Password => RecordKind::Password,
            Self::Card => RecordKind::PaymentRecord,
            Self::Note => RecordKind::SecureNote,
            Self::Document => RecordKind::IdentityDocument,
            Self::License => RecordKind::SoftwareLicense,
            Self::SshKey => RecordKind::SshKey,
            Self::Token => RecordKind::AccessToken,
            Self::Database => RecordKind::DatabaseCredential,
            Self::Vpn => RecordKind::VpnCredential,
            Self::Certificate => RecordKind::Certificate,
            Self::Codes => RecordKind::RecoveryCode,
            Self::Bank
            | Self::Person
            | Self::Wifi
            | Self::Insurance
            | Self::Membership
            | Self::Medical
            | Self::Server
            | Self::Email
            | Self::Wallet
            | Self::Other => RecordKind::CustomRecord,
        }
    }

    /// The word that has to be in the field [`KIND`].
    pub fn marked(self) -> Option<&'static str> {
        let alone = self.stored() != RecordKind::CustomRecord || self == Self::Other;
        (!alone).then_some(self.facts().word)
    }

    /// Which kind something in a chamber is. `mark` is the text of the field
    /// [`KIND`]. A word that this version does not know means a record of a
    /// person's own. `None` for what is no record at all.
    pub fn of(stored: RecordKind, mark: Option<&str>) -> Option<Self> {
        if stored == RecordKind::CustomRecord {
            let known = mark.and_then(Self::of_word);
            return Some(
                known
                    .filter(|kind| kind.marked().is_some())
                    .unwrap_or(Self::Other),
            );
        }
        Self::ALL.into_iter().find(|kind| kind.stored() == stored)
    }
}

/// The last four characters, if enough stays hidden.
pub fn ending(text: &str) -> Option<String> {
    let kept: Vec<char> = text.chars().filter(|c| c.is_alphanumeric()).collect();
    let hidden = kept.len().checked_sub(4).filter(|&n| n >= 4)?;
    Some(kept[hidden..].iter().collect())
}

/// Something that looks like a typing mistake. It is stored all the same: a
/// person may know better.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Doubt {
    /// A digit is wrong, missing or too many.
    Number,
    /// There is no such day or month.
    Date,
    /// No network of this protection accepts it.
    WifiPassword,
}

fn digits(text: &str) -> Option<Vec<u32>> {
    let kept = text.chars().filter(|c| !matches!(c, ' ' | '-'));
    kept.map(|c| c.to_digit(10)).collect()
}

/// The check that is in every card number, by Luhn.
fn card(text: &str) -> bool {
    let sum = |digits: Vec<u32>| {
        let doubled = |(at, d): (usize, &u32)| match (at % 2, d * 2) {
            (0, _) => *d,
            (_, twice) if twice > 9 => twice - 9,
            (_, twice) => twice,
        };
        digits.iter().rev().enumerate().map(doubled).sum::<u32>()
    };
    digits(text).is_some_and(|d| (12..=19).contains(&d.len()) && sum(d) % 10 == 0)
}

/// Of a bank in the United States.
fn routing(text: &str) -> bool {
    let sum = |d: Vec<u32>| {
        d.iter()
            .zip([3, 7, 1].iter().cycle())
            .map(|(d, by)| d * by)
            .sum::<u32>()
    };
    digits(text).is_some_and(|d| d.len() == 9 && sum(d) % 10 == 0)
}

fn iban(text: &str) -> bool {
    let kept: Vec<char> = text.chars().filter(|c| *c != ' ').collect();
    if !(15..=34).contains(&kept.len()) || !kept.iter().all(char::is_ascii_alphanumeric) {
        return false;
    }
    let turned = kept[4..].iter().chain(&kept[..4]);
    let rest = turned.fold(0, |rest, c| {
        let value = c.to_digit(36).unwrap_or(0);
        (rest * if value > 9 { 100 } else { 10 } + value) % 97
    });
    rest == 1
}

fn date(text: &str, day: bool) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    let number = |at: usize, size: usize| {
        let part = parts.get(at).filter(|part| part.len() == size)?;
        let plain = part.bytes().all(|b| b.is_ascii_digit());
        plain.then(|| part.parse::<u32>().ok())?
    };
    let (Some(year), Some(month @ 1..=12)) = (number(0, 4), number(1, 2)) else {
        return false;
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let last = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    match day {
        true => parts.len() == 3 && number(2, 2).is_some_and(|day| (1..=last).contains(&day)),
        false => parts.len() == 2,
    }
}

/// Eight to 63 characters, or the key itself in 64.
fn wifi_password(text: &str) -> bool {
    let key = text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit());
    key || (8..=63).contains(&text.len()) && text.bytes().all(|b| (b' '..=b'~').contains(&b))
}

/// Whether this looks like a typing mistake. Nothing is wrong with an empty one.
pub fn doubt(kind: Kind, label: &str, text: &str) -> Option<Doubt> {
    if text.is_empty() {
        return None;
    }
    let (good, doubt) = match (kind, label, kind.part(label)?.form) {
        (Kind::Card, "number", _) => (card(text), Doubt::Number),
        (Kind::Bank, "routing", _) => (routing(text), Doubt::Number),
        (Kind::Bank, "iban", _) => (iban(text), Doubt::Number),
        (Kind::Wifi, "password", _) => (wifi_password(text), Doubt::WifiPassword),
        (_, _, Date) => (date(text, true), Doubt::Date),
        (_, _, Month) => (date(text, false), Doubt::Date),
        _ => return None,
    };
    (!good).then_some(doubt)
}

/// The text of a code that phones scan to join a network. It holds the password.
/// `None` without the name of a network.
pub fn wifi_code(
    network: &str,
    password: &str,
    protection: &str,
    hidden: bool,
) -> Option<zeroize::Zeroizing<String>> {
    if network.is_empty() {
        return None;
    }
    // Never grows, so that no partial copy of the password is left behind.
    let size = 40 + 2 * (network.len() + password.len());
    let mut code = zeroize::Zeroizing::new(String::with_capacity(size));
    let escaped = |code: &mut String, text: &str| {
        for c in text.chars() {
            if matches!(c, '\\' | ';' | ',' | '"' | ':') {
                code.push('\\');
            }
            code.push(c);
        }
    };
    let open = protection == OPEN_NETWORK || password.is_empty();
    code.push_str(match (open, protection) {
        (true, _) => "WIFI:T:nopass;S:",
        (false, ONLY_WPA3) => "WIFI:T:SAE;S:",
        (false, _) => "WIFI:T:WPA;S:",
    });
    escaped(&mut code, network);
    if !open {
        code.push_str(";P:");
        escaped(&mut code, password);
    }
    code.push_str(if hidden { ";H:true;;" } else { ";;" });
    Some(code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MAX_FIELDS, is_label};

    #[test]
    fn every_kind_is_complete_and_unlike_the_others() {
        for (at, kind) in Kind::ALL.into_iter().enumerate() {
            let facts = kind.facts();
            assert!(is_label(facts.word));
            assert!(facts.parts.len() + 2 <= MAX_FIELDS, "room for more");
            assert_eq!(Kind::of_word(facts.word), Some(kind));
            for other in &Kind::ALL[..at] {
                assert_ne!(other.facts().name, facts.name);
            }
            for (at, part) in facts.parts.iter().enumerate() {
                assert!(is_label(part.label), "{}", part.label);
                assert!(!part.label.starts_with("vault-"), "it belongs to Vault");
                assert!(!facts.parts[..at].iter().any(|p| p.label == part.label));
                assert!(part.secret || !part.ending, "{}", part.label);
                assert!(!part.name.is_empty());
            }
            if let Some(main) = facts.main {
                let main = kind.part(main).expect("one of its fields");
                assert!(main.secret || kind == Kind::Membership);
            }
        }
        assert_eq!(Kind::of_word("something"), None);
    }

    #[test]
    fn what_gives_money_or_a_name_away_is_secret() {
        let secret = |kind: Kind| {
            let parts = kind.facts().parts.iter().filter(|part| part.secret);
            parts.map(|part| part.label).collect::<Vec<_>>()
        };
        assert_eq!(secret(Kind::Card), ["number", "code", "pin", "note"]);
        assert_eq!(secret(Kind::Bank), ["account", "iban", "pin", "note"]);
        assert_eq!(secret(Kind::Wifi), ["password", "router-password", "note"]);
        assert_eq!(secret(Kind::Document), ["number", "note"]);
        assert_eq!(secret(Kind::Medical).len(), 6);
        let which = |fits: fn(&Facts) -> bool| {
            let kinds = Kind::ALL.into_iter().filter(|kind| fits(kind.facts()));
            kinds.map(|kind| kind.facts().word).collect::<Vec<_>>()
        };
        let careful = ["card", "bank", "document", "wallet"];
        assert_eq!(which(|facts| facts.careful), careful);
        assert_eq!(
            which(|facts| facts.personal),
            [
                "card",
                "bank",
                "person",
                "document",
                "insurance",
                "membership",
                "medical",
                "wallet"
            ]
        );
    }

    #[test]
    fn a_kind_is_found_again_in_a_chamber() {
        for kind in Kind::ALL {
            assert_eq!(Kind::of(kind.stored(), kind.marked()), Some(kind));
        }
        let own = RecordKind::CustomRecord;
        assert_eq!(Kind::of(own, None), Some(Kind::Other));
        assert_eq!(Kind::of(own, Some("made later")), Some(Kind::Other));
        // A mark cannot turn it into a kind that has a number of its own.
        assert_eq!(Kind::of(own, Some("card")), Some(Kind::Other));
        assert_eq!(Kind::of(own, Some("other")), Some(Kind::Other));
        assert_eq!(Kind::of(RecordKind::PaymentRecord, None), Some(Kind::Card));
        assert_eq!(
            Kind::of(RecordKind::SshKey, Some("wifi")),
            Some(Kind::SshKey)
        );
        assert_eq!(Kind::of(RecordKind::Passkey, None), None);
        assert_eq!(Kind::of(RecordKind::Totp, None), None);
    }

    #[test]
    fn shows_an_ending_only_if_enough_stays_hidden() {
        assert_eq!(ending("4111 1111 1111 1234").as_deref(), Some("1234"));
        assert_eq!(ending("1234-5678").as_deref(), Some("5678"));
        assert_eq!(ending("1234567"), None);
        assert_eq!(ending(""), None);
        assert_eq!(ending("Größe日本語x").as_deref(), Some("日本語x"));
    }

    fn doubts(kind: Kind, label: &str, good: &[&str], bad: &[&str], why: Doubt) {
        for text in good {
            assert_eq!(doubt(kind, label, text), None, "{text}");
        }
        for text in bad {
            assert_eq!(doubt(kind, label, text), Some(why), "{text}");
        }
        assert_eq!(doubt(kind, label, ""), None);
    }

    /// Numbers that the makers of cards and forms publish as examples.
    #[test]
    fn notices_typing_mistakes_in_numbers() {
        doubts(
            Kind::Card,
            "number",
            &[
                "4111111111111111",
                "5555 5555 5555 4444",
                "3782-822463-10005",
            ],
            &[
                "4111111111111112",
                "411111111111111",
                "1111",
                "4111x11111111111",
                "0",
            ],
            Doubt::Number,
        );
        doubts(
            Kind::Bank,
            "iban",
            &[
                "GB82 WEST 1234 5698 7654 32",
                "DE89370400440532013000",
                "gb82west12345698765432",
            ],
            &[
                "GB82 WEST 1234 5698 7654 33",
                "DE8937040044",
                "DE89370400440532013O00",
            ],
            Doubt::Number,
        );
        doubts(
            Kind::Bank,
            "routing",
            &["110000000"],
            &["110000001", "11000000", "1100000000"],
            Doubt::Number,
        );
    }

    #[test]
    fn notices_days_that_do_not_exist() {
        doubts(
            Kind::Document,
            "expires",
            &["2026-12-24", "2028-02-29", "2000-02-29", "0001-01-01"],
            &[
                "2026-02-29",
                "2100-02-29",
                "2026-13-01",
                "2026-04-31",
                "2026-1-1",
                "24.12.2026",
                "2026-12",
                "2026-12-24-1",
                "2026-12-+1",
                "2026-00-10",
                "2026-01-00",
            ],
            Doubt::Date,
        );
        doubts(
            Kind::Card,
            "expires",
            &["2029-12"],
            &["12/29", "2029-13", "2029-12-01", "2029"],
            Doubt::Date,
        );
    }

    #[test]
    fn notices_passwords_that_no_network_has() {
        let (long, key) = ("a".repeat(63), "0aF9".repeat(16));
        doubts(
            Kind::Wifi,
            "password",
            &["12345678", "with spaces too", &long, &key],
            &[
                "1234567",
                &"a".repeat(65),
                &"g".repeat(64),
                "größer als acht",
            ],
            Doubt::WifiPassword,
        );
        // Only where it was checked.
        assert_eq!(doubt(Kind::Wifi, "router-password", "x"), None);
        assert_eq!(doubt(Kind::Password, "password", "x"), None);
        assert_eq!(doubt(Kind::Other, "expires", "x"), None);
    }

    #[test]
    fn a_wifi_code_says_what_a_phone_needs() {
        let code = |network, password, protection, hidden| {
            wifi_code(network, password, protection, hidden).map(|code| code.to_string())
        };
        let home = code("Home", "made-up words", "WPA2 or WPA3", false);
        assert_eq!(home.as_deref(), Some("WIFI:T:WPA;S:Home;P:made-up words;;"));
        let odd = code("a;b,c", "\"x:\\y", ONLY_WPA3, true);
        let odd_text = r#"WIFI:T:SAE;S:a\;b\,c;P:\"x\:\\y;H:true;;"#;
        assert_eq!(odd.as_deref(), Some(odd_text));
        let guests = Some("WIFI:T:nopass;S:Guests;;".to_owned());
        assert_eq!(code("Guests", "", "", false), guests);
        // The password of an open network is not told.
        assert_eq!(code("Guests", "secret", OPEN_NETWORK, false), guests);
        assert_eq!(code("", "secret", "", false), None);
        let whole = wifi_code(&";".repeat(9), &":".repeat(63), "", true).unwrap();
        assert!(whole.capacity() < 40 + 2 * 72 + 8, "it did not grow");
    }
}
