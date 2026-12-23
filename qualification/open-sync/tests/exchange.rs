// SPDX-License-Identifier: GPL-3.0-only
//! Vault's sealed copies through Open Sync's own gateway. Made-up data only.

mod support;

use goreecloud_vault_chamber::live::{LiveError, Moved, Refusal};
use goreecloud_vault_chamber::store::StoreError;
use goreecloud_vault_exchange::{Report, Trouble, collection};
use open_sync_core::gateway::StorageBackend;
use open_sync_core::{Collection, Error, Event, Mutation, Operation, Page, Principal, Receipt};
use std::cell::Cell;
use std::rc::Rc;
use support::*;

const SENT: Report = Report {
    sent: true,
    unknown: Vec::new(),
    refused: Vec::new(),
};

fn contents(storage: &Shared) -> Vec<(String, Vec<u8>)> {
    let storage = storage.0.borrow();
    let all = storage.accepted.iter().flat_map(|(_, _, batch)| batch);
    all.filter_map(|m| match &m.operation {
        Operation::Put(content) => Some((m.record.clone(), content.clone())),
        Operation::Delete => None,
    })
    .collect()
}

/// A record that no Vault device wrote.
fn junk(record: &str, base: u64) -> Mutation {
    Mutation {
        id: format!("{record}.{base}"),
        record: record.into(),
        base_revision: base,
        schema_version: 1,
        operation: Operation::Put(b"junk".to_vec()),
    }
}

/// How many records the server keeps, deleted ones included.
fn kept(storage: &Shared) -> usize {
    let (mut storage, mut after, mut count) = (storage.clone(), 0, 0);
    loop {
        let place = collection(chamber());
        let page = storage.pull(&principal("laptop"), &place, after, 100);
        let page = page.unwrap();
        count += page.events.len();
        after = page.next_cursor;
        if !page.has_more {
            return count;
        }
    }
}

#[test]
fn changes_made_apart_reach_every_device() {
    let ([mut laptop, mut phone, mut tablet], bank) = family();
    let (mut server, storage) = server();
    laptop.add("mail");
    phone.replace(bank, "bank, changed");
    tablet.add("shop");
    let mut devices = [laptop, phone, tablet];
    settle(&mut devices, &mut server);
    assert_eq!(devices[2].texts(), ["bank, changed", "mail", "shop"]);

    // The server has only sealed bytes and names that say nothing.
    let stored = contents(&storage);
    assert!(stored.len() >= 3);
    for (record, content) in stored {
        assert!(
            record
                .bytes()
                .all(|b| b.is_ascii_hexdigit() || b".ab".contains(&b))
        );
        for text in ["bank", "mail", "shop", FIRST, "laptop"] {
            assert!(!content.windows(text.len()).any(|w| w == text.as_bytes()));
        }
    }
}

/// A TPM wears out. Many copies cost one change, and no news costs none.
#[test]
fn an_exchange_changes_the_counter_at_most_once() {
    let (mut devices, _) = family::<4>();
    let (mut server, storage) = server();
    for device in &mut devices[1..] {
        device.add(device.name);
        device.sync(&mut server);
    }
    let before = devices[0].counter.changes();
    devices[0].sync(&mut server);
    assert_eq!(devices[0].texts().len(), 4);
    assert_eq!(devices[0].counter.changes(), before + 1);
    settle(&mut devices, &mut server);
    let marks: Vec<_> = devices.iter().map(|d| d.counter.changes()).collect();
    let stored = storage.0.borrow().accepted.len();
    settle(&mut devices, &mut server);
    let after: Vec<_> = devices.iter().map(|d| d.counter.changes()).collect();
    assert_eq!(marks, after);
    assert_eq!(
        storage.0.borrow().accepted.len(),
        stored,
        "nothing is sent twice"
    );
}

