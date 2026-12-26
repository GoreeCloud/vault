// SPDX-License-Identifier: GPL-3.0-only
//! Answering a website: making a passkey for it, and signing in with one.
//!
//! The device says which page asks, and that a person was checked just now. The
//! rest is decided here. A key is stored before a website hears of it, and
//! nothing about a page is kept. `docs/ANDROID-PASSKEYS.md` explains it.

use super::passkeys::unused;
use super::{Effect, Home, NewPasskey, Offer, PasskeyRow, Vault};
use goreecloud_vault_catalog::RecordKind;
use goreecloud_vault_chamber::contents::ItemId;
use goreecloud_vault_passkeys::{
    DeviceKey, Making, OnDevice, Page, Passkey, Refusal, SigningIn, Truth, address_of, make,
    make_on_device, new_number, sign, sign_on_device,
};
use goreecloud_vault_records::passkeys::{Card, Found, Keeper, Reach};
use std::collections::BTreeSet;
use std::sync::Arc;

/// The protected place of this device: keys that sign and that nobody can read.
/// A key is found by the number of its passkey.
pub trait DeviceKeys: Send + Sync {
    /// The numbers of all keys, or `None` if the device does not say.
    fn all(&self) -> Option<Vec<Vec<u8>>>;
    /// The public half, as [`DeviceKey::public`] wants it.
    fn public(&self, id: &[u8]) -> Option<[u8; 65]>;
    /// The device has checked the person for this one use.
    fn sign(&self, id: &[u8], message: &[u8]) -> Option<Vec<u8>>;
    fn remove(&self, id: &[u8]) -> bool;
}

struct Held<'a> {
    keys: &'a dyn DeviceKeys,
    id: &'a [u8],
    public: [u8; 65],
}

impl<'a> Held<'a> {
    fn new(keys: &'a dyn DeviceKeys, id: &'a [u8]) -> Result<Self, Refusal> {
        let public = keys.public(id).ok_or(Refusal::Device)?;
        Ok(Self { keys, id, public })
    }
}

impl DeviceKey for Held<'_> {
    fn public(&self) -> [u8; 65] {
        self.public
    }

    fn sign(&self, message: &[u8]) -> Option<Vec<u8>> {
        self.keys.sign(self.id, message)
    }
}

/// What a browser passes on. Only a browser that the device knows for certain
/// is believed about the page.
#[derive(Clone)]
pub struct Asking {
    /// What the website asks, in the JSON form of WebAuthn.
    pub json: String,
    pub origin: String,
    /// The SHA-256 of what the browser tells the website about the page.
    pub hash: [u8; 32],
}

pub enum WebsiteAsk {
    /// Which accounts could sign in there? Nobody has to be there for this, so
    /// it does not keep the vault open.
    Accounts {
        json: String,
        origin: String,
    },
    Save {
        json: String,
        origin: String,
    },
    /// A person agreed and was checked.
    SaveNow(Asking, Box<New>),
    /// To sign in to the account with this number of the website.
    SignIn {
        json: String,
        origin: String,
        user: Vec<u8>,
    },
    /// The same as above, with this passkey.
    SignNow(Asking, u32),
}

/// What a person decided about a new passkey.
pub struct New {
    /// From [`Saving::id`].
    pub id: [u8; 32],
    pub home: Home,
    pub name: String,
    /// Its key belongs to this device. Otherwise it is in the vault.
    pub on_device: bool,
}

pub enum Website {
    Accounts(Vec<Account>),
    Saving(Saving),
    Offer(Offer),
    /// For the website, in the JSON form of WebAuthn.
    Answer(String),
    Refused(Refusal),
    /// It could not be stored. The view says why.
    Failed,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Account {
    /// The user's number at the website.
    pub user: Vec<u8>,
    pub name: String,
}

/// Somebody is about to save a passkey.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Saving {
    /// The number that the new passkey will have.
    pub id: [u8; 32],
    pub address: String,
    pub account: String,
    /// A login that it could go into, and its name.
    pub login: Option<(u32, String)>,
    /// That login is a good default. Otherwise one of its own is.
    pub fits: bool,
    /// The passkeys of that login which are not put aside.
    pub passkeys: Vec<PasskeyRow>,
    /// What it could be called in that login, and in one of its own.
    pub names: (String, String),
}

/// Nothing is asked of the vault before a device has checked the person.
const CHECKED: bool = true;

impl Vault {
    /// Let the keys of this device answer websites.
    pub fn with_keys(mut self, keys: Arc<dyn DeviceKeys>) -> Self {
        self.device_keys = Some(keys);
        self
    }

