// SPDX-License-Identifier: GPL-3.0-only
//! The passkeys of a login, any number of them.
//!
//! Vault keeps a card for each one, and never a key here. Whoever holds the
//! keys says in [`This`] which of them can be used on this device.
//! Nothing here replaces or removes a passkey unless a person asked for exactly
//! that one. `docs/MANY-PASSKEYS.md` explains the rules.

use super::words::{bad, good, plain, record_problem};
use super::{Joining, Line, Sure, Vault};
use crate::places::Places;
use crate::when;
use goreecloud_vault_catalog::RecordKind;
use goreecloud_vault_chamber::contents::{Contents, Draft, EditError, ItemId, Named};
use goreecloud_vault_passwords::{Entry, Field, Own};
use goreecloud_vault_records::passkeys::{
    Asked, Card, Fit, Found, Here, Keeper, Login, Reach, choose, homes, host, same_account,
};
use goreecloud_vault_records::places::Place;
use goreecloud_vault_records::{Field as Labeled, Record};
use std::collections::{BTreeMap, BTreeSet};
use zeroize::Zeroizing;

type Bytes = Zeroizing<Vec<u8>>;

/// This device, as far as passkeys care.
#[derive(Clone, Default)]
pub struct This {
    /// As a person calls it. It becomes the name of a passkey made here.
    pub name: String,
    /// The numbers of all passkeys whose key can be used here.
    pub keys: BTreeSet<Vec<u8>>,
}

/// What a person can do with passkeys. The first number is always the one that a
/// [`PasskeyRow`] or a [`super::Row`] has.
pub enum PasskeyAsk {
    Rename(u32, String),
    /// Which device it belongs to, in a person's words.
    Device(u32, String),
    /// Offer it no more, or again. Its key stays.
    Aside(u32, bool),
    /// Only one that was put aside.
    Remove(u32),
    /// Into another login, or with `None` into a new one of its own.
    Move(u32, Option<u32>),
    /// The picked login has a security key with this name.
    SecurityKey(String),
    /// Something else belongs to the picked login, such as recovery codes.
    Belongs(u32, bool),
    /// Take everything of this login into the picked one.
    Join(u32),
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PasskeyRow {
    pub id: u32,
    pub name: String,
    pub device: String,
    /// `None` for one that cannot be read.
    pub keeper: Option<Keeper>,
    /// Who holds its key, in words.
    pub kept: String,
    /// Whether it works here now, in words.
    pub state: String,
    pub website: String,
    pub account: String,
    pub made: String,
    pub used: String,
    /// It works on this device now.
    pub ready: bool,
    pub aside: bool,
    /// Its number at the website, in small hexadecimal digits. A device finds its
    /// key by it.
    pub number: String,
    /// `false` for one that is damaged or from a later version.
    pub readable: bool,
}

/// A passkey that was just made. The key is stored already.
#[derive(Clone)]
pub struct NewPasskey {
    pub keeper: Keeper,
    pub id: Vec<u8>,
    pub address: String,
    pub account: String,
    pub user: Vec<u8>,
}

/// Where a new passkey goes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Home {
    Into(u32),
    /// Into the login of this one, which is put aside and not removed.
    InsteadOf(u32),
    Separate,
}

/// What to show when a website wants somebody to sign in.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Offer {
    /// The first one is suggested. If there are more, a person picks.
    pub ready: Vec<PasskeyRow>,
    pub security_keys: Vec<PasskeyRow>,
    /// They would do, but not on this device.
    pub away: Vec<PasskeyRow>,
}

fn kept(keeper: Keeper) -> &'static str {
    match keeper {
        Keeper::Vault => "In your vault, on all your devices",
        Keeper::Device => "Only on that device",
        Keeper::SecurityKey => "In a security key",
    }
}

fn state(reach: Reach) -> &'static str {
    match reach {
        Reach::Here => "Works here",
        Reach::OtherDevice => "Works on its own device only",
        Reach::NotArrived => "Its key has not arrived here yet",
        Reach::SecurityKey => "Needs the security key",
        Reach::Aside => "Put aside",
    }
}

fn linked(done: Result<(), EditError>) -> Result<(), EditError> {
    match done {
        Err(EditError::AlreadyLinked | EditError::NotLinked) => Ok(()),
        done => done,
    }
}