/// The server goes back to every earlier state it ever had, also to none at
/// all. Nobody loses anything, and the server is repaired.
#[test]
fn a_server_that_was_rolled_back_or_emptied_is_filled_again() {
    let (mut devices, _) = family::<3>();
    let (mut server, storage) = server();
    for round in 0..3 {
        for device in &mut devices {
            device.add(&format!("{round}-{}", device.name));
            device.sync(&mut server);
        }
    }
    settle(&mut devices, &mut server);
    let all = devices[0].texts();
    let count = storage.0.borrow().accepted.len();
    for keep in (0..count).rev() {
        for announced in [false, true] {
            storage.0.borrow_mut().roll_back(keep);
            if announced {
                server.recover();
            }
            let new = format!("after {keep} {announced}");
            devices[keep % 3].add(&new);
            settle(&mut devices, &mut server);
            assert!(devices[0].texts().contains(&new));
        }
    }
    for text in all {
        assert!(devices[1].texts().contains(&text), "{text}");
    }
}

/// An answer or a request is lost. The device looks again and finds out.
#[test]
fn a_lost_answer_is_neither_an_error_nor_a_second_copy() {
    for fault in [Fault::LostRequest, Fault::LostAnswer, Fault::RolledBack] {
        let ([mut laptop, mut phone], _) = family();
        let (mut server, storage) = server();
        storage.0.borrow_mut().fault = Some((0, fault));
        laptop.add("mail");
        assert_eq!(laptop.exchange(&mut server), Ok(SENT), "{fault:?}");
        assert_eq!(storage.0.borrow().accepted.len(), 1, "{fault:?}");
        phone.sync(&mut server);
        assert_eq!(phone.texts(), ["bank", "mail"]);
    }
}

/// More than 2 MiB cannot be stored in one step. The upload breaks off after
/// each step in turn, for good, and the chamber was even saved again since.
#[test]
fn a_large_chamber_survives_an_upload_that_breaks_off_anywhere() {
    let ([mut laptop, mut phone], bank) = family();
    let (mut server, storage) = server();
    let big = "x".repeat(65_000);
    laptop
        .live()
        .change(|draft| {
            for _ in 0..70 {
                let payload = big.clone().into_bytes().into();
                draft.add_record(goreecloud_vault_catalog::RecordKind::SecureNote, payload)?;
            }
            Ok(())
        })
        .unwrap();
    laptop.sync(&mut server);
    let steps = storage.0.borrow().accepted.len();
    assert_eq!(steps, 3, "70 pieces in steps of 32");
    phone.sync(&mut server);
    assert_eq!(phone.texts().len(), 71);
    for cut in 0..steps {
        laptop.replace(bank, &format!("change {cut}"));
        let keep = storage.0.borrow().accepted.len() + cut;
        laptop.sync(&mut server);
        // As if the laptop had died in the middle.
        storage.0.borrow_mut().roll_back(keep);
        let before = phone.texts();
        phone.sync(&mut server);
        assert_eq!(phone.texts(), before, "nothing half, and nothing lost");
        if cut == 1 {
            laptop.replace(bank, "changed again");
        }
        laptop.sync(&mut server);
        phone.sync(&mut server);
        assert!(phone.live().contents() == laptop.live().contents());
    }
}