    /// Each time the vault is opened, because Android can lose a key.
    pub(super) fn look_at_keys(&mut self) {
        if let Some(keys) = self.device_keys.as_ref().and_then(|keys| keys.all()) {
            self.this.keys = keys.into_iter().collect();
        }
    }

    /// The device no longer needs the key of a passkey that is gone.
    pub(super) fn forget_key(&mut self, id: &[u8]) {
        if let Some(keys) = &self.device_keys {
            keys.remove(id);
        }
        self.this.keys.remove(id);
    }

    pub(super) fn website(&mut self, ask: WebsiteAsk) -> Effect {
        let answer = match ask {
            WebsiteAsk::Accounts { json, origin } => self.accounts(&json, &origin),
            WebsiteAsk::Save { json, origin } => self.saving(&json, &origin),
            WebsiteAsk::SaveNow(asking, new) => self.save_now(&asking, *new),
            WebsiteAsk::SignIn { json, origin, user } => self
                .signing_in(&json, &origin)
                .map(|(_, offer)| Website::Offer(self.only(offer, &user))),
            WebsiteAsk::SignNow(asking, id) => self.sign_now(&asking, id),
        };
        Effect::Website(answer.unwrap_or_else(Website::Refused))
    }

    /// The card of a passkey, by the number that a row has.
    fn numbered(&self, id: u32) -> Option<&Card> {
        match self.places.card(*self.numbers.get(id as usize)?)? {
            Found::Card(card) => Some(card),
            Found::Unclear => None,
        }
    }

    fn signing_in(&mut self, json: &str, origin: &str) -> Result<(SigningIn, Offer), Refusal> {
        let page = address_of(origin).ok_or(Refusal::Address)?;
        let asked = SigningIn::read(json, page)?;
        let offer = self.offer(asked.address(), asked.wanted());
        Ok((asked, offer))
    }

    /// Two people can have an account at the same website.
    fn only(&self, offer: Offer, user: &[u8]) -> Offer {
        let theirs = |row: &PasskeyRow| {
            let card = self.numbered(row.id);
            card.is_some_and(|card| card.user.is_empty() || card.user == user)
        };
        let some = |rows: Vec<_>| rows.into_iter().filter(theirs).collect();
        Offer {
            ready: some(offer.ready),
            security_keys: some(offer.security_keys),
            away: some(offer.away),
        }
    }

    fn accounts(&mut self, json: &str, origin: &str) -> Result<Website, Refusal> {
        let (_, offer) = self.signing_in(json, origin)?;
        let mut accounts = Vec::<Account>::new();
        for row in &offer.ready {
            let Some(card) = self.numbered(row.id) else {
                continue;
            };
            if accounts.iter().all(|account| account.user != card.user) {
                let name = [&card.account, &card.name];
                let name = name.into_iter().find(|name| !name.trim().is_empty());
                accounts.push(Account {
                    user: card.user.clone(),
                    name: name.unwrap_or(&card.address).clone(),
                });
            }
        }
        Ok(Website::Accounts(accounts))
    }

    /// The address and number of every passkey that works here. One that was put
    /// aside is no reason against a new one: a person wants it no more.
    fn working(&self) -> Vec<(String, Vec<u8>)> {
        let cards = self.places.cards().filter_map(|(_, found)| match found {
            Found::Card(card) => Some(card),
            Found::Unclear => None,
        });
        let here = cards.filter(|card| card.reach(self.here()) == Reach::Here);
        here.map(|card| (card.address.clone(), card.id.clone()))
            .collect()
    }

    fn new_passkey(keeper: Keeper, id: &[u8], asked: &Making) -> NewPasskey {
        NewPasskey {
            keeper,
            id: id.to_vec(),
            address: asked.address().to_owned(),
            account: asked.account().to_owned(),
            user: asked.user().to_vec(),
        }
    }

    fn saving(&mut self, json: &str, origin: &str) -> Result<Website, Refusal> {
        let page = address_of(origin).ok_or(Refusal::Address)?;
        let asked = Making::read(json, page)?;
        let have = self.working();
        // Say so at once, and not after a person decided everything.
        asked.may_have_another(have.iter().map(|(address, id)| (&**address, &**id)))?;
        let id = new_number()?;
        let new = Self::new_passkey(Keeper::Vault, &id, &asked);
        let best = self.homes(&new).into_iter().next();
        let mut saving = Saving {
            id,
            address: new.address,
            account: new.account,
            fits: best.as_ref().is_some_and(|(_, _, good)| *good),
            ..Saving::default()
        };
        let own = unused(&self.this.name, &BTreeSet::new());
        saving.names = (own.clone(), own);
        if let Some((login, name, _)) = best {
            let item = self.numbers[login as usize];
            saving.names.0 = unused(&self.this.name, &self.names(item));
            saving.passkeys = self.passkey_rows(item);
            saving.passkeys.retain(|row| !row.aside && row.readable);
            saving.login = Some((login, name));
        }
        Ok(Website::Saving(saving))
    }

