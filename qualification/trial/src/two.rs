// SPDX-License-Identifier: GPL-3.0-only
//! A pretend phone that shares the chamber, to see how copies are combined.
//!
//! It is a second chamber file with its own counter inside the same folder. It
//! starts as a copy each time and is deleted afterwards. Nothing is sent
//! anywhere.

use crate::counter::FileCounter;
use crate::folder::Folder;
use crate::items::{self, Device};
use crate::seen::{self, DAY, Time};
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
Or lose the phone, and see what it can still do.
Or let the server hold back the phone's copies, let some days pass, and see how
you would notice.";

/// Days that pass at once.
const DAYS: u64 = 10;

/// The outer error ends the program, the inner one is for the person to read.
pub type Outcome = Result<Result<(), LiveError>, End>;

pub fn run(console: &mut dyn Console, folder: &Folder, laptop: &mut Live, time: &Time) -> Outcome {
    with_phone(console, folder, |console, path| {
        // A real phone would ask first. See the step by step way.
        let phone = copy(laptop).and_then(|copy| {
            let unlock = Unlock::Key(laptop.key());
            join(path, &copy, &unlock, &phone_name(laptop), time)
        });
        match phone {
            Ok(phone) => session(console, folder, laptop, phone, time),
            Err(error) => Ok(Err(error)),
        }
    })
}

/// Whatever happens, nothing of the phone stays behind.
pub fn with_phone(
    console: &mut dyn Console,
    folder: &Folder,
    use_it: impl FnOnce(&mut dyn Console, &Path) -> Outcome,
) -> Outcome {
    let path = folder.path().join("pretend-phone");
    let _ = std::fs::remove_dir_all(&path); // left by an interrupted try
    let outcome = use_it(console, &path);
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

/// A new folder with a counter that stays out of the way. Only the laptop shows
/// what a worn one does.
pub fn counter(path: &Path) -> Result<FileCounter, LiveError> {
    std::fs::create_dir(path).map_err(|_| refused())?;
    let mut counter = FileCounter::create(&path.join("counter.txt")).map_err(|_| refused())?;
    for _ in 0..20 {
        counter.raise().map_err(|_| refused())?;
    }
    Ok(counter)
}

/// Start the phone from a sealed copy. If that fails, nothing is kept.
pub fn join(
    path: &Path,
    copy: &[u8],
    unlock: &Unlock,
    name: &str,
    time: &Time,
) -> Result<Live, LiveError> {
    let start = || {
        let counter = counter(path)?;
        let file = path.join("chamber.db");
        let mut phone = LiveChamber::join(&file, copy, unlock, counter, chamber())?;
        time.identify(&mut phone, name);
        phone.sign_of_life(DAY)?;
        Ok(phone)
    };
    start().inspect_err(|_| {
        let _ = std::fs::remove_dir_all(path);
    })
}

/// Every pretended phone is a new device. An earlier one stays on the list until
/// the person takes it off, as a real one would.
pub fn phone_name(laptop: &Live) -> String {
    let taken: Vec<_> = laptop.devices().into_iter().map(|seen| seen.name).collect();
    let free = |name: &String| taken.iter().all(|taken| taken.as_str() != name);
    let names = (1..).map(|number| match number {
        1 => Device::Phone.name().to_owned(),
        number => format!("{} {number}", Device::Phone.name()),
    });
    let mut names = names.filter(free);
    names.next().expect("some number is unused")
}

fn menu(using: Device, other: Device, lost: bool, held: bool) -> String {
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
    let server = match (lost, held) {
        (true, _) => "",
        (false, false) => "\n  13  Let the server hold back the phone's copies",
        (false, true) => "\n  13  Let the server hand out the phone's copies again",
    };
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
  9  Let the laptop's counter make more changes{last}
  11  See when each device last saved
  12  Let {DAYS} days pass{server}"
    )
}

pub fn session(
    console: &mut dyn Console,
    folder: &Folder,
    laptop: &mut Live,
    mut phone: Live,
    time: &Time,
) -> Outcome {
    console.say(WELCOME);
    let phone = &mut phone;
    let (mut using, mut other) = (Device::Laptop, Device::Phone);
    let (mut told, mut changes, mut lost) = (None, 0, false);
    // The last copy of the phone that the server let through.
    let mut held: Option<Vec<u8>> = None;
    loop {
        warn(console, laptop, &mut told);
        let answer = choose(console, &menu(using, other, lost, held.is_some()))?;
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
            6 => exchange(laptop, phone, held.as_deref())
                .map(|()| report(console, laptop, held.is_some())),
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
            10 => lost::report(console, folder, laptop, time)?.map(|done| lost = done),
            11 => match using {
                Device::Laptop => seen::look(console, laptop, time)?,
                Device::Phone => seen::look(console, phone, time)?,
            },
            12 => {
                time.pass(DAYS);
                console.say(&format!("{DAYS} days have passed, in this program only."));
                Ok(())
            }
            13 if held.take().is_some() => {
                console.say("The server hands out the phone's copies again.");
                Ok(())
            }
            13 => copy(phone).map(|last| {
                held = Some(last);
                console.say(
                    "From now on the server gives the laptop only the copy that the phone\n\
                     has now, and says nothing about it.",
                );
            }),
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

/// Each takes in the other's copy, as they would through a server. A server that
/// holds back the phone's copies hands out an old one instead.
fn exchange(laptop: &mut Live, phone: &mut Live, held: Option<&[u8]>) -> Result<(), LiveError> {
    // A device that only reads must not look as if its copies did not arrive.
    laptop.sign_of_life(DAY)?;
    phone.sign_of_life(DAY)?;
    match held {
        Some(old) => laptop.receive(old)?,
        None => laptop.receive(&copy(phone)?)?,
    };
    phone.receive(&copy(laptop)?)?;
    Ok(())
}

fn report(console: &mut dyn Console, laptop: &Live, held: bool) {
    console.say(match held {
        false => "Exchanged. Both devices now have the same items.",
        true => "Exchanged. The laptop got a copy and noticed nothing.",
    });
    match laptop.contents().conflicts().count() {
        0 => {}
        1 => console.say("1 item was changed on both. Both values are kept until you choose."),
        count => console.say(&format!(
            "{count} items were changed on both. All values are kept until you choose."
        )),
    }
}
