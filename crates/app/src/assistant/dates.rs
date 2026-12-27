//! Points in time in words, by the clock of this computer.

use std::time::SystemTime;

use jiff::ZonedDateTime;

/// "at 14:32" for today, "on 2026-12-29 at 14:32" for another day.
pub(super) fn when(time: SystemTime) -> String {
    let now = ZonedDateTime::now();
    match ZonedDateTime::try_from(time) {
        Ok(time) => seen_from(&time, &now),
        // Too far away to be written.
        Err(_) => "later".to_owned(),
    }
}

/// For a list: "Today, 14:32", or "2026-12-29, 14:32".
pub(super) fn listed(time: SystemTime) -> String {
    let words = when(time);
    match words.strip_prefix("at ") {
        Some(hour) => format!("Today, {hour}"),
        None => words.trim_start_matches("on ").replace(" at ", ", "),
    }
}

fn seen_from(time: &ZonedDateTime, now: &ZonedDateTime) -> String {
    let format = match time.date() == now.date() {
        true => "at %H:%M",
        false => "on %Y-%m-%d at %H:%M",
    };
    time.strftime(format).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_day_is_named() {
        let zoned = |text: &str| -> ZonedDateTime { text.parse().unwrap() };
        let now = zoned("2026-12-26T23:10[Europe/London]");
        assert_eq!(seen_from(&zoned("2026-12-26T23:50[Europe/London]"), &now), "at 23:50");
        let later = zoned("2026-12-27T04:05[Europe/London]");
        assert_eq!(seen_from(&later, &now), "on 2026-12-27 at 04:05");
    }
}