/// `Phone`, or `Phone 2` if there is one with that name.
pub(super) fn unused(name: &str, taken: &BTreeSet<String>) -> String {
    let name = match name.trim() {
        "" => "Passkey",
        name => name,
    };
    let mut names = std::iter::once(name.to_owned()).chain((2..).map(|n| format!("{name} {n}")));
    let free = |name: &String| !taken.contains(&name.to_lowercase());
    names.find(free).expect("the numbers do not end")
}

/// When a card is changed now. A clock that was set back must not make this the
/// older change, or another device would bring back what was there before.
fn after(changed: u64, now: u64) -> u64 {
    now.max(changed.saturating_add(1))
}

impl Vault {
    /// Say which device this is and which keys it has. Again after each change.
    pub fn is_on(&mut self, this: This) {
        self.this = this;
        if self.live.is_some() {
            self.list();
        }
    }

    pub(super) fn here(&self) -> Here<'_> {
        Here {
            name: &self.this.name,
            keys: &self.usable,
        }
    }

    /// Whether a person can see this one now.
    fn is_shown(&self, item: ItemId) -> bool {
        self.revealed || !self.places.is_in(item, Place::Hidden)
    }

    /// The cards of a login that can be read.
    fn cards(&self, login: ItemId) -> Vec<&Card> {
        let cards = self.places.with(login, true);
        let cards = cards.filter_map(|item| self.places.card(item));
        cards
            .filter_map(|found| match found {
                Found::Card(card) => Some(&**card),
                Found::Unclear => None,
            })
            .collect()
    }

    /// Every login that a person can see now.
    fn logins(&self) -> Vec<(ItemId, Entry)> {
        let live = self.live.iter();
        let items = live.flat_map(|live| live.contents().items());
        let items = items.filter(|&item| self.is_shown(item));
        items
            .filter_map(|item| Some((item, self.read(item).ok()?)))
            .collect()
    }

    fn facts<'a>(&'a self, logins: &'a [(ItemId, Entry)]) -> Vec<Login<'a>> {
        let facts = logins.iter().map(|(item, entry)| Login {
            user: entry.get(Field::User),
            site: entry.get(Field::Site),
            cards: self.cards(*item),
        });
        facts.collect()
    }

    /// Without those that are put aside.
    pub(super) fn passkeys_of(&self, login: ItemId) -> usize {
        let aside = |found: &Found| matches!(found, Found::Card(card) if card.aside.is_some());
        let cards = self.places.with(login, true);
        let cards = cards.filter_map(|item| self.places.card(item));
        cards.filter(|found| !aside(found)).count()
    }

    fn passkey_row(&mut self, item: ItemId) -> PasskeyRow {
        let id = self.number(item);
        let now = (self.clock)();
        let Some(Found::Card(card)) = self.places.card(item) else {
            return PasskeyRow {
                id,
                name: "Cannot be shown".into(),
                state: "Damaged, or made by a newer version of Vault".into(),
                ..PasskeyRow::default()
            };
        };
        let reach = card.reach(self.here());
        PasskeyRow {
            id,
            name: card.name.clone(),
            device: card.device.clone(),
            keeper: Some(card.keeper),
            kept: kept(card.keeper).into(),
            state: state(reach).into(),
            website: card.address.clone(),
            account: card.account.clone(),
            made: when::day(card.made, now),
            used: card
                .used
                .map_or_else(|| "Never".into(), |at| when::recently(at, now)),
            ready: reach == Reach::Here,
            aside: card.aside.is_some(),
            number: card.id.iter().map(|byte| format!("{byte:02x}")).collect(),
            readable: true,
        }
    }

    fn rows(&mut self, items: Vec<ItemId>) -> Vec<PasskeyRow> {
        let rows = items.into_iter().map(|item| self.passkey_row(item));
        let mut rows: Vec<_> = rows.collect();
        rows.sort_by_cached_key(|row| (row.aside, !row.ready, row.name.to_lowercase(), row.id));
        rows
    }

    pub(super) fn passkey_rows(&mut self, login: ItemId) -> Vec<PasskeyRow> {
        let items = self.places.with(login, true).collect();
        self.rows(items)
    }

    /// What else belongs to a login. A hidden thing stays hidden.
    pub(super) fn belongings(&mut self, login: ItemId) -> Vec<(u32, String)> {
        let items: Vec<_> = self.places.with(login, false).collect();
        let name = |item: ItemId| match self.read(item) {
            Ok(entry) => Some(entry.get(Field::Name).to_owned()),
            Err(_) => Some(self.record(item)?.1.name().to_owned()),
        };
        let shown = items.into_iter().filter(|&item| self.is_shown(item));
        let mut all: Vec<_> = shown.filter_map(|i| Some((name(i)?, i))).collect();
        all.sort_by_cached_key(|(name, item)| (name.to_lowercase(), *item));
        all.into_iter()
            .map(|(name, item)| (self.number(item), name))
            .collect()
    }

    /// Those that do not belong to something hidden.
    fn seen_cards(&self) -> impl Iterator<Item = (ItemId, &Card)> {
        let seen = |item: &ItemId| {
            let mut with = self.places.with(*item, false).peekable();
            with.peek().is_none() || with.any(|login| self.is_shown(login))
        };
        let cards = self.places.cards().filter(move |(item, _)| seen(item));
        cards.filter_map(|(item, found)| match found {
            Found::Card(card) => Some((item, &**card)),
            Found::Unclear => None,
        })
    }

    fn works(&self) -> (usize, usize) {
        let here = |card: &Card| card.reach(self.here()) == Reach::Here;
        let cards = self.seen_cards().filter(|(_, card)| here(card));
        let (vault, device): (Vec<_>, Vec<_>) =
            cards.partition(|(_, card)| card.keeper == Keeper::Vault);
        (device.len(), vault.len())
    }

    /// Passkeys without a login, and logins that look like one account.
    pub(super) fn gather(&mut self) {
        let alone = |item: &ItemId| self.places.with(*item, false).next().is_none();
        let loose = self.places.cards().map(|(item, _)| item).filter(alone);
        let loose = loose.collect();
        self.view.loose = self.rows(loose);
        self.view.works = self.works();
        let logins = self.logins();
        let facts = self.facts(&logins);
        // Only those with the same website and user name can be the same.
        let mut near = BTreeMap::<_, Vec<usize>>::new();
        for (at, login) in facts.iter().enumerate() {
            let host = host(login.site);
            let host = host.strip_prefix("www.").unwrap_or(&host).to_owned();
            let user = login.user.trim().to_lowercase();
            near.entry((host, user)).or_default().push(at);
        }
        let mut same = Vec::new();
        for near in near.into_values().filter(|near| near.len() > 1) {
            let (first, rest) = near.split_first().expect("there are two");
            let fits = |at: &&usize| same_account(&facts[*first], &facts[**at]);
            let rest: Vec<_> = rest.iter().filter(fits).copied().collect();
            if !rest.is_empty() {
                let mut all = [&[*first][..], &rest].concat();
                let name = |at: usize| logins[at].1.get(Field::Name).to_lowercase();
                all.sort_by_cached_key(|&at| (name(at), at));
                same.push(all);
            }
        }
        let item = |at: usize| logins[at].0;
        let same: Vec<Vec<_>> = same
            .into_iter()
            .map(|same| same.into_iter().map(item).collect())
            .collect();
        self.view.same = same
            .into_iter()
            .map(|same| same.into_iter().map(|item| self.number(item)).collect())
            .collect();
    }

    /// A card that is on the screen.
    fn card_item(&self, id: u32) -> Option<(ItemId, Card)> {
        let picked = self.view.picked.iter().flat_map(|(_, p)| &p.passkeys);
        let mut shown = picked.chain(&self.view.loose);
        shown.find(|row| row.id == id)?;
        self.any_card(id)
    }

    /// One that a person was asked about, on the screen of a website.
    fn any_card(&self, id: u32) -> Option<(ItemId, Card)> {
        let item = *self.numbers.get(id as usize)?;
        match self.places.card(item)? {
            Found::Card(card) => Some((item, (**card).clone())),
            Found::Unclear => None,
        }
    }

    fn login_item(&self, id: u32) -> Option<(ItemId, Entry)> {
        let item = *self.numbers.get(id as usize)?;
        let entry = self.read(item).ok()?;
        self.is_shown(item).then_some((item, entry))
    }

    fn card_bytes(&mut self, card: &Card) -> Option<Bytes> {
        match card.record() {
            Ok(record) => Some(record.to_bytes()),
            Err(why) => {
                self.view.note = bad(record_problem(&why, str::to_owned));
                None
            }
        }
    }

    /// Save, look again, and stay where a person was.
    fn saved<T>(&mut self, edit: impl FnOnce(&mut Draft) -> Result<T, EditError>) -> Option<T> {
        let live = self.live.as_mut()?;
        match live.change(edit) {
            Ok(outcome) => {
                self.backed_up = false;
                self.list();
                Some(outcome)
            }
            Err(error) => {
                self.failed(error);
                None
            }
        }
    }

    fn done(&mut self, saved: bool, text: &str) {
        if saved {
            self.view.note = good(text);
            self.warn();
        }
    }

    /// Change what a card says, and nothing else.
    fn change_card(&mut self, id: u32, text: &str, change: impl FnOnce(&mut Card, u64)) {
        let Some((item, mut card)) = self.card_item(id) else {
            return;
        };
        let now = (self.clock)();
        change(&mut card, now);
        card.changed = after(card.changed, now);
        let Some(bytes) = self.card_bytes(&card) else {
            return;
        };
        let saved = self.saved(|draft| draft.replace_payload(item, bytes));
        self.done(saved.is_some(), text);
    }

    pub(super) fn passkey(&mut self, ask: PasskeyAsk, sure: Option<Sure>) {
        match ask {
            PasskeyAsk::Rename(id, name) => {
                self.change_card(id, "Saved.", |card, _| {
                    name.trim().clone_into(&mut card.name)
                });
            }
            PasskeyAsk::Device(id, name) => {
                self.change_card(id, "Saved.", |card, _| {
                    name.trim().clone_into(&mut card.device);
                });
            }
            PasskeyAsk::Aside(id, true) => self.change_card(
                id,
                "Put aside. Vault offers it no more, and you can bring it back.",
                |card, now| card.aside = card.aside.or(Some(now)),
            ),
            PasskeyAsk::Aside(id, false) => {
                self.change_card(id, "It is offered again.", |card, _| card.aside = None);
            }
            PasskeyAsk::Remove(id) => self.remove_passkey(id, sure),
            PasskeyAsk::Move(id, login) => self.move_passkey(id, login),
            PasskeyAsk::SecurityKey(name) => self.security_key(&name),
            PasskeyAsk::Belongs(id, on) => self.belongs(id, on),
            PasskeyAsk::Join(id) => self.join(id, sure),
        }
    }

    fn remove_passkey(&mut self, id: u32, sure: Option<Sure>) {
        let Some((item, card)) = self.card_item(id) else {
            return;
        };
        if card.aside.is_none() {
            self.view.note = bad("Put it aside first. Then you can remove it.");
            return;
        }
        if sure != Some(Sure::RemovePasskey(id)) {
            self.view.note = bad(format!(
                "Remove the passkey {} from the website first. Here it will be gone for good. Press Remove once more to agree.",
                card.name
            ));
            self.sure = Some(Sure::RemovePasskey(id));
            return;
        }
        let keys = match card.keeper {
            Keeper::Vault => self.keys_of(&card.address, &card.id),
            Keeper::Device | Keeper::SecurityKey => Vec::new(),
        };
        let saved = self.saved(|draft| {
            for key in keys {
                draft.retire_record(key)?;
            }
            draft.retire_record(item)
        });
        // Only now: if the card had stayed, its key would still be needed.
        if saved.is_some() && card.keeper == Keeper::Device {
            self.forget_key(&card.id);
            self.list();
        }
        self.done(saved.is_some(), "Removed.");
    }

    /// The login that a passkey gets if it has none yet.
    fn login_for(&mut self, card: &Card) -> Option<Bytes> {
        let parts = [&*card.address, &*card.account, &*card.address, "", ""];
        match Entry::account(parts, (self.clock)()) {
            Ok(entry) => Some(entry.to_bytes()),
            Err(why) => {
                self.view.note = bad(super::words::problem(why));
                None
            }
        }
    }

    fn move_passkey(&mut self, id: u32, login: Option<u32>) {
        let Some((item, card)) = self.card_item(id) else {
            return;
        };
        let to = match login {
            Some(login) => match self.login_item(login) {
                Some((login, _)) => Ok(login),
                None => return,
            },
            None => match self.login_for(&card) {
                Some(bytes) => Err(bytes),
                None => return,
            },
        };
        let from: Vec<_> = self.places.with(item, false).collect();
        let saved = self.saved(|draft| {
            let to = match to {
                Ok(login) => login,
                Err(bytes) => draft.add_record(RecordKind::Password, bytes)?,
            };
            for from in from.into_iter().filter(|from| *from != to) {
                linked(draft.unlink(from, item))?;
            }
            linked(draft.link(to, item))
        });
        self.done(saved.is_some(), "Moved.");
    }

    pub(super) fn names(&self, login: ItemId) -> BTreeSet<String> {
        let cards = self.cards(login).into_iter();
        cards.map(|card| card.name.to_lowercase()).collect()
    }

    fn security_key(&mut self, name: &str) {
        let Some(login) = self.picked_item() else {
            return;
        };
        let Ok(entry) = self.read(login) else {
            return;
        };
        let address = host(entry.get(Field::Site));
        if address.is_empty() {
            self.view.note = bad("Give the login its website first.");
            return;
        }
        let mut card = Card::new(Keeper::SecurityKey, "", (self.clock)());
        name.trim().clone_into(&mut card.name);
        if self.names(login).contains(&card.name.to_lowercase()) {
            self.view.note = bad("There is a passkey with that name already.");
            return;
        }
        card.address = address;
        entry.get(Field::User).clone_into(&mut card.account);
        let Some(bytes) = self.card_bytes(&card) else {
            return;
        };
        let saved = self.saved(|draft| {
            let card = draft.add_record(RecordKind::CustomRecord, bytes)?;
            draft.link(login, card)
        });
        self.done(saved.is_some(), "Added. Vault cannot use or copy its key.");
    }

    fn belongs(&mut self, id: u32, on: bool) {
        let other = self.numbers.get(id as usize).copied();
        let (Some(login), Some(other)) = (self.picked_item(), other) else {
            return;
        };
        let usual = !self.places.is_place(other) && self.is_shown(other) && login != other;
        if !usual || self.read(login).is_err() {
            return;
        }
        let saved = self.saved(|draft| {
            linked(match on {
                true => draft.link(login, other),
                false => draft.unlink(login, other),
            })
        });
        self.done(
            saved.is_some(),
            match on {
                true => "It belongs to this login now.",
                false => "It stands by itself again.",
            },
        );
    }

    /// One account that was stored twice. The picked login stays. What only the
    /// other one has fills an empty place, or is kept as an item beside it.
    fn join(&mut self, id: u32, sure: Option<Sure>) {
        let Some((kept_id, _)) = self.view.picked else {
            return;
        };
        let (Some((keep, mine)), Some((other, theirs))) =
            (self.login_item(kept_id), self.login_item(id))
        else {
            return;
        };
        if keep == other {
            return;
        }
        let contents = self.live.as_ref().map(|live| live.contents());
        let why = contents.and_then(|c| keeps_apart(c, &self.places, keep, other));
        if let Some(why) = why {
            self.view.note = bad(why);
            return;
        }
        let differs = |field: &Field| {
            let (mine, theirs) = (mine.get(*field), theirs.get(*field));
            !theirs.is_empty() && theirs != mine
        };
        let parts = [Field::User, Field::Site, Field::Note, Field::Password];
        // It fits into an empty place, or it is left over.
        let (empty, left): (Vec<_>, Vec<_>) = parts
            .into_iter()
            .filter(differs)
            .partition(|&field| mine.get(field).is_empty());
        if sure != Some(Sure::Join(kept_id, id)) {
            let text = match left.is_empty() {
                true => "Everything of the other login comes into this one.",
                false => {
                    "Everything of the other login comes into this one. What is different there is kept as an item that belongs to it."
                }
            };
            self.view.note = plain(format!("{text} Press Join once more to agree."));
            self.view.joining = Some(Joining {
                other: id,
                lines: self.after_joining(keep, other, &empty, &left),
            });
            self.sure = Some(Sure::Join(kept_id, id));
            return;
        }
        let now = (self.clock)();
        let filled = Field::ALL.map(|field| match empty.contains(&field) {
            true => theirs.get(field),
            false => mine.get(field),
        });
        let own = both_own(&mine, &theirs);
        let more = own != mine.own();
        let filled = match Entry::account(filled, now).map(|entry| entry.with_own(own)) {
            Ok(Ok(entry)) => Some(entry).filter(|_| more || !empty.is_empty()),
            _ => {
                self.view.note = bad(TOO_MUCH);
                return;
            }
        };
        let rest = match left.is_empty() {
            true => None,
            false => match earlier(&theirs, &left, now) {
                Some(bytes) => Some(bytes),
                None => {
                    self.view.note = bad(TOO_MUCH);
                    return;
                }
            },
        };
        let cards = self.places.with(other, true);
        let linked_with: Vec<_> = cards.chain(self.places.with(other, false)).collect();
        let places = [Place::Folder, Place::Favorites].map(|place| self.places.of(other, place));
        let places: Vec<_> = places.into_iter().flatten().collect();
        let saved = self.saved(|draft| {
            if let Some(entry) = filled {
                draft.replace_payload(keep, entry.to_bytes())?;
            }
            if let Some(bytes) = rest {
                let rest = draft.add_record(RecordKind::CustomRecord, bytes)?;
                draft.link(keep, rest)?;
            }
            let both = linked_with.into_iter().chain(places);
            for item in both.filter(|item| *item != keep) {
                linked(draft.link(keep, item))?;
            }
            draft.retire_record(other)
        });
        self.done(saved.is_some(), "They are one login now.");
    }

    /// What a person will find in the login that stays.
    fn after_joining(
        &self,
        keep: ItemId,
        other: ItemId,
        empty: &[Field],
        left: &[Field],
    ) -> Vec<Line> {
        let name = |item| self.read(item).map(|e| e.get(Field::Name).to_owned());
        let (Ok(mine), Ok(theirs)) = (name(keep), name(other)) else {
            return Vec::new();
        };
        let line = |title: String, text: String| Line { title, text };
        let mut lines = Vec::new();
        if self
            .read(keep)
            .is_ok_and(|e| !e.get(Field::Password).is_empty())
        {
            lines.push(line("Password".into(), format!("The one of {mine}")));
        } else if empty.contains(&Field::Password) {
            lines.push(line("Password".into(), format!("The one of {theirs}")));
        }
        let mut names: Vec<_> = [self.cards(keep), self.cards(other)].concat();
        names.sort_by_key(|card| card.name.to_lowercase());
        let names: Vec<_> = names.iter().map(|card| &*card.name).collect();
        match names.len() {
            0 => {}
            1 => lines.push(line("1 passkey".into(), names[0].into())),
            n => lines.push(line(format!("{n} passkeys"), names.join(", "))),
        }
        if let (Ok(mine), Ok(theirs)) = (self.read(keep), self.read(other)) {
            let own = both_own(&mine, &theirs).split_off(mine.own().len());
            let names: Vec<_> = own.iter().map(|own| &*own.name).collect();
            if !names.is_empty() {
                lines.push(line("More fields".into(), names.join(", ")));
            }
        }
        let what: Vec<_> = left.iter().map(|field| spoken(*field)).collect();
        if let Some((last, first)) = what.split_last() {
            let what = match first {
                [] => (*last).to_owned(),
                _ => format!("{} and {last}", first.join(", ")),
            };
            lines.push(line(
                format!("Also for {theirs}"),
                format!("Its {what}, kept as an item"),
            ));
        }
        lines
    }

    // For whoever makes and uses the keys.

    /// The logins that a new passkey could go into, the best one first, with
    /// whether it is a good default. Otherwise a login of its own is.
    pub fn homes(&self, new: &NewPasskey) -> Vec<(u32, String, bool)> {
        let logins = self.logins();
        let card = self.new_card(new);
        let homes = homes(&self.facts(&logins), &card);
        let mut found = Vec::new();
        for (place, (at, fit)) in homes.into_iter().enumerate() {
            let (item, entry) = &logins[at];
            let number = self.numbers.iter().position(|known| known == item);
            if let Some(number) = number.and_then(|at| u32::try_from(at).ok()) {
                let good = place == 0 && fit > Fit::Website;
                found.push((number, entry.get(Field::Name).to_owned(), good));
            }
        }
        found
    }

    fn new_card(&self, new: &NewPasskey) -> Card {
        let NewPasskey {
            keeper,
            id,
            address,
            account,
            user,
        } = new.clone();
        Card {
            id,
            address,
            account,
            user,
            ..Card::new(keeper, &self.this.name, (self.clock)())
        }
    }

    fn known(&self, address: &str, id: &[u8]) -> Option<(ItemId, &Card)> {
        self.places.cards().find_map(|(item, found)| match found {
            Found::Card(card) if card.address == address && card.id == id => Some((item, &**card)),
            _ => None,
        })
    }

    /// Store the card of a new passkey, whose key is stored already. Says the
    /// number of its login.
    pub fn keep_passkey(&mut self, new: &NewPasskey, home: Home) -> Option<u32> {
        self.store_passkey(new, home, "", None)
    }

    /// The same with the name that a person gave, and with the key if the vault
    /// keeps it. Card and key are one change, so there is never only one.
    pub(super) fn store_passkey(
        &mut self,
        new: &NewPasskey,
        home: Home,
        name: &str,
        key: Option<Bytes>,
    ) -> Option<u32> {
        if !new.id.is_empty() && self.known(&new.address, &new.id).is_some() {
            self.view.note = bad("Vault has this passkey already.");
            return None;
        }
        let mut card = self.new_card(new);
        if !name.trim().is_empty() {
            name.trim().clone_into(&mut card.name);
        }
        let mut aside = None;
        let login = match home {
            Home::Into(login) => vec![self.login_item(login)?.0],
            Home::InsteadOf(old) => {
                let (item, mut old) = self.any_card(old)?;
                let now = (self.clock)();
                old.aside = old.aside.or(Some(now));
                old.changed = after(old.changed, now);
                aside = Some((item, self.card_bytes(&old)?));
                self.places.with(item, false).collect()
            }
            Home::Separate => Vec::new(),
        };
        let taken = login.iter().flat_map(|login| self.names(*login)).collect();
        card.name = unused(&card.name, &taken);
        let bytes = self.card_bytes(&card)?;
        let own = match login.is_empty() {
            true => Some(self.login_for(&card)?),
            false => None,
        };
        let login = self.saved(|draft| {
            if let Some(key) = key {
                draft.add_record(RecordKind::Passkey, key)?;
            }
            let card = draft.add_record(RecordKind::CustomRecord, bytes)?;
            let mut to = login;
            if let Some(own) = own {
                to.push(draft.add_record(RecordKind::Password, own)?);
            }
            for login in &to {
                draft.link(*login, card)?;
            }
            if let Some((old, bytes)) = aside {
                draft.replace_payload(old, bytes)?;
            }
            Ok(to[0])
        })?;
        self.view.note = good("The passkey is in your vault.");
        self.warn();
        Some(self.number(login))
    }

    /// What a website can be answered with. `wanted` has the numbers that it
    /// named, or none if any will do.
    pub fn offer(&mut self, address: &str, wanted: &[Vec<u8>]) -> Offer {
        let cards = self.seen_cards();
        let (items, cards): (Vec<_>, Vec<_>) = cards.unzip();
        let choice = choose(&cards, Asked { address, wanted }, self.here());
        let mut rows = |at: Vec<usize>| {
            let rows = at.into_iter().map(|at| self.passkey_row(items[at]));
            rows.collect()
        };
        Offer {
            ready: rows(choice.ready),
            security_keys: rows(choice.security_keys),
            away: rows(choice.away),
        }
    }

    /// Note that a passkey signed somebody in. This saves at most once a day,
    /// so that the counter does not wear out with every website.
    pub fn was_used(&mut self, address: &str, id: &[u8]) {
        let now = (self.clock)();
        let Some((item, card)) = self.known(address, id) else {
            return;
        };
        if card.used.is_some_and(|used| used / 86_400 >= now / 86_400) {
            return;
        }
        let mut card = card.clone();
        card.used = Some(now);
        let Ok(record) = card.record() else {
            return;
        };
        let bytes = record.to_bytes();
        if self
            .saved(|draft| draft.replace_payload(item, bytes))
            .is_some()
        {
            self.warn();
        }
    }
}

