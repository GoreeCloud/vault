// SPDX-License-Identifier: GPL-3.0-only
//! A family, a thief who has one of its devices, and a server that anyone may
//! change. Sealed for real; only checking a passphrase is made quick.

mod reports;
mod roster;
mod theft;

use super::*;
use crate::contents::{ItemId, Named, SaveLabel};
use crate::testing::*;

const OLD: &str = "synthetic passphrase, the old one";
const NEW: &str = "synthetic passphrase, the new one";
const LAPTOP: &str = "synthetic passphrase of the laptop";
const TABLET: &str = "synthetic passphrase of the tablet";
const THIRD: &str = "synthetic passphrase, the third one";

fn chamber() -> ChamberId {
    ChamberId::new(7).unwrap()
}

fn first_key() -> ChamberKey {
    confirmed(&Proposal::new(&passphrase(OLD)).unwrap())
}

fn seal(key: &ChamberKey, body: &Body) -> Vec<u8> {
    envelope::seal(key, [0; 16], chamber(), 1, body).unwrap().1
}

fn opens(copy: &[u8], unlock: Unlock) -> bool {
    envelope::open(&unlock, copy).is_ok()
}

/// A device that keeps every accepted state, as a chamber file would.
#[derive(Clone)]
struct Member(Device);

impl Member {
    fn new(key: ChamberKey, contents: Contents) -> Self {
        let body = contents.into();
        Self(Device { key, body })
    }

    fn contents(&self) -> &Contents {
        &self.0.body.contents
    }

    fn keep<T>(&mut self, (next, answer): (Device, T)) -> T {
        assert_storable(&next.body, &next.key);
        self.0 = next;
        answer
    }

    fn save(&mut self, by: SaveLabel, edits: &[Edit]) {
        self.0.body.contents = save(self.contents(), by, edits).unwrap();
    }

    fn send(&self) -> Option<Vec<u8>> {
        let settled = self.0.body.is_settled();
        settled.then(|| seal(&self.0.key, &self.0.body))
    }

    fn receive(&mut self, copy: &[u8]) -> Result<Received, Refusal> {
        let next = self.0.receive(copy, chamber())?;
        Ok(self.keep(next))
    }

    fn move_to(&mut self, copy: &[u8], text: &str) -> Result<Moved, Refusal> {
        let next = self.0.move_to(copy, chamber(), &passphrase(text))?;
        Ok(self.keep(next))
    }

    fn change_key(&mut self, text: &str) -> Result<(), Refusal> {
        let proposal = self.0.propose(&passphrase(text), false)?;
        let next = self.0.change_key(confirmed(&proposal))?;
        self.keep((next, ()));
        Ok(())
    }

    fn report_loss(&mut self, text: &str, backup: Option<&Contents>) -> Result<(), Refusal> {
        let proposal = self.0.propose(&passphrase(text), true)?;
        let next = self.0.report_loss(confirmed(&proposal), backup)?;
        self.keep((next, ()));
        Ok(())
    }

    /// What only a thief would do: change what an earlier save wrote.
    fn forge(&mut self, item: ItemId, text: &str) {
        let values = self.0.body.contents.items.get_mut(&item).unwrap();
        for value in values.values_mut() {
            value.payload = text.as_bytes().to_vec().into();
        }
    }
}

type Texts = BTreeSet<(ItemId, Vec<u8>)>;

fn all_texts(contents: &Contents) -> Texts {
    let items = contents.items.iter();
    items
        .flat_map(|(&item, values)| values.values().map(move |v| (item, v.payload.to_vec())))
        .collect()
}

/// Every device with the same item and the same key.
fn family<const N: usize>() -> [Member; N] {
    let edits = [add("bank password"), name(id(1), "bank")];
    let start = save(&Contents::default(), label(1), &edits).unwrap();
    let key = first_key();
    [0; N].map(|_| Member::new(key.clone(), start.clone()))
}

/// The laptop's owner reports the phone as lost.
fn report(laptop: &mut Member) -> Vec<u8> {
    laptop.report_loss(NEW, None).unwrap();
    laptop.send().unwrap()
}

