// SPDX-License-Identifier: GPL-3.0-only
//! Times as a person reads them. They are claims of a clock, never decisions.

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};

fn local(at: u64) -> Option<ZonedDateTime> {
    let time = Timestamp::from_second(i64::try_from(at).ok()?).ok()?;
    Some(time.to_zoned_datetime(TimeZone::system()))
}

/// `Dec 19`, or `Dec 19, 2025` in another year than `now`.
pub fn day(at: u64, now: u64) -> String {
    let (Some(at), Some(now)) = (local(at), local(now)) else {
        return "at an unknown time".into();
    };
    let form = match at.year() == now.year() {
        true => "%b %-d",
        false => "%b %-d, %Y",
    };
    at.strftime(form).to_string()
}

/// `Today`, and otherwise the same.
pub fn recently(at: u64, now: u64) -> String {
    let day = day(at, now);
    match day == self::day(now, now) {
        true => "Today".into(),
        false => day,
    }
}

/// `Dec 19, 18:02`.
pub fn minute(at: u64, now: u64) -> String {
    match local(at) {
        Some(time) => format!("{}, {}", day(at, now), time.strftime("%H:%M")),
        None => day(at, now),
    }
}

/// How many days are left until the end of a day like `2026-12-24`, or of a month
/// like `2026-12`, and that day as a person reads it.
pub fn until(text: &str, now: u64) -> Option<(i64, String)> {
    let day: Date = match text.len() {
        7 => format!("{text}-01").parse::<Date>().ok()?.last_of_month(),
        10 => text.parse().ok()?,
        _ => return None,
    };
    let left = local(now)?.date().until(day).ok()?.get_days();
    Some((left.into(), day.strftime("%b %-d, %Y").to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_like_a_date() {
        // Noon in UTC is the same day in every zone from -11 to +11.
        let (now, noon) = (1_798_027_200, 1_797_681_600);
        assert_eq!(day(noon, now), "Dec 19");
        assert!(minute(noon, now).starts_with("Dec 19, "));
        assert_eq!(day(noon - 365 * 86_400, now), "Dec 19, 2025");
        assert_eq!(day(u64::MAX, now), "at an unknown time");
    }

    #[test]
    fn counts_the_days_that_are_left() {
        let now = 1_798_027_200; // noon in UTC on December 23, 2026
        let shown = |left, day: &str| Some((left, day.to_owned()));
        assert_eq!(until("2026-12-24", now), shown(1, "Dec 24, 2026"));
        assert_eq!(until("2026-12", now), shown(8, "Dec 31, 2026"));
        assert_eq!(until("2027-02", now), shown(67, "Feb 28, 2027"));
        assert_eq!(until("2025-12-23", now), shown(-365, "Dec 23, 2025"));
        for wrong in ["", "soon", "2026-13", "2026-02-30", "12/2026"] {
            assert_eq!(until(wrong, now), None, "{wrong}");
        }
    }
}