/// Changed, swapped and withheld records, one lie at a time.
#[test]
fn a_lying_server_can_hide_news_but_not_harm_a_device() {
    let ([mut laptop, mut phone], _) = family();
    let (mut server, storage) = server();
    phone.sync(&mut server);
    laptop.add("mail");
    laptop.sync(&mut server);
    let own = contents(&storage).remove(0);
    let before = phone.texts();
    type Lie = Box<dyn Fn(&mut open_sync_core::Event)>;
    let flip = |at: usize| -> Lie {
        Box::new(move |event| {
            if let Operation::Put(content) = &mut event.operation {
                let at = at.min(content.len() - 1);
                content[at] ^= 1;
            }
        })
    };
    let mut lies: Vec<(Lie, usize)> = [70, 150, 1000, usize::MAX]
        .map(|at| (flip(at), 3))
        .into_iter()
        .collect();
    // The parts that only say what belongs together.
    lies.extend([25, 31].map(|at| (flip(at), 0)));
    lies.push((Box::new(|event| event.operation = Operation::Delete), 0));
    lies.push((
        Box::new(|event| event.operation = Operation::Put(vec![1])),
        0,
    ));
    lies.push((Box::new(|event| event.record = "elsewhere".into()), 0));
    // The phone's own copy under every name.
    lies.push((
        Box::new(move |event| event.operation = Operation::Put(own.1.clone())),
        0,
    ));
    for (number, (lie, refused)) in lies.into_iter().enumerate() {
        storage.0.borrow_mut().lie = Some(lie);
        let changes = phone.counter.changes();
        let report = phone.exchange(&mut server);
        if let Ok(report) = report {
            assert!(report.refused.len() <= refused, "lie {number}");
            assert!(report.refused.iter().all(|r| *r == Refusal::Unreadable));
            assert!(report.unknown.is_empty());
        }
        assert_eq!(phone.texts(), before, "lie {number}");
        assert_eq!(phone.counter.changes(), changes, "lie {number}");
    }
    // A changed label on every piece of a copy still leaves a genuine copy.
    storage.0.borrow_mut().lie = Some(flip(0));
    let _ = phone.exchange(&mut server);
    assert_eq!(phone.texts(), ["bank", "mail"]);
    storage.0.borrow_mut().lie = None;
    settle(&mut [laptop, phone], &mut server);
}

/// The thief has the phone, its key, the passphrase and, until it is removed
/// there, its place on the server.
#[test]
fn a_lost_phone_gets_nothing_new_and_is_removed_from_the_server() {
    let ([mut laptop, mut thief, mut tablet], bank) = family();
    let (mut server, storage) = server();
    for device in [&mut laptop, &mut thief, &mut tablet] {
        device.sync(&mut server);
    }
    laptop.report_loss(SECOND);
    laptop.add("made later");
    thief.remove(bank);
    thief.add("bait");
    thief.sync(&mut server);
    let expected = Report {
        sent: true,
        unknown: Vec::new(),
        refused: vec![Refusal::EndedKey; 3 + 1],
    };
    assert_eq!(laptop.exchange(&mut server), Ok(expected), "all old copies");

    // The thief gets a copy that cannot be opened. So does the tablet, which
    // keeps quiet from then on.
    let report = thief.exchange(&mut server).unwrap();
    assert_eq!((report.sent, report.unknown.len()), (false, 1));
    tablet.add("tablet");
    let count = storage.0.borrow().accepted.len();
    let report = tablet.exchange(&mut server).unwrap();
    assert_eq!((report.sent, report.unknown.len()), (false, 1));
    assert_eq!(storage.0.borrow().accepted.len(), count);
    let moved = tablet.live().move_to(&report.unknown[0], &phrase(SECOND));
    assert_eq!(moved, Ok(Moved::Done));
    for device in [&mut tablet, &mut laptop] {
        assert!(device.exchange(&mut server).unwrap().sent);
    }
    for device in [&mut tablet, &mut laptop] {
        assert_eq!(device.texts(), ["bait", "bank", "made later", "tablet"]);
    }

    // The other half of reporting a loss: the server lets it do nothing more.
    server.gateway.revoke("family", thief.name).unwrap();
    assert_eq!(thief.exchange(&mut server), Err(Trouble::NotAllowed));
    assert!(tablet.exchange(&mut server).unwrap().sent);
}

/// A copy under an unknown key could be the new key or junk. Both are handed
/// out, and only the real one opens.
#[test]
fn junk_under_an_unknown_key_does_not_hide_the_real_copy() {
    let ([mut laptop, mut thief, mut tablet], _) = family();
    let (mut server, _) = server();
    // The thief changes the passphrase, to one that nobody else knows.
    thief.report_loss("a passphrase of the thief");
    thief.sync(&mut server);
    laptop.report_loss(SECOND);
    let report = laptop.exchange(&mut server).unwrap();
    assert_eq!((report.sent, report.unknown.len()), (false, 1));

    // The owner knows better. Without removing the junk, this device would ask
    // again every time and never send the new key to anybody.
    let done = laptop.nobody_changed_it(&mut server, &report.unknown);
    assert_eq!(done, Ok(()));
    laptop.sync(&mut server);
    server.gateway.revoke("family", thief.name).unwrap();
    laptop.sync(&mut server);
    let report = tablet.exchange(&mut server).unwrap();
    assert_eq!((report.sent, report.unknown.len()), (false, 1));
    let moved = tablet.live().move_to(&report.unknown[0], &phrase(SECOND));
    assert_eq!(moved, Ok(Moved::Done));
    settle(&mut [laptop, tablet], &mut server);
}