fn spoken(field: Field) -> &'static str {
    match field {
        Field::Name => "name",
        Field::User => "user name",
        Field::Site => "website",
        Field::Note => "note",
        Field::Password => "password",
    }
}

/// What was different in the login that went into another one.
const TOO_MUCH: &str = "Vault cannot store that. Nothing was changed.";

/// The fields that people added to either login. One that is the same in both
/// comes once. One with the same name and another text gets a number.
fn both_own(mine: &Entry, theirs: &Entry) -> Vec<Own> {
    let mut all = mine.own().to_vec();
    for own in theirs.own() {
        let named = |all: &[Own], name: &str| {
            let name = name.to_lowercase();
            all.iter().position(|own| own.name.to_lowercase() == name)
        };
        let mut own = own.clone();
        let same = named(&all, &own.name);
        if let Some(at) = same.filter(|&at| all[at].text == own.text) {
            // Whoever covered it in one of them wanted it covered.
            all[at].covered |= own.covered;
            continue;
        }
        let first = own.name.clone();
        let mut number = 2;
        while named(&all, &own.name).is_some() {
            own.name = format!("{first} {number}");
            number += 1;
        }
        all.push(own);
    }
    all
}

fn earlier(entry: &Entry, left: &[Field], now: u64) -> Option<Bytes> {
    let field = |&field: &Field| {
        let (label, secret) = match field {
            Field::Password => ("password", true),
            Field::Note => ("note", true),
            Field::User => ("login", false),
            Field::Site => ("site", false),
            Field::Name => ("title", false),
        };
        Labeled {
            label: label.into(),
            text: Zeroizing::new(entry.get(field).to_owned()),
            secret,
        }
    };
    let fields: Vec<_> = left.iter().map(field).collect();
    let name = format!("Also for {}", entry.get(Field::Name));
    let record = Record::new(&name, fields.clone(), now);
    // The name of the login may be as long as a name can be.
    let record = record.or_else(|_| Record::new("From another login", fields, now));
    Some(record.ok()?.to_bytes())
}