/// All devices have the newest key. Let them exchange copies until they agree.
fn settle(devices: &mut [Member], note: &str) {
    for _ in 0..2 {
        let copies: Vec<_> = devices.iter().map(|d| d.send().unwrap()).collect();
        for device in &mut *devices {
            for copy in &copies {
                assert_eq!(device.receive(copy), Ok(Received::Combined), "{note}");
            }
        }
    }
    for device in &*devices {
        assert!(device.contents() == devices[0].contents(), "{note}");
    }
}

#[test]
fn a_copy_for_another_chamber_or_a_damaged_one_is_refused() {
    let [mut laptop, tablet] = family();
    let copy = tablet.send().unwrap();
    let other = ChamberId::new(8).unwrap();
    let refused = laptop.0.receive(&copy, other).err();
    assert_eq!(refused, Some(Refusal::WrongChamber));
    let refused = laptop.0.move_to(&copy, other, &passphrase(NEW)).err();
    assert_eq!(refused, Some(Refusal::WrongChamber));
    for at in [0, 9, copy.len() - 1] {
        let mut bad = copy.clone();
        bad[at] ^= 1;
        assert_eq!(laptop.receive(&bad), Err(Refusal::Unreadable), "{at}");
    }
    assert_eq!(laptop.receive(&[]), Err(Refusal::Unreadable));
    assert_eq!(laptop.move_to(&[], NEW), Err(Refusal::Unreadable));
}

/// A device with an open question sends nothing, so such a copy is a trick.
#[test]
fn an_unsettled_copy_is_never_taken_in() {
    let [mut laptop, mut tablet] = family();
    tablet.0.body.asking = true;
    let copy = seal(&tablet.0.key, &tablet.0.body);
    assert_eq!(laptop.receive(&copy), Err(Refusal::Altered));
    tablet.change_key(NEW).unwrap();
    tablet.0.body.asking = true;
    let copy = seal(&tablet.0.key, &tablet.0.body);
    assert_eq!(laptop.move_to(&copy, NEW), Err(Refusal::Altered));
}

/// A key is made for one exact history. If that changed while the person was
/// writing down the recovery key, it must be made again.
#[test]
fn a_new_key_made_too_early_or_for_something_else_is_refused() {
    let [mut laptop, mut tablet] = family();
    let made = |device: &Member, loss| {
        let proposal = device.0.propose(&passphrase(THIRD), loss).unwrap();
        confirmed(&proposal)
    };
    let (change, loss) = (made(&laptop, false), made(&laptop, true));
    let refused = laptop.0.change_key(loss.clone()).err();
    assert_eq!(refused, Some(Refusal::Outdated));
    let refused = laptop.0.report_loss(change.clone(), None).err();
    assert_eq!(refused, Some(Refusal::Outdated));
    let unrelated = laptop.0.change_key(first_key()).err();
    assert_eq!(unrelated, Some(Refusal::Outdated));
    // Edits in the meantime do not matter, but another key does.
    laptop.save(label(2), &[add("meanwhile")]);
    assert!(laptop.0.change_key(change.clone()).is_ok());
    tablet.change_key(TABLET).unwrap();
    let copy = tablet.send().unwrap();
    laptop.move_to(&copy, TABLET).unwrap();
    for key in [change, loss] {
        assert!(laptop.0.change_key(key.clone()).is_err());
        assert!(laptop.0.report_loss(key, None).is_err());
    }
}

