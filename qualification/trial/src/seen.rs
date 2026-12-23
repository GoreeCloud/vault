// SPDX-License-Identifier: GPL-3.0-only
//! When each device last saved, so that a person can notice copies that do not
//! arrive. One line for each device, with the important word first.

use crate::{Console, End, Live};
use goreecloud_vault_chamber::live::{Clock, LiveError};
use goreecloud_vault_chamber::roster::{DeviceName, Seen};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const HOUR: u64 = 3600;
pub const DAY: u64 = 24 * HOUR;
/// Without a word for this long, a device stands out.
const QUIET: u64 = 7 * DAY;
/// Clocks are never exactly the same.
const TOLERANCE: u64 = HOUR;

/// The time, and days that only pass in this program.
#[derive(Clone, Default)]
pub struct Time(Arc<AtomicU64>);

impl Time {
    pub fn now(&self) -> u64 {
        let real = SystemTime::now().duration_since(UNIX_EPOCH);
        real.map_or(0, |t| t.as_secs()) + self.0.load(Ordering::Relaxed)
    }

    pub fn pass(&self, days: u64) {
        self.0.fetch_add(days * DAY, Ordering::Relaxed);
    }

    /// Days that passed in an earlier visit are not taken back.
    pub fn not_before(&self, at: u64) {
        let ahead = at.saturating_sub(self.now()).min(3650 * DAY);
        self.0.fetch_add(ahead, Ordering::Relaxed);
    }

    /// Give a device its name and this clock.
    pub fn identify(&self, live: &mut Live, name: &str) {
        let latest = live.devices().iter().map(|seen| seen.at).max();
        self.not_before(latest.unwrap_or(0));
        let time = self.clone();
        let clock: Clock = Box::new(move || time.now());
        live.identify(DeviceName::new(name).expect("a plain name"), clock);
    }
}

/// `2026-12-22 23:41 UTC`
fn date(at: u64) -> String {
    let (day, minute) = (at / DAY, at % DAY / 60);
    // Days since March 1 of the year 0, in cycles of 400 years.
    let day = day + 719_468;
    let (cycle, day) = (day / 146_097, day % 146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let (day, month) = (day - (153 * month + 2) / 5 + 1, (month + 2) % 12 + 1);
    let year = cycle * 400 + year + u64::from(month <= 2);
    let (hour, minute) = (minute / 60, minute % 60);
    format!("{year}-{month:02}-{day:02} {hour:02}:{minute:02} UTC")
}

fn ago(age: u64) -> String {
    let count = |n: u64, what: &str| match n {
        1 => format!("1 {what} ago"),
        n => format!("{n} {what}s ago"),
    };
    match age {
        0..HOUR => "less than an hour ago".into(),
        HOUR..DAY => count(age / HOUR, "hour"),
        _ => count(age / DAY, "day"),
    }
}

/// What makes a device stand out. The device in use never does: whoever reads
/// this has it in hand.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Note {
    Fine,
    OldKey,
    WrongClock,
    Quiet,
}

fn note(seen: &Seen, now: u64) -> Note {
    match (seen.this, seen.has_key) {
        (true, _) => Note::Fine,
        (_, false) => Note::OldKey,
        _ if seen.at > now.saturating_add(TOLERANCE) => Note::WrongClock,
        _ if now.saturating_sub(seen.at) >= QUIET => Note::Quiet,
        _ => Note::Fine,
    }
}

/// `2 hours ago, 2026-12-22 23:41 UTC`
pub fn when(at: u64, now: u64) -> String {
    // A time from far away has no date that means anything.
    match at.checked_sub(now) {
        Some(ahead) if ahead > TOLERANCE => "at a time that has not come yet".into(),
        _ => format!("{}, {}", ago(now.saturating_sub(at)), date(at)),
    }
}

fn line(seen: &Seen, now: u64) -> String {
    let name = seen.name.as_str();
    let when = format!("last saved {}", when(seen.at, now));
    match (note(seen, now), seen.this) {
        (Note::Quiet, _) => format!("QUIET: {name}, {when}"),
        (Note::OldKey, _) => format!("OLD PASSPHRASE: {name}, {when}"),
        (Note::WrongClock, _) => format!("WRONG CLOCK: {name}, {when}"),
        (Note::Fine, true) => format!("{name} (this device), {when}"),
        (Note::Fine, false) => format!("{name}, {when}"),
    }
}

/// This device first, then the one that has been quiet for the longest.
fn listed(live: &Live) -> Vec<Seen> {
    let mut devices = live.devices();
    devices.sort_by_key(|seen| (!seen.this, seen.at, seen.store));
    devices
}