/// With junk and the real copy side by side, the typed passphrase decides. And
/// a wrong "nobody changed it" is repaired by the device that did change it.
#[test]
fn a_wrong_answer_about_the_passphrase_loses_nothing() {
    let ([mut laptop, mut other, mut tablet], _) = family();
    let (mut server, storage) = server();
    let old = tablet.live().copy().unwrap().unwrap();
    laptop.report_loss(SECOND);
    laptop.add("made later");
    laptop.sync(&mut server);
    let report = tablet.exchange(&mut server).unwrap();
    storage.0.borrow_mut().fault = Some((0, Fault::LostAnswer));
    let done = tablet.nobody_changed_it(&mut server, &report.unknown);
    assert_eq!(done, Ok(()));
    tablet.sync(&mut server);
    assert_eq!(tablet.texts(), ["bank"]);
    // The laptop's copy is gone from the server, and comes back.
    let report = laptop.exchange(&mut server).unwrap();
    assert_eq!((report.sent, report.refused.len()), (true, 1));

    other.report_loss("a passphrase of the thief");
    let junk = other.live().copy().unwrap().unwrap();
    other.exchange(&mut server).unwrap();
    let report = tablet.exchange(&mut server).unwrap();
    assert_eq!((report.sent, report.unknown.len()), (false, 1));
    let secret = phrase(SECOND);
    assert!(tablet.live().move_to(&junk, &secret).is_err());
    assert!(tablet.live().move_to(&old, &secret).is_err());
    let moved = tablet.live().move_to(&report.unknown[0], &secret);
    assert_eq!(moved, Ok(Moved::Done));
    assert_eq!(tablet.texts(), ["bank", "made later"]);
}

/// Until it is removed, the thief can also spoil what others stored. Their
/// devices write it again.
#[test]
fn records_that_another_device_spoiled_are_written_again() {
    let (mut devices, _) = family::<3>();
    let (mut server, storage) = server();
    devices[1].add("mail");
    settle(&mut devices, &mut server);
    let latest: std::collections::BTreeMap<_, _> = {
        let storage = storage.0.borrow();
        let all = storage.accepted.iter().flat_map(|(_, _, batch)| batch);
        all.map(|m| (m.record.clone(), m.base_revision + 1))
            .collect()
    };
    for (number, (record, revision)) in latest.into_iter().enumerate() {
        let spoil = open_sync_core::Mutation {
            id: format!("spoil-{number}"),
            record,
            base_revision: revision,
            schema_version: 1,
            operation: match number % 2 {
                0 => Operation::Delete,
                _ => Operation::Put(b"junk".to_vec()),
            },
        };
        let place = goreecloud_vault_exchange::collection(chamber());
        let epoch = server.epoch;
        let pushed = server.gateway.push(&"phone", epoch, &place, vec![spoil]);
        assert!(pushed.is_ok());
    }
    devices[0].add("after");
    settle(&mut devices, &mut server);
    assert_eq!(devices[2].texts(), ["after", "bank", "mail"]);
}

/// The phone and its counter are put back to an earlier state. It gets its own
/// later work back from the server, under its own name.
#[test]
fn a_restored_phone_finds_its_own_later_work() {
    let ([laptop, mut phone], _) = family();
    let (mut server, _) = server();
    phone.sync(&mut server);
    let key = phone.live().key().clone();
    phone.live = None;
    let file = std::fs::read(phone.file()).unwrap();
    let state = phone.counter.0.borrow().clone();
    phone.open(&key);
    for text in ["one", "two", "three"] {
        phone.add(text);
        phone.sync(&mut server);
    }
    phone.live = None;
    std::fs::write(phone.file(), file).unwrap();
    *phone.counter.0.borrow_mut() = state;
    phone.open(&key);
    assert_eq!(phone.texts(), ["bank"]);
    phone.add("after");
    let mut both = [laptop, phone];
    both[1].sync(&mut server);
    assert_eq!(both[1].texts(), ["after", "bank", "one", "three", "two"]);
    settle(&mut both, &mut server);
    assert_eq!(both[0].texts().len(), 5);
}