    fn truth(&self) -> Truth {
        Truth {
            checked: CHECKED,
            copied: self.backed_up,
        }
    }

    fn save_now(&mut self, asking: &Asking, new: New) -> Result<Website, Refusal> {
        let done = self.save_new(asking, &new);
        // A key that no website will ever hear of is of no use.
        if new.on_device && !matches!(done, Ok(Website::Answer(_))) {
            self.forget_key(&new.id);
        }
        done
    }

    fn save_new(&mut self, asking: &Asking, new: &New) -> Result<Website, Refusal> {
        let page = address_of(&asking.origin).ok_or(Refusal::Address)?;
        let asked = Making::read(&asking.json, page)?;
        let have = self.working();
        let have = have.iter().map(|(address, id)| (&**address, &**id));
        let page = Page::Hash(asking.hash);
        // It is in no backup yet.
        let truth = Truth {
            checked: CHECKED,
            copied: false,
        };
        let (card, key, answer) = match new.on_device {
            true => {
                let keys = self.device_keys.clone().ok_or(Refusal::Device)?;
                let held = Held::new(&*keys, &new.id)?;
                let (made, answer) = make_on_device(&asked, have, truth, page, new.id, &held)?;
                (
                    Self::new_passkey(Keeper::Device, &made.id, &asked),
                    None,
                    answer,
                )
            }
            false => {
                let now = (self.clock)();
                let (made, answer) = make(&asked, have, truth, page, now)?;
                (
                    Self::new_passkey(Keeper::Vault, made.id(), &asked),
                    Some(made.to_bytes()),
                    answer,
                )
            }
        };
        if new.on_device {
            self.this.keys.insert(new.id.to_vec());
        }
        let stored = self.store_passkey(&card, new.home, &new.name, key);
        Ok(match stored {
            Some(_) => Website::Answer(answer),
            None => Website::Failed,
        })
    }

    /// The key that the vault itself holds for a passkey.
    fn key_of(&self, card: &Card) -> Option<Passkey> {
        let mut keys = self.keys_of(&card.address, &card.id).into_iter();
        let live = self.live.as_ref()?;
        keys.find_map(|item| {
            let mut values = live.contents().values(item);
            values.find_map(|value| Passkey::from_bytes(&value.payload).ok())
        })
    }

    pub(super) fn keys_of(&self, address: &str, id: &[u8]) -> Vec<ItemId> {
        let keys = self.places.keys();
        keys.filter(|(_, key)| key.0 == address && key.1 == id)
            .map(|(item, _)| item)
            .collect()
    }

    fn sign_now(&mut self, asking: &Asking, id: u32) -> Result<Website, Refusal> {
        let (asked, offer) = self.signing_in(&asking.json, &asking.origin)?;
        // Only what a person was offered.
        if !offer.ready.iter().any(|row| row.id == id) {
            return Err(Refusal::NotAsked);
        }
        let card = self.numbered(id).ok_or(Refusal::NotAsked)?.clone();
        let page = Page::Hash(asking.hash);
        let answer = match card.keeper {
            Keeper::Vault => {
                let key = self.key_of(&card).ok_or(Refusal::Device)?;
                sign(&asked, &key, self.truth(), page)?
            }
            Keeper::Device => {
                let keys = self.device_keys.clone().ok_or(Refusal::Device)?;
                let passkey = OnDevice {
                    id: card.id.clone(),
                    address: card.address.clone(),
                    user: card.user.clone(),
                    account: card.account.clone(),
                    shown: String::new(),
                };
                let held = Held::new(&*keys, &card.id)?;
                sign_on_device(&asked, &passkey, self.truth(), page, &held)?
            }
            Keeper::SecurityKey => return Err(Refusal::NotAsked),
        };
        self.was_used(&card.address, &card.id);
        Ok(Website::Answer(answer))
    }
}

/// What a chamber holds for a key, if it is one: its address and its number.
pub(crate) fn key(kind: RecordKind, payload: &[u8]) -> Option<(String, Vec<u8>)> {
    let key = Passkey::from_bytes(payload).ok();
    let key = key.filter(|_| kind == RecordKind::Passkey)?;
    Some((key.address().to_owned(), key.id().to_vec()))
}