/// Why two logins cannot become one now. Nothing may get lost on the way.
fn keeps_apart(
    contents: &Contents,
    places: &Places,
    keep: ItemId,
    other: ItemId,
) -> Option<&'static str> {
    let hidden = |item| places.is_in(item, Place::Hidden);
    let values = |item| contents.values(item).count();
    let mut names = contents.names();
    if hidden(keep) != hidden(other) {
        Some("One of them is a hidden item. Hide both or none of them first.")
    } else if values(keep) > 1 || values(other) > 1 {
        Some("Two devices changed one of them. Choose what is right there first.")
    } else if names.any(|(_, now)| now == Named::Item(other)) {
        Some(
            "Programs use the other login by its name, and would no longer find it. Start from that one instead.",
        )
    } else if contents.values(other).any(|value| value.exposed) {
        Some("A lost device may know the password of the other login. Change that first.")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn login(password: &str) -> Bytes {
        let entry = Entry::new(["Example", "ada", "example.org", "", password], 0);
        entry.ok().unwrap().to_bytes()
    }

    #[test]
    fn a_later_change_is_later_whatever_the_clock_says() {
        assert_eq!((after(5, 9), after(5, 5), after(5, 1)), (9, 6, 6));
        assert_eq!(after(u64::MAX, 1), u64::MAX);
    }

    #[test]
    fn what_could_get_lost_keeps_two_logins_apart() {
        let two = Contents::default().edit(|draft| {
            let one = draft.add_record(RecordKind::Password, login("one"))?;
            Ok((one, draft.add_record(RecordKind::Password, login("two"))?))
        });
        let (both, (keep, other)) = two.unwrap();
        let why = |contents: &Contents| {
            let places = Places::read(contents);
            let why = |keep, other| keeps_apart(contents, &places, keep, other);
            (why(keep, other), why(other, keep))
        };
        assert_eq!(why(&both), (None, None));

        let named = both.edit(|draft| draft.add_reference("vault://ada/example", other));
        let (one, back) = why(&named.unwrap().0);
        assert!(one.unwrap().starts_with("Programs use the other login"));
        assert_eq!(back, None);

        let write = |text| both.edit(|draft| draft.replace_payload(other, login(text)));
        let apart = write("a").unwrap().0.combine(&write("b").unwrap().0);
        let (one, back) = why(&apart.unwrap());
        assert!(one.unwrap().starts_with("Two devices changed"));
        assert_eq!(one, back);

        let mut lost = both.clone();
        lost.mark_exposed();
        assert!(why(&lost).0.unwrap().starts_with("A lost device may know"));
    }
}