#[test]
fn every_kind_of_trouble_leaves_the_device_as_it_was() {
    let ([mut laptop, mut phone], _) = family();
    let (mut server, _) = server();
    laptop.sync(&mut server);
    phone.add("mail");
    let check = |phone: &mut Device, server: &mut Server<Shared>, expected| {
        let before = (phone.texts(), phone.counter.changes());
        assert_eq!(phone.exchange(server), Err(expected));
        assert_eq!((phone.texts(), phone.counter.changes()), before);
    };
    server.gateway.authenticator_mut().offline = true;
    check(&mut phone, &mut server, Trouble::Unreachable);
    server.gateway.authenticator_mut().offline = false;
    phone.name = "stranger";
    check(&mut phone, &mut server, Trouble::NotAllowed);
    phone.name = "phone";
    server.gateway.begin_recovery();
    check(&mut phone, &mut server, Trouble::Unreachable);
    server.recover();
    phone.sync(&mut server);
}

/// Open Sync used to stop for good after 2,048 changes.
#[test]
fn thousands_of_changes_do_not_fill_the_server() {
    let ([mut laptop, mut phone], bank) = family();
    let (mut server, storage) = server();
    phone.sync(&mut server);
    for n in 1..=3000 {
        laptop.replace(bank, &format!("change {n}"));
        assert_eq!(laptop.exchange(&mut server), Ok(SENT));
    }
    assert_eq!(storage.0.borrow().accepted.len(), 3001);
    phone.sync(&mut server);
    assert_eq!(phone.texts(), ["change 3000"]);
    // Two places for the laptop, and two for the phone.
    assert_eq!(kept(&storage), 4);
}

/// A record then shows up twice in one reading. The later one counts.
#[test]
fn a_copy_replaced_during_the_reading_arrives_in_its_new_form() {
    let ([mut laptop, mut phone], bank) = family();
    let (mut server, mut storage) = server();
    for text in ["one", "two"] {
        phone.replace(bank, text);
        phone.sync(&mut server);
    }
    // So many records that reading them takes a second page.
    for n in 0..120 {
        let filler = [junk(&format!("junk-{n}"), 0)];
        let pushed = storage.push(&principal("phone"), &collection(chamber()), &filler);
        assert!(pushed.is_ok());
    }
    phone.replace(bank, "three");
    phone.sync(&mut server);
    {
        // Take the third version back, and let it arrive between the pages.
        let mut storage = storage.0.borrow_mut();
        let third = storage.accepted.last().cloned();
        let before = storage.accepted.len() - 1;
        storage.roll_back(before);
        storage.meanwhile = third;
    }
    laptop.sync(&mut server);
    assert!(storage.0.borrow().meanwhile.is_none());
    assert_eq!(laptop.texts(), ["three"]);
}

/// Positions are never reused, so some day they pass every fixed number.
#[test]
fn a_server_that_was_used_for_years_still_works() {
    let (mut devices, bank) = family::<2>();
    let (mut server, mut storage) = server();
    settle(&mut devices, &mut server);
    for n in 0..2100 {
        let batch: Vec<_> = (n * 32..n * 32 + 32).map(|at| junk("busy", at)).collect();
        let pushed = storage.push(&principal("phone"), &collection(chamber()), &batch);
        assert!(pushed.is_ok());
    }
    devices[0].replace(bank, "after years");
    settle(&mut devices, &mut server);
    assert_eq!(devices[1].texts(), ["after years"]);
}

