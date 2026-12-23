// SPDX-License-Identifier: GPL-3.0-only
//! A pretend phone that shares the chamber, to see how copies are combined.
//!
//! It is a second chamber file with its own counter inside the same folder. It
//! starts as a copy each time and is deleted afterwards. Nothing is sent
//! anywhere.

use crate::counter::FileCounter;
use crate::folder::Folder;
use crate::items::{self, Device};
use crate::{Console, End, Live, chamber, choose, explain, is_unclear, lost, raise, warn};
use goreecloud_vault_chamber::live::{LiveChamber, LiveError};
use goreecloud_vault_chamber::store::StoreError;
use goreecloud_vault_chamber::unlock::Unlock;
use std::path::Path;

const WELCOME: &str = "
This pretends that you also have a phone with the same chamber. The phone is a
second file in this folder. Nothing is sent anywhere.

Try this: change an item on the laptop, switch to the phone and change the same
item there. Then exchange copies and choose which value to keep.
Or lose the phone, and see what it can still do.";

/// The outer error ends the program, the inner one is for the person to read.
type Outcome = Result<Result<(), LiveError>, End>;

pub fn run(console: &mut dyn Console, folder: &Folder, laptop: &mut Live) -> Outcome {
    let path = folder.path().join("pretend-phone");
    let _ = std::fs::remove_dir_all(&path); // left by an interrupted try
    let outcome = match join(&path, laptop) {
        Ok(mut phone) => {
            console.say(WELCOME);
            session(console, folder, laptop, &mut phone)
        }
        Err(error) => Ok(Err(error)),
    };
    let _ = std::fs::remove_dir_all(&path);
    outcome
}

pub fn refused() -> LiveError {
    LiveError::Store(StoreError::Refused)
}

pub fn copy(live: &Live) -> Result<Vec<u8>, LiveError> {
    // Held back only while a passphrase question is open. None stays open here.
    live.copy()?.ok_or_else(refused)
}

fn join(path: &Path, laptop: &Live) -> Result<Live, LiveError> {
    let copy = copy(laptop)?;
    std::fs::create_dir(path).map_err(|_| refused())?;
    let mut counter = FileCounter::create(&path.join("counter.txt")).map_err(|_| refused())?;
    // The laptop shows what a worn counter does. This one stays out of the way.
    for _ in 0..20 {
        counter.raise().map_err(|_| refused())?;
    }
    let unlock = Unlock::Key(laptop.key());
    LiveChamber::join(&path.join("chamber.db"), &copy, &unlock, counter, chamber())
}

fn menu(using: Device, other: Device, lost: bool) -> String {
    let who = match (using, lost) {
        (Device::Phone, true) => ", as whoever has it now",
        _ => "",
    };
    let last = match (using, lost) {
        (Device::Laptop, false) => "\n  10  Report the phone as lost",
        (Device::Laptop, true) => "\n  10  Go through the passwords to change",
        (Device::Phone, _) => "",
    };
    let (using, other) = (using.name(), other.name());
    format!(
        "
You are using the {using}{who}.
  1  Show the items
  2  Add a sample item
  3  Change an item
  4  Remove an item
  5  Switch to the {other}
  6  Exchange copies between the two
  7  Choose between two values
  8  Stop using two devices
  9  Let the laptop's counter make more changes{last}"
    )
}

fn session(
    console: &mut dyn Console,
    folder: &Folder,
    laptop: &mut Live,
    phone: &mut Live,
) -> Outcome {
    let (mut using, mut other) = (Device::Laptop, Device::Phone);
    let (mut told, mut changes, mut lost) = (None, 0, false);
    loop {
        warn(console, laptop, &mut told);
        let answer = choose(console, &menu(using, other, lost))?;
        let live = match using {
            Device::Laptop => &mut *laptop,
            Device::Phone => &mut *phone,
        };
        let outcome = match answer {
            1 => {
                items::show(console, live.contents());
                Ok(())
            }
            2 => items::add(live, using).map(|label| {
                console.say(&format!("Added item {label} on the {}.", using.name()));
            }),
            3 => {
                changes += 1;
                items::change(console, live, using, changes)?
            }
            4 => items::remove(console, live)?,
            5 => {
                (using, other) = (other, using);
                Ok(())
            }
            6 if lost => lost::exchange(console, laptop, phone),
            6 => exchange(laptop, phone).map(|()| report(console, laptop)),
            7 => items::settle(console, live)?.map(|settled| {
                if settled > 0 && !lost {
                    let other = other.name();
                    console.say(&format!(
                        "The {other} still has every value until you exchange copies."
                    ));
                }
            }),
            8 if lost || laptop.contents().includes(phone.contents()) => {
                console.say("The phone is gone. The laptop keeps everything.");
                return Ok(Ok(()));
            }
            8 => {
                console.say(
                    "The phone has changes that the laptop does not have.\n\
                     They will be lost unless you exchange copies first.",
                );
                let sure = console.ask("Type yes to stop anyway: ").ok_or(End::Quit)?;
                if sure.trim() == "yes" {
                    console.say("The phone is gone, with those changes.");
                    return Ok(Ok(()));
                }
                Ok(())
            }
            9 => raise(console, folder),
            10 if lost => items::exposed(console, laptop)?,
            10 => lost::report(console, folder, laptop)?.map(|done| lost = done),
            _ => Ok(()),
        };
        if let Err(error) = outcome {
            if is_unclear(error) {
                return Ok(Err(error));
            }
            console.say(explain(error));
        }
    }
}

/// Each takes in the other's copy, as they would through a server.
fn exchange(laptop: &mut Live, phone: &mut Live) -> Result<(), LiveError> {
    laptop.receive(&copy(phone)?)?;
    phone.receive(&copy(laptop)?)?;
    Ok(())
}

fn report(console: &mut dyn Console, laptop: &Live) {
    console.say("Exchanged. Both devices now have the same items.");
    match laptop.contents().conflicts().count() {
        0 => {}
        1 => console.say("1 item was changed on both. Both values are kept until you choose."),
        count => console.say(&format!(
            "{count} items were changed on both. All values are kept until you choose."
        )),
    }
}
