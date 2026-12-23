// SPDX-License-Identifier: GPL-3.0-only
//! Random edits, exchanges and server trouble. Made-up data only.

mod support;

use goreecloud_vault_exchange::Trouble;
use std::collections::BTreeSet;
use support::*;

/// Three devices edit while a server fails, forgets and starts again. Whatever
/// was added and never removed is on every device in the end, and whatever was
/// removed with nobody else changing it is gone.
#[test]
fn nothing_is_lost_in_three_hundred_random_histories() {
    let (mut edits, mut exchanges, mut faults, mut rollbacks, mut troubles) = (0, 0, 0, 0, 0);
    for seed in 0..300 {
        let mut random = Random(seed);
        let (mut devices, bank) = family::<3>();
        let (mut server, storage) = server();
        let mut kept = BTreeSet::from(["bank".to_owned()]);
        let mut gone = BTreeSet::new();
        for step in 0..60 {
            let device = &mut devices[random.below(3)];
            match random.below(10) {
                0..=2 => {
                    let text = format!("item {step}");
                    device.add(&text);
                    kept.insert(text);
                    edits += 1;
                }
                3 => {
                    let items: Vec<_> = device.live().contents().items().collect();
                    let item = items[random.below(items.len())];
                    if item != bank {
                        let contents = device.live().contents();
                        let text = contents.values(item).next().unwrap().payload.to_vec();
                        let text = String::from_utf8(text).unwrap();
                        device.remove(item);
                        kept.remove(&text);
                        gone.insert(text);
                        edits += 1;
                    }
                }
                4 => {
                    let fault = [Fault::LostRequest, Fault::LostAnswer, Fault::RolledBack];
                    let after = random.below(3);
                    storage.0.borrow_mut().fault = Some((after, fault[random.below(3)]));
                    faults += 1;
                }
                5 => {
                    let mut storage = storage.0.borrow_mut();
                    let keep = random.below(storage.accepted.len() + 1);
                    storage.roll_back(keep);
                    drop(storage);
                    if random.below(2) == 0 {
                        server.recover();
                    }
                    rollbacks += 1;
                }
                _ => {
                    exchanges += 1;
                    match device.exchange(&mut server) {
                        Ok(report) => assert!(report.sent && report.refused.is_empty()),
                        Err(trouble) => {
                            assert_eq!(trouble, Trouble::Unreachable);
                            troubles += 1;
                        }
                    }
                }
            }
        }
        storage.0.borrow_mut().fault = None;
        settle(&mut devices, &mut server);
        let texts: BTreeSet<_> = devices[0].texts().into_iter().collect();
        assert!(kept.is_subset(&texts), "seed {seed}");
        assert!(gone.is_disjoint(&texts), "seed {seed}");
    }
    println!(
        "{edits} edits, {exchanges} exchanges, {faults} lost messages, {rollbacks} rollbacks, \
         {troubles} exchanges given up"
    );
    assert!(edits > 5_000 && exchanges > 5_000 && faults > 1_500 && rollbacks > 1_500);
}