/// Not a success. A thief can use up all records, and removed ones keep their
/// place. Devices that have their two places go on. A new device can read but
/// not send, and a copy cannot grow by another piece.
#[test]
fn limit_a_thief_can_use_up_the_room_for_new_records() {
    let ([mut laptop, mut phone, mut tablet], bank) = family();
    let (mut server, mut storage) = server();
    for text in ["one", "two"] {
        laptop.replace(bank, text);
        laptop.sync(&mut server);
        phone.sync(&mut server);
    }
    laptop.sync(&mut server);
    let place = collection(chamber());
    let thief = principal("phone");
    let mut names = 0..;
    let last = loop {
        let name = format!("junk-{}", names.next().unwrap());
        match storage.push(&thief, &place, &[junk(&name, 0)]) {
            Ok(_) => {}
            Err(why) => break (why, name),
        }
    };
    assert_eq!(last.0, Error::Capacity);
    assert_eq!(kept(&storage), 2048);

    for text in ["three", "four", "five"] {
        laptop.replace(bank, text);
        laptop.sync(&mut server);
        phone.sync(&mut server);
        assert_eq!(phone.texts(), [text]);
    }
    assert_eq!(tablet.exchange(&mut server), Err(Trouble::Full));
    assert_eq!(tablet.texts(), ["five"], "it still reads");

    let mut removal = junk("junk-0", 1);
    removal.operation = Operation::Delete;
    storage.push(&thief, &place, &[removal]).unwrap();
    assert_eq!(tablet.exchange(&mut server), Err(Trouble::Full));

    laptop.add(&"x".repeat(60_000));
    laptop.add(&"y".repeat(60_000));
    assert_eq!(laptop.exchange(&mut server), Err(Trouble::Full));
    assert_eq!(laptop.texts().len(), 3, "nothing is lost on the device");
    phone.sync(&mut server);
    assert_eq!(phone.texts(), ["five"], "nor what was stored before");
}

/// A server that always promises another page.
struct Endless {
    names: bool,
    pages: Rc<Cell<usize>>,
}

impl StorageBackend for Endless {
    fn bind_epoch(&mut self, _: &str, _: u64) -> Result<(), Error> {
        Ok(())
    }
    fn push(
        &mut self,
        _: &Principal,
        _: &Collection,
        _: &[Mutation],
    ) -> Result<Vec<Receipt>, Error> {
        panic!("nothing may be sent to it")
    }
    fn pull(
        &mut self,
        _: &Principal,
        _: &Collection,
        after: u64,
        limit: usize,
    ) -> Result<Page, Error> {
        self.pages.set(self.pages.get() + 1);
        assert!(self.pages.get() < 10_000, "it would never end");
        let next_cursor = after + limit as u64;
        let events = (after + 1..=next_cursor).map(|cursor| Event {
            cursor,
            record: if self.names {
                format!("r{cursor}")
            } else {
                "r".into()
            },
            revision: if self.names { 1 } else { cursor },
            schema_version: 1,
            operation: Operation::Put(vec![1]),
        });
        Ok(Page {
            events: events.collect(),
            next_cursor,
            has_more: true,
        })
    }
}

#[test]
fn a_server_without_an_end_is_given_up_on() {
    let ([mut laptop], _) = family();
    // Always new records would fill the memory, so they end the reading early.
    for (names, most) in [(true, 21), (false, 656)] {
        let pages = Rc::new(Cell::new(0));
        let endless = Endless {
            names,
            pages: pages.clone(),
        };
        let mut server = Server::new(endless, 1);
        assert_eq!(laptop.exchange(&mut server), Err(Trouble::Nonsense));
        assert_eq!(pages.get(), most);
    }
    assert_eq!(laptop.texts(), ["bank"]);
}

/// The person must hear that the copies were read but not kept.
#[test]
fn a_chamber_that_cannot_save_says_so() {
    let ([mut laptop, mut phone], _) = family();
    let (mut server, _) = server();
    laptop.add("mail");
    laptop.sync(&mut server);
    let aside = phone.dir.join("aside.db");
    std::fs::rename(phone.file(), &aside).unwrap();
    let moved = Trouble::Chamber(LiveError::Store(StoreError::Moved));
    assert_eq!(phone.exchange(&mut server), Err(moved));
    std::fs::rename(&aside, phone.file()).unwrap();
}
