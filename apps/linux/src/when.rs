// SPDX-License-Identifier: GPL-3.0-only
//! Times as a person reads them. They are claims of a clock, never decisions.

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

/// `Dec 19, 18:02`.
pub fn minute(at: u64, now: u64) -> String {
    match local(at) {
        Some(time) => format!("{}, {}", day(at, now), time.strftime("%H:%M")),
        None => day(at, now),
    }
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
}
