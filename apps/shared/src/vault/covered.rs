// SPDX-License-Identifier: GPL-3.0-only
//! One-time codes that came from another password manager before Vault had a
//! place for them. They lie covered beside their logins, until a person lets
//! them have their own lock.

use super::words::{bad, good};
use super::{Line, Page, Vault};
use crate::covered::{
    Taken, UNRESOLVED_IMPORT, beside, is_a_kind, known, store, take, unresolved_match, user,
};
use goreecloud_vault_chamber::contents::{EditError, ItemId};
use goreecloud_vault_passwords::Field;
use goreecloud_vault_records::places::Place as Sorted;
use std::collections::BTreeMap;

/// What waits until the codes are open.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Waiting {
    /// So many codes get their own place.
    Codes(usize),
    /// So many things of a file are stored, and so many of them are codes.
    File {
        things: usize,
        codes: usize,
        folders: bool,
    },
}

/// What a person sees before they agree. Never a secret.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CodesIn {
    /// Their logins. Only the names, and never a code.
    pub moving: Vec<Line>,
    /// What happens with the others.
    pub different: Vec<Line>,
    /// How many are at their place already, so that only the covered ones go.
    pub doubles: usize,
}

struct Covered {
    /// The record that they lie in.
    item: ItemId,
    name: String,
    user: String,
    login: Option<ItemId>,
    taken: Taken,
}

impl Vault {
    /// Nothing that is hidden, or that nobody settled yet, is touched.
    fn covered(&self) -> Vec<Covered> {
        let (Some(live), Some(_)) = (&self.live, &self.apart) else {
            return Vec::new();
        };
        let contents = live.contents();
        let hidden = |item| self.places.is_in(item, Sorted::Hidden);
        let usual = || contents.items().filter(|&item| !self.places.is_place(item));
        let single = |item| contents.values(item).count() == 1;
        let records: Vec<_> = usual()
            .filter(|&item| single(item) && !hidden(item))
            .filter_map(|item| Some((item, self.record(item)?.1)))
            .filter_map(|(item, record)| {
                // Most records hold no code, so look for one before anything else.
                take(&record, "x", "").map(|_| (item, record))
            })
            .collect();
        if records.is_empty() {
            return Vec::new();
        }
        let mut logins = BTreeMap::<String, Vec<(ItemId, String)>>::new();
        for item in usual() {
            if let Ok(entry) = self.read(item) {
                let login = (item, entry.get(Field::User).to_owned());
                let name = entry.get(Field::Name).to_owned();
                logins.entry(name).or_default().push(login);
            }
        }
        let covered = records.into_iter().filter_map(|(item, record)| {
            let Some(name) = beside(record.name()) else {
                let (name, user) = (record.name().to_owned(), user(&record).to_owned());
                let taken = take(&record, &name, &user)?;
                return Some(Covered {
                    item,
                    name,
                    user,
                    login: None,
                    taken,
                });
            };
            let all = logins.get(name).map(Vec::as_slice).unwrap_or_default();
            // Somebody hid this account. Nobody should meet its code elsewhere.
            if all.iter().any(|(login, _)| hidden(*login)) {
                return None;
            }
            let fits = |login: &&(ItemId, String)| self.eligible_login(login.0);
            let mut all: Vec<_> = all.iter().filter(fits).collect();
            if all.len() > 1 {
                // Two accounts at the same place. The code may say whose it is.
                let taken = take(&record, name, "")?;
                let account = taken.codes.first().map_or("", |code| code.account());
                all.retain(|(_, user)| !account.is_empty() && user == account);
            }
            let login = match all[..] {
                [login] => Some(login),
                _ => None, // nobody can tell
            };
            let user = login.map_or("", |(_, user)| user);
            Some(Covered {
                item,
                name: name.to_owned(),
                user: user.to_owned(),
                login: login.map(|(item, _)| *item),
                taken: take(&record, name, user)?,
            })
        });
        covered.collect()
    }

    /// How many could have their own lock.
    pub(super) fn covered_codes(&self) -> usize {
        let covered = self.covered();
        covered.iter().map(|one| one.taken.codes.len()).sum()
    }