pub fn show(console: &mut dyn Console, live: &Live, time: &Time) -> Vec<Seen> {
    let (devices, now) = (listed(live), time.now());
    if !devices.iter().any(|seen| seen.this) {
        console.say("This device has not saved anything since it got its name.");
    }
    for (number, seen) in (1..).zip(&devices) {
        console.say(&format!("  {number}  {}", line(seen, now)));
    }
    let any = |wanted| devices.iter().any(|seen| note(seen, now) == wanted);
    if any(Note::Quiet) {
        console.say(
            "QUIET means that nothing came from that device for a week or more. Perhaps\n\
             nobody used it. Look at the same list on that device: if it says that it\n\
             saved since then, its copies do not arrive here.",
        );
    }
    if any(Note::OldKey) {
        console.say(
            "OLD PASSPHRASE means that the device was not given the new passphrase yet.\n\
             Open it and type the new one there, unless it is the one that you lost.",
        );
    }
    if any(Note::WrongClock) {
        console.say("WRONG CLOCK means that its clock or the clock here is wrong.");
    }
    devices
}

/// Show the list, and take a device off it if the person wants that.
pub fn look(
    console: &mut dyn Console,
    live: &mut Live,
    time: &Time,
) -> Result<Result<(), LiveError>, End> {
    let devices = show(console, live, time);
    if devices.iter().all(|seen| seen.this) {
        console.say("No other device shares this chamber.");
        return Ok(Ok(()));
    }
    let typed = console
        .ask("Number of a device that you no longer use, to take it off (empty to go back): ")
        .ok_or(End::Quit)?;
    if typed.trim().is_empty() {
        return Ok(Ok(()));
    }
    let number = typed.trim().parse::<usize>().ok();
    let chosen = number.and_then(|number| devices.get(number.checked_sub(1)?));
    let Some(seen) = chosen.filter(|seen| !seen.this) else {
        console.say("That is not another device on the list. Nothing was changed.");
        return Ok(Ok(()));
    };
    let done = live.forget_device(&seen.store);
    Ok(done.map(|()| {
        console.say(&format!("The {} is off the list.", seen.name.as_str()));
        console.say(match seen.has_key {
            true => {
                "That does not shut it out: it returns when it saves again. If you lost it,\n\
                 report that instead."
            }
            false => "It does not have the new passphrase, so it cannot return by itself.",
        });
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_right() {
        for (at, expected) in [
            (0, "1970-01-01 00:00 UTC"),
            (951_782_399, "2000-02-28 23:59 UTC"),
            (951_782_400, "2000-02-29 00:00 UTC"),
            (951_868_800, "2000-03-01 00:00 UTC"),
            (1_709_164_800, "2024-02-29 00:00 UTC"),
            (1_766_447_999, "2025-12-22 23:59 UTC"),
            (1_767_225_600, "2026-01-01 00:00 UTC"),
            (4_107_542_400, "2100-03-01 00:00 UTC"),
        ] {
            assert_eq!(date(at), expected, "{at}");
        }
    }

    fn seen(at: u64, this: bool, has_key: bool) -> Seen {
        Seen {
            store: [0; 16],
            name: DeviceName::new("phone").unwrap(),
            at,
            this,
            has_key,
        }
    }

    #[test]
    fn a_device_stands_out_after_a_week_and_not_before() {
        let now = 1_000 * DAY;
        let line = |age: u64| line(&seen(now - age, false, true), now);
        for (age, start, end) in [
            (0, "phone, last saved less than an hour ago", "UTC"),
            (HOUR - 1, "phone, last saved less than an hour ago", "UTC"),
            (HOUR, "phone, last saved 1 hour ago", "UTC"),
            (DAY - 1, "phone, last saved 23 hours ago", "UTC"),
            (DAY, "phone, last saved 1 day ago", "UTC"),
            (QUIET - 1, "phone, last saved 6 days ago", "UTC"),
            (QUIET, "QUIET: phone, last saved 7 days ago", "UTC"),
            (
                now,
                "QUIET: phone, last saved 1000 days ago",
                "1970-01-01 00:00 UTC",
            ),
        ] {
            let shown = line(age);
            assert!(shown.starts_with(start) && shown.ends_with(end), "{shown}");
        }
    }

    #[test]
    fn the_key_counts_before_the_clock_and_this_device_never_stands_out() {
        let now = 1_000 * DAY;
        for (at, has_key, expected) in [
            (now, true, Note::Fine),
            (now + TOLERANCE, true, Note::Fine),
            (now + TOLERANCE + 1, true, Note::WrongClock),
            (u64::MAX, true, Note::WrongClock),
            (0, false, Note::OldKey),
            (u64::MAX, false, Note::OldKey),
        ] {
            assert_eq!(note(&seen(at, false, has_key), now), expected);
            assert_eq!(note(&seen(at, true, has_key), now), Note::Fine);
            let shown = line(&seen(at, false, has_key), now);
            let unknown = shown.ends_with("a time that has not come yet");
            assert_eq!(unknown, at > now + TOLERANCE, "{shown}");
        }
    }
}
