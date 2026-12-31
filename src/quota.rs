use std::time::{SystemTime, UNIX_EPOCH};

const DAY: u64 = 86_400;
// The last second representable as a four-digit UTC year.
const MAX_TIMESTAMP: u64 = 253_402_300_799;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResetTime(u64);

impl ResetTime {
    pub fn from_unix(timestamp: u64) -> Option<Self> {
        (1..=MAX_TIMESTAMP)
            .contains(&timestamp)
            .then_some(Self(timestamp))
    }

    pub fn countdown(self, now: u64) -> String {
        let seconds = self.0.saturating_sub(now);
        let (days, hours, minutes, seconds) = (
            seconds / DAY,
            seconds % DAY / 3_600,
            seconds % 3_600 / 60,
            seconds % 60,
        );
        match (days, hours, minutes, seconds) {
            (0, 0, 0, 0) => "Due".to_owned(),
            (0, 0, 0, s) => format!("{s}s"),
            (0, 0, m, s) => format!("{m}m {s}s"),
            (0, h, m, _) => format!("{h}h {m}m"),
            (d, h, _, _) => format!("{d}d {h}h"),
        }
    }

    pub fn elapsed_percent(self, now: u64, window_minutes: u64) -> Option<f64> {
        let length = window_minutes * 60;
        let left = self.0.checked_sub(now)?;
        (left > 0 && left <= length).then(|| 100.0 * (length - left) as f64 / length as f64)
    }

    pub fn short_utc(self, now: u64, weekly: bool) -> String {
        if self.0 <= now {
            return "Due".to_owned();
        }
        let days = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
        let day = if weekly || self.0 / DAY != now / DAY {
            days[(self.0 / DAY % 7) as usize]
        } else {
            ""
        };
        let clock = format!("{:02}:{:02}Z", self.0 % DAY / 3600, self.0 % 3600 / 60);
        if day.is_empty() {
            clock
        } else {
            format!("{day} {clock}")
        }
    }

    pub fn utc(self, now: u64) -> String {
        let hour = self.0 % DAY / 3_600;
        let minute = self.0 % 3_600 / 60;
        if self.0 / DAY == now / DAY {
            return format!("{hour:02}:{minute:02} UTC");
        }
        let months = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let (year, month, day) = utc_date(self.0);
        let month = months[month];
        if year == utc_date(now.min(MAX_TIMESTAMP)).0 {
            format!("{month} {day} {hour:02}:{minute:02} UTC")
        } else {
            format!("{month} {day} {year} {hour:02}:{minute:02} UTC")
        }
    }
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn utc_date(timestamp: u64) -> (u64, usize, u64) {
    // A Gregorian cycle contains 146097 days and repeats every 400 years.
    let days = timestamp / DAY;
    let mut year = 1970 + days / 146_097 * 400;
    let mut remaining = days % 146_097;
    let leap = |year: u64| {
        year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
    };
    loop {
        let length = 365 + u64::from(leap(year));
        if remaining < length {
            break;
        }
        remaining -= length;
        year += 1;
    }
    for (month, length) in [
        31,
        28 + u64::from(leap(year)),
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ]
    .into_iter()
    .enumerate()
    {
        if remaining < length {
            return (year, month, remaining + 1);
        }
        remaining -= length;
    }
    unreachable!("a valid Gregorian day belongs to a month")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn countdown_handles_boundaries_and_due_snapshots() {
        let reset = ResetTime::from_unix(1_000_000).unwrap();
        for (difference, expected) in [
            (0, "Due"),
            (35, "35s"),
            (60, "1m 0s"),
            (750, "12m 30s"),
            (8_100, "2h 15m"),
            (302_400, "3d 12h"),
        ] {
            assert_eq!(reset.countdown(1_000_000 - difference), expected);
        }
        assert_eq!(reset.countdown(1_000_001), "Due");
    }

    #[test]
    fn utc_format_does_not_use_the_servers_timezone() {
        // 2024-02-29 15:30 UTC.
        let reset = ResetTime::from_unix(1_709_220_600).unwrap();
        assert_eq!(reset.utc(1_709_220_600 - 60), "15:30 UTC");
        assert_eq!(reset.utc(1_709_220_600 - DAY), "Feb 29 15:30 UTC");
        assert_eq!(reset.utc(1_609_459_200), "Feb 29 2024 15:30 UTC");
        assert_eq!(utc_date(MAX_TIMESTAMP), (9999, 11, 31));
        assert_eq!(ResetTime::from_unix(0), None);
        assert_eq!(ResetTime::from_unix(MAX_TIMESTAMP + 1), None);
    }
}
