// SPDX-License-Identifier: GPL-3.0-only
//! Adding a pretend phone the way a real one would be added, and what somebody
//! in between could try. The person plays both devices.

use crate::folder::Folder;
use crate::seen::{self, Time};
use crate::two::{self, Outcome};
use crate::{Console, End, Live, ask_passphrase, chamber, choose, explain};
use goreecloud_vault_chamber::arrival::{DeviceCode, NotWelcome, Request, WELCOME_LASTS, Welcome};
use goreecloud_vault_chamber::live::{LiveChamber, LiveError};
use goreecloud_vault_chamber::roster::DeviceName;
use goreecloud_vault_chamber::store::StoreError;
use goreecloud_vault_chamber::unlock::{Passphrase, Proposal, RecoveryKey, Unlock};
use std::path::Path;

const WAYS: &str = "
You want to add a phone. In this program you play both devices. Nothing is sent
anywhere. What should happen on the way?
  1  Everything goes as it should
  2  Somebody puts their own phone in place of yours
  3  Somebody hands your phone another chamber
  4  You are called away, and come back an hour later
  5  Go back";

const CODE: &str = "Code that the phone shows (empty to refuse): ";

/// Random bytes. In place of a digest of the phone's secret they serve as well.
fn random() -> Result<[u8; 32], LiveError> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_| two::refused())?;
    Ok(bytes)
}

fn request(name: &str) -> Result<Request, LiveError> {
    Ok(Request {
        name: DeviceName::new(name).ok_or_else(two::refused)?,
        proof: random()?,
    })
}

pub fn run(console: &mut dyn Console, folder: &Folder, laptop: &mut Live, time: &Time) -> Outcome {
    let way = choose(console, WAYS)?;
    if !(1..=4).contains(&way) {
        return Ok(Ok(()));
    }
    let asked = request(&two::phone_name(laptop)).and_then(|mine| {
        let theirs = request(mine.name.as_str())?;
        Ok((mine, theirs))
    });
    let (mine, theirs) = match asked {
        Ok(both) => both,
        Err(error) => return Ok(Err(error)),
    };
    console.say(
        "\nON THE PHONE\n\
         The phone asks to share a chamber. It shows this code:\n",
    );
    console.say(&mine.code().to_text());
    // What the laptop gets is what the server hands out, and only that.
    let sent = match way {
        2 => theirs.to_bytes(),
        _ => mine.to_bytes(),
    };
    if !welcome(console, &sent, way == 4, time)? {
        console.say("Nothing was sent to any device.");
        return Ok(Ok(()));
    }
    let copy = match way {
        3 => strangers_copy(&folder.path().join("stranger")),
        _ => two::copy(laptop),
    };
    let copy = match copy {
        Ok(copy) => copy,
        Err(error) => return Ok(Err(error)),
    };
    two::with_phone(console, folder, |console, path| {
        let phone = match open(console, path, &copy, mine.name.as_str(), time)? {
            Ok(Some(phone)) => phone,
            Ok(None) => return Ok(Ok(())),
            Err(error) => return Ok(Err(error)),
        };
        two::session(console, folder, laptop, phone, time)
    })
}

/// On the laptop. Whether the person let this very phone in.
fn welcome(console: &mut dyn Console, sent: &[u8], late: bool, time: &Time) -> Result<bool, End> {
    let started = time.now();
    let welcome = Welcome::start(started);
    let Some(request) = Request::parse(sent) else {
        console.say("What arrived is not a request.");
        return Ok(false);
    };
    console.say(&format!(
        "\nON THE LAPTOP\n\
         A device that calls itself \"{}\" asks to share this chamber.\n\
         Type the code only if you read it from a device in your own hand. Nobody\n\
         ever needs it by phone, by mail or in a message.",
        request.name.as_str()
    ));
    let typed = loop {
        let typed = console.ask(CODE).ok_or(End::Quit)?;
        if typed.trim().is_empty() {
            console.say("Refused.");
            return Ok(false);
        }
        if RecoveryKey::parse(&typed).is_some() {
            console
                .say("That is a recovery key. It does not belong here. Never show it to anyone.");
            continue;
        }
        match DeviceCode::parse(&typed) {
            Some(code) => break code,
            None => console.say("There is a typing mistake in that. It has eight groups of four."),
        }
    };
    let now = started + if late { 6 * WELCOME_LASTS } else { 0 };
    let request = match welcome.admit(&[request], typed, now) {
        Ok(request) => request,
        Err(NotWelcome::Unknown) => {
            console.say(
                "\nREFUSED: the request that arrived here does not belong to that code.\n\
                 Somebody may have put another device in its place.",
            );
            return Ok(false);
        }
        Err(NotWelcome::TooLate) => {
            console.say("\nThat took too long, so the code no longer counts. Please start again.");
            return Ok(false);
        }
    };
    let name = request.name.as_str();
    console.say(&format!(
        "The code belongs to \"{name}\". Once added, it can see and change everything in\n\
         this chamber."
    ));
    let sure = console.ask("Type yes to add it: ").ok_or(End::Quit)?;
    if sure.trim() != "yes" {
        console.say("Refused.");
        return Ok(false);
    }
    console.say("Added. From now on, and not before, it may fetch the sealed copy.");
    Ok(true)
}

/// On the phone. `None` if the person gave up.
fn open(
    console: &mut dyn Console,
    path: &Path,
    copy: &[u8],
    name: &str,
    time: &Time,
) -> Result<Result<Option<Live>, LiveError>, End> {
    console.say(
        "\nON THE PHONE\n\
         A sealed copy has arrived. Only the passphrase of your chamber opens it.",
    );
    loop {
        let Some(typed) = ask_passphrase(console, "Passphrase (empty to stop): ")? else {
            console.say("The phone kept nothing.");
            return Ok(Ok(None));
        };
        match two::join(path, copy, &Unlock::Passphrase(&typed), name, time) {
            Ok(phone) => {
                console.say("\nIt opened, so it is your chamber. These devices share it:");
                seen::show(console, &phone, time);
                return Ok(Ok(Some(phone)));
            }
            Err(LiveError::Store(StoreError::Unreadable)) => console.say(
                "\nThat did not open the copy. Either the passphrase is wrong, or somebody\n\
                 handed out a chamber that is not yours. The phone kept nothing of it.",
            ),
            Err(error) => {
                console.say(explain(error));
                return Ok(Err(error));
            }
        }
    }
}

/// Somebody else's chamber, with the same number and with a passphrase that only
/// they know.
fn strangers_copy(path: &Path) -> Result<Vec<u8>, LiveError> {
    let _ = std::fs::remove_dir_all(path); // left by an interrupted try
    let make = || {
        let secret: String = random()?.iter().map(|b| format!("{b:02x}")).collect();
        let secret = Passphrase::new(&secret).map_err(|_| two::refused())?;
        let proposal = Proposal::new(&secret).map_err(|_| two::refused())?;
        let key = proposal.confirm(&proposal.recovery_text());
        let counter = two::counter(path)?;
        let file = path.join("chamber.db");
        let key = key.ok_or_else(two::refused)?;
        two::copy(&LiveChamber::create(&file, key, counter, chamber())?)
    };
    let copy = make();
    let _ = std::fs::remove_dir_all(path);
    copy
}