#[test]
fn an_ordinary_change_carries_everything_over() {
    let [mut laptop, mut tablet] = family();
    laptop.change_key(NEW).unwrap();
    let copy = laptop.send().unwrap();
    let edits = [
        replace(id(1), "tablet"),
        retire("bank"),
        add("more"),
        Edit::Link(id(1), item(2, 0)),
    ];
    tablet.save(label(2), &edits);
    assert_eq!(tablet.move_to(&copy, NEW), Ok(Moved::Done));
    assert_eq!(texts(tablet.contents(), id(1)), ["tablet"]);
    assert_eq!(named(tablet.contents(), "bank"), Named::Retired);
    assert_eq!(tablet.contents().links().count(), 1);
    assert_eq!(tablet.contents().to_change().count(), 0);

    // Later changes stay ordinary, but a device that slept through a loss
    // is still treated with care, even if it wakes up two keys later.
    let [mut laptop, mut tablet, mut phone] = family();
    let mut desk = tablet.clone();
    let lost = report(&mut laptop);
    desk.move_to(&lost, NEW).unwrap();
    laptop.change_key(THIRD).unwrap();
    let third = laptop.send().unwrap();
    desk.save(label(6), &[remove(id(1))]);
    desk.move_to(&third, THIRD).unwrap();
    assert_eq!(desk.contents().items().count(), 0, "believed");
    phone.save(label(3), &[remove(id(1))]);
    tablet.receive(&phone.send().unwrap()).unwrap();
    tablet.move_to(&third, THIRD).unwrap();
    assert_eq!(tablet.contents().items().count(), 1, "not believed");
}

#[test]
fn two_changes_at_once_are_settled_by_a_third() {
    let [mut laptop, mut tablet, mut desk] = family();
    let copy = report(&mut laptop);
    tablet.save(label(2), &[add("tablet")]);
    tablet.change_key(TABLET).unwrap();
    let other = tablet.send().unwrap();
    assert_eq!(laptop.receive(&other), Ok(Received::AskForNewPassphrase));
    assert_eq!(laptop.move_to(&other, TABLET), Ok(Moved::ChooseAgain));
    assert!(laptop.send().is_none());
    // Later copies under the tablet's key wait until that is settled.
    let before = laptop.contents().clone();
    assert_eq!(laptop.receive(&other), Ok(Received::ChooseAgain));
    assert!(!laptop.0.body.asking && *laptop.contents() == before);
    laptop.0 = laptop.0.nobody_changed_it();
    assert!(laptop.send().is_none(), "there are still two keys");

    for old in [OLD, NEW, TABLET] {
        assert_eq!(laptop.change_key(old), Err(Refusal::OldPassphrase));
        assert_eq!(laptop.move_to(&other, old), Err(Refusal::OldPassphrase));
    }
    laptop.change_key(THIRD).unwrap();
    let last = laptop.send().unwrap();
    for device in [&mut tablet, &mut desk] {
        assert_eq!(device.move_to(&last, THIRD), Ok(Moved::Done));
        assert_eq!(device.receive(&copy), Err(Refusal::EndedKey));
        assert_eq!(device.receive(&other), Err(Refusal::EndedKey));
        assert_eq!(device.contents().items().count(), 2);
    }
}

/// With two current keys, whatever either of them ended stays ended.
#[test]
fn a_key_ended_by_the_other_current_key_is_refused_too() {
    let [mut laptop, mut tablet, mut desk] = family();
    laptop.change_key(LAPTOP).unwrap();
    tablet.change_key(TABLET).unwrap();
    desk.move_to(&tablet.send().unwrap(), TABLET).unwrap();
    let middle = tablet.send().unwrap();
    tablet.change_key(THIRD).unwrap();
    let last = tablet.send().unwrap();
    laptop.move_to(&last, THIRD).unwrap();
    assert_eq!(laptop.receive(&middle), Err(Refusal::EndedKey));
    assert_eq!(laptop.move_to(&middle, TABLET), Err(Refusal::EndedKey));

    // The other way round, the newer one takes the place of the older.
    let [mut laptop, mut tablet] = family();
    laptop.change_key(LAPTOP).unwrap();
    tablet.change_key(TABLET).unwrap();
    let copy = tablet.send().unwrap();
    assert_eq!(laptop.move_to(&copy, TABLET), Ok(Moved::ChooseAgain));
    tablet.change_key(THIRD).unwrap();
    let copy = tablet.send().unwrap();
    assert_eq!(laptop.move_to(&copy, THIRD), Ok(Moved::ChooseAgain));
    let others: Vec<_> = laptop.0.body.others.keys().collect();
    assert_eq!(others, [&tablet.0.key.label]);
}
