// SPDX-License-Identifier: GPL-3.0-only
//! Which passkey a person most likely wants, and which login a new one is for.
//!
//! These are suggestions. A person sees and confirms each of them, and the
//! signing itself checks the address again.

use super::{Card, Keeper};
use std::cmp::Reverse;
use std::collections::BTreeSet;

/// This device.
#[derive(Clone, Copy)]
pub struct Here<'a> {
    pub name: &'a str,
    /// The numbers of all passkeys whose key can be used here, from whoever
    /// holds the keys. A card alone is no proof of a key.
    pub keys: &'a BTreeSet<Vec<u8>>,
}

/// Whether a passkey can be used on this device now.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reach {
    Here,
    /// Its key never leaves another device.
    OtherDevice,
    /// Vault keeps it, but its key has not arrived here.
    NotArrived,
    /// With the security key in the hand.
    SecurityKey,
    Aside,
}

impl Card {
    pub fn reach(&self, here: Here) -> Reach {
        match self.keeper {
            _ if self.aside.is_some() => Reach::Aside,
            Keeper::SecurityKey => Reach::SecurityKey,
            _ if here.keys.contains(&self.id) => Reach::Here,
            Keeper::Device => Reach::OtherDevice,
            Keeper::Vault => Reach::NotArrived,
        }
    }
}

/// What a website asks for when somebody signs in.
#[derive(Clone, Copy)]
pub struct Asked<'a> {
    pub address: &'a str,
    /// The numbers that will do. Any will do if there are none here.
    pub wanted: &'a [Vec<u8>],
}

/// Positions in the list of cards.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Choice {
    /// Work here now, the one to suggest first. More than one: a person picks.
    pub ready: Vec<usize>,
    /// Need a security key.
    pub security_keys: Vec<usize>,
    /// Would do, but not on this device. Only to explain why nothing is offered.
    pub away: Vec<usize>,
}

/// A passkey that belongs to this device comes first, then one that a person
/// named after it, then the one that was used last.
pub fn choose(cards: &[&Card], asked: Asked, here: Here) -> Choice {
    let fits = |card: &Card| {
        let unknown = card.keeper == Keeper::SecurityKey && card.id.is_empty();
        card.address == asked.address
            && (asked.wanted.is_empty() || unknown || asked.wanted.contains(&card.id))
    };
    let mut order: Vec<_> = (0..cards.len()).filter(|&at| fits(cards[at])).collect();
    order.sort_by_key(|&at| {
        let card = cards[at];
        let named = !here.name.is_empty() && card.device == here.name;
        (
            card.keeper != Keeper::Device,
            !named,
            Reverse((card.used, card.made)),
            &card.name,
            &card.id,
        )
    });
    let mut choice = Choice::default();
    for at in order {
        match cards[at].reach(here) {
            Reach::Here => choice.ready.push(at),
            Reach::SecurityKey => choice.security_keys.push(at),
            Reach::OtherDevice | Reach::NotArrived => choice.away.push(at),
            Reach::Aside => {}
        }
    }
    choice
}

/// A login, as far as it matters here.
pub struct Login<'a> {
    pub user: &'a str,
    pub site: &'a str,
    pub cards: Vec<&'a Card>,
}

/// How well a login fits a new passkey. The later ones are better.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Fit {
    /// The website is right, but it is another account there, or nobody knows.
    Website,
    /// The website and the user name.
    Name,
    /// The website said that it is the same account.
    Account,
}

/// The website in what a person typed, as `login.example.org`.
pub fn host(site: &str) -> String {
    let site = site.trim();
    let rest = site.split_once("://").map_or(site, |(_, rest)| rest);
    let rest = rest.split(['/', '?', '#', '\\']).next().unwrap_or_default();
    let rest = rest.rsplit('@').next().unwrap_or_default();
    let host = rest.split(':').next().unwrap_or_default();
    host.trim_end_matches('.').to_lowercase()
}

/// A passkey for `example.org` belongs to a login at `shop.example.org` as well.
fn at(site: &str, address: &str) -> bool {
    let host = host(site);
    let under = host.strip_suffix(address);
    !address.is_empty() && under.is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
}

fn fit(login: &Login, new: &Card) -> Option<Fit> {
    let mut same = login.cards.iter().filter(|c| c.address == new.address);
    let known = same.clone().any(|card| !card.user.is_empty());
    if !new.user.is_empty() && same.any(|card| card.user == new.user) {
        return Some(Fit::Account);
    }
    if !known && !at(login.site, &new.address) {
        return None;
    }
    let (user, account) = (login.user.trim(), new.account.trim());
    let name = user.is_empty() || user.to_lowercase() == account.to_lowercase();
    // The website said before that this login is somebody else there.
    Some(match name && !known {
        true => Fit::Name,
        false => Fit::Website,
    })
}

/// The logins that a new passkey could go into, the best one first. The first
/// one is a good default if it is more than [`Fit::Website`].
pub fn homes(logins: &[Login], new: &Card) -> Vec<(usize, Fit)> {
    let fits = logins.iter().enumerate();
    let mut fits: Vec<_> = fits
        .filter_map(|(at, login)| Some((at, fit(login, new)?)))
        .collect();
    fits.sort_by_key(|&(at, fit)| Reverse((fit, logins[at].cards.len(), Reverse(at))));
    fits
}

/// Whether two logins look like one account that was stored twice.
pub fn same_account(a: &Login, b: &Login) -> bool {
    let site = |login: &Login| {
        let host = host(login.site);
        host.strip_prefix("www.").unwrap_or(&host).to_owned()
    };
    let user = |login: &Login| login.user.trim().to_lowercase();
    let differs = a.cards.iter().any(|one| {
        let mut others = b.cards.iter();
        others.any(|o| {
            o.address == one.address
                && o.user != one.user
                && !o.user.is_empty()
                && !one.user.is_empty()
        })
    });
    !site(a).is_empty()
        && site(a) == site(b)
        && !user(a).is_empty()
        && user(a) == user(b)
        && !differs
}