    pub(super) fn codes_in_now(&self) -> Option<CodesIn> {
        if self.view.page != Page::CodesIn {
            return None;
        }
        let live = self.apart.as_ref().and_then(|apart| apart.live.as_ref());
        let there = live.map(|live| known(live.contents())).unwrap_or_default();
        let mut all = CodesIn::default();
        let line = |title: &str, text: &str| Line {
            title: title.into(),
            text: text.into(),
        };
        for one in self.covered() {
            for code in &one.taken.codes {
                if there.iter().any(|other| other.same_as(code)) {
                    let text = "At TOTP already. The covered copy goes.";
                    all.different.push(line(&one.name, text));
                    all.doubles += 1;
                    continue;
                }
                let account = match one.user.is_empty() {
                    true => code.account(),
                    false => &one.user,
                };
                all.moving.push(line(&one.name, account));
            }
            for why in &one.taken.odd {
                let text = match is_a_kind(why) {
                    true => "Stays covered. Vault cannot make this kind.",
                    false => "Stays covered. Vault cannot read it.",
                };
                all.different.push(line(&one.name, text));
            }
        }
        let by_name = |line: &Line| (line.title.to_lowercase(), line.text.to_lowercase());
        all.moving.sort_by_cached_key(by_name);
        all.different.sort_by_cached_key(by_name);
        Some(all)
    }

    pub(super) fn move_codes_in(&mut self) {
        let mut covered = self.covered();
        covered.retain(|one| !one.taken.codes.is_empty());
        let count: usize = covered.iter().map(|one| one.taken.codes.len()).sum();
        if count == 0 {
            return;
        }
        let now = (self.clock)();
        let Some(live) = self.apart.as_mut().and_then(|apart| apart.live.as_mut()) else {
            self.view.waiting = Some(Waiting::Codes(count));
            self.view.page = Page::CodesFirst;
            return;
        };
        if unresolved_match(
            live.contents(),
            covered.iter().flat_map(|one| &one.taken.codes),
        ) {
            self.view.note = bad(UNRESOLVED_IMPORT);
            return;
        }
        // They are stored at their place before the covered ones go. If it stops in
        // between, they are at both, and Vault offers the same again.
        let codes = covered.iter().flat_map(|one| {
            let codes = one.taken.codes.iter();
            codes.map(|code| (code.clone(), one.login))
        });
        let passwords = self.live.as_ref().map(|live| live.contents());
        let is_login = |item| passwords.is_some_and(|all| all.values(item).next().is_some());
        if let Err(error) = store(live, codes.collect(), is_login, now) {
            self.failed(error);
            return;
        }
        let there = known(live.contents());
        covered.retain(|one| {
            let mut codes = one.taken.codes.iter();
            codes.all(|code| there.iter().any(|other| other.same_as(code)))
        });
        self.compare_codes();
        let gone = self.sort(|draft| {
            let mut covered = covered.iter();
            covered.try_for_each(|one| match &one.taken.rest {
                Some(rest) => draft.replace_payload(one.item, rest.to_bytes()),
                None => draft.retire_record(one.item),
            })?;
            Ok::<_, EditError>(())
        });
        if !gone || !self.mark_logins() {
            return; // it says why
        }
        self.leave_page();
        self.list();
        self.view.page = Page::CodesMoved;
        self.view.moved_codes = count;
        self.view.note = good("");
        self.warn();
    }

    /// The codes may be open now. Then what waited for them goes on.
    pub(super) fn go_on(&mut self) {
        let live = self.apart.as_ref().and_then(|apart| apart.live.as_ref());
        if live.is_none() || self.view.page != Page::CodesFirst {
            return;
        }
        match self.view.waiting.take() {
            Some(Waiting::Codes(_)) => {
                self.view.page = Page::CodesIn;
                self.move_codes_in();
            }
            Some(Waiting::File { folders, .. }) => self.bring_in_after_all(folders),
            None => {}
        }
    }

    /// Back to where it was asked.
    pub(super) fn stop_waiting(&mut self) {
        if self.view.page == Page::CodesFirst {
            self.view.page = match self.view.waiting.take() {
                Some(Waiting::File { .. }) => Page::Found,
                _ => Page::CodesIn,
            };
        }
    }
}
